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

mod gaps;
mod prompt;
mod targets;
mod vars;

pub use gaps::*;
pub use prompt::*;
pub use targets::*;
pub use vars::*;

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
    /// KAT: what a link that continues the producer's conversation gets
    /// instead of `kat_findings`: the conversation already ends with the
    /// producer's own block, so only what auto's check changed in it (see
    /// `kat::render::update`). `None`: `kat_findings` either way.
    pub kat_update: Option<String>,
    /// In a chain: every tool any link's flow loads (`None` when a link
    /// loads its agent's whole set). See [`AgentRequest::shared_tools`].
    pub chain_tools: Option<Vec<crate::catalog::Tool>>,
    /// The run's cost cap from the command line (`--max-cost`; the flow's
    /// own `max_cost` counts too). Only for warnings: an agent that reports
    /// no cost can't be counted. The cap itself is `ExecOptions::budget`.
    pub max_cost: Option<f64>,
    /// A chain link that continues the previous link's conversation (see
    /// [`Continued`]).
    pub continues: Option<Continued>,
}

/// The conversation a chain link continues.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Continued {
    /// Its system text (`None`: it had none): the link's first step keeps
    /// it, so the agent's prompt cache still matches, and gets this flow's
    /// own skills in its prompt instead.
    pub system: Option<String>,
    /// What auto already told the agent in it (the earlier links' prompts):
    /// a section of the first step's prompt found here word for word (the
    /// large files, the shell rules, the failure line) is not sent again.
    pub said: String,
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
    /// The first step continues a conversation already told how live notes
    /// arrive (an earlier link's prompt carried it): not told again.
    pub notes_told: bool,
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
        extra_args: extra_args_for(ws, flow, opts, &brand, &mut warnings),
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
        said: None,
    };
    // In a sequential flow only the last step hands findings on.
    let earlier = Extras {
        produce: None,
        ..extras.clone()
    };
    // A link that continues a conversation: its first step isn't told again
    // what the conversation already holds, and gets only what auto's check
    // changed in findings the conversation ends with.
    let (first, first_earlier) = (continued(&extras, opts), continued(&earlier, opts));
    let render_one = |body: &str, i: usize| {
        let last = i + 1 == prompts.len();
        let extras = match (i == 0, last) {
            (true, true) => &first,
            (true, false) => &first_earlier,
            (false, true) => &extras,
            (false, false) => &earlier,
        };
        finish_prompt(&render(body, &vars), &targets, extras)
    };
    let mut steps = match flow.mode {
        Mode::Combined => {
            let text = if prompts.len() == 1 {
                render_one(&prompts[0].1, 0)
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
                finish_prompt(&parts.join("\n\n"), &targets, &first)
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
                    prompt: render_one(body, i),
                    ..base.clone()
                },
            })
            .collect(),
    };

    if let (Some(c), Some(first)) = (&opts.continues, steps.first_mut()) {
        continue_in(&mut first.request, c.system.clone());
    }
    // A conversation the caller picked (a person's own, in `auto handover
    // --source`), whose system text auto can't know: Claude Code keeps the
    // system text a conversation started with when it is resumed, so skills
    // sent as system text would be dropped. They go at the top of the
    // prompt instead.
    if opts.continues.is_none()
        && matches!(
            opts.session,
            Some(
                crate::brands::session::Session::Resume { .. }
                    | crate::brands::session::Session::Last { .. }
            )
        )
    {
        for step in &mut steps {
            step.request.prompt = step.request.full_prompt();
            step.request.system = None;
        }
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
        notes_told: opts
            .continues
            .as_ref()
            .is_some_and(|c| c.said.contains(crate::exec::LIVE_NOTES_EXPLAINED.trim())),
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

/// The extra arguments for `brand`: its own `brands.<id>.extra_args`, then
/// the flow's `extra_args` when `brand` is the flow's own agent (as with its
/// model: another agent's CLI would reject them, `--effort` sent to Gemini,
/// say), then the arguments after `--` (a fallback agent never gets them:
/// the engine plans those without them). Says so when they are left out.
fn extra_args_for(
    ws: &Workspace,
    flow: &Flow,
    opts: &RunOptions,
    brand: &str,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let canonical = |id: &str| {
        crate::brands::find(&ws.config, id).map_or_else(|| id.to_string(), |b| b.id().to_string())
    };
    let own = canonical(flow.brand.as_deref().unwrap_or(&ws.config.default_brand));
    let flow_args: &[String] = if own == brand {
        &flow.extra_args
    } else {
        if !flow.extra_args.is_empty() {
            warnings.push(format!(
                "the flow's extra_args ({}) are for {own}: {brand} doesn't get them",
                flow.extra_args.join(" ")
            ));
        }
        &[]
    };
    let given: Vec<&String> = flow_args.iter().chain(&opts.passthrough).collect();
    let others: Vec<String> = flow
        .fallback
        .iter()
        .map(|f| canonical(f))
        .filter(|f| f != brand)
        .collect();
    if !given.is_empty() && !others.is_empty() {
        let given: Vec<&str> = given.iter().map(|a| a.as_str()).collect();
        warnings.push(format!(
            "the extra arguments ({}) are for {brand} only: its fallback agents ({}) run without them",
            given.join(" "),
            others.join(", ")
        ));
    }
    ws.config
        .brand(brand)
        .extra_args
        .iter()
        .chain(flow_args)
        .chain(&opts.passthrough)
        .cloned()
        .collect()
}

/// An agent's configured model in words, for the warnings above.
fn own_model(brand: &str, configured: Option<&str>) -> String {
    match configured {
        Some(m) => format!("\"{m}\" from brands.{brand}.model"),
        None => "its default model".into(),
    }
}

/// What the first step of a link that continues a conversation is told
/// besides its task (`extras` for any other step).
fn continued<'a>(extras: &Extras<'a>, opts: &'a RunOptions) -> Extras<'a> {
    match &opts.continues {
        Some(c) => Extras {
            said: Some(c.said.as_str()),
            findings: opts.kat_update.as_deref().or(extras.findings),
            ..extras.clone()
        },
        None => extras.clone(),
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

#[cfg(test)]
mod tests;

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
