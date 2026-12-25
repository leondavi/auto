//! Developing flows *with* agents. Writing prompts and skills is agent
//! work; people should only describe what they want and approve the result.
//!
//! - [`draft`]: an agent proposes a flow (plus any new prompts and skills)
//!   as JSON, read-only — nothing is written yet.
//! - [`preview_to`] / [`problems_at`]: what the user reviews before
//!   approving, for the [`Place`] they chose ([`place`]; this home unless
//!   they pick another).
//! - [`save_to`]: writes an approved proposal there.
//! - [`new_template_to`]: a blank flow + prompt for people who like to type.
//! - [`teach_skill`]: a skill that lets any agent CLI author flows directly.
//!
//! The CLI (`auto create`, `auto new`, `auto teach`) and the UI's Create tab
//! both use this module.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::config::{DirKind, Workspace};
use crate::exec;
use crate::usage::{find_json_object, Usage};

pub mod place;
pub use place::Place;

/// How long an agent may take to draft a flow.
const DRAFT_TIMEOUT: Duration = Duration::from_secs(600);

/// Name of the skill installed by `auto teach`.
pub const SKILL_NAME: &str = "auto-flows";

/// A prompt or skill the agent wants to add.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Doc {
    pub name: String,
    pub description: String,
    pub body: String,
}

/// The flow part of a proposal (a subset of the flow format).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlowDraft {
    pub name: String,
    pub description: String,
    pub prompts: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autonomy: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    /// The only tools the flow's agent loads (see [`crate::catalog::Tool`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    /// Shell commands the agent may run headlessly.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub allow_commands: Vec<String>,
    /// Files the run must produce.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    /// The run fails when no target changed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub must_edit: bool,
    /// Variable declarations, as written in a flow file (checked when the
    /// saved file is loaded, see [`problems`]).
    #[serde(skip_serializing_if = "serde_json::Map::is_empty")]
    pub vars: serde_json::Map<String, serde_json::Value>,
}

/// Everything the agent proposes to create.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Proposal {
    pub flow: FlowDraft,
    pub prompts: Vec<Doc>,
    pub skills: Vec<Doc>,
    /// The agent's short explanation for the user.
    pub notes: String,
    /// Tokens / cost of drafting (filled in by auto).
    #[serde(skip)]
    pub usage: Usage,
}

/// The format reference shared by the drafting prompt and the taught skill.
pub const FORMAT: &str = r#"## auto's format

An auto **flow** is a JSON file `flows/<name>.json` (the file name is the command name):

```json
{
  "description": "One line: what the flow does, and to what",
  "prompts": ["prompt_name"],
  "skills": ["skill-name"],
  "files": ["src/**/*.py"],
  "autonomy": "edits",
  "tools": ["read", "edit"],
  "must_edit": true,
  "check": "./lint.sh"
}
```

