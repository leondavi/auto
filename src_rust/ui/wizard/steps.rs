//! What each step of the Run wizard shows, what it is missing, and how a
//! setting changes. Plain data and words: drawing is `dialogs/wizard.rs`.

use std::path::{Path, PathBuf};

use super::{Button, Ctx, Field, Row, Step, Target};
use crate::catalog::LinkRef;
use crate::cli::FlowArgs;
use crate::config::Autonomy;
use crate::ui::app::RunChoices;
use crate::ui::browser::{pretty_path, FileBrowser};
use crate::ui::preflight::{CHAIN_EACH, NEEDS_TARGET};

/// Parallel runs offered (one run per file only).
pub const JOB_STEPS: [usize; 4] = [1, 2, 4, 8];
/// Files per agent offered when files are batched (`--batch`).
pub const BATCH_STEPS: [u32; 5] = [2, 3, 5, 10, 20];
/// Files per agent when batching is first chosen.
const DEFAULT_BATCH: u32 = 5;
/// Retries offered (`None`: the flow's own).
const RETRY_STEPS: [u32; 4] = [1, 2, 3, 0];

/// How a value reads on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Chosen in the wizard.
    Set,
    /// The flow's or auto's default.
    Default,
    /// Needed and not given yet.
    Missing,
    /// Nothing, and that's fine.
    Unset,
    /// Worth a second look (full autonomy).
    Warn,
}

// ----- rows -------------------------------------------------------------------

/// What the run works on when nothing was chosen for this flow before.
pub fn default_target(ctx: &Ctx) -> Target {
    if !ctx.own_files.is_empty() {
        Target::FlowFiles
    } else if !ctx.needs_target {
        Target::NoFiles
    } else {
        Target::Unset
    }
}

/// The choices step 1 offers this flow.
pub fn offered(ctx: &Ctx) -> Vec<Target> {
    let mut out = vec![Target::Here, Target::Files];
    if !ctx.needs_target && ctx.own_files.is_empty() {
        out.push(Target::NoFiles);
    }
    if !ctx.own_files.is_empty() {
        out.push(Target::FlowFiles);
    }
    out
}

/// The settings of step 2, in order.
pub fn fields(ctx: &Ctx, choices: &RunChoices) -> Vec<Field> {
    let mut out: Vec<Field> = ctx
        .vars
        .iter()
        .map(|(v, _)| Field::Var(v.name.clone()))
        .collect();
    out.extend([Field::Note, Field::Agent, Field::Model, Field::Autonomy]);
    if choices.each {
        out.push(Field::Jobs);
    }
    if choices.each && choices.batch.is_some() {
        out.push(Field::Batch);
    }
    out.extend([Field::MaxCost, Field::Tags]);
    if choices.more {
        out.extend(MORE);
    }
    out
}

/// The settings "More options" shows.
pub const MORE: [Field; 6] = [
    Field::Retries,
    Field::Fallback,
    Field::Timeout,
    Field::Check,
    Field::Dirs,
    Field::ReadDirs,
];

/// The rows of `step` that take the keyboard, buttons last.
pub fn rows(step: Step, browsing: bool, ctx: &Ctx, choices: &RunChoices) -> Vec<Row> {
    let mut rows: Vec<Row> = match step {
        Step::What if browsing => Vec::new(),
        Step::What => {
            let mut rows: Vec<Row> = offered(ctx).into_iter().map(Row::Choice).collect();
            if shows_each(choices) {
                rows.push(Row::Each);
            }
            rows
        }
        Step::Settings => {
            let mut rows: Vec<Row> = fields(ctx, choices).into_iter().map(Row::Field).collect();
            rows.push(Row::More);
            rows
        }
        Step::Review => Vec::new(),
    };
    rows.extend(buttons(step, browsing).iter().map(|b| Row::Button(*b)));
    rows
}

/// "One run per file" matters with several files (and is shown while on,
/// so it can be turned off).
fn shows_each(choices: &RunChoices) -> bool {
    choices.each || matches!(choices.target, Target::Files | Target::FlowFiles)
}

