//! `auto export`: write flows in each agent CLI's *own* format, so auto
//! complements those formats instead of competing with them.
//!
//! A flow becomes a native command (a Claude Code slash command, a Copilot
//! prompt file, a Gemini TOML command, a Codex prompt) and its skills are
//! copied into the CLI's skills folder as standard `SKILL.md` folders. The
//! per-brand formats live in `brands/<brand>/export.rs`; this module holds
//! everything shared: placeholder mapping, skill rendering, writing files.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Serialize;

use crate::brands::{self, Brand};
use crate::catalog::flow::VarDecl;
use crate::catalog::{self, Catalog, Flow, Skill};
use crate::config::{user_dir, Workspace};
use crate::term;

/// Where a CLI keeps commands and skills: project-relative paths, and
/// home-relative paths for user-wide installs (`None` = not supported).
#[derive(Debug, Clone, Copy)]
pub struct NativeLayout {
    pub commands: &'static str,
    pub user_commands: Option<&'static str>,
    pub skills: &'static str,
    pub user_skills: Option<&'static str>,
}

/// A flow, flattened for rendering as a native command.
#[derive(Debug, Clone)]
pub struct CommandDoc {
    pub name: String,
    pub description: String,
    /// Prompt text with auto's `{{placeholders}}` still in place.
    pub body: String,
    /// Names of skills the command relies on (exported alongside).
    pub skills: Vec<String>,
    pub model: Option<String>,
    /// Declared variables, in order (they follow the target file as
    /// arguments of the native command).
    pub vars: Vec<VarDecl>,
    /// Shell commands the flow may run without asking (`allow_commands`);
    /// brands that support it pre-approve them (Claude: `allowed-tools`).
    pub allow_commands: Vec<String>,
    /// The flow works on the repository, not on files given to it (the
    /// built-in handover flows): arguments are its variables from `$1`.
    pub no_files: bool,
}

/// How a brand spells command arguments, for [`CommandDoc::render_body`].
pub struct ArgSyntax<'a> {
    /// The first target file (`$1`).
    pub path: &'a str,
    /// All arguments (`$ARGUMENTS`).
    pub files: &'a str,
    /// Declared variable number `i` (0-based) named `name`.
    pub var: &'a dyn Fn(usize, &VarDecl) -> String,
    /// Where this brand's exported skills live (for `{{skill_dir:x}}`).
    pub skills_dir: &'a str,
}

/// A variable only auto sets (description starts with `internal:`).
fn is_internal(v: &VarDecl) -> bool {
    v.description.starts_with("internal:")
}

impl CommandDoc {
    /// The variables a person passes as arguments, in order.
    fn args(&self) -> impl Iterator<Item = &VarDecl> {
        self.vars.iter().filter(|v| !is_internal(v))
    }

    /// Body with `{{path}}` / `{{files}}` mapped (test helper).
    #[cfg(test)]
    pub fn body_with(&self, path: &str, files: &str) -> String {
        let var = |_: usize, v: &VarDecl| format!("<{}>", v.name);
        self.render_body(&ArgSyntax {
            path,
            files,
            var: &var,
            skills_dir: "",
        })
    }

