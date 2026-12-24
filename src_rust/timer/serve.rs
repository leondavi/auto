//! The timer process (`auto timer serve <id>`, detached, started by
//! [`super::create`]): wait, check, run the flow ([`super::run`]), record
//! the run, and again — until its count, lifetime, cap, failures,
//! `--until` or a stop request ends it.
//!
//! - Its lifetime is a hard limit: a run still going [`super::GRACE_MS`]
//!   after it is interrupted, and the timer ends `expired`.
//! - It is the only writer of its record while it lives. A reader closes a
//!   record only when the timer looks dead (see [`super::liveness`]); if
//!   it was alive after all (a laptop asleep for a long time), it finds its
//!   record closed at its next write, stops its run and exits, so a closed
//!   timer never comes back. A timer that can't write its record stops
//!   too, rather than spend with nobody able to see it.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};

use super::run::run_once;
use super::{args, lock, EndReason, Probe, Status, Timer, TimerRun, HEARTBEAT_MS};
use crate::config::Workspace;
use crate::history;

/// How long a `--if` or `--until` command may take.
const PROBE_TIMEOUT: Duration = Duration::from_secs(60);
/// Failed writes in a row after which the timer stops.
const MAX_WRITE_FAILURES: u32 = 3;
/// Spending this close to the cap counts as reaching it.
const CAP_EPSILON: f64 = 0.0001;

pub(super) fn log(msg: &str) {
    eprintln!("[{}] {msg}", history::now_ms());
}

/// How the timer ends: its reason and one line of detail.
type Ending = (EndReason, String);

/// What a wait or a check decided.
enum Next {
    /// Go on.
    Go,
    /// End the timer, with this reason.
    End(Ending),
    /// Stop now, leaving the record as it is: a reader closed it (it took
    /// the timer for dead), or the record can't be written.
    Closed,
}

/// What came of a `--if`/`--until` command.
enum Probed {
    Passed,
    Failed,
    /// The timer must end or stop while (or because) it ran.
    Halt(Next),
}

impl Next {
    /// Run `then` only if this is [`Next::Go`].
    fn and(self, then: impl FnOnce() -> Next) -> Next {
        match self {
            Next::Go => then(),
            other => other,
        }
    }
}

/// Run timer `id` to its end.
pub fn serve(ws: &Workspace, id: &str) -> Result<()> {
    let home = ws.home.clone();
    let mut t = super::read(&home, id).with_context(|| format!("no timer record for {id}"))?;
    if !t.active() || t.approved_by.is_none() {
        return Ok(());
    }
    // Only a record nobody has served yet: never two processes for one
    // timer, and never one brought back after its process died or the
    // computer restarted (that would outlive a reboot).
    if served_before(&t) {
        log(&format!(
            "timer {id} was already served (process {}); a timer is never started twice",
            t.pid
                .map_or_else(|| "unknown".to_string(), |p| p.to_string())
        ));
        return Ok(());
    }
    t.pid = Some(std::process::id());
    t.boot = super::boot::boot_time();
    t.heartbeat_at = history::now_ms();
    super::write(&home, &t);
    log(&format!("timer {id} started for flow {}", t.flow));
    // Found once, now: on Linux, once auto is upgraded while the timer
    // waits, the running binary's path reads "… (deleted)".
    let ending = match std::env::current_exe() {
        Ok(exe) => match run(&home, &mut t, &exe) {
            Ok(Some(ending)) => ending,
            Ok(None) => return Ok(()),
            Err(e) => (EndReason::Error, format!("{e:#}")),
        },
        Err(e) => (
            EndReason::Error,
            format!("couldn't find the auto executable to run the flow with: {e}"),
        ),
    };
    end(&home, &mut t, ending);
    Ok(())
}

/// Has a timer process ever served this record? A new record (written by
/// [`super::create`] just before it starts the process) has no process id,
/// boot time or heartbeat yet.
pub(super) fn served_before(t: &Timer) -> bool {
    t.pid.is_some() || t.boot.is_some() || t.heartbeat_at != 0
}

/// Write the record unless a reader closed it meanwhile. False: stop now
/// (closed by a reader, or [`MAX_WRITE_FAILURES`] writes failed in a row).
fn save(home: &Path, t: &mut Timer) -> bool {
    if super::read(home, &t.id).is_some_and(|r| !r.active()) {
        return false;
    }
    t.heartbeat_at = history::now_ms();
    if super::write(home, t) {
        t.write_failures = 0;
        return true;
    }
    t.write_failures += 1;
    log(&format!(
        "couldn't write the timer's record in {} ({} in a row)",
        super::dir(home).display(),
        t.write_failures
    ));
    if t.write_failures >= MAX_WRITE_FAILURES {
        log("stopping: a timer nobody can see must not keep spending");
        return false;
    }
    true
}