/// The buttons of a step, left to right.
pub fn buttons(step: Step, browsing: bool) -> &'static [Button] {
    match step {
        Step::What if browsing => &[Button::Done],
        Step::What => &[Button::Cancel, Button::Next],
        Step::Settings => &[Button::Back, Button::Next],
        Step::Review => &[Button::Back, Button::DryRun, Button::Run],
    }
}

/// The row a step opens on the first time: the choice made, or the first
/// variable that still needs a value.
pub fn entry_row(step: Step, ctx: &Ctx, choices: &RunChoices) -> usize {
    match step {
        Step::What => offered(ctx)
            .iter()
            .position(|t| *t == choices.target)
            .unwrap_or(0),
        Step::Settings => ctx
            .vars
            .iter()
            .position(|(v, required)| *required && value(choices, &v.name).is_none())
            .unwrap_or(0),
        Step::Review => 0,
    }
}

// ----- what a step is missing ------------------------------------------------------

/// Why `step` can't be left forward yet, with the fix; `None` when it can.
pub fn missing(step: Step, ctx: &Ctx, choices: &RunChoices, marked: &[PathBuf]) -> Option<String> {
    match step {
        Step::What => missing_target(ctx, choices, marked),
        Step::Settings => missing_values(ctx, choices),
        Step::Review => None,
    }
}

fn missing_target(ctx: &Ctx, choices: &RunChoices, marked: &[PathBuf]) -> Option<String> {
    let reason = match choices.target {
        Target::Unset if ctx.needs_target => NEEDS_TARGET,
        Target::Unset => "pick what to work on: This folder, files, or No files",
        Target::Files if marked.is_empty() => {
            "no files marked yet: choose files and mark them with space, or pick This folder"
        }
        Target::NoFiles if ctx.needs_target => NEEDS_TARGET,
        _ if choices.each && ctx.is_chain() => CHAIN_EACH,
        _ => return None,
    };
    Some(reason.to_string())
}

fn missing_values(ctx: &Ctx, choices: &RunChoices) -> Option<String> {
    let names: Vec<&str> = ctx
        .vars
        .iter()
        .filter(|(v, required)| *required && value(choices, &v.name).is_none())
        .map(|(v, _)| v.name.as_str())
        .collect();
    let (list, verb) = match names.as_slice() {
        [] => return None,
        [one] => (one.to_string(), "is"),
        [rest @ .., last] => (format!("{} and {last}", rest.join(", ")), "are"),
    };
    Some(format!(
        "{list} {verb} required: press enter on it and type a value"
    ))
}

/// The value given to variable `name`, if any.
fn value<'a>(choices: &'a RunChoices, name: &str) -> Option<&'a str> {
    choices
        .vars
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

// ----- changing a setting -------------------------------------------------------------

/// The text a setting is edited from.
pub fn text_of(field: &Field, choices: &RunChoices) -> String {
    match field {
        Field::Var(name) => value(choices, name).unwrap_or_default().to_string(),
        Field::MaxCost => choices
            .max_cost
            .map(|v| format!("{v:.2}"))
            .unwrap_or_default(),
        Field::Tags => choices.tags.join(", "),
        Field::Model => choices.model.clone().unwrap_or_default(),
        Field::Fallback => choices.fallback.join(", "),
        Field::Timeout => choices.timeout.map(|t| t.to_string()).unwrap_or_default(),
        Field::Check => choices.check.clone().unwrap_or_default(),
        Field::Dirs => choices.dirs.join(", "),
        Field::ReadDirs => choices.read_dirs.join(", "),
        _ => String::new(),
    }
}

