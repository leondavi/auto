//! Composition: turn a flow plus command-line options into one or more
//! brand-neutral [`AgentRequest`]s.
//!
//! This is where skills become a system preamble, prompt templates get their
//! `{{variables}}` filled in, and target files are resolved from `--path` or
//! the flow's defaults.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::access::{holds_secrets, too_broad, unshareable};
use crate::brands::AgentRequest;
use crate::catalog::{self, Catalog, Flow, Mode, Skill};
use crate::config::{Autonomy, Workspace};
use crate::dirspec::DirSpec;

/// Options for a single flow run, gathered from the CLI or the UI.
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// Target paths; when non-empty they replace the flow's `files`.
    pub paths: Vec<String>,
    /// Run in an existing agent conversation (resume/fork) instead of a
    /// new one. `None`: a new conversation (auto assigns its id).
    pub session: Option<crate::brands::session::Session>,
    /// `paths` are exact file names, never patterns (a chain's handover:
    /// `notes[v2].md` is that file, even before it exists).
    pub literal: bool,
    /// Extra template variables (`--var key=value`), used as written.
    pub vars: Vec<(String, String)>,
    /// Variable values from outside the flow that are filled in like the
    /// flow's own defaults: a chain's variable defaults and a link's `vars`.
    /// A value in `vars` with the same name wins.
    pub defaults: Vec<VarDefault>,
    pub brand: Option<String>,
    pub model: Option<String>,
    pub autonomy: Option<Autonomy>,
    /// Extra free-form instruction appended to every prompt.
    pub note: Option<String>,
    /// Arguments after `--`, forwarded to the agent CLI.
    pub passthrough: Vec<String>,
    /// Extra folders for the agent (`--dir`, `--read-dir`), relative to
    /// where auto runs.
    pub dirs: Vec<DirSpec>,
    /// Run the agent in this folder instead of the flow's `workdir`
    /// (`auto compare` gives each agent its own copy).
    pub workdir: Option<PathBuf>,
    /// KAT: the instructions for a chain link that hands the next one
    /// checked findings (see `kat::render::producer`).
    pub kat_produce: Option<String>,
    /// KAT: the findings delivered from the previous link, rendered for
    /// this prompt (see `kat::render::delivered`).
    pub kat_findings: Option<String>,
    /// In a chain: every tool any link's flow loads (`None` when a link
    /// loads its agent's whole set). See [`AgentRequest::shared_tools`].
    pub chain_tools: Option<Vec<crate::catalog::Tool>>,
    /// The run's cost cap from the command line (`--max-cost`; the flow's
    /// own `max_cost` counts too). Only for warnings: an agent that reports
    /// no cost can't be counted. The cap itself is `ExecOptions::budget`.
    pub max_cost: Option<f64>,
    /// A chain link that continues the previous link's conversation: its
    /// first step keeps that conversation's system text (`Some(None)`:
    /// it had none), so the agent's prompt cache still matches, and gets
    /// this flow's own skills in its prompt instead.
    pub continues: Option<Option<String>>,
}

/// A variable value given from outside a flow that is filled in like the
/// flow's own `default` (its `{{placeholders}}` and other variables are
/// expanded for each run): a chain's own variable defaults, and a link's
/// `vars`. A `--var` value, by contrast, is used as written.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct VarDefault {
    pub name: String,
    pub value: String,
    /// The chain declares the variable a path (`true`) or never one
    /// (`false`); the flow's own declaration wins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<bool>,
}

/// A run that can't be composed for want of something the user gives.
/// Typed (and worded for the command line), so the UI can name its own
/// key that fixes it instead (`ui::preflight`).
#[derive(Debug)]
pub enum Missing {
    /// The prompts use `{{path}}` or `{{files}}`, and there is no target.
    Target { flow: String },
    /// Variables without a value.
    Vars { names: Vec<String>, message: String },
}

impl Missing {
    fn var(name: &str, message: String) -> anyhow::Error {
        Missing::Vars {
            names: vec![name.to_string()],
            message,
        }
        .into()
    }
}

impl std::fmt::Display for Missing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Missing::Target { flow } => write!(
                f,
                "flow '{flow}' needs a target — pass one with `--path <file>` (or give the flow default `files`)"
            ),
            Missing::Vars { message, .. } => f.write_str(message),
        }
    }
}

impl std::error::Error for Missing {}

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
    /// What the agent's CLI can't do of what the run asks (command rules,
    /// the cost cap, autonomy, tools; see [`capability_gaps`]), also in
    /// `warnings`. A captured run says these at its start too.
    pub gaps: Vec<String>,
    /// Every template variable (built-ins, defaults, `--var`, skill dirs),
    /// also used to render the `check` command.
    pub vars: BTreeMap<String, String>,
    /// The flow's own variables with their values, exported to checks as
    /// `AUTO_VAR_<NAME>`.
    pub user_vars: Vec<(String, String)>,
    /// The auto home, exported to checks as `AUTO_HOME`.
    pub home: PathBuf,
    /// Files the agent must produce (absolute), checked after each attempt.
    pub outputs: Vec<PathBuf>,
    /// At least one target must change during an attempt (`must_edit`).
    pub must_edit: bool,
    /// A retry starts a new conversation (`"retry": "fresh"`) instead of
    /// going back into the failed attempt's.
    pub retry_fresh: bool,
    /// Output folders that don't exist yet: created just before the run
    /// (never while planning, so `--dry-run` changes nothing).
    pub create_dirs: Vec<PathBuf>,
    /// Read-only folders the agent's CLI can't keep read-only: the agent
    /// is told not to change them, and auto checks them after each step.
    pub unenforced: Vec<PathBuf>,
    /// Read-only folders the agent's CLI keeps from file edits, but not
    /// from the shell commands the flow allows (Claude Code).
    pub commands_unchecked: bool,
    /// Skill folders, given read-only as far as the CLI allows (an edit
    /// deny rule, no writable folder flag), but never checked after a step.
    pub skill_dirs: Vec<PathBuf>,
    /// The flow takes live notes (`auto note`); `false` when it sets
    /// `"live_notes": false`.
    pub live_notes: bool,
}