/// Save if the heartbeat is due. False: stop now (see [`save`]).
pub(super) fn beat(home: &Path, t: &mut Timer) -> bool {
    history::now_ms().saturating_sub(t.heartbeat_at) < HEARTBEAT_MS || save(home, t)
}

/// Close the record (unless a reader already closed it).
fn end(home: &Path, t: &mut Timer, (reason, detail): Ending) {
    t.close(reason, detail.clone(), history::now_ms());
    if save(home, t) {
        log(&format!("ended: {} — {detail}", reason.label()));
    }
    let _ = std::fs::remove_file(super::stop_path(home, &t.id));
    let _ = std::fs::remove_file(super::pause_path(home, &t.id));
}

/// A stop request waiting for this timer, as an ending.
fn stop_asked(home: &Path, t: &mut Timer) -> Option<Ending> {
    let r = t
        .stop
        .clone()
        .or_else(|| super::stop_request(home, &t.id))?;
    let what = if r.reason == EndReason::Flushed {
        "flushed"
    } else {
        "stopped"
    };
    let detail = format!("{what} by {} ({})", r.by.who(), r.from);
    let reason = r.reason;
    t.stop = Some(r);
    Some((reason, detail))
}

fn expired(t: &Timer) -> Ending {
    (
        EndReason::Expired,
        format!(
            "its lifetime of {} ran out",
            super::duration::show(t.lifetime_s)
        ),
    )
}

/// Why the timer must end now: a stop request, or its lifetime.
fn must_end(home: &Path, t: &mut Timer) -> Option<Ending> {
    stop_asked(home, t).or_else(|| (history::now_ms() >= t.deadline).then(|| expired(t)))
}

/// It has spent its cap (to within [`CAP_EPSILON`]).
fn cap_reached(t: &Timer) -> bool {
    t.max_cost - t.spent <= CAP_EPSILON
}

/// Pause or go on as asked (`auto timer pause|resume`): record the
/// change and save it. False: stop now.
fn follow_pause(home: &Path, t: &mut Timer) -> bool {
    let asked = super::pause_request(home, &t.id);
    let now = history::now_ms();
    match (&asked, t.status == Status::Paused) {
        (Some(p), false) => {
            t.status = Status::Paused;
            t.pauses.push(super::Paused {
                paused_at: now,
                resumed_at: None,
                by: p.by,
            });
            log(&format!("paused by {}", p.by.who()));
            save(home, t)
        }
        (None, true) => {
            t.status = Status::Waiting;
            if let Some(last) = t.pauses.last_mut() {
                last.resumed_at = Some(now);
            }
            log("resumed");
            save(home, t)
        }
        _ => true,
    }
}

/// Sleep until `at`, keeping the heartbeat, unless the timer must end.
/// While paused it doesn't go on, even when `at` has passed (its lifetime
/// keeps counting, and a stop still ends it).
fn wait_until(home: &Path, t: &mut Timer, at: u64) -> Next {
    loop {
        if let Some(ending) = must_end(home, t) {
            return Next::End(ending);
        }
        if !follow_pause(home, t) {
            return Next::Closed;
        }
        let now = history::now_ms();
        if now >= at && t.status != Status::Paused {
            return Next::Go;
        }
        if !beat(home, t) {
            return Next::Closed;
        }
        let left = Duration::from_millis(at.saturating_sub(now).max(1));
        std::thread::sleep(left.min(Duration::from_secs(1)));
    }
}

