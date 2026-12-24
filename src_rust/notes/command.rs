//! `auto note [RUN] "text"` and `auto note --list [RUN]`.
//!
//! Which run: a full id, or a unique start or end of one; without one, the
//! running run started in this folder. A chain's link means its chain:
//! notes on a chain apply to its running and later links.
//!
//! Refused: a run that isn't running (finished, or its process is gone), a
//! flow with `"live_notes": false`, comparisons and agent handovers. An
//! agent (`AUTO_DEPTH > 0`) may add soft and `now` notes, up to
//! [`AGENT_CAP`] per run, but may not stop a run it is itself part of.

use std::path::Path;

use anyhow::{bail, Context, Result};
use serde_json::json;

use super::deliver::RUNS_ENV;
use super::store::Store;
use super::{Level, Note, NotesFile, Status, UnitKey, UnitState, AGENT_CAP, MAX_TEXT};
use crate::config::Workspace;
use crate::history::pick::{self, Here, RunHead};
use crate::history::{self, RunRecord};
use crate::term;
use crate::usage::Usage;

/// What `auto note` was asked to do.
#[derive(Debug, Default)]
pub struct NoteOptions {
    pub run: Option<String>,
    pub text: Option<String>,
    pub level: Level,
    pub file: Option<String>,
    pub yes: bool,
    pub list: bool,
    pub json: bool,
}

pub fn note(ws: &Workspace, o: NoteOptions) -> Result<()> {
    if o.list {
        let runs = pick::heads(&ws.home);
        let record = find(&runs, o.run.as_deref(), true)?;
        let target = full(ws, chain_of(&runs, record))?;
        let store = Store::new(&history::runs_dir(&ws.home), &target.id)
            .context("this run has no valid id")?;
        return list(&target, &store, o.json);
    }
    let added = add(ws, &o, |_, target| confirm_hard(&ws.home, target, o.yes))?;
    if let Some((link, number)) = &added.via_link {
        if !o.json {
            term::dim(&format!(
                "run {link} is link {number} of chain run {}: the note goes to the chain (its running and later links)",
                added.run.id
            ));
        }
    }
    report_added(&added, o.json)
}

/// A note added to a run in progress.
#[derive(Debug, Clone)]
pub struct Added {
    /// The run it went to (a link's chain, when a link was named).
    pub run: RunRecord,
    pub note: Note,
    /// How it reaches each agent, one line per kind of agent.
    pub delivery: Vec<String>,
    /// The chain link that was named (its id and 1-based number), when
    /// the note went to its chain instead.
    pub via_link: Option<(String, usize)>,
}

/// The full record of a run picked from the listing.
fn full(ws: &Workspace, head: &RunHead) -> Result<RunRecord> {
    history::get(&ws.home, &head.id)
        .with_context(|| format!("run {} could not be read from the history", head.id))
}

/// Add the note `o` describes to a run in progress, with every check of
/// `auto note`; the UI's live notes come here too. `confirm_hard` is asked
/// before a hard note stops the agent (with every run, and the run).
pub fn add(
    ws: &Workspace,
    o: &NoteOptions,
    confirm_hard: impl FnOnce(&[RunHead], &RunRecord) -> Result<()>,
) -> Result<Added> {
    let runs = pick::heads(&ws.home);
    let record = find(&runs, o.run.as_deref(), false)?;
    let target = &full(ws, chain_of(&runs, record))?;
    let store =
        Store::new(&history::runs_dir(&ws.home), &target.id).context("this run has no valid id")?;
    let text = o.text.as_deref().map(str::trim).unwrap_or_default();
    check_text(text)?;
    refuse_unless_open(target)?;
    let file = store.read().with_context(|| {
        format!(
            "run {} doesn't take live notes (it was started by an auto without them, or without run history)",
            target.id
        )
    })?;
    if let Some(why) = &file.refused {
        bail!("run {} doesn't take live notes: {why}", target.id);
    }
    let from_agent = crate::exec::depth() > 0;
    if from_agent {
        agent_rules(target, &record.id, &file, o.level)?;
    }
    let path = o
        .file
        .as_deref()
        .map(|f| unit_file(f, target, &file))
        .transpose()?;
    let units = targets(&file, o.level, path.as_deref())?;
    if o.level == Level::Hard {
        confirm_hard(&runs, target)?;
    }
    let mut new = Note {
        level: o.level,
        text: text.to_string(),
        file: path,
        added_at: history::now_ms(),
        units,
        from_agent,
        ..Note::default()
    };
    let file = push(&store, &mut new, &target.id)?;
    let via_link =
        (record.id != target.id).then(|| (record.id.clone(), record.link.map_or(0, |l| l + 1)));
    let later = later_pause(&ws.home, target, &file);
    Ok(Added {
        run: target.clone(),
        delivery: delivery(&new, &file, later),
        note: new,
        via_link,
    })
}