/// Keep the text typed into a setting, or say why it can't be used.
pub fn apply_text(field: &Field, text: &str, choices: &mut RunChoices) -> Result<(), String> {
    let text = text.trim();
    match field {
        Field::Var(name) => set_var(choices, name, text),
        Field::MaxCost => choices.max_cost = parse_cost(text)?,
        Field::Tags => choices.tags = parse_tags(text)?,
        Field::Model => choices.model = some_text(text),
        Field::Fallback => choices.fallback = parse_list(text),
        Field::Timeout => choices.timeout = parse_timeout(text)?,
        Field::Check => choices.check = some_text(text),
        Field::Dirs => choices.dirs = parse_list(text),
        Field::ReadDirs => choices.read_dirs = parse_list(text),
        _ => {}
    }
    Ok(())
}

/// The text, or `None` when it is empty.
fn some_text(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_string())
}

/// "codex, gemini" or "codex gemini" -> each word.
fn parse_list(text: &str) -> Vec<String> {
    text.split([',', ' '])
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// "90", "90s", "10m" or "1h" -> seconds; empty -> no timeout.
fn parse_timeout(text: &str) -> Result<Option<u64>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    let lower = text.to_lowercase();
    let (digits, unit) = match lower.strip_suffix(['s', 'm', 'h']) {
        Some(d) if lower.ends_with('m') => (d, 60),
        Some(d) if lower.ends_with('h') => (d, 3600),
        Some(d) => (d, 1),
        None => (lower.as_str(), 1),
    };
    digits
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0)
        .map(|n| Some(n * unit))
        .ok_or_else(|| "expected seconds, e.g. 600, or 10m or 1h (empty: no timeout)".to_string())
}

/// Set a variable; empty text removes it (its default applies again).
fn set_var(choices: &mut RunChoices, name: &str, text: &str) {
    choices.vars.retain(|(k, _)| k != name);
    if !text.is_empty() {
        choices.vars.push((name.to_string(), text.to_string()));
    }
}

/// "2.50" or "$2.50" → a cap; empty → no cap of the user's own.
fn parse_cost(text: &str) -> Result<Option<f64>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    text.trim_start_matches('$')
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| *v > 0.0 && v.is_finite())
        .map(Some)
        .ok_or_else(|| {
            "expected an amount in US dollars, e.g. 2.50 (empty: no cap of your own)".to_string()
        })
}

/// "weekly, ci" → tags, each checked.
fn parse_tags(text: &str) -> Result<Vec<String>, String> {
    let tags: Vec<String> = text
        .split([',', ' '])
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    match tags.iter().find(|t| !crate::history::valid_tag(t)) {
        Some(bad) => Err(format!(
            "'{bad}' can't be a tag: 1–40 letters, digits or - _ . / : @ +"
        )),
        None => Ok(tags),
    }
}

/// The flow's (or default) agent, then each installed agent in turn.
pub fn cycle_agent(ctx: &Ctx, choices: &mut RunChoices) {
    choices.brand = match &choices.brand {
        None => ctx.agents.first().cloned(),
        Some(cur) => ctx
            .agents
            .iter()
            .position(|b| b == cur)
            .and_then(|i| ctx.agents.get(i + 1))
            .cloned(),
    };
}

/// The flow's (or default) autonomy → plan → edits → full → back.
pub fn cycle_autonomy(choices: &mut RunChoices) {
    choices.autonomy = match choices.autonomy {
        None => Some(Autonomy::Plan),
        Some(Autonomy::Plan) => Some(Autonomy::Edits),
        Some(Autonomy::Edits) => Some(Autonomy::Full),
        Some(Autonomy::Full) => None,
    };
}

/// One run for all the files → one per file → a few files per agent (when
/// the flow can take them) → back.
pub fn cycle_split(ctx: &Ctx, choices: &mut RunChoices) {
    let batches = ctx.can_batch && !ctx.is_chain();
    match (choices.each, choices.batch) {
        (false, _) => {
            choices.each = true;
            choices.batch = None;
        }
        (true, None) if batches => choices.batch = Some(DEFAULT_BATCH),
        _ => {
            choices.each = false;
            choices.batch = None;
        }
    }
}