/// Compose a [`Plan`] for `flow`.
pub fn plan(ws: &Workspace, cat: &Catalog, flow: &Flow, opts: &RunOptions) -> Result<Plan> {
    let cwd = std::env::current_dir().context("reading current directory")?;
    // A relative `workdir` is relative to the auto home that defines the
    // flow (so a repository's flows can say "run in the repo root").
    let workdir = match (&opts.workdir, &flow.workdir) {
        (Some(dir), _) => dir.clone(),
        (None, Some(dir)) => absolutize(&ws.home, &crate::config::expand_tilde(dir)),
        (None, None) => cwd.clone(),
    };
    if !workdir.is_dir() {
        bail!(
            "flow '{}' has workdir {} which does not exist",
            flow.name,
            workdir.display()
        );
    }
    // The agent reaches everything in its work folder (and may change it
    // under `edits`): never the filesystem root, the home folder (or above)
    // or a credentials folder. A top-level folder is fine here (`/app` in a
    // container): unlike a shared folder, it is where the work is.
    if let Some(why) = crate::access::unsafe_workdir(&workdir) {
        bail!(
            "won't run the agent in {}: {why}, and the agent could reach everything in it — \
             cd into a project folder first, or set the flow's \"workdir\" to one",
            workdir.display()
        );
    }
    // Defaults from outside the flow (a chain's, a link's `vars`) work
    // like the flow's own: they become its declared defaults.
    let merged;
    let flow = if opts.defaults.is_empty() {
        flow
    } else {
        merged = with_defaults(flow, &opts.defaults);
        &merged
    };

    let mut warnings = flow.key_warnings();
    let patterns: &[String] = if opts.paths.is_empty() {
        &flow.files
    } else {
        &opts.paths
    };
    let targets = if opts.literal && !opts.paths.is_empty() {
        opts.paths
            .iter()
            .map(|p| absolutize(&cwd, &crate::config::expand_tilde(p)))
            .collect()
    } else {
        resolve_targets(&cwd, patterns, &mut warnings)?
    };

    let skills = catalog::resolve_skills(cat, flow)?;
    let prompts = catalog::resolve_prompts(cat, flow)?;
    if flow.is_chain() {
        let links = crate::chain::arrow(flow.chain.iter().map(crate::catalog::LinkRef::flow));
        bail!(
            "'{}' is a chain ({links}) — run it with `auto {}`",
            flow.name,
            flow.name
        );
    }
    if prompts.is_empty() {
        bail!("flow '{}' has no prompts", flow.name);
    }
    if targets.is_empty() && uses_targets(flow, &prompts, &opts.vars) {
        return Err(Missing::Target {
            flow: flow.name.clone(),
        }
        .into());
    }

    let skill_dirs: Vec<(String, String)> = skills
        .iter()
        .map(|skill| {
            let dir = skill.dir.clone().unwrap_or_else(|| {
                skill
                    .path
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_default()
            });
            (
                format!("skill_dir:{}", skill.name),
                dir.display().to_string(),
            )
        })
        .collect();
    let mut builtins = variables(flow, &targets, &workdir, &[]);
    builtins.extend(skill_dirs.iter().cloned());
    let (user_vars, var_paths) = resolve_vars(
        flow,
        &opts.vars,
        flow_vars(flow, &opts.vars)?,
        &builtins,
        &cwd,
        opts.workdir.as_deref(),
    );
    warnings.extend(guessed_paths(flow, &opts.vars, &user_vars));
    let mut vars = variables(flow, &targets, &workdir, &user_vars);
    unfilled_vars(
        flow,
        &opts.vars,
        &user_vars,
        &var_paths,
        &vars,
        &mut warnings,
    )?;
    // Skills may name their own helper scripts as `{{skill_dir:<name>}}`,
    // as prompts and checks do. Only those placeholders: a skill is a
    // durable convention, not a task, so `{{path}}` there stays as written.
    let skill_dir_vars: BTreeMap<String, String> = skill_dirs.iter().cloned().collect();
    vars.extend(skill_dirs);
    for (name, body) in &prompts {
        for missing in unresolved(body, &vars) {
            warnings.push(format!(
                "prompt '{name}' uses {{{{{missing}}}}} but no value was given — pass --var {missing}=… (or declare it in the flow's \"vars\")"
            ));
        }
    }
    if let Some(check) = &flow.check {
        warnings.extend(check_placeholders("the flow's check", check, &vars));
    }
    let requested = opts
        .brand
        .clone()
        .or_else(|| flow.brand.clone())
        .unwrap_or_else(|| ws.config.default_brand.clone());
    // Canonical id, so `--brand Claude` still finds `brands.claude` settings.
    let brand =
        crate::brands::find(&ws.config, &requested).map_or(requested, |b| b.id().to_string());
    let settings = ws.config.brand(&brand);
    let autonomy = opts
        .autonomy
        .or(flow.autonomy)
        .unwrap_or(ws.config.autonomy);
    // `plan` is read-only, but an allowed command (`python3 -I *`) could
    // write anything: a plan run gets none of them.
    let allow_commands = if autonomy == Autonomy::Plan && !flow.allow_commands.is_empty() {
        warnings.push(format!(
            "autonomy is plan (read-only): the flow's allow_commands ({}) are not given to the agent",
            flow.allow_commands.join(", ")
        ));
        Vec::new()
    } else {
        flow.allow_commands.clone()
    };

    let base = AgentRequest {
        system: skills_preamble(&skills).map(|text| render(&text, &skill_dir_vars)),
        system_file: None,
        structured: false,
        allow_commands,
        tools: flow.tools.clone(),
        targets: targets.clone(),
        session: opts.session.clone().unwrap_or_default(),
        max_budget_usd: None,
        workdir: Some(workdir.clone()),
        shared_tools: shared_tools(flow.tools.as_deref(), opts.chain_tools.as_deref()),
        prompt: String::new(),
        // Skill folders are added as read-only below.
        add_dirs: Vec::new(),
        read_only_dirs: Vec::new(),
        model: model_for(ws, flow, opts, &brand, &mut warnings),
        autonomy,
        extra_args: settings
            .extra_args
            .iter()
            .chain(&flow.extra_args)
            .chain(&opts.passthrough)
            .cloned()
            .collect(),
    };

    // Declared outputs, rendered like prompts (e.g. "{{out}}").
    let mut outputs = Vec::new();
    for raw in &flow.outputs {
        let rendered = render(raw, &vars);
        if let Some(missing) = unresolved(&rendered, &vars).first() {
            return Err(Missing::var(
                missing,
                format!(
                    "flow '{}' output '{raw}' needs a value — pass --var {missing}=…",
                    flow.name
                ),
            ));
        }
        unfilled_path(&flow.name, &format!("output '{raw}'"), &rendered)?;
        outputs.push(absolutize(
            &workdir,
            &crate::config::expand_tilde(&rendered),
        ));
    }
    // An agent may only read and write inside its work folder (plus folders
    // it was given). Targets or outputs elsewhere would be unreachable, so
    // grant access to their folders and say so — for read-only runs too.
    //
    // Only a path's *own* folder is ever granted — never a parent of it, and
    // never the filesystem root or the user's home folder (or above): a
    // typo in a path must not open up the whole disk.
    let mut base = base;
    // Folders asked for by name (the flow's `dirs`, `--dir`, `--read-dir`)
    // come first, so targets inside them need nothing more. They are shared
    // as given, but never one that is too broad or holds credentials: that
    // stops the run, because it was asked for explicitly. A folder that
    // doesn't exist (yet) is left out with a warning.
    let named = flow
        .dirs
        .iter()
        .map(|d| (d, workdir.as_path()))
        .chain(opts.dirs.iter().map(|d| (d, cwd.as_path())));
    let mut read_only: Vec<PathBuf> = Vec::new();
    for (spec, relative_to) in named {
        let raw = &spec.path;
        let rendered = render(raw.trim(), &vars);
        if let Some(missing) = unresolved(&rendered, &vars).first() {
            return Err(Missing::var(
                missing,
                format!(
                    "flow '{}' folder '{raw}' needs a value — pass --var {missing}=…",
                    flow.name
                ),
            ));
        }
        unfilled_path(&flow.name, &format!("folder '{raw}'"), &rendered)?;
        if rendered.is_empty() {
            continue;
        }
        let dir = absolutize(relative_to, &crate::config::expand_tilde(&rendered));
        if let Some(why) = unshareable(&dir) {
            bail!("won't give the agent access to {}: {why}", dir.display());
        }
        if !dir.is_dir() {
            warnings.push(format!(
                "folder {} doesn't exist — not shared with the agent",
                dir.display()
            ));
            continue;
        }
        if spec.read_only {
            if !read_only.iter().any(|r| same_path(r, &dir)) {
                read_only.push(dir);
            }
            continue;
        }
        let covered = within(&dir, &workdir) || base.add_dirs.iter().any(|d| within(&dir, d));
        if !covered {
            base.add_dirs.push(dir);
        }
    }
    // A folder named both ways stays read-only (the stricter wins).
    base.add_dirs
        .retain(|d| !read_only.iter().any(|r| same_path(r, d)));
    read_only_conflicts(
        flow,
        &workdir,
        &targets,
        &outputs,
        &read_only,
        &base.add_dirs,
        &mut warnings,
    )?;
    let mut create_dirs: Vec<PathBuf> = Vec::new();
    {
        // The folders shared so far, looked up by each path's ancestors:
        // a glob over tens of thousands of files outside the work folder
        // must not compare every one with every folder already shared.
        let mut shared: std::collections::HashSet<PathBuf> =
            base.add_dirs.iter().map(|d| path_key(d)).collect();
        let mut refused: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
        let in_shared = |shared: &std::collections::HashSet<PathBuf>, dir: &Path| {
            path_key(dir).ancestors().any(|a| shared.contains(a))
        };
        let kinds = targets
            .iter()
            .map(|p| (p, Access::Target))
            .chain(outputs.iter().map(|p| (p, Access::Output)))
            .chain(var_paths.iter().map(|p| (p, Access::Var)));
        for (path, kind) in kinds {
            let dir = if path.is_dir() {
                path.clone()
            } else {
                path.parent().map(Path::to_path_buf).unwrap_or_default()
            };
            // Inside a read-only folder: readable, which is all a target or
            // a path variable may need (outputs there were refused above).
            let covered = within(&dir, &workdir)
                || in_shared(&shared, &dir)
                || read_only.iter().any(|d| within(&dir, d));
            if covered || dir.as_os_str().is_empty() {
                // An output inside a folder the agent may write gets its
                // missing parent folders made before the step: not every
                // agent's file tool can create one (Copilot CLI's can't),
                // and an agent without a shell has no `mkdir`. Only the
                // parent: the output itself must still be written.
                if kind == Access::Output
                    && covered
                    && !dir.is_dir()
                    && !read_only.iter().any(|d| within(&dir, d))
                    && !create_dirs.contains(&dir)
                {
                    create_dirs.push(dir.clone());
                }
                continue;
            }
            // A folder already refused is said once, not once per file in it.
            if refused.contains(&path_key(&dir)) {
                continue;
            }
            if too_broad(&dir) {
                refused.insert(path_key(&dir));
                warnings.push(format!(
                    "{} is outside the work folder {}, and its folder {} is too broad to share \
                     (the filesystem root or your home folder) — move the file into a project \
                     folder, or grant it yourself with `-- --add-dir {}`",
                    path.display(),
                    workdir.display(),
                    dir.display(),
                    dir.display()
                ));
                continue;
            }
            if holds_secrets(&dir) {
                refused.insert(path_key(&dir));
                warnings.push(format!(
                    "{} is outside the work folder {}, and its folder {} holds credentials \
                     (such as ~/.ssh or ~/.aws) — not shared with the agent",
                    path.display(),
                    workdir.display(),
                    dir.display()
                ));
                continue;
            }
            if !dir.is_dir() {
                if kind != Access::Output {
                    warnings.push(format!(
                        "{} is outside the work folder {}, and its folder doesn't exist — not shared with the agent",
                        path.display(),
                        workdir.display()
                    ));
                    continue;
                }
                if !create_dirs.contains(&dir) {
                    create_dirs.push(dir.clone());
                }
            }
            warnings.push(format!(
                "{} is outside the work folder {} — giving the agent access to {}{}",
                path.display(),
                workdir.display(),
                dir.display(),
                if dir.is_dir() {
                    ""
                } else {
                    " (created before the run)"
                }
            ));
            shared.insert(path_key(&dir));
            base.add_dirs.push(dir);
        }
    }

    // Some agents can't take every folder name (Gemini: no commas).
    let adapter = crate::brands::find(&ws.config, &brand);
    if let Some(adapter) = &adapter {
        for dirs in [&mut base.add_dirs, &mut read_only] {
            dirs.retain(|d| {
                let ok = adapter.can_share(d);
                if !ok {
                    warnings.push(format!(
                        "{} can't be given {} (its name has a comma) — not shared with the agent",
                        adapter.display_name(),
                        d.display()
                    ));
                }
                ok
            });
        }
    }
    // Read-only folders: kept read-only as far as the agent's CLI allows,
    // and the agent is told in any case. Never claim more than that.
    base.read_only_dirs = read_only.clone();
    let writes = !outputs.is_empty() || flow.must_edit;
    let capped = opts.max_cost.or(flow.max_cost).is_some();
    let Gaps {
        read_only: read_only_gaps,
        unenforced,
        commands_unchecked,
        other: gaps,
    } = capability_gaps(adapter.as_deref(), &brand, &base, &workdir, writes, capped);
    warnings.extend(read_only_gaps);
    if commands_unchecked {
        warnings.push(commands_reach_read_only(&base.allow_commands));
    }
    if let Some(tools) = &base.tools {
        warnings.extend(tool_gaps(tools, &base.allow_commands, writes, autonomy));
    }
    warnings.extend(gaps.iter().cloned());
    // Only a CLI that really narrows its tools goes without a shell.
    let no_shell = base
        .tools
        .as_ref()
        .is_some_and(|t| !t.contains(&crate::catalog::Tool::Shell))
        && adapter.as_ref().is_some_and(|a| a.narrows_tools());
    let refuses = adapter.as_ref().is_some_and(|a| a.reads_allow_commands());
    // Skill folders hold instructions and helper files: the agent reads
    // them, never changes them. Kept from edits as far as the agent's CLI
    // allows (Claude Code: an edit deny rule; Codex reads any folder, so it
    // gets no writable `--add-dir`). The preamble tells the agent too, so
    // no warning: these are auto's own folders, not ones the user named.
    // Not checked after the step: a skill's own scripts may write caches
    // there, and that is no reason to fail the agent's work.
    let mut skill_dirs: Vec<PathBuf> = Vec::new();
    for dir in skills.iter().filter_map(|s| s.dir.clone()) {
        // A skill inside the work folder, or one the work folder is inside
        // (working on the skill itself), is part of the project the agent
        // works on: left as is.
        if base.read_only_dirs.iter().any(|d| same_path(d, &dir))
            || within(&dir, &workdir)
            || within(&workdir, &dir)
            || adapter.as_ref().is_some_and(|a| !a.can_share(&dir))
        {
            continue;
        }
        base.read_only_dirs.push(dir.clone());
        skill_dirs.push(dir);
    }
    let large = large_files_once(&workdir, &targets);
    let extras = Extras {
        note: opts.note.as_deref(),
        outputs: &outputs,
        read_only: &read_only,
        commands: shell_rules(refuses, autonomy, &base.allow_commands, no_shell),
        findings: opts.kat_findings.as_deref(),
        produce: opts.kat_produce.as_deref(),
        large: &large,
    };
    // In a sequential flow only the last step hands findings on.
    let earlier = Extras {
        produce: None,
        ..extras.clone()
    };
    let render_one = |body: &str, last: bool| {
        let extras = if last { &extras } else { &earlier };
        finish_prompt(&render(body, &vars), &targets, extras)
    };
    let mut steps = match flow.mode {
        Mode::Combined => {
            let text = if prompts.len() == 1 {
                render_one(&prompts[0].1, true)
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
                finish_prompt(&parts.join("\n\n"), &targets, &extras)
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
            .enumerate()
            .map(|(i, (name, body))| Step {
                label: name.clone(),
                request: AgentRequest {
                    prompt: render_one(body, i + 1 == prompts.len()),
                    ..base.clone()
                },
            })
            .collect(),
    };

    if let (Some(inherited), Some(first)) = (&opts.continues, steps.first_mut()) {
        continue_in(&mut first.request, inherited.clone());
    }
    if let Some(a) = &adapter {
        // A command line the system can't start: stop now, with the fix.
        if let Some(why) = steps.iter().find_map(|s| a.argv_problem(&s.request)) {
            bail!("{why}");
        }
        // The CLI's own settings in the work folder that widen auto's flags.
        warnings.extend(a.workdir_warnings(&workdir));
    }

    Ok(Plan {
        flow: flow.name.clone(),
        brand,
        targets,
        workdir,
        steps,
        warnings,
        gaps,
        vars,
        user_vars,
        home: ws.home.clone(),
        outputs,
        must_edit: flow.must_edit,
        retry_fresh: flow.retry == Some(crate::catalog::RetryMode::Fresh),
        create_dirs,
        unenforced,
        commands_unchecked,
        skill_dirs,
        live_notes: flow.live_notes != Some(false),
    })
}

/// The model for `brand`: `--model` (a fallback agent never gets it: the
/// engine plans those without it), else the flow's `model` when `brand` is
/// the flow's own agent (its `brand`, else the default one), else the
/// agent's own `brands.<id>.model`. A model name means one agent's model:
/// `opus` sent to Gemini or Codex would fail every run. Says so when the
/// flow's model is left out, and when its fallback agents won't get it.
fn model_for(
    ws: &Workspace,
    flow: &Flow,
    opts: &RunOptions,
    brand: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    let canonical = |id: &str| {
        crate::brands::find(&ws.config, id).map_or_else(|| id.to_string(), |b| b.id().to_string())
    };
    let own = canonical(flow.brand.as_deref().unwrap_or(&ws.config.default_brand));
    let settings = ws.config.brand(brand);
    let flow_model = flow.model.clone().filter(|m| !m.trim().is_empty());
    if let (Some(m), None, false) = (&flow_model, &opts.model, own == brand) {
        warnings.push(format!(
            "the flow's model \"{m}\" is for {own}: {brand} uses its own ({})",
            own_model(brand, settings.model.as_deref())
        ));
    }
    let model = opts
        .model
        .clone()
        .or_else(|| flow_model.filter(|_| own == brand));
    if let Some(m) = &model {
        let others: Vec<String> = flow
            .fallback
            .iter()
            .map(|f| canonical(f))
            .filter(|f| f != brand)
            .collect();
        if !others.is_empty() {
            let theirs: Vec<String> = others
                .iter()
                .map(|f| format!("{f}: {}", own_model(f, ws.config.brand(f).model.as_deref())))
                .collect();
            warnings.push(format!(
                "model \"{m}\" is for {brand} only: its fallback agents use their own ({})",
                theirs.join("; ")
            ));
        }
    }
    model.or(settings.model)
}

/// An agent's configured model in words, for the warnings above.
fn own_model(brand: &str, configured: Option<&str>) -> String {
    match configured {
        Some(m) => format!("\"{m}\" from brands.{brand}.model"),
        None => "its default model".into(),
    }
}

/// How a step that continues an earlier conversation starts: with that
/// conversation's system text (`inherited`), its own skills (when they
/// differ) at the top of its prompt, and a line saying a new task begins.
fn continue_in(req: &mut AgentRequest, inherited: Option<String>) {
    let own = std::mem::replace(&mut req.system, inherited);
    let skills = own
        .filter(|text| !text.trim().is_empty() && Some(text) != req.system.as_ref())
        .map(|text| format!("{}\n\n---\n\n", text.trim_end()))
        .unwrap_or_default();
    req.prompt = format!("{CONTINUED}{skills}{}", req.prompt);
}

/// The start of a prompt that continues the previous link's conversation.
pub const CONTINUED: &str = "# Next task\n\nYour previous task in this conversation is finished and was checked. \
     Here is a new one. Use what you already read and learned above, and re-read a file only if it may have changed since.\n\n";

/// Read-only folders that contradict the flow stop the run before anything
/// is paid for: the work folder, a declared output or a target the flow
/// must edit inside one could never be written by an agent that enforces
/// read-only. A writable folder inside one only gets a warning.
fn read_only_conflicts(
    flow: &Flow,
    workdir: &Path,
    targets: &[PathBuf],
    outputs: &[PathBuf],
    read_only: &[PathBuf],
    writable: &[PathBuf],
    warnings: &mut Vec<String>,
) -> Result<()> {
    let inside = |p: &Path| read_only.iter().find(|r| within(p, r));
    if let Some(r) = inside(workdir) {
        bail!(
            "the read-only folder {} contains the work folder {} — the agent could change nothing; \
             name a folder beside the work folder instead",
            r.display(),
            workdir.display()
        );
    }
    for o in outputs {
        if let Some(r) = inside(o) {
            bail!(
                "flow '{}' must write {}, which is inside the read-only folder {}",
                flow.name,
                o.display(),
                r.display()
            );
        }
    }
    if flow.must_edit {
        for t in targets {
            if let Some(r) = inside(t) {
                bail!(
                    "flow '{}' edits its targets in place, but {} is inside the read-only folder {}",
                    flow.name,
                    t.display(),
                    r.display()
                );
            }
        }
    }
    for w in writable {
        if let Some(r) = inside(w) {
            warnings.push(format!(
                "{} is inside the read-only folder {} — agents that enforce read-only won't write there either",
                w.display(),
                r.display()
            ));
        }
    }
    Ok(())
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
        // A path that exists is taken literally, even with `[`, `*` or `?`
        // in its name (handed-over files, `--each` units, odd file names).
        if raw.contains(['*', '?', '[']) && !full.exists() {
            // Escape the base folder so `[`/`*` in *its* name are literal;
            // only the user's pattern is a glob.
            let pattern = if expanded.is_absolute() {
                expanded.to_string_lossy().into_owned()
            } else {
                let base = glob::Pattern::escape(&cwd.to_string_lossy());
                format!("{base}{}{raw}", std::path::MAIN_SEPARATOR)
            };
            let mut matched = false;
            let mut unreadable = 0;
            let mut skipped = 0;
            // `*` and `**` don't go into hidden folders (`.venv`, `.git`)
            // or dependency and build folders unless the pattern names
            // them: `--each '**/*.py'` must not start an agent per file
            // of a virtual env.
            let options = glob::MatchOptions {
                require_literal_leading_dot: true,
                ..glob::MatchOptions::new()
            };
            // A folder the pattern names as a whole path part (`target/`
            // in `target/**/*.rs`; not `targets/`).
            let named = |dir: &str| raw.split(['/', '\\']).any(|part| part == dir);
            // Only the part the pattern matched counts: a project that
            // itself lives in a folder named `target` is still searched.
            let literal = {
                let upto = pattern.find(['*', '?', '[']).unwrap_or(pattern.len());
                let head = Path::new(&pattern[..upto]);
                let head = if pattern[..upto].ends_with(std::path::MAIN_SEPARATOR) {
                    head.to_path_buf()
                } else {
                    head.parent().map(Path::to_path_buf).unwrap_or_default()
                };
                head
            };
            for entry in
                glob::glob_with(&pattern, options).with_context(|| format!("bad glob '{raw}'"))?
            {
                match entry {
                    Ok(p) => {
                        let rel = p.strip_prefix(&literal).unwrap_or(&p);
                        let in_skipped = rel.components().any(|c| {
                            let c = c.as_os_str().to_string_lossy();
                            GLOB_SKIP.contains(&c.as_ref()) && !named(&c)
                        });
                        if in_skipped {
                            skipped += 1;
                        } else {
                            out.push(p);
                            matched = true;
                        }
                    }
                    // A folder it can't read (a root-owned volume): its
                    // files are left out, the rest of the run goes on.
                    Err(_) => unreadable += 1,
                }
            }
            if unreadable > 0 {
                warnings.push(format!(
                    "pattern '{raw}': {unreadable} folder(s) could not be read and were skipped"
                ));
            }
            if !matched {
                warnings.push(if skipped > 0 {
                    format!(
                        "pattern '{raw}' matched only files in dependency or build folders ({}), which are skipped — name the folder in the pattern to include them",
                        GLOB_SKIP.join(", ")
                    )
                } else {
                    format!("pattern '{raw}' matched no files")
                });
            } else if skipped > 0 {
                // Never silently: a project may have a package of that name.
                warnings.push(format!(
                    "pattern '{raw}': skipped {skipped} file{} in dependency or build folders ({}) — name the folder in the pattern to include them",
                    if skipped == 1 { "" } else { "s" },
                    GLOB_SKIP.join(", ")
                ));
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

/// Dependency and build folders a target pattern never goes into unless it
/// names them (hidden folders are left out by the glob itself).
const GLOB_SKIP: &[&str] = &["node_modules", "target", "venv", "__pycache__"];

/// Whether a prompt template refers to its targets.
pub fn needs_target(body: &str) -> bool {
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("{{path}}") || compact.contains("{{files}}")
}

/// Whether `text` names a single target (`{{path}}`).
pub fn needs_one_target(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("{{path}}")
}

/// Where `flow` names a single target (`{{path}}`, the first one): a
/// prompt, an output, a folder, the check or a variable default it uses.
/// `None` when it names none (it uses `{{files}}`, or no target at all).
pub fn names_one_target(flow: &Flow, prompts: &[(String, String)]) -> Option<String> {
    let one = needs_one_target;
    if let Some((name, _)) = prompts.iter().find(|(_, body)| one(body)) {
        return Some(format!("the prompt {name}"));
    }
    if flow.outputs.iter().any(|o| one(o)) {
        return Some("an output".into());
    }
    if flow.dirs.iter().any(|d| one(&d.path)) {
        return Some("a folder".into());
    }
    if flow.check.as_deref().is_some_and(one) {
        return Some("the check".into());
    }
    flow.vars
        .iter()
        .find(|v| v.default.as_deref().is_some_and(one))
        .map(|v| format!("the default of variable {}", v.name))
}

/// Whether a run of `flow` needs a target: a prompt, an output, a folder,
/// the check or a variable default (one `given` doesn't replace) uses
/// `{{path}}` or `{{files}}`, which would be empty without one.
pub fn uses_targets(flow: &Flow, prompts: &[(String, String)], given: &[(String, String)]) -> bool {
    // Not the check: `pytest {{files}}` with no files runs the whole suite,
    // as it always did. A variable counts where these use it.
    let used = |name: &str| {
        let ph = format!("{{{{{name}}}}}");
        prompts.iter().any(|(_, body)| body.contains(&ph))
            || flow.outputs.iter().any(|o| o.contains(&ph))
            || flow.dirs.iter().any(|d| d.path.contains(&ph))
    };
    prompts.iter().any(|(_, body)| needs_target(body))
        || flow.outputs.iter().any(|o| needs_target(o))
        || flow.dirs.iter().any(|d| needs_target(&d.path))
        || flow.vars.iter().any(|v| {
            !given.iter().any(|(k, _)| *k == v.name)
                && v.default.as_deref().is_some_and(needs_target)
                && used(&v.name)
        })
}

/// `flow` with `defaults` as its own declared defaults (a variable it
/// doesn't declare is added). Its own `"path"` setting wins.
fn with_defaults(flow: &Flow, defaults: &[VarDefault]) -> Flow {
    let mut flow = flow.clone();
    for d in defaults {
        match flow.vars.iter_mut().find(|v| v.name == d.name) {
            Some(v) => {
                v.default = Some(d.value.clone());
                v.path = v.path.or(d.path);
            }
            None => flow.vars.push(catalog::flow::VarDecl {
                name: d.name.clone(),
                default: Some(d.value.clone()),
                path: d.path,
                ..catalog::flow::VarDecl::default()
            }),
        }
    }
    flow
}

/// Every `{{placeholder}}` still in `text` (after rendering, nothing
/// should be left in a path).
fn leftovers(text: &str) -> Vec<String> {
    unresolved(text, &BTreeMap::new())
}

/// A rendered output or folder path must not keep a placeholder: it came
/// from a value used as written, and would make a folder named `{{cwd}}`.
fn unfilled_path(flow: &str, what: &str, rendered: &str) -> Result<()> {
    if let Some(key) = leftovers(rendered).first() {
        bail!(
            "flow '{flow}' {what} became '{rendered}', which still has {{{{{key}}}}} in it — \
             a --var value is used as written, so give the path itself"
        );
    }
    Ok(())
}

/// Variables whose value still has a placeholder after resolving: an error
/// for a path (it would name a folder `{{cwd}}`), a warning otherwise (a
/// `--var` value is used as written; a default may refer to nothing).
fn unfilled_vars(
    flow: &Flow,
    given: &[(String, String)],
    resolved: &[(String, String)],
    var_paths: &[PathBuf],
    vars: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    for (name, value) in resolved {
        let Some(key) = leftovers(value).into_iter().next() else {
            continue;
        };
        let as_given = given.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v);
        let is_path = var_paths.iter().any(|p| p.display().to_string() == *value);
        match (is_path, as_given) {
            (true, None) if !vars.contains_key(&key) => {
                return Err(Missing::var(
                    &key,
                    format!(
                        "flow '{}' variable '{name}' is a path made with {{{{{key}}}}}, which has no value — pass --var {key}=…",
                        flow.name
                    ),
                ))
            }
            (true, Some(raw)) => bail!(
                "--var {name}={raw} is a path, but a --var value is used as written, so its \
                 {{{{{key}}}}} would stay in the path — give the path itself"
            ),
            (true, None) => bail!(
                "flow '{}' variable '{name}' is a path, but its value {value} still has \
                 {{{{{key}}}}} in it (a default that refers back to itself?)",
                flow.name
            ),
            (false, Some(raw)) => warnings.push(format!(
                "--var {name}={raw} is used as written: the {{{{{key}}}}} in it is not filled in"
            )),
            (false, None) => warnings.push(format!(
                "variable '{name}' is '{value}': nothing fills its {{{{{key}}}}}"
            )),
        }
    }
    Ok(())
}

/// A check command with a placeholder nothing fills: a warning only, since
/// the braces may be the command's own (`docker inspect --format
/// '{{.State}}'`); the check runs with them as written.
pub fn check_placeholders(
    label: &str,
    cmd: &str,
    vars: &BTreeMap<String, String>,
) -> Option<String> {
    let left = leftovers(&render(cmd, vars));
    if left.is_empty() {
        return None;
    }
    let list: Vec<String> = left.iter().map(|k| format!("{{{{{k}}}}}")).collect();
    Some(format!(
        "{label} has {}, which no value fills: it runs with the braces as written \
         (fine when they are the command's own, as in docker's --format '{{{{.State}}}}'; \
         otherwise pass --var or fix the name)",
        list.join(", ")
    ))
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
                "Resources for this skill live in `{}` (read them; don't change them).\n",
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

/// The flow's declared variables merged with `--var` values: defaults fill
/// gaps, and a missing required variable is an error that lists them all.
/// Undeclared `--var`s are kept too (flows don't have to declare).
pub fn flow_vars(flow: &Flow, given: &[(String, String)]) -> Result<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut missing = Vec::new();
    for decl in &flow.vars {
        let value = given
            .iter()
            .rev()
            .find(|(k, _)| *k == decl.name)
            .map(|(_, v)| v.clone());
        match value.or_else(|| decl.default.clone()) {
            Some(v) => out.push((decl.name.clone(), v)),
            None if decl.required => missing.push(decl),
            None => {}
        }
    }
    if !missing.is_empty() {
        let lines: Vec<String> = missing
            .iter()
            .map(|d| {
                let desc = if d.description.is_empty() {
                    String::new()
                } else {
                    format!(" — {}", d.description)
                };
                format!("  --var {}=…{desc}", d.name)
            })
            .collect();
        return Err(Missing::Vars {
            names: missing.iter().map(|d| d.name.clone()).collect(),
            message: format!(
                "flow '{}' needs {}:\n{}",
                flow.name,
                if missing.len() == 1 {
                    "a value"
                } else {
                    "values"
                },
                lines.join("\n")
            ),
        }
        .into());
    }
    for (k, v) in given {
        if !out.iter().any(|(n, _)| n == k) {
            out.push((k.clone(), v.clone()));
        }
    }
    Ok(out)
}

/// Why a path outside the work folder needs access.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Target,
    Output,
    Var,
}

/// Is an undeclared variable's value a path? Only with evidence, because
/// many values contain `/` without being paths (`origin/main`, `feature/x`,
/// `owner/repo`): path syntax (`./a`, `../a`, `~/a`, `/a`, `C:\a`), a file
/// name with an extension (`out/deck.html`), or a first folder that exists
/// where auto runs (`reports/2026` when `reports/` exists).
pub fn path_value(value: &str, cwd: &Path) -> bool {
    let v = value.trim();
    if !looks_like_path(v) {
        return false;
    }
    let explicit = ["./", "../", "~", ".\\", "..\\"]
        .iter()
        .any(|p| v.starts_with(p))
        || v.starts_with('/')
        || Path::new(v).is_absolute();
    // The last part is a file name: `deck.html`, `out/notes.md` (not `main`).
    let last = v.rsplit(['/', '\\']).next().unwrap_or(v);
    let file_name = last.contains('.') && looks_like_path(last);
    // The first folder exists here: `reports/2026` with a `reports/` folder.
    let first = v.split(['/', '\\']).next().unwrap_or(v);
    let known_folder = !first.is_empty() && cwd.join(first).is_dir();
    explicit || file_name || known_folder || cwd.join(v).exists()
}

/// Does a variable value look like a file path? (`out/deck.html`,
/// `~/x`, `./a`, `deck.html` — but not `dark`, `v1.2` or URLs.)
pub fn looks_like_path(value: &str) -> bool {
    let v = value.trim();
    if v.is_empty() || v.contains("://") || v.contains(char::is_whitespace) {
        return false;
    }
    if v.contains('/') || v.contains('\\') || v.starts_with('~') || v.starts_with('.') {
        return true;
    }
    // A file name with an extension that has a letter: deck.html, notes.md.
    match v.rsplit_once('.') {
        Some((stem, ext)) => {
            !stem.is_empty()
                && (1..=6).contains(&ext.len())
                && ext.chars().all(|c| c.is_ascii_alphanumeric())
                && ext.chars().any(|c| c.is_ascii_alphabetic())
        }
        None => false,
    }
}

/// Say when a `--var` value was taken for a path by guessing (the flow
/// doesn't declare `"path"` for it), so a rewrite is never silent.
fn guessed_paths(
    flow: &Flow,
    given: &[(String, String)],
    resolved: &[(String, String)],
) -> Vec<String> {
    given
        .iter()
        .filter(|(name, _)| {
            flow.vars
                .iter()
                .find(|d| &d.name == name)
                .is_none_or(|d| d.path.is_none())
        })
        .filter_map(|(name, value)| {
            let (_, now) = resolved.iter().find(|(n, _)| n == name)?;
            (now != value).then(|| {
                format!(
                    "--var {name}={value} was taken as a path ({now}); if it isn't one, declare \"{name}\": {{\"path\": false}} in the flow's vars"
                )
            })
        })
        .collect()
}

/// Make path-valued variables absolute (relative to where auto was run,
/// like `--path`): the agent works in another folder and would otherwise
/// write to the wrong place. Returns the value and, for a path, the path.
///
/// With an isolated copy (`isolated`, as `auto compare` gives each agent),
/// a path inside the original folder points to the same place in the copy,
/// so agents never write into the real tree or over each other.
fn resolve_path_var(
    flow: &Flow,
    name: &str,
    value: String,
    cwd: &Path,
    isolated: Option<&Path>,
) -> (String, Option<PathBuf>) {
    let declared = flow
        .vars
        .iter()
        .find(|d| d.name == name)
        .and_then(|d| d.path);
    let is_path = match declared {
        Some(path) => path,
        None => path_value(&value, cwd),
    };
    if !is_path {
        return (value, None);
    }
    let mut p = absolutize(cwd, &crate::config::expand_tilde(value.trim()));
    if let (Some(copy), Ok(rel)) = (isolated, p.strip_prefix(cwd)) {
        p = copy.join(rel);
    }
    (p.display().to_string(), Some(p))
}

/// The flow's variables, resolved. A default may use placeholders
/// (`"out": {"default": "{{path}}.review.md"}`): the built-ins (`path`,
/// `files`, `cwd`, `flow`, `skill_dir:…`) and other variables, each filled
/// in once that variable is itself resolved (so a path is already
/// absolute). Values given with `--var` are taken literally. A default
/// that refers back to itself through others is kept as written.
fn resolve_vars(
    flow: &Flow,
    given: &[(String, String)],
    vars: Vec<(String, String)>,
    builtins: &BTreeMap<String, String>,
    cwd: &Path,
    isolated: Option<&Path>,
) -> (Vec<(String, String)>, Vec<PathBuf>) {
    let is_default = |name: &str| !given.iter().any(|(g, _)| g == name);
    let names: Vec<&str> = vars.iter().map(|(k, _)| k.as_str()).collect();
    let mut done: Vec<Option<(String, Option<PathBuf>)>> = vec![None; vars.len()];
    let pending = |done: &[Option<_>], key: &str| {
        names
            .iter()
            .position(|n| *n == key)
            .is_some_and(|j| done[j].is_none())
    };
    loop {
        let mut progress = false;
        for (i, (name, value)) in vars.iter().enumerate() {
            if done[i].is_some() {
                continue;
            }
            let expand = is_default(name);
            let refs = unresolved(value, &BTreeMap::new());
            if expand && refs.iter().any(|r| r != name && pending(&done, r)) {
                continue; // wait for the variables it refers to
            }
            let value = if expand {
                let mut known = builtins.clone();
                for (j, d) in done.iter().enumerate() {
                    if let Some((v, _)) = d {
                        known.insert(names[j].to_string(), v.clone());
                    }
                }
                render(value, &known)
            } else {
                value.clone()
            };
            done[i] = Some(resolve_path_var(flow, name, value, cwd, isolated));
            progress = true;
        }
        if !progress {
            break;
        }
    }
    let mut out = Vec::new();
    let mut paths = Vec::new();
    for ((name, raw), d) in vars.into_iter().zip(done) {
        let (value, path) = d.unwrap_or_else(|| resolve_path_var(flow, &name, raw, cwd, isolated));
        paths.extend(path);
        out.push((name, value));
    }
    (out, paths)
}

/// Placeholders in `template` that `vars` can't fill.
pub fn unresolved(template: &str, vars: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        let key = after[..end].trim();
        let plausible = !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-:.".contains(c));
        if plausible && !vars.contains_key(key) && !out.iter().any(|k| k == key) {
            out.push(key.to_string());
        }
        rest = &after[end + 2..];
    }
    out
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

/// What a prompt is told besides its task.
#[derive(Default, Clone)]
struct Extras<'a> {
    note: Option<&'a str>,
    outputs: &'a [PathBuf],
    read_only: &'a [PathBuf],
    /// The shell commands the agent may run, when its CLI refuses the rest
    /// in a headless run (`None`: nothing to say).
    commands: Option<Vec<String>>,
    /// KAT: findings from the previous chain link.
    findings: Option<&'a str>,
    /// KAT: how to hand findings to the next link (the last step only).
    produce: Option<&'a str>,
    /// Large files in the work folder, with their sizes: an agent that
    /// doesn't know a file is large reads it whole (a 140 KB log fills its
    /// context and the prompt cache).
    large: &'a [(String, u64)],
}

/// What a flow's `tools` leave out that the rest of the flow needs.
pub(crate) fn tool_gaps(
    tools: &[crate::catalog::Tool],
    allow_commands: &[String],
    writes: bool,
    autonomy: Autonomy,
) -> Vec<String> {
    use crate::catalog::Tool;
    let mut out = Vec::new();
    if !allow_commands.is_empty() && !tools.contains(&Tool::Shell) {
        out.push(format!(
            "the flow's allow_commands ({}) need the \"shell\" tool, which its \"tools\" leave out — add \"shell\" or drop them",
            allow_commands.join(", ")
        ));
    }
    if writes
        && autonomy != Autonomy::Plan
        && !tools.contains(&Tool::Edit)
        && !tools.contains(&Tool::Shell)
    {
        out.push(
            "the flow must write files (outputs or must_edit), but its \"tools\" leave out \"edit\" — add it".into(),
        );
    }
    out
}

/// What an agent's CLI can't do of what a run asks, or does wider than
/// asked ([`capability_gaps`]).
#[derive(Debug, Default)]
pub(crate) struct Gaps {
    /// One warning per read-only folder the CLI can't keep read-only.
    pub read_only: Vec<String>,
    /// Those folders.
    pub unenforced: Vec<PathBuf>,
    /// Read-only folders are kept from the agent's file edits, but not from
    /// the commands the flow allows (they need [`commands_reach_read_only`]).
    pub commands_unchecked: bool,
    /// The rest: command rules, the cost cap, autonomy, tools.
    pub other: Vec<String>,
}

/// Every gap between what `req` asks of agent `brand` (`adapter`: `None`
/// when it is unknown) and what its CLI does, worked out from the brand's
/// capabilities in one place: read-only folders it can't enforce, command
/// rules it can't match or matches wider, a cost cap (`capped`) it can't
/// be counted against, an autonomy it doesn't get, a flow that must write
/// (`writes`) under `plan`, and tools it can't narrow.
pub(crate) fn capability_gaps(
    adapter: Option<&dyn crate::brands::Brand>,
    brand: &str,
    req: &AgentRequest,
    workdir: &Path,
    writes: bool,
    capped: bool,
) -> Gaps {
    let mut gaps = Gaps::default();
    // Kept read-only as far as the CLI allows; the agent is told in any
    // case. Never claim more than that.
    for dir in &req.read_only_dirs {
        let gap = match adapter {
            Some(a) => a.read_only_gap(dir, req, workdir),
            None => Some(format!("{brand} is not a known agent")),
        };
        if let Some(why) = gap {
            gaps.read_only.push(format!(
                "{} is meant to be read-only, but {why} — auto checks it after each step and fails the step if it changed",
                dir.display()
            ));
            gaps.unenforced.push(dir.clone());
        }
    }
    let Some(a) = adapter else {
        return gaps;
    };
    // A read-only folder is protected from the agent's file edits, not from
    // the shell commands the flow allows (`git -C *` can also reset or
    // push). A CLI that doesn't read them (Codex) keeps every command in
    // its sandbox.
    gaps.commands_unchecked = a.reads_allow_commands()
        && !req.allow_commands.is_empty()
        && req
            .read_only_dirs
            .iter()
            .any(|d| !gaps.unenforced.contains(d));
    // Command rules: entries with the same gap are said together.
    let mut by_gap: Vec<(String, Vec<String>)> = Vec::new();
    for pattern in &req.allow_commands {
        let Some(gap) = a.command_rule_gap(pattern, req.autonomy) else {
            continue;
        };
        let quoted = format!("\"{pattern}\"");
        match by_gap.iter_mut().find(|(g, _)| *g == gap) {
            Some((_, list)) => list.push(quoted),
            None => by_gap.push((gap, vec![quoted])),
        }
    }
    for (gap, list) in by_gap {
        gaps.other
            .push(format!("allow_commands {}: {gap}", list.join(", ")));
    }
    if capped {
        gaps.other.extend(cost_gap(a));
    }
    // Only `plan` promises something a custom agent can't keep (no edits);
    // under `edits`, its command line is what decides, as it always was.
    if !a.honors_autonomy() && req.autonomy == Autonomy::Plan {
        gaps.other.push(format!(
            "{brand} is a custom agent and gets no autonomy setting: it edits as its command line allows, not as autonomy {} says",
            req.autonomy.label()
        ));
    }
    if writes && req.autonomy == Autonomy::Plan && a.honors_autonomy() {
        gaps.other.push(
            "autonomy is plan (read-only), but the flow must write files (outputs or must_edit): the agent can't — use edits".into(),
        );
    }
    if req.tools.is_some() && !a.narrows_tools() {
        gaps.other.push(format!(
            "{} has no setting that limits its tools: it loads its full tool set, not just the flow's \"tools\"",
            a.display_name()
        ));
    }
    gaps
}

/// How a cost cap falls short for agent `a`: it can't be counted (no cost
/// reported), or it is only checked between steps. `None` for Claude Code.
pub(crate) fn cost_gap(a: &dyn crate::brands::Brand) -> Option<String> {
    let brand = a.id();
    if !a.reports_cost() {
        Some(format!(
            "--max-cost can't count {brand}'s steps (it reports no cost); they run uncapped"
        ))
    } else if !a.caps_cost_in_step() {
        Some(format!(
            "--max-cost is checked between {brand}'s steps only: a step always finishes, so a run can end over its cap"
        ))
    } else {
        None
    }
}

/// The [`capability_gaps`] of running `flow` on its own agent, for `auto
/// show`: folders as written (a relative one in the flow's work folder, or
/// here), skipping those with `{{placeholders}}`, and the flow's own cap.
pub fn flow_gaps(ws: &Workspace, flow: &Flow) -> Vec<String> {
    let requested = flow
        .brand
        .clone()
        .unwrap_or_else(|| ws.config.default_brand.clone());
    let adapter = crate::brands::find(&ws.config, &requested);
    let brand = adapter.as_ref().map_or(requested, |a| a.id().to_string());
    let autonomy = flow.autonomy.unwrap_or(ws.config.autonomy);
    let workdir = match &flow.workdir {
        Some(dir) => absolutize(&ws.home, &crate::config::expand_tilde(dir)),
        None => std::env::current_dir().unwrap_or_default(),
    };
    let req = AgentRequest {
        // `plan` gets none of them (see `plan`).
        allow_commands: if autonomy == Autonomy::Plan {
            Vec::new()
        } else {
            flow.allow_commands.clone()
        },
        autonomy,
        tools: flow.tools.clone(),
        read_only_dirs: flow
            .dirs
            .iter()
            .filter(|d| d.read_only && !d.path.contains("{{") && !d.path.trim().is_empty())
            .map(|d| absolutize(&workdir, &crate::config::expand_tilde(d.path.trim())))
            .collect(),
        ..AgentRequest::default()
    };
    let writes = !flow.outputs.is_empty() || flow.must_edit;
    let gaps = capability_gaps(
        adapter.as_deref(),
        &brand,
        &req,
        &workdir,
        writes,
        flow.max_cost.is_some(),
    );
    let mut out = gaps.read_only;
    if gaps.commands_unchecked {
        out.push(commands_reach_read_only(&req.allow_commands));
    }
    out.extend(gaps.other);
    out
}

/// The `allow_commands` warning for a flow with read-only folders.
pub(crate) fn commands_reach_read_only(allowed: &[String]) -> String {
    format!(
        "read-only folders are protected from the agent's file edits, not from the commands the flow allows ({}): one of those could still change them — keep allow_commands to read-only commands, or narrow them",
        allowed.join(", ")
    )
}

/// The tools a chain link loads so that every link starts with the same
/// tool definitions, the first thing a provider's prompt cache keys on: a
/// link that may not edit still loads the chain's edit tools, with every
/// edit refused (Claude Code: an `Edit(//**)` deny rule, which keeps the
/// definitions but refuses each use, in every permission mode), so the next
/// link reads the shared start of its context from the cache instead of
/// writing it again. Only when the link's own tools differ from the chain's
/// by `edit` alone: other tools can only be refused by removing them.
pub fn shared_tools(
    own: Option<&[crate::catalog::Tool]>,
    chain: Option<&[crate::catalog::Tool]>,
) -> Option<Vec<crate::catalog::Tool>> {
    use crate::catalog::Tool;
    let (own, chain) = (own?, chain?);
    let missing: Vec<&Tool> = chain.iter().filter(|t| !own.contains(t)).collect();
    let covers = own.iter().all(|t| chain.contains(t));
    (covers && missing == [&Tool::Edit]).then(|| chain.to_vec())
}

/// The union of the tools a chain's Claude Code links load, in canonical
/// order (`None` when one of them loads its agent's whole set, or none runs
/// on Claude Code). Only Claude Code links share tool definitions, so links
/// on other agents don't count. `brands`: each link's agent.
pub fn chain_tools(flows: &[&Flow], brands: &[String]) -> Option<Vec<crate::catalog::Tool>> {
    let mut all = Vec::new();
    let mut any = false;
    for (f, b) in flows.iter().zip(brands) {
        if b != "claude" {
            continue;
        }
        any = true;
        all.extend(f.tools.clone()?);
    }
    if !any {
        return None;
    }
    Some(
        crate::catalog::Tool::ALL
            .into_iter()
            .filter(|t| all.contains(t))
            .collect(),
    )
}

/// Files at least this large are named in the prompt (`large_files`).
const LARGE_FILE: u64 = 32 * 1024;
/// At most this many are named, the largest first.
const LARGE_SHOWN: usize = 8;
/// How many entries the scan looks at before it stops (a huge folder must
/// not slow planning down).
const LARGE_SCAN: usize = 5000;

/// The large files of each set of folders, found once per run (see
/// [`LargeFilesOnce`]): every unit of a run gets the same list, and the
/// scan isn't repeated for each of them.
static LARGE_SEEN: std::sync::Mutex<LargeSeen> = std::sync::Mutex::new(LargeSeen {
    runs: 0,
    found: Vec::new(),
});

/// Large files with their sizes (see [`large_files`]).
type Large = Vec<(String, u64)>;

/// Scanned folder sets and their large files, while runs are going.
struct LargeSeen {
    runs: usize,
    found: Vec<(Vec<PathBuf>, Large)>,
}

/// While it lives, a run is going: [`large_files`] scans each set of
/// folders once and every plan gets the same answer. When the last run
/// ends, what was found is forgotten (the next run, a dry run or the UI
/// looks again).
pub struct LargeFilesOnce(());

impl LargeFilesOnce {
    pub fn begin() -> LargeFilesOnce {
        LARGE_SEEN.lock().unwrap_or_else(|e| e.into_inner()).runs += 1;
        LargeFilesOnce(())
    }
}

impl Drop for LargeFilesOnce {
    fn drop(&mut self) {
        let mut seen = LARGE_SEEN.lock().unwrap_or_else(|e| e.into_inner());
        seen.runs = seen.runs.saturating_sub(1);
        if seen.runs == 0 {
            seen.found.clear();
        }
    }
}

/// [`large_files`], found once per run while one is going.
fn large_files_once(workdir: &Path, targets: &[PathBuf]) -> Vec<(String, u64)> {
    let roots = large_roots(workdir, targets);
    {
        let seen = LARGE_SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if seen.runs == 0 {
            drop(seen);
            return large_files(workdir, &roots);
        }
        if let Some((_, found)) = seen.found.iter().find(|(r, _)| *r == roots) {
            return found.clone();
        }
    }
    let found = large_files(workdir, &roots);
    let mut seen = LARGE_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.runs > 0 && !seen.found.iter().any(|(r, _)| *r == roots) {
        seen.found.push((roots, found.clone()));
    }
    found
}

/// The folders [`large_files`] looks in: the work folder, then target
/// folders outside it (sorted).
fn large_roots(workdir: &Path, targets: &[PathBuf]) -> Vec<PathBuf> {
    let mut outside: Vec<PathBuf> = targets
        .iter()
        .filter(|t| !t.starts_with(workdir) && t.is_dir())
        .cloned()
        .collect();
    outside.sort();
    outside.dedup();
    let mut roots = vec![workdir.to_path_buf()];
    roots.extend(outside);
    roots
}

/// The largest files (at least [`LARGE_FILE`]) under `roots` (the work
/// folder first), largest first: paths relative to the work folder where
/// they are inside it. Hidden folders and build or dependency folders are
/// skipped, and the scan is bounded. Folders are read in name order, so a
/// folder too big to scan whole gives the same answer every time (the
/// prompt, and with it the agent's prompt cache, stays the same).
fn large_files(workdir: &Path, roots: &[PathBuf]) -> Vec<(String, u64)> {
    const SKIP: [&str; 8] = [
        "node_modules",
        "target",
        "dist",
        "build",
        "__pycache__",
        "vendor",
        ".venv",
        "venv",
    ];
    let mut found: Vec<(String, u64)> = Vec::new();
    let mut seen = 0usize;
    'roots: for root in roots {
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut entries: Vec<std::fs::DirEntry> = entries.flatten().collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            let mut subdirs = Vec::new();
            for e in entries {
                seen += 1;
                if seen > LARGE_SCAN {
                    break 'roots;
                }
                let name = e.file_name();
                let name = name.to_string_lossy();
                let Ok(meta) = e.metadata() else { continue };
                if meta.is_dir() {
                    if !name.starts_with('.') && !SKIP.contains(&name.as_ref()) {
                        subdirs.push(e.path());
                    }
                } else if meta.is_file() && meta.len() >= LARGE_FILE && !name.starts_with('.') {
                    let path = e.path();
                    let shown = path
                        .strip_prefix(workdir)
                        .map(|r| r.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| path.display().to_string());
                    found.push((shown, meta.len()));
                }
            }
            // Popped in name order.
            stack.extend(subdirs.into_iter().rev());
        }
    }
    found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    found.dedup_by(|a, b| a.0 == b.0);
    found.truncate(LARGE_SHOWN);
    found
}

