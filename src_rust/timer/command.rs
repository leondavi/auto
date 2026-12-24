//! `auto timer list|show|wait|stop|flush`.
//!
//! Who may do what (the agent that started a timer usually runs these):
//! - **list, show, wait**: anyone; they only read.
//! - **stop** a timer from its own folder (or a folder inside it): no
//!   approval, since stopping only ends spending. From anywhere else (a
//!   folder above it included) a person confirms in a terminal or in
//!   `auto ui`.
//! - **flush** (stop every active timer here, or `--all`): a person
//!   confirms in a terminal or in `auto ui`; there is no `--yes`, and an
//!   agent started by auto may not ask.
//!
//! Ended timers stay listed with why they ended (`flushed` included), and
//! `flushes` lists every flush, so an agent can tell what happened.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use serde_json::json;

use super::duration::show as dur;
use super::{By, EndReason, Flush, Request, Status, Timer};
use crate::config::Workspace;
use crate::history;
use crate::term;

fn here() -> PathBuf {
    std::env::current_dir().unwrap_or_default()
}

/// Which timers a listing shows.
#[derive(Debug, Clone, Copy, Default)]
pub struct ListOpts {
    pub all: bool,
    pub active: bool,
    pub ended: bool,
    pub json: bool,
}

pub fn list(ws: &Workspace, o: ListOpts) -> Result<()> {
    let here = here();
    let timers: Vec<Timer> = super::all(&ws.home, true)
        .into_iter()
        .filter(|t| o.all || t.belongs_to(&here))
        .filter(|t| !o.active || t.active())
        .filter(|t| !o.ended || !t.active())
        .collect();
    let flushes: Vec<Flush> = super::flushes(&ws.home)
        .into_iter()
        .filter(|f| {
            o.all
                || f.scope == "all"
                || super::inside(Path::new(&f.from), &here)
                || super::inside(&here, Path::new(&f.from))
        })
        .collect();
    if o.json {
        let v = json!({
            "kind": "timers",
            "slots": super::slots(&ws.home),
            "timers": timers,
            "flushes": flushes,
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    if timers.is_empty() {
        term::dim(if o.all {
            "no timers"
        } else {
            "no timers in this folder (`auto timer list --all` for every folder)"
        });
        return Ok(());
    }
    for t in &timers {
        println!(
            "{}  {}  {}",
            term::accent(&t.id),
            term::silver(&t.flow),
            t.state_line()
        );
        if o.all {
            term::dim(&format!("    in {}", t.cwd));
        }
        if let Some(e) = &t.end {
            term::dim(&format!("    {}", e.detail));
        }
    }
    if let Some(f) = flushes.first() {
        term::dim(&format!(
            "last flush: {} timer(s), by {} ({})",
            f.timers.len(),
            f.by.who(),
            term::ago(f.at, history::now_ms())
        ));
    }
    Ok(())
}

/// The timers `query` names: those of a flow by that name (this folder's,
/// or every folder's with `all`), else the one with that id; without a
/// query, all of this folder's (or every folder's). Active timers first,
/// then ended ones, newest first: only the newest ended one of each flow
/// unless `ended` (a flow used daily would otherwise list 200).
pub fn matching(home: &Path, query: Option<&str>, all: bool, ended: bool) -> Result<Vec<Timer>> {
    let here = here();
    let in_scope = |t: &Timer| all || t.belongs_to(&here);
    let timers = super::all(home, true);
    let mut out: Vec<Timer> = match query.map(str::trim).filter(|q| !q.is_empty()) {
        None => timers.into_iter().filter(|t| in_scope(t)).collect(),
        Some(q) => {
            let by_flow: Vec<Timer> = timers
                .into_iter()
                .filter(|t| t.flow == q && in_scope(t))
                .collect();
            if by_flow.is_empty() {
                vec![super::find(home, q).map_err(|_| {
                    anyhow::anyhow!(
                        "no timer of a flow `{q}`{} and no timer with that id (see `auto timer list --all`)",
                        if all { "" } else { " in this folder" }
                    )
                })?]
            } else {
                by_flow
            }
        }
    };
    if !ended {
        let mut seen = std::collections::BTreeSet::new();
        out.retain(|t| t.active() || seen.insert(t.flow.clone()));
    }
    // Stable: newest first within each group, as `all` returns them.
    out.sort_by_key(|t| !t.active());
    Ok(out)
}

/// `auto timer status [FLOW|ID] [--all] [--ended] [--json]`: for each
/// matching timer, its runs (done, passed, failed, timed out, left), its
/// time and money left, its next run and how it ended.
pub fn status(
    ws: &Workspace,
    query: Option<&str>,
    all: bool,
    ended: bool,
    json_out: bool,
) -> Result<()> {
    let now = history::now_ms();
    let summaries: Vec<super::Summary> = matching(&ws.home, query, all, ended)?
        .iter()
        .map(|t| t.summary(now))
        .collect();
    if json_out {
        let v = json!({
            "kind": "timer_status",
            "slots": super::slots(&ws.home),
            "timers": summaries,
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    if summaries.is_empty() {
        term::dim("no timers here (`auto timer status --all` for every folder)");
    }
    for s in &summaries {
        println!(
            "{}  {}  {}",
            term::accent(&s.id),
            term::silver(&s.flow),
            status_line(s)
        );
        if let Some(e) = &s.end {
            term::dim(&format!("    {}", e.detail));
        }
    }
    Ok(())
}

/// `running · 3 of 8 runs done (2 ok, 1 failed: 1 timed out) · 5 left · …`.
fn status_line(s: &super::Summary) -> String {
    let r = &s.runs;
    let state = match (&s.end, s.status) {
        (Some(e), _) => format!("ended: {}", e.reason.label()),
        (None, Status::Running) => "running".to_string(),
        (None, Status::Paused) => "paused".to_string(),
        (None, _) => "waiting".to_string(),
    };
    let mut parts = vec![
        state,
        format!(
            "{} of {} runs done ({} ok, {} failed{})",
            r.done,
            r.times,
            r.ok,
            r.failed,
            if r.timed_out > 0 {
                format!(": {} timed out", r.timed_out)
            } else {
                String::new()
            }
        ),
    ];
    if s.end.is_none() {
        parts.push(format!("{} left", r.left));
        parts.push(if s.time.expired {
            "lifetime over (a run in progress may finish)".to_string()
        } else {
            format!("{} of lifetime left", dur(s.time.left_s.max(1)))
        });
        if let Some(n) = s.time.next_in_s {
            parts.push(if n == 0 {
                "next run now".into()
            } else {
                format!("next in {}", dur(n))
            });
        }
    }
    if r.skipped > 0 {
        parts.push(format!("{} skipped", r.skipped));
    }
    parts.push(format!(
        "${} of ${}{}",
        super::spent_usd(s.cost.spent),
        super::trim_usd(s.cost.cap),
        if s.cost.partial { " (partial)" } else { "" }
    ));
    parts.join(" · ")
}

/// `auto timer show <id>`: the whole record (the one command that prints
/// it raw; the others print its [`super::Summary`]).
pub fn show(ws: &Workspace, id: &str, json_out: bool) -> Result<()> {
    let t = super::find(&ws.home, id)?;
    if json_out {
        println!("{}", serde_json::to_string_pretty(&t)?);
        return Ok(());
    }
    print_timer(&t);
    Ok(())
}

fn print_timer(t: &Timer) {
    term::kv("timer", &t.id);
    term::kv("flow", &t.flow);
    term::kv("folder", &t.cwd);
    term::kv("state", &t.state_line());
    term::kv("schedule", &t.schedule_line());
    if let Some(c) = &t.if_cmd {
        term::kv("if", c);
    }
    if let Some(c) = &t.until {
        term::kv("until", c);
    }
    if let Some(p) = t.last_probe.as_ref().filter(|p| !p.passed) {
        let how = p
            .exit_code
            .map_or("no exit code".to_string(), |c| format!("exit {c}"));
        term::kv("last check", &format!("`{}` didn't pass ({how})", p.cmd));
    }
    let scheduled = t.active() && t.status != Status::Paused;
    if let Some(next) = t.next_at.filter(|_| scheduled) {
        let secs = next.saturating_sub(history::now_ms()) / 1000;
        term::kv(
            "next run",
            &if secs == 0 {
                "now".to_string()
            } else {
                format!("in {}", dur(secs))
            },
        );
    }
    if let Some(e) = &t.end {
        term::kv("ended", &format!("{} — {}", e.reason.label(), e.detail));
    }
    print_runs(t.runs.iter().enumerate());
    term::dim(&format!(
        "  its runs: tag {} (dashboard: Runs, filter by tag)",
        t.tag()
    ));
}

/// One line per run (numbered from 1), with why a failed one failed.
fn print_runs<'a>(runs: impl Iterator<Item = (usize, &'a super::TimerRun)>) {
    for (i, r) in runs {
        let cost = r
            .cost_usd
            .map(|c| format!(" · ${c:.3}"))
            .unwrap_or_default();
        let id = r.run_id.as_deref().unwrap_or("(not recorded)");
        let mark = if r.ok {
            term::green("✓")
        } else {
            term::red("✗")
        };
        println!("  {mark} run {}  {id}{cost}", i + 1);
        if let Some(why) = &r.reason {
            term::dim(&format!("      {why}"));
        }
    }
}

/// Exit status of `auto timer wait --next` when the timer ended with no
/// new run (so `while auto timer wait <id> --next; do …; done` stops).
pub const EXIT_ENDED: i32 = 3;

/// `auto timer wait <id> [--next | --after N] [--timeout SECS]`.
///
/// Without `--next`: waits until the timer ends; exit 0 when it ended as
/// planned (`done`, `until`), 1 otherwise. With `--next`: returns once a
/// run finishes that the caller hasn't seen (`--after N`: it has seen N
/// runs; default: the runs finished when the wait started); exit 0 when
/// every new run passed, 1 when one failed, [`EXIT_ENDED`] when the timer
/// ended without a new run. Exit 2: `--timeout` came first. A tick `--if`
/// skipped is no run, so it never wakes `--next`.
pub fn wait(
    ws: &Workspace,
    id: &str,
    next: bool,
    after: Option<usize>,
    timeout: Option<u64>,
    json_out: bool,
) -> Result<()> {
    let first = super::find(&ws.home, id)?;
    let start = Instant::now();
    let next = next || after.is_some();
    let seen = after.unwrap_or(first.runs.len());
    let mut t = first;
    let code = loop {
        if next && t.runs.len() > seen {
            break if t.runs[seen..].iter().any(|r| !r.ok) {
                1
            } else {
                0
            };
        }
        if !t.active() {
            break match (next, t.end.as_ref().is_some_and(|e| e.reason.ok())) {
                (true, _) => EXIT_ENDED,
                (false, true) => 0,
                (false, false) => 1,
            };
        }
        if timeout.is_some_and(|s| start.elapsed() >= Duration::from_secs(s)) {
            break 2;
        }
        std::thread::sleep(Duration::from_secs(1));
        t = match super::read(&ws.home, &t.id) {
            Some(rec) => super::settle(&ws.home, rec, true),
            None => bail!("timer {} disappeared", t.id),
        };
    };
    let new_runs = t.runs.get(seen.min(t.runs.len())..).unwrap_or_default();
    if json_out {
        let mut summary = t.summary(history::now_ms());
        // The newest run is in `new_runs` already: not twice.
        if !new_runs.is_empty() {
            summary.last_run = None;
        }
        let v = json!({
            "kind": "timer_wait",
            "exit": code,
            "timer": summary,
            "new_runs": new_runs,
            "seen": t.runs.len(),
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        term::kv("timer", &t.id);
        term::kv("state", &t.state_line());
        if let Some(e) = &t.end {
            term::kv("ended", &format!("{} — {}", e.reason.label(), e.detail));
        }
        print_runs(new_runs.iter().enumerate().map(|(i, r)| (i + seen, r)));
        match code {
            2 => term::dim("still active: the wait timed out"),
            EXIT_ENDED => term::dim("the timer ended without a new run"),
            _ => {}
        }
        if next {
            term::dim(&format!(
                "  seen: {} runs (next time: auto timer wait {} --after {})",
                t.runs.len(),
                t.id,
                t.runs.len()
            ));
        }
    }
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

/// May this caller stop `t`, and as whom? From the timer's own folder (or
/// one inside it): yes, without asking. From anywhere else, a folder above
/// it included: only a person who confirms in a terminal.
pub fn stop_permission(
    t: &Timer,
    here: &Path,
    interactive: bool,
    ask: impl FnOnce() -> bool,
) -> Result<By> {
    if t.owned_from(here) {
        return Ok(By::Folder);
    }
    if !interactive {
        bail!(
            "timer {} was started in {}, not in this folder: stopping it from here needs the user's approval. Ask them to run `auto timer stop {}` in a terminal of their own (or to stop it in auto ui: Runs tab, t, then x), or run it from {}",
            t.id,
            t.cwd,
            t.id,
            t.cwd
        );
    }
    if ask() {
        Ok(By::Terminal)
    } else {
        bail!("the timer was not stopped")
    }
}

/// Ask a timer to stop (or close it, if its process is gone). With `wait`,
/// returns the record after a short wait (a waiting timer ends within a
/// second or two); otherwise at once (the UI never blocks).
pub fn stop_with(
    home: &Path,
    t: &Timer,
    now: bool,
    by: By,
    reason: EndReason,
    flush_id: Option<String>,
    wait: bool,
) -> Result<Timer> {
    let req = Request {
        reason,
        now,
        at: history::now_ms(),
        by,
        from: here().display().to_string(),
        flush_id,
    };
    super::request_stop(home, &t.id, &req)?;
    // A running timer without --now ends after its run: no point waiting.
    let secs = if !wait || (t.status == Status::Running && !now) {
        0
    } else {
        5
    };
    await_record(home, &t.id, secs, |r| !r.active())
}

/// Read the record until `done` holds (or it ended), for at most `secs`.
fn await_record(home: &Path, id: &str, secs: u64, done: impl Fn(&Timer) -> bool) -> Result<Timer> {
    let until = Instant::now() + Duration::from_secs(secs);
    loop {
        let rec = super::read(home, id).map(|r| super::settle(home, r, true));
        match rec {
            Some(r) if done(&r) || !r.active() || Instant::now() >= until => return Ok(r),
            None => bail!("timer {id} disappeared"),
            _ => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

pub fn stop(ws: &Workspace, id: &str, now: bool, json_out: bool) -> Result<()> {
    let t = super::find(&ws.home, id)?;
    if !t.active() {
        let e = t.end.as_ref().map(|e| e.reason.label()).unwrap_or("ended");
        if json_out {
            println!(
                "{}",
                serde_json::to_string_pretty(&t.summary(history::now_ms()))?
            );
        } else {
            term::dim(&format!("timer {} already ended ({e})", t.id));
        }
        return Ok(());
    }
    let by = stop_permission(&t, &here(), term::interactive(), || {
        term::ask(&format!(
            "Stop timer {} (flow {}, started in {})?",
            t.id, t.flow, t.cwd
        ))
    })?;
    let after = stop_with(&ws.home, &t, now, by, EndReason::Stopped, None, true)?;
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&after.summary(history::now_ms()))?
        );
    } else if after.active() {
        term::success(&format!(
            "timer {} stops after its current run{}",
            after.id,
            if now {
                " (interrupting it)"
            } else {
                " (add --now to interrupt it)"
            }
        ));
    } else {
        term::success(&format!("timer {} stopped", after.id));
    }
    Ok(())
}

/// Who paused `t` (the pause asked for, or the one it is in), if anyone.
pub fn paused_by(home: &Path, t: &Timer) -> Option<By> {
    super::pause_request(home, &t.id).map(|p| p.by).or_else(|| {
        t.pauses
            .last()
            .filter(|p| p.resumed_at.is_none())
            .map(|p| p.by)
    })
}

/// May this caller resume `t`? A pause a person made (at a terminal or in
/// `auto ui`) is theirs to lift: only a person who confirms in a terminal
/// may resume it, from any folder. Otherwise as for a stop
/// ([`stop_permission`]).
pub fn resume_permission(
    t: &Timer,
    paused_by: Option<By>,
    here: &Path,
    interactive: bool,
    ask: impl FnOnce() -> bool,
) -> Result<By> {
    let Some(person @ (By::Terminal | By::Ui)) = paused_by else {
        return stop_permission(t, here, interactive, ask);
    };
    if !interactive {
        bail!(
            "timer {} was paused by {}: resuming it needs a person too. Ask the user to run `auto timer resume {}` in a terminal of their own (or to resume it in auto ui: Runs tab, t, then p)",
            t.id,
            person.who(),
            t.id
        );
    }
    if ask() {
        Ok(By::Terminal)
    } else {
        bail!("the timer was not resumed")
    }
}

/// Pause or resume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    Pause,
    Resume,
}

/// Ask a timer to pause (after any run in progress) or to go on. With
/// `wait`, returns the record once the timer has followed (or after a few
/// seconds; a running timer pauses only after its run).
pub fn hold_with(home: &Path, t: &Timer, hold: Hold, by: By, wait: bool) -> Result<Timer> {
    match hold {
        Hold::Pause => super::request_pause(
            home,
            &t.id,
            &super::Pause {
                at: history::now_ms(),
                by,
                from: here().display().to_string(),
            },
        )?,
        Hold::Resume => super::request_resume(home, &t.id)?,
    }
    let followed = |r: &Timer| match hold {
        Hold::Pause => r.status == Status::Paused,
        Hold::Resume => r.status != Status::Paused,
    };
    let secs = if wait && t.status != Status::Running {
        3
    } else {
        0
    };
    await_record(home, &t.id, secs, followed)
}

/// `auto timer pause|resume <id>`: the same permission as a stop (no
/// approval from the timer's own folder; a person at a terminal from
/// anywhere else). A pause never stretches the timer's lifetime.
pub fn hold(ws: &Workspace, id: &str, hold: Hold, json_out: bool) -> Result<()> {
    let t = super::find(&ws.home, id)?;
    if !t.active() {
        bail!(
            "timer {} already ended ({})",
            t.id,
            t.end.as_ref().map_or("ended", |e| e.reason.label())
        );
    }
    let verb = match hold {
        Hold::Pause => "Pause",
        Hold::Resume => "Resume",
    };
    let ask = || {
        term::ask(&format!(
            "{verb} timer {} (flow {}, started in {})?",
            t.id, t.flow, t.cwd
        ))
    };
    let by = match hold {
        Hold::Pause => stop_permission(&t, &here(), term::interactive(), ask)?,
        Hold::Resume => resume_permission(
            &t,
            paused_by(&ws.home, &t),
            &here(),
            term::interactive(),
            ask,
        )?,
    };
    let after = hold_with(&ws.home, &t, hold, by, true)?;
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&after.summary(history::now_ms()))?
        );
        return Ok(());
    }
    match (hold, after.status) {
        (Hold::Pause, Status::Paused) => term::success(&format!(
            "timer {} paused; its lifetime keeps counting (resume it with `auto timer resume {}`)",
            after.id, after.id
        )),
        (Hold::Pause, _) => {
            term::success(&format!("timer {} pauses after its current run", after.id))
        }
        (Hold::Resume, _) => term::success(&format!(
            "timer {} goes on: {}",
            after.id,
            after.state_line()
        )),
    }
    Ok(())
}

/// The active timers a flush of `scope` (this folder, or all when `None`)
/// would stop: the ones started there or in a folder inside it.
pub fn flushable(home: &Path, scope: Option<&Path>) -> Vec<Timer> {
    super::all(home, true)
        .into_iter()
        .filter(|t| t.active() && scope.is_none_or(|s| t.belongs_to(s)))
        .collect()
}

/// Stop the timers `ids` (the ones the person was shown and approved; any
/// that ended meanwhile are left out). Returns the flush and the timers as
/// they stand (after a short wait when `wait`). A flush that stops nothing
/// isn't logged.
pub fn flush_with(
    home: &Path,
    ids: &[String],
    scope: Option<&Path>,
    now: bool,
    by: By,
    wait: bool,
) -> Result<(Flush, Vec<Timer>)> {
    let active: Vec<Timer> = flushable(home, scope)
        .into_iter()
        .filter(|t| ids.contains(&t.id))
        .collect();
    let f = Flush {
        id: history::new_id(history::now_ms()),
        at: history::now_ms(),
        by,
        from: here().display().to_string(),
        scope: if scope.is_some() {
            "this folder"
        } else {
            "all"
        }
        .to_string(),
        now,
        timers: active.iter().map(|t| t.id.clone()).collect(),
    };
    let mut after = Vec::new();
    for t in &active {
        after.push(stop_with(
            home,
            t,
            now,
            by,
            EndReason::Flushed,
            Some(f.id.clone()),
            wait,
        )?);
    }
    if !f.timers.is_empty() {
        super::log_flush(home, &f)?;
    }
    Ok((f, after))
}

pub fn flush(ws: &Workspace, all: bool, now: bool, json_out: bool) -> Result<()> {
    let here = here();
    if crate::exec::depth() > 0 || !term::interactive() {
        bail!(
            "flushing stops every active timer{}, so the user must confirm it: ask them to run `auto timer flush{}{}` in a terminal of their own (or to flush in auto ui: Runs tab, t, then F)",
            if all { "" } else { " started in this folder" },
            if all { " --all" } else { "" },
            if now { " --now" } else { "" },
        );
    }
    let scope = (!all).then_some(here.as_path());
    let active = flushable(&ws.home, scope);
    if active.is_empty() {
        term::dim("no active timers to flush");
        return Ok(());
    }
    for t in &active {
        eprintln!("  {}  {}  {}", t.id, t.flow, t.state_line());
    }
    if !term::ask(&format!(
        "Flush these {} timer(s){}?",
        active.len(),
        if now {
            ", interrupting runs in progress"
        } else {
            ""
        }
    )) {
        bail!("nothing was flushed");
    }
    let ids: Vec<String> = active.iter().map(|t| t.id.clone()).collect();
    let (f, after) = flush_with(&ws.home, &ids, scope, now, By::Terminal, true)?;
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "kind": "flush", "flush": f, "timers": after }))?
        );
    } else {
        let still = after.iter().filter(|t| t.active()).count();
        term::success(&format!(
            "flushed {} timer(s){}",
            f.timers.len(),
            if still > 0 {
                format!("; {still} stop after their current run")
            } else {
                String::new()
            }
        ));
    }
    Ok(())
}