/// 2 → 3 → 5 → 10 → 20 → 2 files per agent.
pub fn cycle_batch(choices: &mut RunChoices) {
    let i = BATCH_STEPS
        .iter()
        .position(|b| Some(*b) == choices.batch)
        .map_or(0, |i| i + 1);
    choices.batch = Some(BATCH_STEPS[i % BATCH_STEPS.len()]);
}

/// The flow's retries → 1 → 2 → 3 → none → back.
pub fn cycle_retries(choices: &mut RunChoices) {
    choices.retries = match choices.retries {
        None => Some(RETRY_STEPS[0]),
        Some(r) => RETRY_STEPS
            .iter()
            .position(|s| *s == r)
            .and_then(|i| RETRY_STEPS.get(i + 1))
            .copied(),
    };
}

/// 1 → 2 → 4 → 8 → 1 runs at a time.
pub fn cycle_jobs(choices: &mut RunChoices) {
    let i = JOB_STEPS
        .iter()
        .position(|j| *j == choices.jobs)
        .unwrap_or(0);
    choices.jobs = JOB_STEPS[(i + 1) % JOB_STEPS.len()];
}

// ----- words ----------------------------------------------------------------------------

/// A choice's name and what it means.
pub fn choice_text(target: Target, ctx: &Ctx, marked: usize) -> (String, String) {
    let folder = ctx
        .start_dir
        .file_name()
        .map(|n| format!("{}/", n.to_string_lossy()))
        .unwrap_or_else(|| pretty_path(&ctx.start_dir));
    match target {
        Target::Here => (
            format!("This folder  ({folder})"),
            "the agent works on everything in the folder auto ui was opened in".into(),
        ),
        Target::Files => {
            let about = match marked {
                0 => "opens a file browser: mark files or folders with space".to_string(),
                n => format!("{n} marked · enter to change them"),
            };
            ("Choose files or folders…".into(), about)
        }
        Target::NoFiles => (
            "No files".into(),
            "this flow works without any: it just runs its prompts".into(),
        ),
        Target::FlowFiles => ("The flow's own files".into(), ctx.own_files.join(", ")),
        Target::Unset => (String::new(), String::new()),
    }
}

/// "Working on: this folder (proj/)" — what the run works on, in a line.
pub fn summary(ctx: &Ctx, choices: &RunChoices, browser: &FileBrowser) -> String {
    let on = match choices.target {
        Target::Unset => "nothing yet".to_string(),
        Target::Here => browser.display(&ctx.start_dir),
        Target::Files => files_text(browser),
        Target::NoFiles => "no files (this flow doesn't need any)".to_string(),
        Target::FlowFiles => format!("the flow's own files: {}", ctx.own_files.join(", ")),
    };
    let each = match split_text(choices) {
        Some(how) if shows_each(choices) => format!(" · {how}"),
        _ => String::new(),
    };
    format!("Working on: {on}{each}")
}

/// "one run per file" or "up to 5 files per agent"; `None` for one run
/// for all the files.
pub fn split_text(choices: &RunChoices) -> Option<String> {
    match (choices.each, choices.batch) {
        (false, _) => None,
        (true, None) => Some("one run per file".into()),
        (true, Some(n)) => Some(format!("up to {n} files per agent")),
    }
}

/// "a.md", or "3 files: a.md, b.md, c.md".
fn files_text(browser: &FileBrowser) -> String {
    let names: Vec<String> = browser.marked.iter().map(|p| browser.display(p)).collect();
    match names.len() {
        0 => "no files marked yet".to_string(),
        1 => names[0].clone(),
        n => format!("{n} files: {}", names.join(", ")),
    }
}

/// A setting's name on the form (a required variable is marked `*`).
pub fn label_of(field: &Field, ctx: &Ctx) -> String {
    match field {
        Field::Var(name) => {
            let required = ctx.vars.iter().any(|(v, r)| v.name == *name && *r);
            if required {
                format!("{name} *")
            } else {
                name.clone()
            }
        }
        Field::Note => "Note".into(),
        Field::Agent => "Agent".into(),
        Field::Model => "Model".into(),
        Field::Autonomy => "Autonomy".into(),
        Field::Jobs => "Parallel runs".into(),
        Field::Batch => "Files per agent".into(),
        Field::MaxCost => "Max cost".into(),
        Field::Tags => "Tags".into(),
        Field::Retries => "Retries".into(),
        Field::Fallback => "Fallback".into(),
        Field::Timeout => "Timeout".into(),
        Field::Check => "Check".into(),
        Field::Dirs => "Folders".into(),
        Field::ReadDirs => "Read-only".into(),
    }
}