- `prompts` (required): names of `prompts/<name>.md`. `"mode": "sequential"` runs each prompt as its own pass (draft → review → polish); `"combined"` (default) sends them together.
- `skills`: names of `skills/<name>/SKILL.md`: durable conventions loaded before the prompts.
- `files`: default targets (paths or globs); `--path` replaces them. Leave empty when the user should always choose.
- `autonomy`: `plan` (read-only), `edits` (default; may edit files) or `full` (any tool; avoid). No other values.
- `tools`: always set it, to the least the agent needs: any of `read`, `edit`, `shell`, `web`, `agents`, `skills` (the agent CLI's own skills; the flow's `skills` arrive either way), `mcp`. A review `["read"]`, an edit `["read", "edit"]`; add `"shell"` only with `allow_commands`. Without it the agent loads every tool and MCP server it has, which costs context on every turn.
- `allow_commands`: the only shell commands the agent may run in a headless run, e.g. `["python3 -m pytest *"]`; under `edits` every other command is refused. Keep them narrow: `git -C * log *`, not `git *`.
- Say how auto knows the work was done; a flow that changes something needs at least one: `"must_edit": true` (it edits its targets in place: a run that changes none fails), `"outputs": ["{{out}}"]` (it creates files: this run must have written them), `check` (a shell command run in the work folder afterwards that must exit 0: tests, a linter, a schema check; it can use the prompt placeholders). Don't add `must_edit` to a flow that only writes a new file.
- `vars`: values for `{{name}}` in prompts and checks, passed as `--var name=value`: `"vars": {"out": {"required": true, "path": true, "description": "where to write the report"}}`. `"default": "{{path}}.review.md"` instead of `required`; `"path": true` for a file or folder (made absolute), `"path": false` for a value that only looks like one (`origin/main`).
- `chain` (instead of `prompts`): run existing flows one after another, e.g. `"chain": ["review_code", {"flow": "fix_code", "check": "npm test"}]`. Each link works on the previous one's `outputs` (else the same files), and every handover is checked. A link that declares `outputs` hands over only those: the next link's `{{path}}` is that file (a fixer given a review can still edit the code it names; check the fix with tests, not `must_edit`). Use a chain to combine flows that already exist rather than duplicating them. A short follow-up link (investigate then fix) can take `"session": "continue"` to continue the previous link's conversation.
- Repeated work (every 15 minutes, until CI is green, once in an hour): a flow does one pass and never loops, sleeps or polls itself. Write the prompt for one pass over whatever is waiting; it runs on a timer, `auto <flow> --every 15m --times 8 --max-cost 2`, where `--if CMD` starts no agent unless a shell check finds work and `--until CMD` ends the timer early.