/// Whether the run still has a natural pause ahead where an agent without
/// hooks can get a note: a unit or chain link not started yet. (A later
/// step or retry of a running unit is one too, but can't be told from
/// here.) Unknown counts as yes.
fn later_pause(home: &Path, target: &RunRecord, file: &NotesFile) -> bool {
    let running_link = file
        .units
        .iter()
        .filter(|u| u.running)
        .filter_map(|u| u.link)
        .max();
    let (link, total) = if target.kind == "chain" {
        let Some(link) = running_link else {
            return true; // between links: the next one starts
        };
        if target
            .chain
            .iter()
            .skip(link + 1)
            .any(|l| matches!(l.status.as_str(), "" | "pending"))
        {
            return true;
        }
        let total = target
            .chain
            .get(link)
            .and_then(|l| l.run_id.as_deref())
            .and_then(|id| history::get(home, id))
            .map(|r| r.units_total);
        (Some(link), total)
    } else {
        (None, Some(target.units_total))
    };
    let started = file.units.iter().filter(|u| u.link == link).count();
    match total {
        Some(total) if total > 0 => started < total,
        _ => true,
    }
}

/// What a hard note to run `id` would cost, in words (shown before the
/// person confirms it).
pub fn hard_estimate(ws: &Workspace, id: &str) -> String {
    let last = history::get(&ws.home, id)
        .map(|r| match &r.parent {
            Some(chain) => history::get(&ws.home, chain).unwrap_or(r),
            None => r,
        })
        .and_then(|r| last_step_usage(&ws.home, &r));
    hard_cost(last)
}

/// A note is text only, not empty and at most [`MAX_TEXT`] bytes.
pub fn check_text(text: &str) -> Result<()> {
    if text.is_empty() {
        bail!("say what the note is: auto note [RUN] \"text\"");
    }
    if text.len() > MAX_TEXT {
        bail!(
            "a note is at most {} KB (this one is {} bytes): put the details in a file and point the note at it",
            MAX_TEXT / 1024,
            text.len()
        );
    }
    Ok(())
}