/// What a setting is for (a variable: its description).
pub fn about_of(field: &Field, ctx: &Ctx) -> String {
    let text = match field {
        Field::Var(name) => {
            return ctx
                .vars
                .iter()
                .find(|(v, _)| v.name == *name)
                .map(|(v, _)| v.description.clone())
                .unwrap_or_default()
        }
        Field::Note => "added to every prompt",
        Field::Agent => "enter: the next installed one",
        Field::Model => "empty: the agent's default",
        Field::Autonomy => "what the agent may do unasked",
        Field::Jobs => "files worked on at once",
        Field::Batch => "fewer agents, each started once",
        Field::MaxCost => "a spending cap, in US dollars",
        Field::Tags => "labels for the dashboard",
        Field::Retries => "extra tries when it fails",
        Field::Fallback => "agents to try next, e.g. codex",
        Field::Timeout => "per agent step, e.g. 10m",
        Field::Check => "must pass afterwards, e.g. npm test",
        Field::Dirs => "extra folders it may use",
        Field::ReadDirs => "folders it may only read",
    };
    text.to_string()
}

/// A setting's value as shown, and how it reads.
pub fn value_of(field: &Field, ctx: &Ctx, choices: &RunChoices) -> (String, Tone) {
    match field {
        Field::Var(name) => var_value(name, ctx, choices),
        Field::Note => match &choices.note {
            Some(n) => (one_line(n), Tone::Set),
            None => ("none".into(), Tone::Unset),
        },
        Field::Agent => agent_value(ctx, choices),
        Field::Autonomy => autonomy_value(ctx, choices),
        Field::Jobs => match choices.jobs {
            1 => ("1 at a time (default)".into(), Tone::Default),
            n => (format!("{n} at a time"), Tone::Set),
        },
        Field::MaxCost => match (choices.max_cost, ctx.flow.max_cost) {
            (Some(c), _) => (format!("${c:.2}"), Tone::Set),
            (None, Some(c)) => (format!("${c:.2} (flow)"), Tone::Default),
            (None, None) => ("no cap".into(), Tone::Unset),
        },
        Field::Tags => match choices.tags.as_slice() {
            [] => ("none".into(), Tone::Unset),
            tags => (tags.join(", "), Tone::Set),
        },
        Field::Model => model_value(ctx, choices),
        Field::Batch => match choices.batch {
            Some(n) => (format!("up to {n}"), Tone::Set),
            None => ("-".into(), Tone::Unset),
        },
        Field::Retries => match (choices.retries, ctx.flow.retries) {
            (Some(0), _) => ("none".into(), Tone::Set),
            (Some(r), _) => (format!("{r}"), Tone::Set),
            (None, Some(r)) => (format!("{r} (flow)"), Tone::Default),
            (None, None) => ("none".into(), Tone::Unset),
        },
        Field::Fallback => list_value(&choices.fallback, &ctx.flow.fallback),
        Field::Timeout => match (choices.timeout, ctx.flow.timeout) {
            (Some(t), _) => (duration(t), Tone::Set),
            (None, Some(t)) => (format!("{} (flow)", duration(t)), Tone::Default),
            (None, None) => ("none".into(), Tone::Unset),
        },
        Field::Check => match (&choices.check, &ctx.flow.check) {
            (Some(c), _) => (c.clone(), Tone::Set),
            (None, Some(c)) => (format!("the flow's: {c}"), Tone::Default),
            (None, None) => ("none".into(), Tone::Unset),
        },
        Field::Dirs => list_value(&choices.dirs, &[]),
        Field::ReadDirs => list_value(&choices.read_dirs, &[]),
    }
}