A **prompt** is Markdown with front-matter and `{{placeholders}}`: `{{path}}` (first target), `{{files}}` (all targets as a list), `{{cwd}}`, `{{flow}}`, `{{skill_dir:<skill>}}` (a skill's folder, for its scripts) and each var's `{{name}}`. No others exist (no `{{basename}}`, `{{date}}`): pass anything else with `--var`.

```markdown
---
description: One line shown in listings
---
Clear, specific instructions for the agent working on {{path}}. Say what to change, what to keep, and how to report back.
```

auto appends the failure protocol itself (the agent ends with `AUTO_FAILED: <reason>` when it can't do the task), so prompts needn't.

A **skill** is Markdown with front-matter (`name`, `description`) holding durable conventions a prompt relies on: style rules, checklists, house standards. Keep tasks in prompts and conventions in skills.

Names: lowercase letters, digits, `_` or `-` (flows and prompts usually `snake_case`, skills `kebab-case`). Reuse existing prompts and skills when they fit instead of duplicating them."#;

/// Build the drafting prompt.
fn drafting_prompt(
    cat: &Catalog,
    description: &str,
    name: Option<&str>,
    previous: Option<(&Proposal, &str)>,
) -> String {
    // A proposal is one flow with its own prompts: the format's `chain`
    // (combining saved flows) is for people and agents writing files.
    let format: String = FORMAT
        .lines()
        .filter(|l| !l.starts_with("- `chain`"))
        .map(|l| format!("{l}\n"))
        .collect();
    let mut p = format!(
        "You are helping a user build an automation for the `auto` CLI, which runs saved agent \
         flows with one short command.\n\n{format}\n## What exists already\n"
    );
    let list = |items: Vec<(&str, &str)>| -> String {
        if items.is_empty() {
            return "(none)\n".into();
        }
        items
            .iter()
            .map(|(n, d)| format!("- `{n}` — {d}\n"))
            .collect()
    };
    p.push_str("Flows (names you must not reuse):\n");
    p.push_str(&list(
        cat.flows
            .iter()
            .map(|f| (f.name.as_str(), f.description.as_str()))
            .collect(),
    ));
    p.push_str("Prompts you may reuse:\n");
    p.push_str(&list(
        cat.prompts
            .iter()
            .map(|x| (x.name.as_str(), x.description.as_str()))
            .collect(),
    ));
    p.push_str("Skills you may reuse:\n");
    p.push_str(&list(
        cat.skills
            .iter()
            .map(|x| (x.name.as_str(), x.description.as_str()))
            .collect(),
    ));

    p.push_str(&format!(
        "\n## The user's request\n\n{}\n",
        description.trim()
    ));
    if let Some(n) = name {
        p.push_str(&format!("\nThe flow must be named `{n}`.\n"));
    } else {
        p.push_str(&format!(
            "\nThe flow's name must not be one of auto's commands: {}.\n",
            crate::cli::builtin_names().join(", ")
        ));
    }
    if let Some((prev, feedback)) = previous {
        p.push_str(&format!(
            "\n## Revise your previous proposal\n\nPrevious proposal:\n```json\n{}\n```\n\nUser feedback: {}\n",
            serde_json::to_string_pretty(prev).unwrap_or_default(),
            feedback.trim()
        ));
    }
    p.push_str(
        "\n## Your answer\n\nDo not create or edit any files. Reply with ONLY one JSON object:\n\
         {\"flow\": {\"name\": …, \"description\": …, \"prompts\": […], \"skills\": […], \"files\": […], \"tools\": […], \
         and when needed \"mode\", \"autonomy\", \"allow_commands\", \"outputs\", \"must_edit\", \"vars\", \"check\"},\n \
         \"prompts\": [{\"name\": …, \"description\": …, \"body\": \"markdown without front-matter\"}],\n \
         \"skills\": [{\"name\": …, \"description\": …, \"body\": \"markdown without front-matter\"}],\n \
         \"notes\": \"2–3 sentences for the user: what the flow does and how to run it\"}\n\
         List under `prompts`/`skills` only NEW ones; reference existing ones by name in `flow`. \
         Write prompts that are specific and high quality — they will be reused many times.",
    );
    p
}

/// Ask `brand` to draft (or revise) a flow. Read-only: nothing is written.
pub fn draft(
    ws: &Workspace,
    brand: &str,
    description: &str,
    name: Option<&str>,
    previous: Option<(&Proposal, &str)>,
) -> Result<Proposal> {
    let cat = Catalog::load(ws);
    let prompt = drafting_prompt(&cat, description, name, previous);
    let (text, usage) = exec::ask(ws, brand, &prompt, &ws.home, DRAFT_TIMEOUT)?;
    let mut proposal = parse_proposal(&text)?;
    if let Some(n) = name {
        proposal.flow.name = n.to_string();
    }
    proposal.usage = usage;
    Ok(proposal)
}

/// Pull a proposal out of the agent's reply.
pub fn parse_proposal(text: &str) -> Result<Proposal> {
    let value = find_json_object(text)
        .context("the agent did not return a JSON proposal — try again or rephrase")?;
    let proposal: Proposal =
        serde_json::from_value(value).context("the agent's proposal has an unexpected shape")?;
    if proposal.flow.name.trim().is_empty() || proposal.flow.prompts.is_empty() {
        bail!("the agent's proposal is incomplete (no flow name or prompts)");
    }
    Ok(proposal)
}

/// Why `name` can't be a flow's name although its letters are fine: it is
/// also an auto command (or an alias of one), so `auto <name>` would run
/// the command instead of the flow.
pub fn reserved(name: &str) -> Option<String> {
    crate::cli::is_builtin(name).then(|| {
        format!("'{name}' is an auto command (`auto {name}`), so a flow can't use that name — pick another")
    })
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Everything wrong with a proposal; empty means it can be saved.
pub fn problems(ws: &Workspace, p: &Proposal) -> Vec<String> {
    let cat = Catalog::load(ws);
    let mut out = Vec::new();
    let mut names = vec![("flow", &p.flow.name)];
    names.extend(p.prompts.iter().map(|d| ("prompt", &d.name)));
    names.extend(p.skills.iter().map(|d| ("skill", &d.name)));
    for (kind, n) in names {
        if !valid_name(n) {
            out.push(format!(
                "{kind} name '{n}' should use only a-z, 0-9, _ or -"
            ));
        }
    }
    if let Some(why) = reserved(&p.flow.name) {
        out.push(why);
    }
    let mut seen = std::collections::HashSet::new();
    for d in &p.prompts {
        if !seen.insert(("prompt", d.name.as_str())) {
            out.push(format!("the proposal defines prompt '{}' twice", d.name));
        }
    }
    for d in &p.skills {
        if !seen.insert(("skill", d.name.as_str())) {
            out.push(format!("the proposal defines skill '{}' twice", d.name));
        }
    }
    if cat.flow(&p.flow.name).is_some() {
        out.push(format!("a flow named '{}' already exists", p.flow.name));
    }
    for r in &p.flow.prompts {
        if !p.prompts.iter().any(|d| &d.name == r) && cat.prompt(r).is_none() {
            out.push(format!("prompt '{r}' is neither new nor existing"));
        }
    }
    for r in &p.flow.skills {
        if !p.skills.iter().any(|d| &d.name == r) && cat.skill(r).is_none() {
            out.push(format!("skill '{r}' is neither new nor existing"));
        }
    }
    for t in p.flow.tools.iter().flatten() {
        if !crate::catalog::Tool::ALL.iter().any(|k| k.label() == t) {
            let known: Vec<&str> = crate::catalog::Tool::ALL
                .iter()
                .map(|k| k.label())
                .collect();
            out.push(format!("tool '{t}' is not one of {}", known.join(", ")));
        }
    }
    // The file as it would be saved must load (`"autonomy": "read-only"`
    // would be saved, then skipped by the catalog). A bad tool is named
    // above already.
    let tools_ok = !out.iter().any(|o| o.starts_with("tool '"));
    if let (Err(e), true) = (
        serde_json::from_str::<crate::catalog::Flow>(&flow_json(p)),
        tools_ok,
    ) {
        let why = e.to_string();
        let why = why.split(" at line ").next().unwrap_or(&why);
        out.push(format!("the flow would not load: {why}"));
    }
    for d in &p.prompts {
        if cat.prompt(&d.name).is_some() {
            out.push(format!("a prompt named '{}' already exists", d.name));
        }
    }
    for d in &p.skills {
        if cat.skill(&d.name).is_some() {
            out.push(format!("a skill named '{}' already exists", d.name));
        }
    }
    out
}

/// Every file saving `p` into `place` would write, with its text: the
/// flow, its new prompts and skills, and the place's `auto.config.json`
/// when one is added.
pub fn preview_to(place: &Place, p: &Proposal) -> Vec<(PathBuf, String)> {
    let mut files = vec![(
        place.flows.join(format!("{}.json", p.flow.name)),
        flow_json(p),
    )];
    for d in &p.prompts {
        files.push((place.prompts.join(format!("{}.md", d.name)), prompt_md(d)));
    }
    for d in &p.skills {
        files.push((
            place.skills.join(&d.name).join("SKILL.md"),
            crate::export::skill_markdown(&d.name, &d.description, &d.body),
        ));
    }
    files.extend(place.config_file().map(|f| (f, "{}\n".to_string())));
    files
}

/// [`problems`], plus the files that already exist in `place`.
pub fn problems_at(ws: &Workspace, p: &Proposal, place: &Place) -> Vec<String> {
    let mut out = problems(ws, p);
    out.extend(
        preview_to(place, p)
            .into_iter()
            .filter(|(f, _)| f.exists())
            .map(|(f, _)| format!("{} already exists", f.display())),
    );
    out
}

/// Existing prompts and skills the flow reuses that live outside `place`:
/// a flow finds them by name, so auto must also see their folders wherever
/// the flow runs. Empty when saving into this home (the default).
pub fn reused_elsewhere(ws: &Workspace, p: &Proposal, place: &Place) -> Vec<String> {
    if place.same_folders(&Place::home(ws)) {
        return Vec::new();
    }
    let cat = Catalog::load(ws);
    let is_new = |n: &str, docs: &[Doc]| docs.iter().any(|d| d.name == n);
    let note = |kind: &str, name: &str, file: &std::path::Path| {
        let dir = file.parent().unwrap_or(file);
        format!("reuses {kind} '{name}' from {}", dir.display())
    };
    let prompts = p.flow.prompts.iter().filter(|n| !is_new(n, &p.prompts));
    let skills = p.flow.skills.iter().filter(|n| !is_new(n, &p.skills));
    let mut out: Vec<String> = prompts
        .filter_map(|n| cat.prompt(n).map(|x| (n, &x.path)))
        .filter(|(_, path)| !path.starts_with(&place.prompts))
        .map(|(n, path)| note("prompt", n, path))
        .collect();
    // Built-in skills are found everywhere; only the user's own count.
    out.extend(
        skills
            .filter_map(|n| cat.skills.iter().find(|s| &s.name == n))
            .filter(|s| !s.path.starts_with(&place.skills))
            .map(|s| note("skill", &s.name, s.dir.as_deref().unwrap_or(&s.path))),
    );
    out
}

fn flow_json(p: &Proposal) -> String {
    let mut flow = p.flow.clone();
    flow.name = String::new(); // the file name is the flow name
    let v = serde_json::to_value(&flow).unwrap_or_default();
    // The header first, so the file says what it is at a glance.
    let mut out = serde_json::Map::new();
    out.insert(
        crate::catalog::header::KEY.into(),
        crate::catalog::header::FLOW.into(),
    );
    if let serde_json::Value::Object(map) = v {
        out.extend(
            map.into_iter()
                .filter(|(k, _)| k != "name" && k != crate::catalog::header::KEY),
        );
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(out)).unwrap_or_default() + "\n"
}

fn prompt_md(d: &Doc) -> String {
    format!(
        "---\ndescription: {}\n---\n{}\n",
        crate::export::yaml_value(&d.description),
        d.body.trim()
    )
}

/// Write an approved proposal into `place` (`Place::home` is where auto
/// always saved). Refuses to overwrite anything: names are checked against
/// this home's catalog and the place's files.
pub fn save_to(ws: &Workspace, p: &Proposal, place: &Place) -> Result<Vec<PathBuf>> {
    let issues = problems_at(ws, p, place);
    if !issues.is_empty() {
        bail!("cannot save: {}", issues.join("; "));
    }
    write_all(preview_to(place, p))
}

fn write_all(files: Vec<(PathBuf, String)>) -> Result<Vec<PathBuf>> {
    if let Some((path, _)) = files.iter().find(|(p, _)| p.exists()) {
        bail!("{} already exists", path.display());
    }
    let mut written = Vec::new();
    for (path, content) in files {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        fs::write(&path, content).with_context(|| format!("writing {}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}

/// `auto new <name> [--to <dir>]`: a blank flow and prompt to fill in by
/// hand, in `place` (this home unless `--to` names another folder).
pub fn new_template_to(ws: &Workspace, name: &str, place: &Place) -> Result<Vec<PathBuf>> {
    if !valid_name(name) {
        bail!("use only a-z, 0-9, _ or - in flow names");
    }
    if let Some(why) = reserved(name) {
        bail!(why);
    }
    if Catalog::load(ws).flow(name).is_some() {
        bail!("a flow named '{name}' already exists");
    }
    let flow = format!(
        "{{\n  \"auto\": \"flow/1\",\n  \"description\": \"What {name} does, in one line\",\n  \"prompts\": [\"{name}\"],\n  \"skills\": [],\n  \"files\": [],\n  \"tools\": [\"read\", \"edit\"],\n  \"must_edit\": true\n}}\n"
    );
    let prompt = "---\ndescription: What this prompt asks for\n---\nDescribe the task for {{path}} here: what to change, what to keep,\nand how to report back.\n".to_string();
    let mut files = vec![
        (place.flows.join(format!("{name}.json")), flow),
        (place.prompts.join(format!("{name}.md")), prompt),
    ];
    files.extend(place.config_file().map(|f| (f, "{}\n".to_string())));
    write_all(files)
}

/// The skill `auto teach` installs: lets an agent author flows in place.
pub fn teach_skill(ws: &Workspace) -> (String, String) {
    let dirs = |k: DirKind| {
        ws.dirs(k)
            .first()
            .map(|d| d.display().to_string())
            .unwrap_or_default()
    };
    let body = format!(
        "# Authoring and running auto flows\n\n\
         Use this skill when the user asks to create, improve, run, repeat or hand over agent work \
         with auto (auto runs saved agent flows with one short command). `auto guide` prints the \
         full agent guide, with recipes; read it before anything this page doesn't cover.\n\n\
         ## Where flows live\n\n\
         - Flows: `{}`\n- Prompts: `{}`\n- Skills: `{}`\n\n\
         Run `auto list --json` to see what exists and `auto config keys` for all configured folders.\n\n\
         ## Pick the part\n\n\
         | The user wants | Use |\n\
         |---|---|\n\
         | one job done now | `auto <flow> --path <file> --json` (an existing flow, or a new one) |\n\
         | the same job on many files | `--each` (`-j 4` in parallel), or `--batch 10` for small files |\n\
         | a test, lint, schema check or score to decide pass/fail | a `check` on the flow, or `--check CMD` |\n\
         | steps with different models or tools, or a person approving between them | a chain; the gate is a link `check` such as `test -f {{{{out}}}}/APPROVED`, approved with `touch <out>/APPROVED && auto resume <id> --recheck` |\n\
         | the job again later, every N minutes, or once something is ready | a timer (`--every`, `--times`, `--if`, `--until`) |\n\
         | another agent to take over your work | `auto handover new --to <brand>`, fill the brief yourself, `auto handover check` |\n\n\
         Compose before you build around auto: most needs are a chain of small flows plus checks. If \
         something seems missing, look for a recipe in `auto guide` section 3; tell the user before \
         you propose a new auto feature or write a large wrapper script.\n\n\
         {FORMAT}\n\n\
         ## How to work\n\n\
         1. Ask what the flow should do and what it runs on, if unclear.\n\
         2. Reuse existing flows, prompts and skills; write new ones only when needed.\n\
         3. Show the user the files you plan to write and get approval before writing. Never overwrite an \
         existing flow, prompt or skill without it.\n\
         4. Give the flow the least privilege that does the job: the narrowest `tools`, the lowest `autonomy`, \
         narrow `allow_commands`, and read-only `dirs` where the agent only reads.\n\
         5. Validate with `auto show <flow>` (every reference ticked, warnings read) and \
         `auto <flow> --path <file> --dry-run`.\n\
         6. Tell the user the one command that runs it: `auto <flow> --path <file>`.\n\n\
         ## Running it\n\n\
         - A run starts another agent that costs money and may edit files: `--dry-run` first, and get the \
         user's go-ahead before big `--each` runs or `full` autonomy. Cap chains and big runs with `--max-cost`.\n\
         - `--json` prints the report: `ok`, `units[].reason` for each failed unit, and \
         `units[].attempts[-1].steps[-1].output` (what the agent said). Exit status 0 means every unit passed.\n\
         - A failed run: continue it, don't start over. `auto resume <id>` (the report's `run_id`) runs only \
         the failed units again, told why; add `--note \"…\"` to correct them, or `--recheck` after you fixed \
         the files yourself. Don't switch `--brand` or `--model` to a costlier agent without asking.\n\
         - Never run `auto ui`, a plain `auto dashboard`, or `auto timer wait <id>` in the foreground: they wait \
         for a person or for hours (use `--next`, `--timeout SECS`, or a background command).\n\
         - Repeated or waiting work goes on a timer, not in your conversation (no `sleep` loops): show the \
         user the preview (`auto <flow> --every 15m --times 8 --max-cost 2 --dry-run`), start it with `--yes` \
         only after they agree, and follow it with `auto timer status <flow> --json` or `auto timer wait <id>`. \
         At most 5 timers run at once across all the user's projects (they share one run-history folder): \
         check `slots` in `auto timer status --json` first. Stop your own with `auto timer stop <id>`; never \
         flush timers: that is the user's, at their own terminal.\n",
        dirs(DirKind::Flows),
        dirs(DirKind::Prompts),
        dirs(DirKind::Skills),
    );
    (
        "Create, improve and run auto flows (saved agent automations run with one command): checks, chains, approval gates, timers, handovers".into(),
        body,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    /// A private folder per test: tests run in parallel.
    fn ws(name: &str) -> (Workspace, PathBuf) {
        let root = std::env::temp_dir().join(format!("auto-author-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("prompts")).unwrap();
        fs::write(
            root.join("prompts/existing.md"),
            "---\ndescription: e\n---\nx",
        )
        .unwrap();
        (
            Workspace {
                home: root.clone(),
                config: Config::default(),
            },
            root,
        )
    }

    const REPLY: &str = r#"Here you go:
```json
{"flow": {"name": "notes_to_tasks", "description": "Turn notes into tasks", "prompts": ["extract_tasks", "existing"]},
 "prompts": [{"name": "extract_tasks", "description": "Extract tasks", "body": "List tasks in {{path}}."}],
 "skills": [], "notes": "Run auto notes_to_tasks -p notes.md"}
```"#;

    #[test]
    fn parse_check_and_save_a_proposal() {
        let (ws, root) = ws("save");
        let p = parse_proposal(REPLY).unwrap();
        assert_eq!(p.flow.name, "notes_to_tasks");
        assert!(problems(&ws, &p).is_empty(), "{:?}", problems(&ws, &p));
        let written = save_to(&ws, &p, &Place::home(&ws)).unwrap();
        assert_eq!(written.len(), 2);
        let flow = fs::read_to_string(root.join("flows/notes_to_tasks.json")).unwrap();
        assert!(flow.contains("\"extract_tasks\"") && !flow.contains("\"name\""));
        assert!(Catalog::load(&ws).flow("notes_to_tasks").is_some());
        // Saving again is refused: the flow now exists.
        assert!(save_to(&ws, &p, &Place::home(&ws)).is_err());
    }

    #[test]
    fn flags_bad_names_and_dangling_references() {
        let (ws, _) = ws("problems");
        let mut p = parse_proposal(REPLY).unwrap();
        p.flow.name = "Bad Name".into();
        p.flow.skills = vec!["ghost".into()];
        let issues = problems(&ws, &p).join(" | ");
        assert!(
            issues.contains("Bad Name") && issues.contains("ghost"),
            "{issues}"
        );
    }

    #[test]
    fn a_flow_that_would_not_load_is_not_saved() {
        let (ws, _) = ws("badenum");
        let mut p = parse_proposal(REPLY).unwrap();
        p.flow.autonomy = Some("read-only".into());
        let issues = problems(&ws, &p).join(" | ");
        assert!(
            issues.contains("the flow would not load") && issues.contains("read-only"),
            "{issues}"
        );
        assert!(save_to(&ws, &p, &Place::home(&ws)).is_err());
        p.flow.autonomy = Some("plan".into());
        p.flow.mode = Some("parallel".into());
        assert!(problems(&ws, &p).join(" | ").contains("parallel"));
        p.flow.mode = Some("sequential".into());
        assert!(problems(&ws, &p).is_empty(), "{:?}", problems(&ws, &p));
    }

    #[test]
    fn save_to_writes_into_the_chosen_place() {
        let (ws, root) = ws("saveto");
        let p = parse_proposal(REPLY).unwrap();
        let elsewhere = Place::folder(&root.join("elsewhere"));
        let written = save_to(&ws, &p, &elsewhere).unwrap();
        assert_eq!(
            written,
            [
                root.join("elsewhere/flows/notes_to_tasks.json"),
                root.join("elsewhere/prompts/extract_tasks.md")
            ]
        );
        assert!(!root.join("flows/notes_to_tasks.json").exists());
        assert!(!root
            .join("elsewhere")
            .join(crate::config::CONFIG_FILE)
            .exists());
        // The same files again: refused, and named before writing.
        let again = problems_at(&ws, &p, &elsewhere).join(" | ");
        assert!(
            again.contains("notes_to_tasks.json already exists"),
            "{again}"
        );
        assert!(save_to(&ws, &p, &elsewhere).is_err());
        // The flow reuses `existing`, which stays in this home's prompts.
        let reused = reused_elsewhere(&ws, &p, &elsewhere);
        assert_eq!(reused.len(), 1, "{reused:?}");
        assert!(reused[0].starts_with("reuses prompt 'existing' from "));
        assert!(reused_elsewhere(&ws, &p, &Place::home(&ws)).is_empty());
    }

    #[test]
    fn a_project_place_gets_its_config_file() {
        let (ws, root) = ws("project");
        let p = parse_proposal(REPLY).unwrap();
        let proj = root.with_extension("proj"); // next to the home, not inside
        let _ = fs::remove_dir_all(&proj);
        fs::create_dir_all(&proj).unwrap();
        let place = place::places(&ws, &proj)
            .into_iter()
            .find(|pl| pl.marks_home)
            .expect("a project choice outside the home");
        let config = proj.join(crate::config::CONFIG_FILE);
        assert!(preview_to(&place, &p)
            .iter()
            .any(|(f, t)| *f == config && t == "{}\n"));
        save_to(&ws, &p, &place).unwrap();
        assert_eq!(fs::read_to_string(&config).unwrap(), "{}\n");
        assert!(proj.join("flows/notes_to_tasks.json").exists());
        // An existing config is kept, never rewritten.
        assert!(place.config_file().is_none());
        let written = new_template_to(&ws, "by_hand", &place).unwrap();
        assert_eq!(written.len(), 2);
    }

    #[test]
    fn a_proposal_keeps_how_the_run_is_checked() {
        let (ws, root) = ws("checked");
        let reply = r#"{"flow": {"name": "review_to_file", "description": "d", "prompts": ["existing"],
            "tools": ["read", "edit", "shell"], "allow_commands": ["python3 -I *lint.py *"],
            "outputs": ["{{out}}"], "must_edit": false,
            "vars": {"out": {"default": "{{path}}.review.md", "path": true}}},
            "prompts": [], "skills": [], "notes": ""}"#;
        let p = parse_proposal(reply).unwrap();
        assert!(problems(&ws, &p).is_empty(), "{:?}", problems(&ws, &p));
        save_to(&ws, &p, &Place::home(&ws)).unwrap();
        let flow = Catalog::load(&ws).flow("review_to_file").cloned().unwrap();
        assert_eq!(flow.outputs, ["{{out}}"]);
        assert_eq!(flow.allow_commands, ["python3 -I *lint.py *"]);
        assert_eq!(flow.vars.len(), 1);
        assert!(!flow.must_edit);
        let saved = fs::read_to_string(root.join("flows/review_to_file.json")).unwrap();
        assert!(!saved.contains("must_edit"), "{saved}");
        // A var declaration that wouldn't load is named before saving.
        let mut bad = p.clone();
        bad.flow.name = "bad_vars".into();
        bad.flow
            .vars
            .insert("out".into(), serde_json::json!({"required": "yes"}));
        assert!(problems(&ws, &bad)
            .join(" | ")
            .contains("the flow would not load"));
    }

    #[test]
    fn rejects_replies_without_json() {
        assert!(parse_proposal("I could not do that.").is_err());
    }

    #[test]
    fn the_drafting_agent_is_not_offered_a_chain_it_could_not_return() {
        let (ws, _) = ws("nochain");
        let prompt = drafting_prompt(&Catalog::load(&ws), "x", None, None);
        assert!(!prompt.contains("`chain`"), "{prompt}");
        assert!(prompt.contains("`must_edit`") && prompt.contains("## What exists already"));
        // The taught skill keeps it: an agent writing files can make one.
        assert!(FORMAT.contains("- `chain`"));
    }
}