/// `142 KB`, `3.4 MB`.
fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

/// The shell commands to list in the prompt: under `edits`, a CLI that
/// reads `allow_commands` (`refuses`: Claude Code, Copilot, Gemini) refuses
/// every command that isn't allowed (or read-only) because nobody can
/// approve it, so the agent should know before it tries. Codex's sandbox
/// allows commands, `plan` allows none, `full` allows all. An agent with no
/// shell at all (its CLI narrows tools and the flow's `tools` leave out
/// `shell`) gets no rules: they would cost tokens on every turn and
/// describe commands it can't run.
fn shell_rules(
    refuses: bool,
    autonomy: Autonomy,
    allowed: &[String],
    no_shell: bool,
) -> Option<Vec<String>> {
    (refuses && autonomy == Autonomy::Edits && !no_shell).then(|| allowed.to_vec())
}

/// Append the target list (unless the template already placed it), the
/// expected outputs, read-only folders, allowed commands and the optional
/// user note.
fn finish_prompt(rendered: &str, targets: &[PathBuf], extras: &Extras) -> String {
    let Extras {
        note,
        outputs,
        read_only,
        commands,
        findings,
        produce,
        large,
    } = extras;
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
    if !outputs.is_empty() {
        text.push_str("\n\n# Expected output\n\nThis task must produce (auto checks each one exists afterwards):\n");
        for o in outputs.iter() {
            text.push_str(&format!("- {}\n", o.display()));
        }
    }
    if !large.is_empty() {
        text.push_str(
            "\n\n# Large files\n\nThese files are large: search them, or read only the lines you need, \
             rather than reading them whole.\n",
        );
        for (path, bytes) in large.iter() {
            text.push_str(&format!("- {path} ({})\n", human_size(*bytes)));
        }
    }
    if !read_only.is_empty() {
        text.push_str(
            "\n\n# Read-only folders\n\nYou may read these folders, but do not create, change, \
             move or delete anything in them:\n",
        );
        for d in read_only.iter() {
            text.push_str(&format!("- {}\n", d.display()));
        }
    }
    if let Some(allowed) = commands {
        text.push_str(
            "\n\n# Shell commands\n\nThis run is headless: nobody can approve a command, so one that \
             isn't allowed is refused, and each refusal wastes a turn. Read and search files with your file \
             tools, not `cat`, `grep` or `find`, and don't read a large file (a log, a data file) whole: search \
             it, or read only the lines you need. Run one plain command per call: a command with `|`, `;`, \
             `&&`, `$(…)`, a variable or a loop needs every part allowed, and output redirected (`>`, `2>`) \
             to a file outside the folders you were given, `/tmp` included, is refused. Simple read-only \
             commands such as `ls` or `wc` usually work.",
        );
        if allowed.is_empty() {
            text.push_str(" No other commands are allowed.\n");
        } else {
            text.push_str(" Besides those, you may run commands matching (`*` = anything):\n");
            for a in allowed {
                text.push_str(&format!("- `{a}`\n"));
            }
        }
        text.push_str(
            "If the task needs another command, don't work around the refusal: say which command, and why, in your reply.\n",
        );
    }
    // KAT: what the previous chain link found (data, already fenced).
    if let Some(found) = findings.filter(|f| !f.trim().is_empty()) {
        text.push_str(&format!("\n\n{}", found.trim_end()));
        text.push('\n');
    }
    if let Some(note) = note.filter(|n| !n.trim().is_empty()) {
        text.push_str(&format!(
            "\n\n# Additional instructions\n\n{}\n",
            note.trim()
        ));
    }
    // KAT: how to hand this step's findings to the next link.
    if let Some(how) = produce.filter(|p| !p.trim().is_empty()) {
        text.push_str(&format!("\n\n{}", how.trim_end()));
        text.push('\n');
    }
    // Give the agent a way to fail the step honestly instead of reporting
    // success with nothing done.
    // Work that is done but couldn't be tested by the agent is not a
    // failure: checking the result is the flow's `check`, and a headless
    // run often refuses the agent's own test command.
    text.push_str(&format!(
        "\n\nIf you could not complete the task (missing input, impossible request, a required step failed), \
         end your reply with a final line `{} <short reason>` so the run is reported as failed. \
         If you did the work but could not test it yourself (for example, a command was refused), \
         don't add that line: say in your reply what you could not test.\n",
        crate::exec::FAILED_MARKER
    ));
    text
}