/// A list chosen here, else the flow's own (`flow`), else none.
fn list_value(chosen: &[String], flow: &[String]) -> (String, Tone) {
    match (chosen, flow) {
        ([], []) => ("none".into(), Tone::Unset),
        ([], own) => (format!("{} (flow)", own.join(", ")), Tone::Default),
        (list, _) => (list.join(", "), Tone::Set),
    }
}

/// "45s", "10 min", "2 h", "1 h 30 min".
pub fn duration(secs: u64) -> String {
    match (secs / 3600, secs % 3600 / 60, secs % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, 0) => format!("{m} min"),
        (h, 0, 0) => format!("{h} h"),
        (0, m, s) => format!("{m} min {s}s"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

/// The model a run asks for: chosen here, else the flow's, else the one
/// configured for the agent (`brands.<id>.model`), else the agent's own.
fn model_value(ctx: &Ctx, choices: &RunChoices) -> (String, Tone) {
    if let Some(m) = &choices.model {
        return (m.clone(), Tone::Set);
    }
    if let Some(m) = &ctx.flow.model {
        return (format!("{m} (flow)"), Tone::Default);
    }
    let brand = choices
        .brand
        .as_deref()
        .or(ctx.flow.brand.as_deref())
        .unwrap_or(&ctx.default_brand);
    match ctx
        .models
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(brand))
    {
        Some((_, m)) => (format!("{m} (settings)"), Tone::Default),
        None => ("the agent's default".into(), Tone::Default),
    }
}

fn var_value(name: &str, ctx: &Ctx, choices: &RunChoices) -> (String, Tone) {
    if let Some(v) = value(choices, name) {
        return (v.to_string(), Tone::Set);
    }
    let decl = ctx.vars.iter().find(|(v, _)| v.name == name);
    match decl {
        Some((_, true)) => ("not set yet".into(), Tone::Missing),
        Some((v, false)) => match &v.default {
            Some(d) => (format!("{d} (default)"), Tone::Default),
            None => ("not set".into(), Tone::Unset),
        },
        None => ("not set".into(), Tone::Unset),
    }
}

fn agent_value(ctx: &Ctx, choices: &RunChoices) -> (String, Tone) {
    match (&choices.brand, &ctx.flow.brand) {
        (Some(b), _) => (b.clone(), Tone::Set),
        (None, Some(b)) => (format!("{b} (flow)"), Tone::Default),
        (None, None) => (format!("{} (default)", ctx.default_brand), Tone::Default),
    }
}

fn autonomy_value(ctx: &Ctx, choices: &RunChoices) -> (String, Tone) {
    let (text, tone) = match (choices.autonomy, ctx.flow.autonomy) {
        (Some(a), _) => (a.label().to_string(), Tone::Set),
        (None, Some(a)) => (format!("{} (flow)", a.label()), Tone::Default),
        (None, None) => (
            format!("{} (default)", ctx.default_autonomy.label()),
            Tone::Default,
        ),
    };
    let level = choices
        .autonomy
        .or(ctx.flow.autonomy)
        .unwrap_or(ctx.default_autonomy);
    match level {
        Autonomy::Full => (text, Tone::Warn),
        _ => (text, tone),
    }
}

/// A note on one line: its lines joined, shortened.
fn one_line(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    shorten(&joined, 60)
}

/// Keep the head of a long string, ending with an ellipsis.
fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{head}…")
}

// ----- review ------------------------------------------------------------------------------