/// The timer's loop. `Ok(None)`: stop without closing the record.
fn run(home: &Path, t: &mut Timer, exe: &Path) -> Result<Option<Ending>> {
    let ws = Workspace::load(Some(Path::new(&t.home)))
        .or_else(|_| Workspace::load(Some(home)))
        .context("loading the auto home")?;
    loop {
        let at = t.next_at.unwrap_or_else(history::now_ms);
        match wait_until(home, t, at).and(|| before_run(home, &ws, t)) {
            Next::Go => {}
            Next::End(ending) => return Ok(Some(ending)),
            Next::Closed => return Ok(None),
        }
        // A tick counts once it is decided (skipped or run): a pause or a
        // stop seen during the `--if` check leaves it due, uncounted.
        if let Some(cmd) = t.if_cmd.clone() {
            match probe(home, t, &cmd) {
                Probed::Passed => {}
                Probed::Failed => {
                    // `--if` didn't pass: skip this tick (no run).
                    t.ticks += 1;
                    t.skipped += 1;
                    t.next_at = Some(history::now_ms() + t.every_s * 1000);
                    if !save(home, t) {
                        return Ok(None);
                    }
                    log(&format!("tick {}: `{cmd}` didn't pass; no run", t.ticks));
                    continue;
                }
                Probed::Halt(Next::End(ending)) => return Ok(Some(ending)),
                Probed::Halt(_) => return Ok(None),
            }
        }
        // The checks above can take a while: a stop or a pause asked
        // meanwhile wins over starting a paid run.
        if let Some(ending) = must_end(home, t) {
            return Ok(Some(ending));
        }
        if super::pause_request(home, &t.id).is_some() {
            continue; // `wait_until` pauses; the tick stays due
        }
        let remaining = t.max_cost - t.spent;
        let cap = t.flow_max_cost.map_or(remaining, |f| f.min(remaining));
        t.ticks += 1;
        t.status = Status::Running;
        t.next_at = None;
        if !save(home, t) {
            return Ok(None);
        }
        let Some(r) = run_once(home, t, cap, exe)? else {
            return Ok(None);
        };
        match after_run(home, t, r) {
            Next::Go => {}
            Next::End(ending) => return Ok(Some(ending)),
            Next::Closed => return Ok(None),
        }
        t.next_at = Some(history::now_ms() + t.every_s * 1000);
        if !save(home, t) {
            return Ok(None);
        }
    }
}

/// Before a tick: the flow still resolves to what was approved, the timer
/// has runs and money left, and `--until` hasn't passed.
fn before_run(home: &Path, ws: &Workspace, t: &mut Timer) -> Next {
    let ws_now = Workspace::load(Some(&ws.home)).unwrap_or_else(|_| ws.clone());
    let changed = match lock::lock(&ws_now, &t.flow, &t.then) {
        Ok(now) => lock::differs(&t.fingerprint, &now),
        Err(e) => Some(format!("{e:#}")),
    };
    if let Some(what) = changed {
        return Next::End((
            EndReason::FlowChanged,
            format!("{what} since the timer started; start a new timer to run the new version"),
        ));
    }
    if t.runs_left() == 0 {
        return Next::End(done(t));
    }
    if cap_reached(t) {
        return Next::End((EndReason::Cost, spent_detail(t)));
    }
    until_passed(home, t)
}

/// After a run: record it, then decide whether the timer goes on. The
/// most truthful ending wins: a stop asked for; the lifetime, if it cut
/// the run short; the cap, if the run failed on it; failed runs;
/// `--until`; all runs made; the cap spent.
fn after_run(home: &Path, t: &mut Timer, r: TimerRun) -> Next {
    log(&format!(
        "run {} of {}: {} {}",
        t.runs.len() + 1,
        t.times,
        if r.ok { "ok" } else { "failed" },
        r.reason.as_deref().unwrap_or("")
    ));
    // A run with no cost cost nothing ([`run_once`] marks the spend
    // partial when an agent that reports no cost ran).
    t.spent += r.cost_usd.unwrap_or(0.0);
    t.fails_in_a_row = if r.ok { 0 } else { t.fails_in_a_row + 1 };
    let (last_ok, last_cut, last_reason) = (r.ok, r.interrupted, r.reason.clone());
    t.runs.push(r);
    t.status = Status::Waiting;
    if !save(home, t) {
        return Next::Closed;
    }
    if let Some(ending) = stop_asked(home, t) {
        return Next::End(ending);
    }
    if last_cut && history::now_ms() >= t.deadline {
        return Next::End(expired(t));
    }
    // A run that failed because it hit the cap that was left: the timer
    // ended on its cap, not on failures.
    if !last_ok && cap_reached(t) && last_reason.as_deref().is_some_and(at_cap) {
        return Next::End((EndReason::Cost, spent_detail(t)));
    }
    if !last_ok && (t.fails_in_a_row >= t.max_failures || t.runs_left() == 0) {
        return Next::End((
            EndReason::Failures,
            format!(
                "{} failed run{} in a row; the last: {}",
                t.fails_in_a_row,
                if t.fails_in_a_row == 1 { "" } else { "s" },
                last_reason.as_deref().unwrap_or("no reason given")
            ),
        ));
    }
    // Checked right away, so a met condition doesn't wait out an interval.
    match until_passed(home, t) {
        Next::Go if t.runs_left() == 0 => Next::End(done(t)),
        Next::Go if cap_reached(t) => Next::End((EndReason::Cost, spent_detail(t))),
        other => other,
    }
}