/// How a path is compared with others: as written, or case-folded on
/// Windows, whose file systems ignore case (`c:\proj` is `C:\Proj`).
fn path_key(p: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(p.as_os_str().to_string_lossy().to_lowercase())
    }
    #[cfg(not(windows))]
    {
        p.to_path_buf()
    }
}

/// `p` is `dir` or inside it (see [`path_key`]).
fn within(p: &Path, dir: &Path) -> bool {
    path_key(p).starts_with(path_key(dir))
}

/// `a` and `b` name the same path (see [`path_key`]).
fn same_path(a: &Path, b: &Path) -> bool {
    path_key(a) == path_key(b)
}

fn absolutize(base: &Path, p: &Path) -> PathBuf {
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    };
    normalize(&joined)
}

/// Remove `.` and `..` without touching the disk, so `/w2/../w1` is seen as
/// `/w1` (folder-access checks compare paths lexically).
pub(crate) fn normalize(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(c);
                }
            }
            other => out.push(other),
        }
    }
    out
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
    fn a_continued_step_keeps_the_conversation_s_system_text() {
        let req = |system: Option<&str>| AgentRequest {
            system: system.map(String::from),
            prompt: "Fix it".into(),
            ..AgentRequest::default()
        };
        // Its own skills differ: they move to the top of its prompt.
        let mut r = req(Some("fix skills"));
        continue_in(&mut r, Some("look skills".into()));
        assert_eq!(r.system.as_deref(), Some("look skills"));
        assert!(r.prompt.starts_with(CONTINUED));
        assert!(r.prompt.ends_with("fix skills\n\n---\n\nFix it"));
        // The same skills, or none: only the new-task line.
        for own in [Some("look skills"), None] {
            let mut r = req(own);
            continue_in(&mut r, Some("look skills".into()));
            assert_eq!(r.prompt, format!("{CONTINUED}Fix it"));
        }
        // A conversation without system text keeps having none.
        let mut r = req(Some("fix skills"));
        continue_in(&mut r, None);
        assert_eq!(r.system, None);
        assert!(r.prompt.contains("fix skills"));
    }
    use crate::catalog::flow::VarDecl;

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
    fn large_files_are_named_with_their_size() {
        let dir = std::env::temp_dir().join(format!("auto-large-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["logs", ".git", "node_modules/pkg", "src"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let big = vec![b'x'; 142 * 1024];
        std::fs::write(dir.join("logs/report.log"), &big).unwrap();
        std::fs::write(dir.join(".git/pack"), &big).unwrap();
        std::fs::write(dir.join("node_modules/pkg/bundle.js"), &big).unwrap();
        std::fs::write(dir.join("src/main.sh"), "echo hi").unwrap();
        let large = large_files(&dir, std::slice::from_ref(&dir));
        assert_eq!(large, vec![("logs/report.log".to_string(), 142 * 1024)]);
        let extras = Extras {
            large: &large,
            ..Extras::default()
        };
        let text = finish_prompt("Fix it", &[], &extras);
        assert!(text.contains("# Large files"), "{text}");
        assert!(text.contains("- logs/report.log (142 KB)"), "{text}");
        assert!(!finish_prompt("Fix it", &[], &Extras::default()).contains("# Large files"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn large_files_are_looked_for_once_per_run() {
        let dir = std::env::temp_dir().join(format!("auto-large-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let big = vec![b'x'; 40 * 1024];
        std::fs::write(dir.join("a.log"), &big).unwrap();
        let names =
            |found: Vec<(String, u64)>| found.into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        {
            let _run = LargeFilesOnce::begin();
            assert_eq!(names(large_files_once(&dir, &[])), ["a.log"]);
            // Written during the run: every later unit still gets the list
            // the first one got (one scan, the same prompt).
            std::fs::write(dir.join("b.log"), &big).unwrap();
            assert_eq!(names(large_files_once(&dir, &[])), ["a.log"]);
        }
        // A new look finds it (the next run's; other tests' runs may still
        // be going, so `large_files_once` could still answer from theirs).
        assert_eq!(
            names(large_files(&dir, &large_roots(&dir, &[]))),
            ["a.log", "b.log"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skipped_build_folders_are_always_said_and_named_by_whole_parts() {
        let dir = std::env::temp_dir().join(format!("auto-glob-skip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["pkg/core", "pkg/target", "targets"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("pkg/core/a.py"), "x").unwrap();
        std::fs::write(dir.join("pkg/target/b.py"), "x").unwrap();
        std::fs::write(dir.join("targets/c.py"), "x").unwrap();
        let mut warnings = Vec::new();
        let found = resolve_targets(&dir, &["**/*.py".into()], &mut warnings).unwrap();
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("skipped 1 file in dependency or build folders")),
            "{warnings:?}"
        );
        // `targets/` is not `target/`: still skipped below it.
        let mut warnings = Vec::new();
        let found =
            resolve_targets(&dir, &["targets/../pkg/**/*.py".into()], &mut warnings).unwrap();
        assert!(
            found
                .iter()
                .all(|p| !p.to_string_lossy().contains("/target/")),
            "{found:?}"
        );
        // Named as a whole part: included.
        let mut warnings = Vec::new();
        let found = resolve_targets(&dir, &["pkg/target/*.py".into()], &mut warnings).unwrap();
        assert_eq!(found.len(), 1, "{found:?} {warnings:?}");
        assert!(warnings.is_empty(), "{warnings:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn target_section_only_when_not_mentioned() {
        let t = vec![PathBuf::from("/x/a.md")];
        let none = Extras::default();
        assert!(finish_prompt("Fix it", &t, &none).contains("# Target files"));
        assert!(!finish_prompt("Fix /x/a.md", &t, &none).contains("# Target files"));
    }

    #[test]
    fn the_agent_is_told_which_commands_it_may_run() {
        let allowed = vec!["git -C * log *".to_string()];
        use crate::brands::Brand;
        let refuses = |brand: &dyn Brand| brand.reads_allow_commands();
        let claude = refuses(&crate::brands::claude::Claude);
        let told = |refuses: bool, autonomy: Autonomy| {
            let extras = Extras {
                commands: shell_rules(refuses, autonomy, &allowed, false),
                ..Extras::default()
            };
            finish_prompt("Review it", &[], &extras)
        };
        let text = told(claude, Autonomy::Edits);
        assert!(text.contains("# Shell commands") && text.contains("`git -C * log *`"));
        // Codex's sandbox allows commands; plan and full need no list.
        let codex = refuses(&crate::brands::codex::Codex);
        assert!(!told(codex, Autonomy::Edits).contains("# Shell commands"));
        assert!(!told(claude, Autonomy::Plan).contains("# Shell commands"));
        assert!(!told(claude, Autonomy::Full).contains("# Shell commands"));
        let none = Extras {
            commands: shell_rules(
                refuses(&crate::brands::gemini::Gemini),
                Autonomy::Edits,
                &[],
                false,
            ),
            ..Extras::default()
        };
        assert!(finish_prompt("x", &[], &none).contains("No other commands are allowed"));
        // No shell at all: no rules about commands.
        assert!(shell_rules(claude, Autonomy::Edits, &allowed, true).is_none());
    }

    #[test]
    fn capability_gaps_say_what_each_agent_can_t_do() {
        use crate::brands::{claude::Claude, codex::Codex, copilot::Copilot, Brand};
        let req = AgentRequest {
            allow_commands: vec!["python -m pytest *".into(), "make *".into()],
            autonomy: Autonomy::Edits,
            ..AgentRequest::default()
        };
        let gaps = |a: &dyn Brand, capped: bool| {
            capability_gaps(Some(a), a.id(), &req, Path::new("/w"), false, capped).other
        };
        assert!(gaps(&Claude, true).is_empty());
        let copilot = gaps(&Copilot, true);
        assert_eq!(copilot.len(), 2, "{copilot:?}");
        assert!(copilot[0].starts_with("allow_commands \"python -m pytest *\": "));
        assert_eq!(
            copilot[1],
            "--max-cost can't count copilot's steps (it reports no cost); they run uncapped"
        );
        assert_eq!(gaps(&Copilot, false).len(), 1);
        // Codex reads none of them: one warning for both.
        let codex = gaps(&Codex, false);
        assert_eq!(codex.len(), 1, "{codex:?}");
        assert!(codex[0].starts_with("allow_commands \"python -m pytest *\", \"make *\": "));
        // A plan run can't write what the flow must write.
        let plan = AgentRequest {
            autonomy: Autonomy::Plan,
            ..AgentRequest::default()
        };
        let g = capability_gaps(Some(&Claude), "claude", &plan, Path::new("/w"), true, false);
        assert!(g.other.iter().any(|w| w.contains("must write files")));
    }

    #[test]
    fn tools_that_leave_out_what_the_flow_needs_are_warned_about() {
        use crate::catalog::Tool;
        let cmds = vec!["python3 *check.py *".to_string()];
        let gaps = tool_gaps(&[Tool::Read, Tool::Edit], &cmds, true, Autonomy::Edits);
        assert_eq!(gaps.len(), 1);
        assert!(gaps[0].contains("\"shell\""));
        let gaps = tool_gaps(&[Tool::Read], &[], true, Autonomy::Edits);
        assert!(gaps[0].contains("\"edit\""));
        // A read-only run that writes nothing needs neither.
        assert!(tool_gaps(&[Tool::Read], &[], false, Autonomy::Plan).is_empty());
        assert!(tool_gaps(&[Tool::Read, Tool::Shell], &cmds, true, Autonomy::Edits).is_empty());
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
    fn broad_folders_are_never_shared() {
        assert!(too_broad(Path::new("/")));
        assert!(too_broad(Path::new("/etc")));
        assert!(too_broad(&crate::config::user_dir().unwrap()));
        assert!(!too_broad(&std::env::temp_dir()));
        assert!(!too_broad(&std::env::temp_dir().join("project")));
        #[cfg(unix)]
        assert!(!too_broad(Path::new("/tmp")));
    }

    #[test]
    fn recognises_path_values() {
        for p in [
            "out/deck.html",
            "deck.html",
            "~/x",
            "./a",
            "../b.md",
            "C:\\x\\y",
        ] {
            assert!(looks_like_path(p), "{p}");
        }
        for v in ["dark", "v1.2", "3.14", "https://x.io/a", "two words.md", ""] {
            assert!(!looks_like_path(v), "{v}");
        }
    }

    #[test]
    fn globs_skip_hidden_and_dependency_folders_unless_named() {
        let root = std::env::temp_dir().join(format!("auto-globskip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // The project itself lives in a folder named `target`.
        let cwd = root.join("target/proj");
        for d in ["src/.venv/lib", "src/node_modules/pkg", "src/app"] {
            std::fs::create_dir_all(cwd.join(d)).unwrap();
        }
        for f in [
            "src/.venv/lib/z.py",
            "src/node_modules/pkg/q.py",
            "src/app/a.py",
        ] {
            std::fs::write(cwd.join(f), "x").unwrap();
        }
        let mut w = Vec::new();
        let got = resolve_targets(&cwd, &["src/**/*.py".into()], &mut w).unwrap();
        assert_eq!(got, vec![cwd.join("src/app/a.py")], "{w:?}");
        let got = resolve_targets(&cwd, &["src/node_modules/**/*.py".into()], &mut w).unwrap();
        assert_eq!(got, vec![cwd.join("src/node_modules/pkg/q.py")]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = cwd.join("src/locked");
            std::fs::create_dir_all(&locked).unwrap();
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
            let mut w = Vec::new();
            let got = resolve_targets(&cwd, &["src/**/*.py".into()], &mut w);
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(got.unwrap(), vec![cwd.join("src/app/a.py")]);
        }
    }

    #[test]
    fn only_values_with_evidence_are_taken_for_paths() {
        let cwd = std::env::temp_dir().join(format!("auto-pathvals-{}", std::process::id()));
        std::fs::create_dir_all(cwd.join("reports")).unwrap();
        // Paths: path syntax, a file name, a folder that exists here.
        for p in [
            "./out",
            "../b",
            "~/x",
            "out/deck.html",
            "deck.html",
            "reports/2026",
        ] {
            assert!(path_value(p, &cwd), "{p}");
        }
        // Not paths: git refs, repo names, plain words, versions, URLs.
        for v in [
            "origin/master",
            "feature/x",
            "leondavi/auto",
            "dark",
            "v1.2",
            "https://x.io/a",
        ] {
            assert!(!path_value(v, &cwd), "{v}");
        }
        let _ = std::fs::remove_dir_all(&cwd);
    }

    #[test]
    fn a_declared_path_setting_wins_over_the_guess() {
        let cwd = std::env::temp_dir();
        let flow = |path: Option<bool>| Flow {
            vars: vec![VarDecl {
                name: "base".into(),
                path,
                ..VarDecl::default()
            }],
            ..Flow::default()
        };
        let resolved = |f: &Flow, v: &str| resolve_path_var(f, "base", v.into(), &cwd, None).0;
        // "path": false: never rewritten, even when it looks like a path.
        assert_eq!(
            resolved(&flow(Some(false)), "out/deck.html"),
            "out/deck.html"
        );
        // "path": true: always a path, even a plain word.
        assert_eq!(
            resolved(&flow(Some(true)), "notes"),
            cwd.join("notes").display().to_string()
        );
        // Unset: a git ref stays as written.
        assert_eq!(resolved(&flow(None), "origin/master"), "origin/master");
        // And a guessed rewrite is reported.
        let given = vec![("base".to_string(), "out/deck.html".to_string())];
        let now = vec![(
            "base".to_string(),
            cwd.join("out/deck.html").display().to_string(),
        )];
        let w = guessed_paths(&flow(None), &given, &now);
        assert!(w[0].contains("\"path\": false"), "{w:?}");
        assert!(guessed_paths(&flow(Some(true)), &given, &now).is_empty());
    }

    #[test]
    fn detects_target_placeholders() {
        assert!(needs_target("Edit {{ path }} now"));
        assert!(!needs_target("Summarise the repo"));
    }

    #[test]
    fn defaults_use_placeholders_and_other_vars() {
        let decl = |name: &str, default: &str| VarDecl {
            name: name.into(),
            default: Some(default.into()),
            ..Default::default()
        };
        let flow = Flow {
            name: "f".into(),
            vars: vec![
                // Refers to a variable declared after it.
                decl("cmd", "wc -l {{path}} > {{out}} # {{flow}} {{nope}}"),
                decl("out", "{{path}}.out"),
                decl("loop", "{{loop}}{{cycle}}"),
                decl("cycle", "{{loop}}"),
            ],
            ..Default::default()
        };
        let base = std::env::temp_dir().join("w");
        let cwd = base.as_path();
        let a = base.join("a.txt").display().to_string();
        let out = format!("{a}.out");
        let mut builtins = BTreeMap::new();
        builtins.insert("path".to_string(), a.clone());
        builtins.insert("flow".to_string(), "f".to_string());
        let get = |vars: &[(String, String)], k: &str| {
            vars.iter().find(|(n, _)| n == k).unwrap().1.clone()
        };

        let (vars, paths) = resolve_vars(
            &flow,
            &[],
            flow_vars(&flow, &[]).unwrap(),
            &builtins,
            cwd,
            None,
        );
        assert_eq!(get(&vars, "out"), out);
        assert_eq!(
            get(&vars, "cmd"),
            format!("wc -l {a} > {out} # f {{{{nope}}}}")
        );
        assert_eq!(
            get(&vars, "cycle"),
            "{{loop}}",
            "a cycle is kept as written"
        );
        assert_eq!(paths, [PathBuf::from(&out)]);

        // A --var value is literal, and defaults that use it see it resolved.
        let given = [("out".to_string(), "r/{{x}}.md".to_string())];
        let (vars, _) = resolve_vars(
            &flow,
            &given,
            flow_vars(&flow, &given).unwrap(),
            &builtins,
            cwd,
            None,
        );
        let given_out = absolutize(cwd, Path::new("r/{{x}}.md"))
            .display()
            .to_string();
        assert_eq!(get(&vars, "out"), given_out);
        assert!(get(&vars, "cmd").ends_with(&format!("> {given_out} # f {{{{nope}}}}")));
    }

    #[test]
    fn parse_var_requires_key() {
        assert_eq!(parse_var("a=b=c").unwrap(), ("a".into(), "b=c".into()));
        assert!(parse_var("=x").is_err());
        assert!(parse_var("nokey").is_err());
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    fn paths_are_compared_without_case_on_windows() {
        assert!(within(
            Path::new(r"C:\Proj\Docs\a.md"),
            Path::new(r"c:\proj")
        ));
        assert!(same_path(Path::new(r"C:\Proj"), Path::new(r"c:\PROJ")));
        assert!(!within(Path::new(r"C:\Other"), Path::new(r"c:\proj")));
    }
}