    /// Body with every auto placeholder mapped to the brand's syntax:
    /// targets, declared variables (`{{out}}` → `$2` …) and skill folders.
    /// Ends with a short argument guide so the agent knows what it got.
    pub fn render_body(&self, syntax: &ArgSyntax) -> String {
        let mut map: Vec<(String, String)> = vec![
            ("path".into(), syntax.path.to_string()),
            ("files".into(), syntax.files.to_string()),
        ];
        for v in &self.vars {
            if is_internal(v) {
                // Set only by auto itself (e.g. the handover driver).
                map.push((v.name.clone(), String::new()));
            }
        }
        for (i, v) in self.args().enumerate() {
            map.push((v.name.clone(), (syntax.var)(i, v)));
        }
        if !syntax.skills_dir.is_empty() {
            for skill in &self.skills {
                map.push((
                    format!("skill_dir:{skill}"),
                    format!("{}/{skill}", syntax.skills_dir),
                ));
            }
        }
        let mut text = replace_placeholders(&self.body, &map);
        if !self.no_files && !mentions_targets(&self.body) {
            text.push_str(&format!("\n\nTarget files: {}", syntax.files));
        }
        if self.args().next().is_some() {
            text.push_str(if self.no_files {
                "\n\nArguments, in order: "
            } else {
                "\n\nArguments, in order: the target file, then "
            });
            let names: Vec<String> = self
                .args()
                .enumerate()
                .map(|(i, v)| {
                    let desc = if v.description.is_empty() {
                        String::new()
                    } else {
                        format!(" — {}", v.description)
                    };
                    let default = v
                        .default
                        .as_ref()
                        .filter(|d| !d.is_empty())
                        .map_or(String::new(), |d| format!(" (default: {d})"));
                    format!("{}{desc}{default} = {}", v.name, (syntax.var)(i, v))
                })
                .collect();
            text.push_str(&names.join("; "));
            text.push('.');
        }
        if !self.skills.is_empty() {
            let list: Vec<String> = self.skills.iter().map(|s| format!("`{s}`")).collect();
            text.push_str(&format!(
                "\n\nUse the {} skill{} for this task.\n",
                list.join(", "),
                if list.len() == 1 { "" } else { "s" }
            ));
        }
        text
    }

    /// `<file> <out> …` for argument hints.
    pub fn argument_hint(&self) -> String {
        let mut hint = if self.no_files {
            String::new()
        } else {
            String::from("<file>")
        };
        for v in self.args() {
            hint.push_str(&if v.required {
                format!(" <{}>", v.name)
            } else {
                format!(" [{}]", v.name)
            });
        }
        hint.trim_start().to_string()
    }
}

/// `$N` for declared variable `i`: `$1` is the file, variables follow.
fn positional_var(i: usize, _: &VarDecl) -> String {
    format!("${}", i + 2)
}

/// `$N` for a flow without files: variables start at `$1`.
fn positional_var_no_file(i: usize, _: &VarDecl) -> String {
    format!("${}", i + 1)
}

/// Positional syntax shared by Claude Code and Codex prompts: `$1` = the
/// file, `$2…` = declared variables in order. Without variables
/// `$ARGUMENTS` stands for every file; with them, one file is passed.
pub fn positional<'a>(cmd: &CommandDoc, skills_dir: &'a str) -> ArgSyntax<'a> {
    ArgSyntax {
        path: "$1",
        files: if cmd.vars.is_empty() {
            "$ARGUMENTS"
        } else {
            "$1"
        },
        var: if cmd.no_files {
            &positional_var_no_file
        } else {
            &positional_var
        },
        skills_dir,
    }
}

/// One file of a native command, relative to the commands folder.
#[derive(Debug, Clone)]
pub struct NativeFile {
    pub file_name: String,
    pub content: String,
}

/// What `auto export` wrote (or would write), for `--json`.
#[derive(Debug, Clone, Serialize)]
pub struct Written {
    pub brand: String,
    pub path: PathBuf,
    pub kind: &'static str,
    pub status: &'static str,
}

/// Options for one export.
#[derive(Debug, Clone)]
pub struct ExportOptions {
    /// Brand ids, or empty for every brand with a native format.
    pub brands: Vec<String>,
    /// Install user-wide (home folder) instead of into a project.
    pub user: bool,
    /// Project root (default: current folder).
    pub out: PathBuf,
    pub force: bool,
    pub dry_run: bool,
    /// Symlink folder skills to their source instead of copying them, so
    /// the exported copy can't drift.
    pub link: bool,
    /// Write nothing; report exported files that are missing or differ from
    /// what auto would write now ("out of date").
    pub check: bool,
}

/// Replace `{{ path }}` and `{{ files }}` (any spacing) with CLI syntax.
#[cfg(test)]
pub fn map_placeholders(text: &str, path: &str, files: &str) -> String {
    replace_placeholders(
        text,
        &[("path".into(), path.into()), ("files".into(), files.into())],
    )
}