/// What the run will do, as (label, value, tone) lines for the Review step.
pub fn review_facts(
    ctx: &Ctx,
    choices: &RunChoices,
    browser: &FileBrowser,
) -> Vec<(&'static str, String, Tone)> {
    let mut out = vec![runs_fact(ctx)];
    let on = summary(ctx, choices, browser);
    let on = on.strip_prefix("Working on: ").unwrap_or(&on).to_string();
    out.push(("On", on, Tone::Set));
    if let Some(how) = split_text(choices).filter(|_| shows_each(choices)) {
        out.push((
            "How",
            format!("{how}, {} at a time", choices.jobs),
            Tone::Set,
        ));
    }
    let (agent, tone) = agent_value(ctx, choices);
    let (model, _) = model_value(ctx, choices);
    out.push(("Agent", format!("{agent} · model: {model}"), tone));
    let (autonomy, tone) = autonomy_value(ctx, choices);
    let autonomy = match tone {
        Tone::Warn => format!("{autonomy} · edits and runs commands without asking"),
        _ => autonomy,
    };
    out.push(("Autonomy", autonomy, tone));
    if !ctx.vars.is_empty() {
        out.push(("Variables", vars_text(ctx, choices), Tone::Set));
    }
    let (note, tone) = value_of(&Field::Note, ctx, choices);
    out.push(("Note", note, tone));
    out.extend(limits(ctx, choices));
    out.extend(access(ctx, choices));
    out
}

/// "Runs  erlang_wx_game", or the chain with its links.
fn runs_fact(ctx: &Ctx) -> (&'static str, String, Tone) {
    if ctx.is_chain() {
        let links = crate::chain::arrow(ctx.links.iter().map(String::as_str));
        return ("Chain", links, Tone::Set);
    }
    ("Runs", ctx.flow.name.clone(), Tone::Set)
}