/// The run `query` names (any run, a link too), or the one running in
/// this folder or one inside it (the folder rule `auto resume` uses).
fn find<'r>(runs: &'r [RunHead], query: Option<&str>, any: bool) -> Result<&'r RunHead> {
    let Some(q) = query else {
        let here = Here::current()?;
        let running: Vec<&RunHead> = runs
            .iter()
            .filter(|r| r.parent.is_none() && here.holds(&r.cwd) && is_live(r))
            .filter(|r| r.kind == "flow" || r.kind == "chain")
            // A timer's run is noted by its id (it may start any time).
            .filter(|r| !crate::timer::is_timer_run(&r.tags))
            .collect();
        return match running.as_slice() {
            [one] => Ok(one),
            [] if any => runs
                .iter()
                .find(|r| r.parent.is_none() && here.holds(&r.cwd))
                .context("no run was started in this folder (pass a run id)"),
            [] => {
                let elsewhere: Vec<String> = runs
                    .iter()
                    .filter(|r| r.parent.is_none() && is_live(r))
                    .filter(|r| r.kind == "flow" || r.kind == "chain")
                    .take(3)
                    .map(|r| format!("  auto note {} \"…\"   ({} in {})", r.id, r.flow, r.cwd))
                    .collect();
                if elsewhere.is_empty() {
                    bail!(
                        "no run is running in this folder — pass a run id (`auto runs --status running` lists them); to continue a run that stopped, use `auto resume ID --note \"…\"`"
                    );
                }
                bail!(
                    "no run is running in {} or a folder inside it — runs going elsewhere take notes by their id:\n{}",
                    here.path.display(),
                    elsewhere.join("\n")
                )
            }
            many => bail!(
                "{} runs are running in this folder: {} — pass one's id",
                many.len(),
                many.iter()
                    .map(|r| format!("{} ({})", r.id, r.flow))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
    };
    pick::by_query(runs, q).map_err(|e| match e.downcast::<crate::term::Hinted>() {
        // No run of that id: maybe it is the note's first word.
        Ok(h) => crate::term::hinted(
            &h.message,
            &format!("`auto runs` lists run ids; if '{q}' is the start of your note, quote the note: auto note \"{q} …\""),
        ),
        Err(e) => e,
    })
}

/// Running, and its process still there.
fn is_live(r: &RunHead) -> bool {
    r.status == Some(history::Status::Running) && (r.pid.is_none() || r.process_alive())
}

/// A chain's link stands for its chain (when the chain is in history).
fn chain_of<'r>(runs: &'r [RunHead], r: &'r RunHead) -> &'r RunHead {
    r.parent
        .as_ref()
        .and_then(|p| runs.iter().find(|c| &c.id == p))
        .unwrap_or(r)
}

/// Refuse runs that can't take a note now, saying what to do instead.
pub fn refuse_unless_open(r: &RunRecord) -> Result<()> {
    if r.kind == "compare" {
        bail!("run {} is a comparison: it doesn't take live notes", r.id);
    }
    if r.tags.iter().any(|t| t.starts_with("handover:")) {
        bail!(
            "run {} is part of an agent handover: it doesn't take live notes (use the handover's brief)",
            r.id
        );
    }
    match r.status {
        Some(history::Status::Running) if r.pid.is_some() && !r.process_alive() => bail!(
            "run {}'s process ({}) is gone, so it isn't running any more — continue it with a note: auto resume {} --note \"…\"",
            r.id,
            r.pid.unwrap_or_default(),
            r.id
        ),
        Some(history::Status::Running) => Ok(()),
        Some(history::Status::Done) => bail!(
            "run {} isn't running: it finished. Notes are for runs in progress; run the flow again with --note \"…\"",
            r.id
        ),
        _ => bail!(
            "run {} isn't running — to continue it with a note: auto resume {} --note \"…\"",
            r.id,
            r.id
        ),
    }
}

/// What agents may not do: stop a run they are part of, or add more than
/// [`AGENT_CAP`] notes to one run.
fn agent_rules(target: &RunRecord, named: &str, file: &NotesFile, level: Level) -> Result<()> {
    let inside = std::env::var(RUNS_ENV).unwrap_or_default();
    let mine = inside.split(',').any(|id| id == target.id || id == named);
    if level == Level::Hard && mine {
        bail!(
            "you are an agent inside run {}: --hard would stop the run you are part of. Use a soft note or --now",
            target.id
        );
    }
    agent_cap(file, &target.id)
}

/// Agents have added [`AGENT_CAP`] notes to run `id` already: refused.
fn agent_cap(file: &NotesFile, id: &str) -> Result<()> {
    let added = file.notes.iter().filter(|n| n.from_agent).count();
    if added >= AGENT_CAP {
        bail!(
            "agents have already added {added} notes to run {id} (the most allowed): leave the rest to the person running it"
        );
    }
    Ok(())
}

/// Add `new` to run `id`'s notes, giving it its id; the file as it is
/// then. An agent's note is counted against [`AGENT_CAP`] again under the
/// store's lock, so agents adding notes at the same moment can't go past it.
fn push(store: &Store, new: &mut Note, id: &str) -> Result<NotesFile> {
    store.update(std::time::Duration::from_secs(3), |f| {
        if new.from_agent {
            agent_cap(f, id)?;
        }
        new.id = f.next_id();
        f.notes.push(new.clone());
        Ok(f.clone())
    })?
}

/// `--file`: the absolute path of one unit's target, which must be one of
/// the run's units.
fn unit_file(given: &str, r: &RunRecord, file: &NotesFile) -> Result<String> {
    let here = std::env::current_dir().context("reading current directory")?;
    let path = here.join(crate::config::expand_tilde(given));
    let path = std::fs::canonicalize(&path).unwrap_or(path);
    let shown = path.display().to_string();
    let known = file
        .units
        .iter()
        .flat_map(|u| &u.targets)
        .cloned()
        .chain(
            r.planned
                .iter()
                .flatten()
                .map(|p| Path::new(&r.cwd).join(p).display().to_string()),
        )
        .any(|t| super::same_file(&t, &shown));
    if !known {
        bail!(
            "{given} isn't one of run {}'s files (--file picks one unit of an --each run)",
            r.id
        );
    }
    Ok(shown)
}

/// The units a `now` or `hard` note is for: those running now (on `file`,
/// when given). Soft notes wait for every unit not finished.
fn targets(file: &NotesFile, level: Level, path: Option<&str>) -> Result<Vec<UnitKey>> {
    if level == Level::Soft {
        return Ok(Vec::new());
    }
    let running: Vec<&UnitState> = file
        .units
        .iter()
        .filter(|u| u.running && u.refused.is_none())
        .filter(|u| path.is_none_or(|p| u.targets.iter().any(|t| super::same_file(t, p))))
        .collect();
    if running.is_empty() {
        bail!(
            "no agent is working on {} right now — a soft note (without --{}) reaches the next one",
            path.unwrap_or("this run"),
            level.label()
        );
    }
    if level == Level::Now && !running.iter().any(|u| u.hooks) {
        let brands = brands_of(&running);
        bail!(
            "--now refuses the agent's next tool call, which needs Claude Code's hooks; {brands} gets notes only at natural pauses (the next file, step, link or retry). \
             Add a soft note, or use --hard to stop it now"
        );
    }
    Ok(running.iter().map(|u| u.key()).collect())
}

fn brands_of(units: &[&UnitState]) -> String {
    let mut out: Vec<&str> = units
        .iter()
        .map(|u| u.brand.as_deref().unwrap_or("the agent"))
        .collect();
    out.dedup();
    out.join(", ")
}

/// `--hard` re-sends the conversation: say what that costs and ask.
fn confirm_hard(home: &Path, target: &RunRecord, yes: bool) -> Result<()> {
    eprintln!("{}", term::muted(&hard_cost(last_step_usage(home, target))));
    if yes {
        return Ok(());
    }
    if !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        bail!("--hard stops the agent: pass --yes to confirm without a terminal");
    }
    if !crate::commands::confirm("Stop the agent and continue with this note?")? {
        bail!("nothing was added");
    }
    Ok(())
}