/// A run's failure reason says it stopped at its cost cap.
fn at_cap(reason: &str) -> bool {
    reason.contains("cost limit reached") || reason.contains("cost cap")
}

/// `--until` passed: end. (Checked before every tick and after each run.)
fn until_passed(home: &Path, t: &mut Timer) -> Next {
    let Some(cmd) = t.until.clone() else {
        return Next::Go;
    };
    match probe(home, t, &cmd) {
        Probed::Passed => {
            let when = match t.runs.len() {
                0 => "before the first run".to_string(),
                n => format!("after run {n}"),
            };
            Next::End((EndReason::Until, format!("`{cmd}` passed {when}")))
        }
        Probed::Failed => Next::Go,
        Probed::Halt(next) => next,
    }
}

fn done(t: &Timer) -> Ending {
    (EndReason::Done, format!("made all {} of its runs", t.times))
}

fn spent_detail(t: &Timer) -> String {
    format!(
        "${} spent of its ${} cap",
        super::spent_usd(t.spent),
        super::trim_usd(t.max_cost)
    )
}

/// A probe command that can't run at all, rather than one that ran and
/// said no: exit 126 or 127 (not executable, not found), the shell itself
/// unable to open a script (`sh missing.sh`: dash exits 2 with "cannot
/// open"), or on Windows `cmd`'s unknown command (exit 9009, "is not
/// recognized"). A command's own exit 2 (`grep` on a file not there yet)
/// is an answer, not a typo.
fn cannot_run(exit_code: Option<i32>, output: &str) -> bool {
    let low = output.to_lowercase();
    let shell_said = low.contains("cannot open") || low.contains("can't open");
    matches!(exit_code, Some(126 | 127 | 9009))
        || (exit_code == Some(2) && shell_said)
        || (exit_code == Some(1)
            && low.contains("is not recognized as an internal or external command"))
}

/// The environment of `--if`/`--until` commands.
pub fn probe_env(t: &Timer) -> Vec<(String, String)> {
    let mut env = vec![
        (super::ENV.to_string(), t.id.clone()),
        ("AUTO_TIMER_RUNS".to_string(), t.runs.len().to_string()),
        ("AUTO_FLOW".to_string(), t.flow.clone()),
        ("AUTO_HOME".to_string(), t.home.clone()),
    ];
    for (k, v) in args::vars_of(&t.args) {
        env.push((format!("AUTO_VAR_{}", k.to_uppercase()), v));
    }
    env
}

