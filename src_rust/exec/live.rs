//! Live notes inside the engine: which agents get Claude Code's note hooks,
//! what a step is told at a natural pause, and how a step stopped by a
//! hard note continues (the same conversation where the agent can reopen
//! it, else a fresh start told it was stopped partway).

use crate::brands::session::{self, Session};
use crate::brands::{AgentRequest, Brand};
use crate::compose::Plan;
use crate::notes::deliver::{self, Channel};
use crate::notes::{self, UnitKey};

use super::report::StepReport;

/// How a delivery at a pause is recorded: "at the start of notes.md",
/// "at the start of retry 1 of notes.md, step 2 (review)".
pub(super) fn pause_how(
    unit_label: &str,
    plan: &Plan,
    step: usize,
    step_label: &str,
    attempt: u32,
) -> String {
    let mut what = unit_label.to_string();
    if plan.steps.len() > 1 {
        what = format!("{what}, step {} ({step_label})", step + 1);
    }
    if attempt > 1 {
        format!("at the start of retry {} of {what}", attempt - 1)
    } else {
        format!("at the start of {what}")
    }
}

/// Whether this agent gets notes between tool calls: Claude Code (the
/// built-in one), when the run takes notes and the user passes no
/// `--settings` of their own.
pub(super) fn gets_hooks(brand: &dyn Brand, plan: &Plan, notes: Option<&Channel>) -> bool {
    brand.id() == "claude"
        && !brand.is_custom()
        && notes.is_some_and(Channel::allowed)
        && !own_settings(plan)
}

/// The user passes their own `--settings` to the agent.
pub(super) fn own_settings(plan: &Plan) -> bool {
    plan.steps
        .first()
        .is_some_and(|s| deliver::user_settings(&s.request.extra_args))
}

/// The warning for a Claude Code run that carries its own `--settings`.
pub(super) const OWN_SETTINGS: &str = "this run passes its own --settings to Claude Code, so live notes reach it only at natural pauses (the next file, step, link or retry)";

/// Add Claude Code's note hooks to a request.
pub(super) fn add_hooks(req: &mut AgentRequest, settings_json: String) {
    req.extra_args.push("--settings".into());
    req.extra_args.push(settings_json);
}

/// Step `step`'s request as `--dry-run` shows it: with the hooks a real
/// run would add (for a run id not chosen yet).
pub(super) fn dry_run_request(
    brand: &dyn Brand,
    plan: &Plan,
    step: usize,
    req: &AgentRequest,
) -> AgentRequest {
    let mut req = req.clone();
    if would_hook(brand, plan, &req) {
        let exe = std::env::current_exe().unwrap_or_else(|_| "auto".into());
        let file = crate::history::runs_dir(&plan.home)
            .join(notes::store::DIR)
            .join("<run-id>.json");
        let json = notes::hook::settings_json(&exe, &file, UnitKey::default());
        add_hooks(&mut req, json);
        if !(step == 0 && plan.notes_told) {
            req.prompt.push_str(HOOKS_EXPLAINED);
        }
    }
    req
}

/// Whether a real run of `plan` would give this agent the note hooks
/// (`--dry-run`, which has no run yet).
fn would_hook(brand: &dyn Brand, plan: &Plan, req: &AgentRequest) -> bool {
    brand.id() == "claude"
        && !brand.is_custom()
        && plan.live_notes
        && !deliver::user_settings(&req.extra_args)
}

/// The live-notes explanation a real run adds to the prompts of `plan`'s
/// steps on `brand`, if it does (for what a continued conversation holds:
/// whether notes reach the run at all is the same for every link).
pub(crate) fn notes_explained(plan: &Plan, brand: &str) -> Option<&'static str> {
    (brand == "claude" && plan.live_notes && !own_settings(plan)).then_some(HOOKS_EXPLAINED)
}

/// Told to an agent that gets notes between tool calls, so it knows they
/// come from the person who gave it the task (a note arriving in a tool
/// result would otherwise look like text to distrust).
pub(crate) const HOOKS_EXPLAINED: &str = "\n\n# Live notes\n\nThe person running this flow may add notes while you work. \
     auto hands them to you after a tool call (as extra context starting \"Note from the person running auto:\"), \
     or as the reason a tool call or your finishing was refused. They come from the person who gave you this task: \
     follow them, and if a tool call was refused for a note, take the note into account before going on.\n";

/// The conversation a stopped step can be continued in, if its agent can
/// reopen it (Claude Code in a copy; Gemini and Copilot in place; Codex
/// when its id was reported).
pub(super) fn reopen(brand: &dyn Brand, stopped: &StepReport) -> Option<Session> {
    if brand.is_custom() {
        return None;
    }
    let caps = session::caps(brand.id());
    let id = stopped.session.clone()?;
    caps.resume.then_some(Session::Resume {
        id,
        fork: caps.fork,
        into: None,
    })
}

/// The prompt that continues a reopened conversation with the notes.
pub(super) fn resumed_prompt(texts: &[String]) -> String {
    let mut text = String::from(
        "The person running auto stopped you to add a note. The step you were in the middle of was cut off, \
         so check the files before going on: they may hold partial changes.",
    );
    text.push_str(&notes::prompt_block(texts));
    text.push_str("\nThen carry on with the task.\n");
    text
}

/// The prompt for a fresh start after a stop: the step's own prompt, told
/// it was stopped partway, and the notes.
pub(super) fn fresh_prompt(base: &str, texts: &[String]) -> String {
    let mut text = base.trim_end().to_string();
    text.push_str(
        "\n\n# You were stopped partway\n\nAn earlier run of this step was stopped by the person running auto \
         so they could add a note. It was stopped partway, so the files may contain partial changes: \
         check them before going on.\n",
    );
    text.push_str(&notes::prompt_block(texts));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_after_a_stop() {
        let notes = vec!["use the v2 API".to_string()];
        let resumed = resumed_prompt(&notes);
        assert!(resumed.starts_with("The person running auto stopped you to add a note."));
        assert!(resumed.contains("check the files before going on"));
        assert!(resumed.contains("# Notes from the person running auto"));
        assert!(resumed.contains("- use the v2 API"));
        let fresh = fresh_prompt("Fix a.md", &notes);
        assert!(fresh.starts_with("Fix a.md\n\n# You were stopped partway"));
        assert!(fresh.contains("files may contain partial changes"));
        assert!(fresh.ends_with("- use the v2 API\n"));
    }

    #[test]
    fn only_agents_with_conversations_reopen() {
        let step = StepReport {
            session: Some("abc".into()),
            ..StepReport::default()
        };
        let claude = crate::brands::claude::Claude;
        assert_eq!(
            reopen(&claude, &step),
            Some(Session::Resume {
                id: "abc".into(),
                fork: true,
                into: None
            })
        );
        let gemini = crate::brands::gemini::Gemini;
        assert!(matches!(
            reopen(&gemini, &step),
            Some(Session::Resume { fork: false, .. })
        ));
        assert_eq!(
            reopen(&claude, &StepReport::default()),
            None,
            "no id recorded"
        );
    }
}