/// What a hard note costs, in words, from the run's last recorded step.
pub fn hard_cost(last: Option<Usage>) -> String {
    let base = "--hard stops the agent and continues its conversation with your note, so the conversation so far is sent again.";
    let cache = "It is cheaper within about 5 minutes of the agent's last activity, thanks to prompt caching.";
    match last {
        Some(u) if u.input_tokens.is_some() || u.cost_usd.is_some() => {
            let tokens = u
                .input_tokens
                .map(|t| format!("{t} input tokens"))
                .unwrap_or_else(|| "its input".into());
            let cost = u
                .cost_usd
                .map(|c| format!(" (${c:.4})"))
                .unwrap_or_default();
            format!("{base} Estimate: about as much as the run's last recorded step, {tokens}{cost}. {cache}")
        }
        _ => format!(
            "{base} No step of this run has finished yet, so there is no estimate: expect about the size of the conversation so far. {cache}"
        ),
    }
}

/// The usage of the last step the run (or its chain's links) recorded.
fn last_step_usage(home: &Path, r: &RunRecord) -> Option<Usage> {
    let links: Vec<RunRecord> = r
        .chain
        .iter()
        .filter_map(|l| l.run_id.as_deref())
        .filter_map(|id| history::get(home, id))
        .collect();
    let mut records: Vec<&RunRecord> = vec![r];
    records.extend(&links);
    records
        .iter()
        .flat_map(|rec| &rec.units)
        .filter_map(|u| serde_json::from_value::<crate::exec::report::UnitReport>(u.clone()).ok())
        .flat_map(|u| u.attempts.into_iter().flat_map(|a| a.steps))
        .filter(|s| !s.usage.is_empty())
        .map(|s| s.usage)
        .next_back()
}