/// Run a `--if`/`--until` command in the timer's folder, keeping the
/// heartbeat and honouring stop requests and the lifetime while it runs,
/// and record it as the timer's last probe. A command that can't run at
/// all (exit 126 or 127: not executable, not found) ends the timer with an
/// error: a typo would otherwise fail silently for its whole lifetime.
fn probe(home: &Path, t: &mut Timer, cmd: &str) -> Probed {
    let (env, cwd, command) = (probe_env(t), t.cwd.clone(), cmd.to_string());
    let halt = Arc::new(AtomicBool::new(false));
    let halted = Arc::clone(&halt);
    let job = std::thread::spawn(move || {
        let stop = move || halted.load(Ordering::Relaxed);
        crate::exec::process::run_shell_until(
            &command,
            Path::new(&cwd),
            &env,
            Some(PROBE_TIMEOUT),
            &stop,
        )
    });
    while !job.is_finished() {
        let why = match must_end(home, t) {
            Some(ending) => Some(Next::End(ending)),
            None if !beat(home, t) => Some(Next::Closed),
            None => None,
        };
        if let Some(next) = why {
            // Stop the command (and what it started) before this process
            // ends: a hung check would otherwise outlive the timer.
            halt.store(true, Ordering::Relaxed);
            let _ = job.join();
            return Probed::Halt(next);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut p = Probe {
        cmd: cmd.to_string(),
        at: history::now_ms(),
        ..Probe::default()
    };
    match job.join() {
        Ok(Ok(r)) => {
            p.passed = r.success;
            p.exit_code = r.exit_code;
            p.timed_out = r.timed_out;
            if !r.success {
                let out = format!("{}{}", r.stdout, r.stderr);
                let tail: Vec<&str> = out.lines().rev().take(3).collect();
                p.output = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
            }
        }
        Ok(Err(e)) => p.output = format!("couldn't run it: {e:#}"),
        Err(_) => p.output = "it crashed".to_string(),
    }
    if p.timed_out {
        log(&format!(
            "`{cmd}` timed out after {}s",
            PROBE_TIMEOUT.as_secs()
        ));
    }
    let broken = cannot_run(p.exit_code, &p.output);
    let passed = p.passed;
    let detail = format!(
        "`{cmd}` can't run (exit {}): {}",
        p.exit_code.unwrap_or(-1),
        p.output
            .lines()
            .last()
            .unwrap_or("not found or not executable")
    );
    t.last_probe = Some(p);
    if broken {
        Probed::Halt(Next::End((EndReason::Error, detail)))
    } else if passed {
        Probed::Passed
    } else {
        Probed::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::{after_run, cannot_run, Next};
    use crate::timer::{EndReason, Timer, TimerRun};

    fn ending(n: Next) -> Option<EndReason> {
        match n {
            Next::End((reason, _)) => Some(reason),
            Next::Go => None,
            Next::Closed => panic!("closed"),
        }
    }

    #[test]
    fn after_a_run_the_cap_and_missing_costs_are_read_right() {
        let home = std::env::temp_dir().join(format!("auto-timer-after-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let mut t = Timer {
            kind: "timer".into(),
            id: "20261224-120000-0000000-cafe".into(),
            times: 5,
            max_cost: 1.0,
            max_failures: 3,
            deadline: u64::MAX,
            ..Timer::default()
        };
        let run = |ok: bool, cost: Option<f64>, reason: Option<&str>| TimerRun {
            ok,
            cost_usd: cost,
            reason: reason.map(str::to_string),
            ..TimerRun::default()
        };
        // A run with no cost (nothing ran) costs nothing; nothing is
        // left out of the spend.
        assert_eq!(
            ending(after_run(
                &home,
                &mut t,
                run(false, None, Some("folder gone"))
            )),
            None
        );
        assert_eq!(t.spent, 0.0);
        assert!(!t.cost_partial);
        // Runs that spend the cap end the timer on it.
        assert_eq!(
            ending(after_run(&home, &mut t, run(true, Some(0.6), None))),
            None
        );
        assert_eq!(
            ending(after_run(&home, &mut t, run(true, Some(0.4), None))),
            Some(EndReason::Cost)
        );
        // A last run that failed at the cap ends on the cap, not on failures.
        let mut last = Timer {
            times: 1,
            spent: 0.5,
            ..t.clone()
        };
        last.runs.clear();
        let at_cap = "cost limit reached: $0.50 spent of the $0.50 cap (--max-cost)";
        assert_eq!(
            ending(after_run(
                &home,
                &mut last,
                run(false, Some(0.5), Some(at_cap))
            )),
            Some(EndReason::Cost)
        );
        // One that failed for another reason ends on failures.
        let mut other = Timer {
            times: 1,
            spent: 0.5,
            ..t.clone()
        };
        other.runs.clear();
        assert_eq!(
            ending(after_run(
                &home,
                &mut other,
                run(false, Some(0.5), Some("check failed"))
            )),
            Some(EndReason::Failures)
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_probe_that_cannot_run_is_told_from_one_that_says_no() {
        assert!(cannot_run(
            Some(127),
            "sh: tools/pendng.sh: No such file or directory"
        ));
        assert!(cannot_run(Some(126), "permission denied"));
        assert!(cannot_run(
            Some(2),
            "sh: 0: cannot open tools/pendng.sh: No such file"
        ));
        // An answer: grep on a file that isn't there yet, or plain "no".
        assert!(!cannot_run(
            Some(2),
            "grep: inbox/new.txt: No such file or directory"
        ));
        assert!(!cannot_run(Some(1), ""));
        assert!(!cannot_run(None, "timed out"));
        // Windows: cmd's unknown command.
        assert!(cannot_run(
            Some(9009),
            "'pendng' is not recognized as an internal or external command,"
        ));
        assert!(cannot_run(
            Some(1),
            "'pendng' is not recognized as an internal or external command,"
        ));
    }
}