/// "out=report.md, theme=dark (default)".
fn vars_text(ctx: &Ctx, choices: &RunChoices) -> String {
    ctx.vars
        .iter()
        .map(|(v, _)| {
            let (text, tone) = var_value(&v.name, ctx, choices);
            match tone {
                Tone::Set => format!("{}={text}", v.name),
                _ => format!("{}: {text}", v.name),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The cost cap, retries, fallbacks, timeout and tags, when there are any.
fn limits(ctx: &Ctx, choices: &RunChoices) -> Vec<(&'static str, String, Tone)> {
    let mut out = Vec::new();
    for (label, field) in [
        ("Max cost", Field::MaxCost),
        ("Retries", Field::Retries),
        ("Fallback", Field::Fallback),
        ("Timeout", Field::Timeout),
    ] {
        let (text, tone) = value_of(&field, ctx, choices);
        if tone != Tone::Unset {
            out.push((label, text, tone));
        }
    }
    if !choices.tags.is_empty() {
        out.push(("Tags", choices.tags.join(", "), Tone::Set));
    }
    out
}

/// Folders (read-only marked), outputs and checks the flow and the
/// wizard set.
fn access(ctx: &Ctx, choices: &RunChoices) -> Vec<(&'static str, String, Tone)> {
    let flow = &ctx.flow;
    let mut out = Vec::new();
    let given = crate::dirspec::from_flags(&choices.dirs, &choices.read_dirs);
    if !flow.dirs.is_empty() || !given.is_empty() {
        let dirs: Vec<String> = flow
            .dirs
            .iter()
            .chain(&given)
            .map(ToString::to_string)
            .collect();
        let tone = if given.is_empty() {
            Tone::Default
        } else {
            Tone::Set
        };
        out.push(("Folders", dirs.join(", "), tone));
    }
    if !flow.outputs.is_empty() {
        out.push(("Outputs", flow.outputs.join(", "), Tone::Default));
    }
    let mut checks = Vec::new();
    if flow.must_edit {
        checks.push("must change a file".to_string());
    }
    if let Some(c) = &flow.check {
        checks.push(c.clone());
    }
    if let Some(c) = &choices.check {
        checks.push(c.clone());
    }
    for (i, link) in flow.chain.iter().map(LinkRef::spec).enumerate() {
        if let Some(c) = &link.check {
            checks.push(format!("link {}: {c}", i + 1));
        }
    }
    if !checks.is_empty() {
        out.push(("Checks", checks.join(" · "), Tone::Default));
    }
    out
}

/// The same run from a terminal: `auto <flow> --path … --var …`.
pub fn command_line(ctx: &Ctx, args: &FlowArgs) -> String {
    let mut cmd = vec!["auto".to_string(), ctx.flow.name.clone()];
    let mut flag = |name: &str, value: &str| {
        cmd.push(name.to_string());
        cmd.push(quote(value));
    };
    for p in &args.paths {
        flag("--path", &shell_path(Path::new(p), &ctx.start_dir));
    }
    for (k, v) in &args.vars {
        flag("--var", &format!("{k}={v}"));
    }
    for t in &args.then {
        flag("--then", t);
    }
    if let Some(b) = &args.brand {
        flag("--brand", b);
    }
    if let Some(m) = &args.model {
        flag("--model", m);
    }
    if let Some(a) = args.autonomy {
        flag("--autonomy", a.label());
    }
    if let Some(c) = args.max_cost {
        flag("--max-cost", &format!("{c:.2}"));
    }
    for t in &args.tags {
        flag("--tag", t);
    }
    if let Some(n) = &args.note {
        let first = n.lines().next().unwrap_or("");
        let shown = if n.contains('\n') {
            format!("{first}…")
        } else {
            first.to_string()
        };
        flag("--note", &shown);
    }
    if let Some(r) = args.retries {
        flag("--retries", &r.to_string());
    }
    if !args.fallback.is_empty() {
        flag("--fallback", &args.fallback.join(","));
    }
    if let Some(t) = args.timeout {
        flag("--timeout", &t.to_string());
    }
    if let Some(c) = &args.check {
        flag("--check", c);
    }
    for d in &args.dirs {
        flag("--dir", d);
    }
    for d in &args.read_dirs {
        flag("--read-dir", d);
    }
    if let Some(n) = args.batch {
        flag("--batch", &n.to_string());
    }
    if args.each {
        cmd.push("--each".into());
    }
    if args.per_unit() {
        if let Some(j) = args.jobs.filter(|j| *j > 1) {
            cmd.push(format!("-j {j}"));
        }
    }
    cmd.join(" ")
}

/// A target as typed in a terminal opened where auto ui was: `.`, a
/// relative path, or `~/…`.
fn shell_path(path: &Path, base: &Path) -> String {
    if path == base {
        return ".".to_string();
    }
    match path.strip_prefix(base) {
        Ok(rel) => rel.display().to_string(),
        Err(_) => pretty_path(path),
    }
}

/// Quote a word for a POSIX shell when it needs it.
fn quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_alphanumeric() || "-_./=:@+,~".contains(c));
    if plain {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_quoted_only_when_needed() {
        assert_eq!(quote("out=report.md"), "out=report.md");
        assert_eq!(quote("theme=dark blue"), "'theme=dark blue'");
        assert_eq!(quote("it's"), "'it'\\''s'");
        assert_eq!(quote(""), "''");
    }

    #[test]
    fn costs_and_tags_are_checked() {
        assert_eq!(parse_cost("$1.5"), Ok(Some(1.5)));
        assert_eq!(parse_cost(""), Ok(None));
        assert!(parse_cost("lots").unwrap_err().contains("US dollars"));
        assert_eq!(parse_tags("weekly, ci").unwrap(), ["weekly", "ci"]);
        assert!(parse_tags("bad tag!").is_err());
    }

    #[test]
    fn timeouts_take_seconds_minutes_or_hours() {
        assert_eq!(parse_timeout("90"), Ok(Some(90)));
        assert_eq!(parse_timeout("90s"), Ok(Some(90)));
        assert_eq!(parse_timeout("10m"), Ok(Some(600)));
        assert_eq!(parse_timeout("2H"), Ok(Some(7200)));
        assert_eq!(parse_timeout(""), Ok(None));
        assert!(parse_timeout("0").is_err());
        assert!(parse_timeout("soon").is_err());
        assert_eq!(duration(45), "45s");
        assert_eq!(duration(600), "10 min");
        assert_eq!(duration(5400), "1 h 30 min");
        assert_eq!(
            parse_list("codex, gemini copilot"),
            ["codex", "gemini", "copilot"]
        );
    }
}