/// Say the note was added, and how it reaches each agent.
fn report_added(added: &Added, json_out: bool) -> Result<()> {
    let (r, note, how) = (&added.run, &added.note, &added.delivery);
    if json_out {
        let v = json!({ "kind": "note", "run": r.id, "note": note, "delivery": how });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    term::success(&format!(
        "note {} added to run {} ({}, {})",
        note.id,
        r.id,
        r.flow,
        note.level.label()
    ));
    for line in how {
        println!("  {}", term::muted(line));
    }
    println!(
        "  {}",
        term::muted(&format!("see where it went: auto note --list {}", r.id))
    );
    Ok(())
}

/// How `note` reaches the agents of the run, one line per kind of agent,
/// saying so when an agent without hooks has no pause left to get it at
/// (`later`: the run still has a unit or link to start).
fn delivery(note: &Note, file: &NotesFile, later: bool) -> Vec<String> {
    let units: Vec<&UnitState> = file
        .units
        .iter()
        .filter(|u| u.running && u.refused.is_none() && note.applies_to(u))
        .collect();
    let mut lines: Vec<String> = Vec::new();
    for u in &units {
        let brand = u.brand.as_deref().unwrap_or("the agent");
        let line = match (note.level, u.hooks) {
            (Level::Soft, true) => format!("{brand}: delivered after its next tool call (or before it finishes)"),
            (Level::Soft | Level::Now, false) if !later => format!(
                "{brand}: gets it only if it starts another step or a retry — no file or link is left to start in this run (--hard delivers it now)"
            ),
            (Level::Soft, false) => format!(
                "{brand}: delivered at the next natural pause (when the next file, step, link or retry starts)"
            ),
            (Level::Now, true) => format!("{brand}: its next tool call is refused, with your note as the reason"),
            (Level::Now, false) => format!("{brand}: delivered at the next natural pause (it can't take notes between tool calls)"),
            (Level::Hard, _) if resumable(brand) => format!(
                "{brand}: auto stops it within about a second and continues the same conversation with your note"
            ),
            (Level::Hard, _) => format!(
                "{brand}: auto stops it and starts the step again with your note (it can't reopen its conversation)"
            ),
        };
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    if file.units.iter().any(|u| u.running && u.refused.is_some()) {
        lines.push("the running link's flow doesn't take live notes: later links get it".into());
    }
    if lines.is_empty() {
        lines.push("delivered when the next agent starts".into());
    }
    lines
}

/// Whether auto can reopen `brand`'s conversation after stopping it.
fn resumable(brand: &str) -> bool {
    crate::brands::session::caps(brand).resume
}

/// `auto note --list`: the run's notes, their status, and where and how
/// each was delivered.
fn list(r: &RunRecord, store: &Store, json_out: bool) -> Result<()> {
    let (notes, units) = match store.read() {
        Some(f) => (f.notes, f.units),
        None => (r.live_notes.clone(), Vec::new()),
    };
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "kind": "notes", "run": r.id, "notes": notes }))?
        );
        return Ok(());
    }
    if notes.is_empty() {
        term::dim(&format!("run {} ({}) has no live notes", r.id, r.flow));
        return Ok(());
    }
    println!("{} {} {}", term::accent("◆"), r.flow, term::muted(&r.id));
    let now = history::now_ms();
    for n in &notes {
        println!(
            "\n  {} {} {}  {}",
            term::accent(&format!("#{}", n.id)),
            n.level.label(),
            status_mark(n.status),
            term::muted(&term::ago(n.added_at, now))
        );
        for line in n.text.lines() {
            println!("    {line}");
        }
        for d in &n.deliveries {
            println!(
                "    {} {} · {} · {}",
                term::muted("→"),
                unit_name(&units, d.link, d.unit),
                d.how,
                term::muted(&term::ago(d.at, now))
            );
        }
    }
    Ok(())
}

