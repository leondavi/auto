//! Composition: turn a flow plus command-line options into one or more
//! brand-neutral [`AgentRequest`]s.
//!
//! This is where skills become a system preamble, prompt templates get their
//! `{{variables}}` filled in, and target files are resolved from `--path` or
//! the flow's defaults.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::brands::AgentRequest;
use crate::catalog::{self, Catalog, Flow, Mode, Skill};
use crate::config::{Autonomy, Workspace};

/// Options for a single flow run, gathered from the CLI or the UI.
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// Target paths; when non-empty they replace the flow's `files`.
    pub paths: Vec<String>,
    /// Extra template variables (`--var key=value`).
    pub vars: Vec<(String, String)>,
    pub brand: Option<String>,
    pub model: Option<String>,
    pub autonomy: Option<Autonomy>,
    /// Extra free-form instruction appended to every prompt.
    pub note: Option<String>,
    /// Arguments after `--`, forwarded to the agent CLI.
    pub passthrough: Vec<String>,
    /// Run the agent in this folder instead of the flow's `workdir`
    /// (`auto compare` gives each agent its own copy).
    pub workdir: Option<PathBuf>,
}

/// One agent invocation in a flow run.
#[derive(Debug, Clone)]
pub struct Step {
    /// Prompt name(s) for progress output.
    pub label: String,
    pub request: AgentRequest,
}

/// A fully composed run, ready for a brand adapter.
#[derive(Debug, Clone)]
pub struct Plan {
    pub flow: String,
    pub brand: String,
    pub targets: Vec<PathBuf>,
    pub workdir: PathBuf,
    pub steps: Vec<Step>,
    /// Non-fatal notes for the user (e.g. targets that do not exist yet).
    pub warnings: Vec<String>,
}

/// Compose a [`Plan`] for `flow`.
pub fn plan(ws: &Workspace, cat: &Catalog, flow: &Flow, opts: &RunOptions) -> Result<Plan> {
    let cwd = std::env::current_dir().context("reading current directory")?;
    let workdir = match (&opts.workdir, &flow.workdir) {
        (Some(dir), _) => dir.clone(),
        (None, Some(dir)) => absolutize(&cwd, &crate::config::expand_tilde(dir)),
        (None, None) => cwd.clone(),
    };
    if !workdir.is_dir() {
        bail!(
            "flow '{}' has workdir {} which does not exist",
            flow.name,
            workdir.display()
        );
    }

    let mut warnings = Vec::new();
    let patterns: &[String] = if opts.paths.is_empty() {
        &flow.files
    } else {
        &opts.paths
    };
    let targets = resolve_targets(&cwd, patterns, &mut warnings)?;

    let skills = catalog::resolve_skills(cat, flow)?;
    let prompts = catalog::resolve_prompts(cat, flow)?;
    if prompts.is_empty() {
        bail!("flow '{}' has no prompts", flow.name);
    }
    if targets.is_empty() && prompts.iter().any(|(_, body)| needs_target(body)) {
        bail!(
            "flow '{}' needs a target — pass one with `--path <file>` (or give the flow default `files`)",
            flow.name
        );
    }

    let vars = variables(flow, &targets, &workdir, &opts.vars);
    let requested = opts
        .brand
        .clone()
        .or_else(|| flow.brand.clone())
        .unwrap_or_else(|| ws.config.default_brand.clone());
    // Canonical id, so `--brand Claude` still finds `brands.claude` settings.
    let brand =
        crate::brands::find(&ws.config, &requested).map_or(requested, |b| b.id().to_string());
    let settings = ws.config.brand(&brand);

    let base = AgentRequest {
        system: skills_preamble(&skills),
        system_file: None,
        structured: false,
        prompt: String::new(),
        add_dirs: skills.iter().filter_map(|s| s.dir.clone()).collect(),
        model: opts
            .model
            .clone()
            .or_else(|| flow.model.clone())
            .or(settings.model.clone()),
        autonomy: opts
            .autonomy
            .or(flow.autonomy)
            .unwrap_or(ws.config.autonomy),
        extra_args: settings
            .extra_args
            .iter()
            .chain(&flow.extra_args)
            .chain(&opts.passthrough)
            .cloned()
            .collect(),
    };

    let render_one =
        |body: &str| finish_prompt(&render(body, &vars), &targets, opts.note.as_deref());
    let steps = match flow.mode {
        Mode::Combined => {
            let text = if prompts.len() == 1 {
                render_one(&prompts[0].1)
            } else {
                let parts: Vec<String> = prompts
                    .iter()
                    .enumerate()
                    .map(|(i, (_, body))| {
                        format!(
                            "## Task {} of {}\n\n{}",
                            i + 1,
                            prompts.len(),
                            render(body, &vars)
                        )
                    })
                    .collect();
                finish_prompt(&parts.join("\n\n"), &targets, opts.note.as_deref())
            };
            let label = prompts
                .iter()
                .map(|(n, _)| n.as_str())
                .collect::<Vec<_>>()
                .join(" + ");
            vec![Step {
                label,
                request: AgentRequest {
                    prompt: text,
                    ..base
                },
            }]
        }
        Mode::Sequential => prompts
            .iter()
            .map(|(name, body)| Step {
                label: name.clone(),
                request: AgentRequest {
                    prompt: render_one(body),
                    ..base.clone()
                },
            })
            .collect(),
    };

    Ok(Plan {
        flow: flow.name.clone(),
        brand,
        targets,
        workdir,
        steps,
        warnings,
    })
}