/// Replace every `{{ key }}` found in `map`; leave the rest untouched.
fn replace_placeholders(text: &str, map: &[(String, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let key = after[..end].trim();
                match map.iter().find(|(k, _)| k == key) {
                    Some((_, v)) => out.push_str(v),
                    None => out.push_str(&rest[start..start + end + 4]),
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

fn mentions_targets(body: &str) -> bool {
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("{{path}}") || compact.contains("{{files}}")
}

/// A standard `SKILL.md` (front-matter + body), understood by every CLI
/// that supports Agent Skills.
pub fn skill_markdown(name: &str, description: &str, body: &str) -> String {
    let desc = description.replace('\n', " ");
    format!(
        "---\nname: {name}\ndescription: {}\n---\n\n{}\n",
        yaml_scalar(&desc),
        body.trim()
    )
}

/// Quote a YAML scalar when it contains characters YAML would misread.
/// Always a double-quoted scalar: YAML has too many special cases (`key:`,
/// `# …`, `true`, `2024`, leading spaces…) to quote selectively. JSON string
/// escaping is valid YAML double-quoted syntax.
fn yaml_scalar(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// Flatten a flow's prompts into one command body.
pub fn command_doc(cat: &Catalog, flow: &Flow) -> Result<CommandDoc> {
    let prompts = catalog::resolve_prompts(cat, flow)?;
    let body = if prompts.len() == 1 {
        prompts[0].1.trim().to_string()
    } else {
        prompts
            .iter()
            .enumerate()
            .map(|(i, (_, p))| format!("## Step {} of {}\n\n{}", i + 1, prompts.len(), p.trim()))
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    Ok(CommandDoc {
        name: flow.name.clone(),
        description: if flow.description.is_empty() {
            format!("auto flow {}", flow.name)
        } else {
            flow.description.clone()
        },
        body,
        skills: flow.skills.clone(),
        model: flow.model.clone(),
        vars: flow.vars.clone(),
        allow_commands: flow.allow_commands.clone(),
        no_files: flow.source.to_string_lossy().starts_with("builtin:"),
    })
}

/// Export the named flows (or all) for the selected brands.
pub fn export(ws: &Workspace, flows: &[String], opts: &ExportOptions) -> Result<Vec<Written>> {
    let cat = Catalog::load(ws);
    let selected: Vec<&Flow> = if flows.is_empty() {
        // Chains have no prompt of their own to export.
        for chain in cat.flows.iter().filter(|f| f.is_chain()) {
            term::dim(&format!(
                "{} is a chain — not exported; run it with `auto {}`",
                chain.name, chain.name
            ));
        }
        cat.flows.iter().filter(|f| !f.is_chain()).collect()
    } else {
        let named = flows
            .iter()
            .map(|f| cat.require_flow(f))
            .collect::<Result<Vec<_>>>()?;
        if let Some(chain) = named.iter().find(|f| f.is_chain()) {
            bail!(
                "{} is a chain — agents can't run chains natively; run it with `auto {}`",
                chain.name,
                chain.name
            );
        }
        named
    };
    if selected.is_empty() {
        bail!("no flows to export");
    }
    let targets = target_brands(ws, &opts.brands)?;
    let mut written = Vec::new();
    for brand in &targets {
        let layout = brand.native_layout().expect("filtered to native brands");
        let Some((commands_dir, skills_dir)) = roots(&layout, opts)? else {
            term::warn(&format!(
                "{} has no user-wide folder for commands — skipped (export into a project instead)",
                brand.display_name()
            ));
            continue;
        };
        for flow in &selected {
            let doc = command_doc(&cat, flow)?;
            if let Some(file) = brand.render_command(&doc) {
                // Defence in depth (names are also checked when loading):
                // an export never writes outside its folder.
                if !catalog::safe_name(&file.file_name) {
                    bail!(
                        "refusing to export '{}': its name points outside the export folder",
                        file.file_name
                    );
                }
                let path = commands_dir.join(&file.file_name);
                written.push(write(brand.id(), &path, "command", &file.content, opts)?);
            }
            for skill in catalog::resolve_skills(&cat, flow)? {
                written.extend(write_skill(brand.id(), &skills_dir, skill, opts)?);
            }
        }
    }
    Ok(written)
}

/// Install one skill (by content) into every selected brand's skills
/// folder — used by `auto teach`.
pub fn install_skill(
    ws: &Workspace,
    name: &str,
    description: &str,
    body: &str,
    opts: &ExportOptions,
) -> Result<Vec<Written>> {
    let mut written = Vec::new();
    for brand in target_brands(ws, &opts.brands)? {
        let layout = brand.native_layout().expect("filtered to native brands");
        let Some((_, skills_dir)) = roots(&layout, opts)? else {
            continue;
        };
        let path = skills_dir.join(name).join("SKILL.md");
        written.push(write(
            brand.id(),
            &path,
            "skill",
            &skill_markdown(name, description, body),
            opts,
        )?);
    }
    Ok(written)
}

/// Brands to export to: the requested ones, or every brand with a native
/// format. Requesting a brand without one is an error.
fn target_brands(ws: &Workspace, requested: &[String]) -> Result<Vec<Box<dyn Brand>>> {
    let all = brands::registry(&ws.config);
    if requested.is_empty() || requested.iter().any(|b| b == "all") {
        return Ok(all
            .into_iter()
            .filter(|b| b.native_layout().is_some())
            .collect());
    }
    requested
        .iter()
        .map(|id| {
            let brand =
                brands::find(&ws.config, id).with_context(|| format!("unknown brand '{id}'"))?;
            if brand.native_layout().is_none() {
                bail!(
                    "{} has no native command format to export to",
                    brand.display_name()
                );
            }
            Ok(brand)
        })
        .collect()
}

/// Resolve the commands and skills folders for the chosen scope.
fn roots(layout: &NativeLayout, opts: &ExportOptions) -> Result<Option<(PathBuf, PathBuf)>> {
    if !opts.user {
        return Ok(Some((
            opts.out.join(layout.commands),
            opts.out.join(layout.skills),
        )));
    }
    let home = user_dir().context("cannot find your home folder")?;
    Ok(match (layout.user_commands, layout.user_skills) {
        (Some(c), Some(s)) => Some((home.join(c), home.join(s))),
        _ => None,
    })
}

/// Write one file unless it exists (and `--force` was not given).
fn write(
    brand: &str,
    path: &Path,
    kind: &'static str,
    content: &str,
    opts: &ExportOptions,
) -> Result<Written> {
    write_bytes(brand, path, kind, content.as_bytes(), opts)
}

/// `write` for any content, text or binary.
fn write_bytes(
    brand: &str,
    path: &Path,
    kind: &'static str,
    content: &[u8],
    opts: &ExportOptions,
) -> Result<Written> {
    let exists = path.exists();
    let unchanged = exists && fs::read(path).is_ok_and(|c| c == content);
    let status = if unchanged {
        "unchanged"
    } else if opts.check {
        if exists {
            "out of date"
        } else {
            "missing"
        }
    } else if exists && !opts.force {
        "skipped (exists — use --force)"
    } else if opts.dry_run {
        if exists {
            "would overwrite"
        } else {
            "would create"
        }
    } else {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        fs::write(path, content).with_context(|| format!("writing {}", path.display()))?;
        if exists {
            "overwritten"
        } else {
            "created"
        }
    };
    Ok(Written {
        brand: brand.to_string(),
        path: path.to_path_buf(),
        kind,
        status,
    })
}

/// Write a skill folder: `SKILL.md` plus any resource files next to it.
fn write_skill(
    brand: &str,
    skills_dir: &Path,
    skill: &Skill,
    opts: &ExportOptions,
) -> Result<Vec<Written>> {
    if !catalog::safe_name(&skill.name) {
        bail!(
            "refusing to export skill '{}': its name points outside the export folder",
            skill.name
        );
    }
    let dir = skills_dir.join(&skill.name);
    if opts.link {
        if let Some(src) = &skill.dir {
            return Ok(vec![link_skill(brand, src, &dir, opts)?]);
        }
        // Single-file skills have no folder to link; they're written as usual.
    }
    // Exported earlier with --link: the folder *is* the source, so it is up
    // to date by definition — even for `--check` without `--link`. Only an
    // explicit --force (without --link) replaces the link with a copy.
    if let Some(src) = &skill.dir {
        if links_to(&dir, src) {
            if !opts.force || opts.check || opts.dry_run {
                return Ok(vec![Written {
                    brand: brand.to_string(),
                    path: dir,
                    kind: "skill link",
                    status: "unchanged",
                }]);
            }
            fs::remove_file(&dir).with_context(|| format!("replacing link {}", dir.display()))?;
        }
    }
    // A link to some other folder (another skill's source, exported earlier
    // with --link): writing through it would overwrite that source. Only
    // --force replaces the link itself, never what it points to.
    let foreign_link = fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink());
    if foreign_link {
        if opts.check || opts.dry_run || !opts.force {
            return Ok(vec![Written {
                brand: brand.to_string(),
                path: dir,
                kind: "skill link",
                status: if opts.check {
                    "out of date"
                } else if opts.dry_run && opts.force {
                    "would replace link"
                } else {
                    "skipped (a link to another folder — use --force)"
                },
            }]);
        }
        fs::remove_file(&dir).with_context(|| format!("replacing link {}", dir.display()))?;
    }
    let mut out = vec![write(
        brand,
        &dir.join("SKILL.md"),
        "skill",
        &skill_markdown(&skill.name, &skill.description, &skill.body),
        opts,
    )?];
    if let Some(src) = &skill.dir {
        for (rel, file) in resource_files(src)? {
            let content = fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            match String::from_utf8(content) {
                Ok(text) => out.push(write(
                    brand,
                    &dir.join(&rel),
                    "skill resource",
                    &text,
                    opts,
                )?),
                Err(raw) => out.push(write_bytes(
                    brand,
                    &dir.join(&rel),
                    "skill resource",
                    raw.as_bytes(),
                    opts,
                )?),
            }
        }
    }
    Ok(out)
}

/// `--link`: make `dest` a symlink to the skill's source folder.
fn link_skill(brand: &str, src: &Path, dest: &Path, opts: &ExportOptions) -> Result<Written> {
    let src = fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
    let current = fs::read_link(dest).ok();
    let status = if current.as_deref() == Some(src.as_path()) {
        "unchanged"
    } else if opts.check {
        if dest.exists() {
            "out of date"
        } else {
            "missing"
        }
    } else if dest.exists() && !opts.force {
        "skipped (exists — use --force)"
    } else if opts.dry_run {
        "would link"
    } else {
        if dest.is_dir() && current.is_none() {
            fs::remove_dir_all(dest).with_context(|| format!("replacing {}", dest.display()))?;
        } else if dest.exists() || current.is_some() {
            fs::remove_file(dest).with_context(|| format!("replacing {}", dest.display()))?;
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        symlink_dir(&src, dest).with_context(|| {
            format!("linking {} → {} (on Windows this needs Developer Mode; export without --link to copy)", dest.display(), src.display())
        })?;
        "linked"
    };
    Ok(Written {
        brand: brand.to_string(),
        path: dest.to_path_buf(),
        kind: "skill link",
        status,
    })
}

/// Is `dest` a symlink to `src` (compared after resolving both)?
fn links_to(dest: &Path, src: &Path) -> bool {
    let Ok(target) = fs::read_link(dest) else {
        return false;
    };
    let target = if target.is_relative() {
        dest.parent().map(|p| p.join(&target)).unwrap_or(target)
    } else {
        target
    };
    match (fs::canonicalize(&target), fs::canonicalize(src)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(unix)]
fn symlink_dir(src: &Path, dest: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(src, dest)
}

#[cfg(windows)]
fn symlink_dir(src: &Path, dest: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(src, dest)
}

/// Every file under a skill folder except its main `SKILL.md`.
fn resource_files(root: &Path) -> Result<Vec<(PathBuf, PathBuf)>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let path = entry?.path();
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            if path.is_dir() {
                stack.push(path);
            } else if !matches!(rel.to_str(), Some("SKILL.md" | "skill.md" | "README.md")) {
                out.push((rel, path));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Print an export result table.
pub fn print(written: &[Written], dry_run: bool) {
    let mut last = String::new();
    for w in written {
        if w.brand != last {
            println!("\n{} {}", term::accent("◆"), term::accent(&w.brand));
            last = w.brand.clone();
        }
        let mark = match w.status {
            "created" | "overwritten" | "copied" | "linked" => term::green("✓"),
            "out of date" | "missing" => term::red("✗"),
            s if s.starts_with("would") => term::cyan("○"),
            s if s.starts_with("skipped") => term::paint("!", term::palette::AMBER, true),
            _ => term::muted("="),
        };
        println!(
            "  {mark} {:<15} {}  {}",
            w.kind,
            w.path.display(),
            term::muted(w.status)
        );
    }
    if dry_run {
        term::dim("\n(dry run — nothing was written)");
    }
}

/// Escape text for a TOML multi-line string, preferring a literal string
/// (no escaping needed) when the text allows it.
pub fn toml_multiline(text: &str) -> String {
    // Literal strings can't hold `'''` or control characters (other than
    // tab and newline); fall back to an escaped basic string for those.
    let has_control = text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t');
    if !text.contains("'''") && !has_control {
        return format!("'''\n{text}'''");
    }
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' | '\t' => escaped.push(c),
            c if c.is_control() => escaped.push_str(&format!("\\u{:04X}", c as u32)),
            c => escaped.push(c),
        }
    }
    format!("\"\"\"\n{escaped}\"\"\"")
}

/// Escape a one-line TOML basic string.
pub fn toml_string(text: &str) -> String {
    format!(
        "\"{}\"",
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', " ")
    )
}

/// Front-matter value for Markdown command files (same quoting as skills).
pub fn yaml_value(s: &str) -> String {
    yaml_scalar(&s.replace('\n', " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_placeholders_and_keeps_others() {
        let out = map_placeholders(
            "Fix {{ path }} then {{files}} and {{tone}}",
            "$1",
            "$ARGUMENTS",
        );
        assert_eq!(out, "Fix $1 then $ARGUMENTS and {{tone}}");
    }

    #[test]
    fn body_appends_targets_and_skills_when_needed() {
        let doc = CommandDoc {
            name: "x".into(),
            description: "d".into(),
            body: "Summarise".into(),
            skills: vec!["style".into()],
            model: None,
            vars: vec![],
            allow_commands: vec![],
            no_files: false,
        };
        let body = doc.body_with("$1", "$ARGUMENTS");
        assert!(body.contains("Target files: $ARGUMENTS"));
        assert!(body.contains("Use the `style` skill"));
    }

    #[test]
    fn declared_vars_map_to_positional_arguments() {
        let doc = CommandDoc {
            name: "deck".into(),
            description: "d".into(),
            body: "Turn {{path}} into {{out}} ({{theme}}); see {{skill_dir:style}}/x.py; {{other}}"
                .into(),
            skills: vec!["style".into()],
            model: None,
            vars: vec![
                VarDecl {
                    name: "out".into(),
                    required: true,
                    ..VarDecl::default()
                },
                VarDecl {
                    name: "theme".into(),
                    default: Some("dark".into()),
                    ..VarDecl::default()
                },
            ],
            allow_commands: vec![],
            no_files: false,
        };
        let body = doc.render_body(&positional(&doc, ".claude/skills"));
        assert!(
            body.starts_with("Turn $1 into $2 ($3); see .claude/skills/style/x.py; {{other}}"),
            "{body}"
        );
        assert!(body.contains("out = $2") && body.contains("(default: dark) = $3"));
        assert_eq!(doc.argument_hint(), "<file> <out> [theme]");
    }

    #[test]
    fn built_in_handover_flows_take_no_file_and_preapprove_their_commands() {
        let cat = Catalog::default();
        let flow = catalog::builtin::flows()
            .into_iter()
            .find(|f| f.name == "takeover")
            .unwrap();
        let doc = command_doc(&cat, &flow).unwrap();
        assert!(doc.no_files);
        assert_eq!(doc.argument_hint(), "[name] [task]");
        let body = doc.render_body(&positional(&doc, ".claude/skills"));
        assert!(
            body.contains("auto takeover $1") && !body.contains("Target files"),
            "{body}"
        );
        let file =
            crate::brands::Brand::render_command(&crate::brands::claude::Claude, &doc).unwrap();
        assert!(
            file.content.contains(
                "allowed-tools: Bash(auto takeover:*), Bash(auto handover next:*), Bash(auto handover check:*), Bash(auto handover status:*), Bash(git status:*)"
            ),
            "{}",
            file.content
        );
    }

    #[cfg(unix)]
    #[test]
    fn linked_skills_are_up_to_date_for_check() {
        let root = std::env::temp_dir().join(format!("auto-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let src = root.join("home/skills/style");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("SKILL.md"), "---\nname: style\n---\nRules").unwrap();
        let skill = Skill {
            name: "style".into(),
            description: String::new(),
            body: "Rules".into(),
            path: src.join("SKILL.md"),
            dir: Some(src.clone()),
        };
        let skills_dir = root.join("proj/.claude/skills");
        let opts = |link, check| ExportOptions {
            brands: vec![],
            user: false,
            out: root.join("proj"),
            force: false,
            dry_run: false,
            link,
            check,
        };
        let linked = write_skill("claude", &skills_dir, &skill, &opts(true, false)).unwrap();
        assert_eq!(linked[0].status, "linked");
        // --check without --link: the link is up to date, not "out of date".
        let checked = write_skill("claude", &skills_dir, &skill, &opts(false, true)).unwrap();
        assert_eq!(checked[0].status, "unchanged");
    }

    #[cfg(unix)]
    #[test]
    fn force_replaces_a_link_to_another_skill_never_its_source() {
        let root = std::env::temp_dir().join(format!("auto-foreign-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        // A global skill exported earlier with --link ...
        let global = root.join("home/skills/style");
        fs::create_dir_all(&global).unwrap();
        fs::write(global.join("SKILL.md"), "global rules").unwrap();
        let skills_dir = root.join("proj/.claude/skills");
        fs::create_dir_all(&skills_dir).unwrap();
        symlink_dir(&global, &skills_dir.join("style")).unwrap();
        // ... and now the project's own skill of the same name, with a
        // binary resource.
        let local = root.join("proj/skills/style");
        fs::create_dir_all(&local).unwrap();
        fs::write(local.join("SKILL.md"), "local").unwrap();
        fs::write(local.join("logo.bin"), [0xff_u8, 0xfe, 0x00]).unwrap();
        let skill = Skill {
            name: "style".into(),
            description: String::new(),
            body: "local".into(),
            path: local.join("SKILL.md"),
            dir: Some(local.clone()),
        };
        let opts = |force, check| ExportOptions {
            brands: vec![],
            user: false,
            out: root.join("proj"),
            force,
            dry_run: false,
            link: false,
            check,
        };
        let checked = write_skill("claude", &skills_dir, &skill, &opts(false, true)).unwrap();
        assert_eq!(checked[0].status, "out of date");
        write_skill("claude", &skills_dir, &skill, &opts(true, false)).unwrap();
        assert_eq!(
            fs::read_to_string(global.join("SKILL.md")).unwrap(),
            "global rules",
            "the global source is untouched"
        );
        assert!(!fs::symlink_metadata(skills_dir.join("style"))
            .unwrap()
            .file_type()
            .is_symlink());
        // --check writes nothing, binary resources included.
        fs::remove_file(skills_dir.join("style/logo.bin")).unwrap();
        let checked = write_skill("claude", &skills_dir, &skill, &opts(true, true)).unwrap();
        assert!(checked.iter().any(|w| w.status == "missing"), "{checked:?}");
        assert!(!skills_dir.join("style/logo.bin").exists());
    }

    #[test]
    fn skill_markdown_quotes_risky_descriptions() {
        let md = skill_markdown("s", "Rules: be brief", "Body");
        assert!(md.starts_with("---\nname: s\ndescription: \"Rules: be brief\"\n---"));
        assert!(skill_markdown("s", "Checklist:", "B").contains("description: \"Checklist:\""));
    }

    #[test]
    fn toml_prefers_literal_strings() {
        assert_eq!(toml_multiline("a \"b\" c\\d\n"), "'''\na \"b\" c\\d\n'''");
        assert!(toml_multiline("has ''' inside").starts_with("\"\"\""));
        assert_eq!(
            toml_multiline("esc\u{1b}[0m"),
            "\"\"\"\nesc\\u001B[0m\"\"\""
        );
    }
}