fn status_mark(s: Status) -> String {
    match s {
        Status::Delivered => term::green(s.label()),
        Status::Waiting => term::accent(s.label()),
        Status::NotDelivered => term::red(s.label()),
    }
}

/// A unit as people know it: its file, else its position.
fn unit_name(units: &[UnitState], link: Option<usize>, unit: usize) -> String {
    let label = units
        .iter()
        .find(|u| u.link == link && u.unit == unit)
        .map(|u| u.label.clone());
    match (label, link) {
        (Some(l), Some(i)) => format!("link {} ({l})", i + 1),
        (Some(l), None) => l,
        (None, Some(i)) => format!("link {}", i + 1),
        (None, None) => format!("unit {}", unit + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(id: &str) -> RunRecord {
        RunRecord {
            id: id.into(),
            kind: "flow".into(),
            status: Some(history::Status::Running),
            ..RunRecord::default()
        }
    }

    #[test]
    fn refuses_runs_that_cant_take_notes() {
        assert!(refuse_unless_open(&running("r1")).is_ok());
        let done = RunRecord {
            status: Some(history::Status::Done),
            ..running("r2")
        };
        assert!(format!("{}", refuse_unless_open(&done).unwrap_err()).contains("finished"));
        let failed = RunRecord {
            status: Some(history::Status::Error),
            ..running("r3")
        };
        assert!(format!("{}", refuse_unless_open(&failed).unwrap_err())
            .contains("auto resume r3 --note"));
        let handover = RunRecord {
            tags: vec!["handover:amber-otter".into()],
            ..running("r4")
        };
        assert!(format!("{}", refuse_unless_open(&handover).unwrap_err()).contains("handover"));
        let compare = RunRecord {
            kind: "compare".into(),
            ..running("r5")
        };
        assert!(refuse_unless_open(&compare).is_err());
        // A pid that can't be alive: the process is gone.
        let gone = RunRecord {
            pid: Some(u32::MAX - 1),
            ..running("r6")
        };
        assert!(format!("{}", refuse_unless_open(&gone).unwrap_err()).contains("is gone"));
    }

    #[test]
    fn text_is_capped() {
        assert!(check_text("").is_err());
        assert!(check_text("use tabs").is_ok());
        assert!(check_text(&"x".repeat(MAX_TEXT + 1)).is_err());
    }

    #[test]
    fn now_needs_a_running_agent_with_hooks() {
        let mut file = NotesFile::default();
        assert!(targets(&file, Level::Now, None).is_err(), "nothing running");
        file.upsert(UnitState {
            unit: 0,
            brand: Some("copilot".into()),
            running: true,
            ..UnitState::default()
        });
        let err = targets(&file, Level::Now, None).unwrap_err().to_string();
        assert!(
            err.contains("copilot gets notes only at natural pauses"),
            "{err}"
        );
        assert_eq!(targets(&file, Level::Hard, None).unwrap().len(), 1);
        assert!(targets(&file, Level::Soft, None).unwrap().is_empty());
        file.upsert(UnitState {
            unit: 1,
            brand: Some("claude".into()),
            hooks: true,
            running: true,
            ..UnitState::default()
        });
        assert_eq!(targets(&file, Level::Now, None).unwrap().len(), 2);
    }

    #[test]
    fn delivery_says_how_per_agent() {
        let mut file = NotesFile::default();
        file.upsert(UnitState {
            unit: 0,
            brand: Some("claude".into()),
            hooks: true,
            running: true,
            ..UnitState::default()
        });
        file.upsert(UnitState {
            unit: 1,
            brand: Some("fake".into()),
            running: true,
            ..UnitState::default()
        });
        let soft = delivery(&Note::default(), &file, true);
        assert_eq!(soft.len(), 2);
        assert!(soft[0].starts_with("claude: delivered after its next tool call"));
        assert!(soft[1].contains("next natural pause"));
        let hard = delivery(
            &Note {
                level: Level::Hard,
                ..Note::default()
            },
            &file,
            true,
        );
        assert!(hard[0].contains("continues the same conversation"));
        assert!(hard[1].contains("starts the step again"));
    }

    #[test]
    fn an_agent_without_hooks_on_the_last_file_is_told_honestly() {
        let mut file = NotesFile::default();
        file.upsert(UnitState {
            unit: 0,
            brand: Some("fake".into()),
            running: true,
            ..UnitState::default()
        });
        let home = std::env::temp_dir();
        // One file, already started: no file or link is left to start.
        let one = RunRecord {
            units_total: 1,
            ..running("r1")
        };
        assert!(!later_pause(&home, &one, &file));
        let lines = delivery(&Note::default(), &file, false);
        assert!(lines[0].contains("no file or link is left"), "{lines:?}");
        assert!(lines[0].contains("--hard"), "{lines:?}");
        // Two files: the next one is a pause.
        let two = RunRecord {
            units_total: 2,
            ..running("r2")
        };
        assert!(later_pause(&home, &two, &file));
        // Not planned yet: assume there is one.
        assert!(later_pause(&home, &running("r3"), &file));
        // A chain with a link still to come.
        file.units[0].link = Some(0);
        let chain = RunRecord {
            kind: "chain".into(),
            chain: vec![
                crate::history::ChainLink {
                    status: "running".into(),
                    ..Default::default()
                },
                crate::history::ChainLink {
                    status: "pending".into(),
                    ..Default::default()
                },
            ],
            ..running("c1")
        };
        assert!(later_pause(&home, &chain, &file));
        let last = RunRecord {
            chain: chain.chain[..1].to_vec(),
            ..chain.clone()
        };
        // Its last link, whose record (and so its file count) is unknown.
        assert!(later_pause(&home, &last, &file));
    }

    #[test]
    fn hard_cost_uses_the_last_step() {
        let with = hard_cost(Some(Usage {
            input_tokens: Some(12000),
            output_tokens: None,
            cost_usd: Some(0.0123),
            ..Usage::default()
        }));
        assert!(with.contains("12000 input tokens ($0.0123)"), "{with}");
        assert!(with.contains("5 minutes"));
        assert!(hard_cost(None).contains("no estimate"));
    }

    #[test]
    fn the_agent_cap_is_counted_under_the_lock() {
        let dir = std::env::temp_dir().join(format!("auto-notes-cap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(crate::notes::deliver::open_run(&dir, "r1", None));
        let store = Store::new(&dir, "r1").unwrap();
        let agent = |text: &str| Note {
            text: text.into(),
            from_agent: true,
            ..Note::default()
        };
        // Two agents that both read the file with room left: the last
        // one to take the lock is refused, not let past the cap.
        for i in 0..AGENT_CAP {
            push(&store, &mut agent(&format!("n{i}")), "r1").unwrap();
        }
        let e = push(&store, &mut agent("one too many"), "r1").unwrap_err();
        assert!(e.to_string().contains("the most allowed"), "{e}");
        assert_eq!(store.read().unwrap().notes.len(), AGENT_CAP);
        // A person's note isn't counted.
        let mut person = Note {
            text: "from the person".into(),
            ..Note::default()
        };
        push(&store, &mut person, "r1").unwrap();
        assert_eq!(person.id as usize, AGENT_CAP + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