/// Expand target patterns (paths, directories or globs) relative to `cwd`.
pub fn resolve_targets(
    cwd: &Path,
    patterns: &[String],
    warnings: &mut Vec<String>,
) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for raw in patterns {
        let expanded = crate::config::expand_tilde(raw);
        let full = absolutize(cwd, &expanded);
        if raw.contains(['*', '?', '[']) {
            // Escape the base folder so `[`/`*` in *its* name are literal;
            // only the user's pattern is a glob.
            let pattern = if expanded.is_absolute() {
                expanded.to_string_lossy().into_owned()
            } else {
                let base = glob::Pattern::escape(&cwd.to_string_lossy());
                format!("{base}{}{raw}", std::path::MAIN_SEPARATOR)
            };
            let mut matched = false;
            for entry in glob::glob(&pattern).with_context(|| format!("bad glob '{raw}'"))? {
                out.push(entry?);
                matched = true;
            }
            if !matched {
                warnings.push(format!("pattern '{raw}' matched no files"));
            }
        } else {
            if !full.exists() {
                warnings.push(format!(
                    "'{raw}' does not exist yet (the agent may create it)"
                ));
            }
            out.push(full);
        }
    }
    // Keep the first occurrence of each path, preserving order.
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(p.clone()));
    Ok(out)
}

/// Whether a prompt template refers to its targets.
fn needs_target(body: &str) -> bool {
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("{{path}}") || compact.contains("{{files}}")
}

/// Build the system preamble that loads every skill of the flow.
pub fn skills_preamble(skills: &[&Skill]) -> Option<String> {
    if skills.is_empty() {
        return None;
    }
    let mut text = String::from(
        "# Loaded skills\n\nThe following skills are loaded for this task. Follow their \
         instructions and conventions closely; they take precedence over general habits.\n",
    );
    for skill in skills {
        text.push_str(&format!("\n## Skill: {}\n", skill.name));
        if !skill.description.is_empty() {
            text.push_str(&format!("_{}_\n", skill.description));
        }
        if let Some(dir) = &skill.dir {
            text.push_str(&format!(
                "Resources for this skill live in `{}`.\n",
                dir.display()
            ));
        }
        text.push('\n');
        text.push_str(skill.body.trim());
        text.push('\n');
    }
    Some(text)
}

/// Template variables available to prompts as `{{name}}`.
fn variables(
    flow: &Flow,
    targets: &[PathBuf],
    workdir: &Path,
    extra: &[(String, String)],
) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    let list: Vec<String> = targets.iter().map(|p| p.display().to_string()).collect();
    vars.insert(
        "files".into(),
        list.iter()
            .map(|p| format!("- {p}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    vars.insert("path".into(), list.first().cloned().unwrap_or_default());
    vars.insert("flow".into(), flow.name.clone());
    vars.insert("cwd".into(), workdir.display().to_string());
    for (k, v) in extra {
        vars.insert(k.clone(), v.clone());
    }
    vars
}

/// Replace `{{ name }}` placeholders. Unknown placeholders are left intact.
pub fn render(template: &str, vars: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let key = after[..end].trim();
                match vars.get(key) {
                    Some(value) => out.push_str(value),
                    None => out.push_str(&rest[start..start + 2 + end + 2]),
                }
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Append the target list (unless the template already placed it) and the
/// optional user note.
fn finish_prompt(rendered: &str, targets: &[PathBuf], note: Option<&str>) -> String {
    let mut text = rendered.trim_end().to_string();
    let mentions_all = targets
        .iter()
        .all(|t| text.contains(&t.display().to_string()));
    if !targets.is_empty() && !mentions_all {
        text.push_str("\n\n# Target files\n\nApply this to:\n");
        for t in targets {
            text.push_str(&format!("- {}\n", t.display()));
        }
    }
    if let Some(note) = note.filter(|n| !n.trim().is_empty()) {
        text.push_str(&format!(
            "\n\n# Additional instructions\n\n{}\n",
            note.trim()
        ));
    }
    text
}

fn absolutize(base: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

/// Parse `key=value` for `--var`.
pub fn parse_var(raw: &str) -> Result<(String, String), String> {
    raw.split_once('=')
        .map(|(k, v)| (k.trim().to_string(), v.to_string()))
        .filter(|(k, _)| !k.is_empty())
        .ok_or_else(|| format!("expected key=value, got '{raw}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_fills_known_and_keeps_unknown() {
        let mut vars = BTreeMap::new();
        vars.insert("path".to_string(), "a.md".to_string());
        assert_eq!(
            render("Edit {{ path }} and {{other}}", &vars),
            "Edit a.md and {{other}}"
        );
        assert_eq!(render("open {{ never", &vars), "open {{ never");
    }

    #[test]
    fn target_section_only_when_not_mentioned() {
        let t = vec![PathBuf::from("/x/a.md")];
        assert!(finish_prompt("Fix it", &t, None).contains("# Target files"));
        assert!(!finish_prompt("Fix /x/a.md", &t, None).contains("# Target files"));
    }

    #[test]
    fn targets_dedup_and_escape_base() {
        let base = std::env::temp_dir().join(format!("auto-[t]-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("a.md"), "").unwrap();
        std::fs::write(base.join("b.md"), "").unwrap();
        let mut warnings = Vec::new();
        let pats = ["a.md".to_string(), "b.md".to_string(), "*.md".to_string()];
        let out = resolve_targets(&base, &pats, &mut warnings).unwrap();
        assert_eq!(out, [base.join("a.md"), base.join("b.md")]);
        assert!(warnings.is_empty(), "{warnings:?}");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn detects_target_placeholders() {
        assert!(needs_target("Edit {{ path }} now"));
        assert!(!needs_target("Summarise the repo"));
    }

    #[test]
    fn parse_var_requires_key() {
        assert_eq!(parse_var("a=b=c").unwrap(), ("a".into(), "b=c".into()));
        assert!(parse_var("=x").is_err());
        assert!(parse_var("nokey").is_err());
    }
}
