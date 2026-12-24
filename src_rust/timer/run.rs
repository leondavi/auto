//! One run of a timer's flow: a child `auto run <flow> … --json` started by
//! the timer process ([`super::serve`]), watched until it ends, and read
//! back into a [`TimerRun`]: ok, reason, cost, whether it timed out, the
//! agent's last reply and where its full record is.
//!
//! While it runs, the watcher keeps the timer's heartbeat and honours a
//! stop request with `--now` and the lifetime's hard limit by interrupting
//! the run, then harder, then killing it with its agents.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::Value;

use super::serve::{beat, log};
use super::{args, Timer, TimerRun, OUTPUT_MAX};
use crate::history;

/// Runs at least this far apart (seconds) get Claude Code's one-hour
/// prompt cache: with the 5-minute cache auto otherwise asks for, each
/// tick would write the whole shared prefix (Claude Code's own prompt, the
/// tools, the flow's prompt and skills: ~30k tokens) to the cache again.
/// An hour's write costs more once and is then read at a tenth of the
/// price, so it pays from the second tick on.
const LONG_CACHE_FROM_S: u64 = 270;

/// The cache lifetime to ask for, if any: `1h` for runs far apart, unless
/// the person chose a lifetime (the variable, or Claude Code's settings).
fn cache_ttl_for(far_apart: bool, chosen: bool) -> Option<&'static str> {
    (far_apart && !chosen).then_some("1h")
}

/// The run starting `now` is one of runs [`LONG_CACHE_FROM_S`] apart: by
/// its interval, or, for a timer with `--if` (whose runs come when there
/// is work, often far apart even at a short interval), by every gap so
/// far, this one included.
fn far_apart(t: &Timer, now: u64) -> bool {
    if t.every_s >= LONG_CACHE_FROM_S {
        return true;
    }
    if t.if_cmd.is_none() || t.runs.is_empty() {
        return false;
    }
    let ends = t.runs.iter().map(|r| r.finished_at);
    let starts = t
        .runs
        .iter()
        .skip(1)
        .map(|r| r.started_at)
        .chain(std::iter::once(now));
    ends.zip(starts)
        .all(|(end, start)| start.saturating_sub(end) >= LONG_CACHE_FROM_S * 1000)
}

/// How often the watcher looks for a stop request (and the child's end).
const POLL: Duration = Duration::from_millis(500);
/// After an interrupt, how long the run gets before it is told harder
/// (SIGTERM), and then killed with its agents.
const STOP_GRACE_MS: u64 = 15_000;

/// Why a run was interrupted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// `auto timer stop --now` or a flush with `--now`.
    Stop,
    /// It outlived the timer's lifetime plus its grace.
    Lifetime,
}

impl Cut {
    fn reason(self) -> &'static str {
        match self {
            Cut::Stop => "interrupted by a stop request",
            Cut::Lifetime => "interrupted: it outlived the timer's lifetime",
        }
    }
}

/// How a watched run ended.
enum Watched {
    Finished(Option<Cut>),
    /// A reader closed the record (it took the timer for dead): the run was
    /// stopped.
    Closed,
}

/// Run the flow once with `exe` (auto itself, found when the timer
/// started) and read its report. `None`: a reader closed the record
/// meanwhile (the run was stopped).
pub fn run_once(home: &Path, t: &mut Timer, cap: f64, exe: &Path) -> Result<Option<TimerRun>> {
    let started_at = history::now_ms();
    if !Path::new(&t.cwd).is_dir() {
        return Ok(Some(failed(
            started_at,
            format!("the timer's folder {} no longer exists", t.cwd),
        )));
    }
    let tags = match std::env::var("AUTO_TAGS") {
        Ok(v) if !v.trim().is_empty() => format!("{v},{}", t.tag()),
        _ => t.tag(),
    };
    let log_path = super::log_path(home, &t.id);
    let log_file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;
    let log_start = log_file.metadata().map(|m| m.len()).unwrap_or(0);
    let own = [
        "--json".to_string(),
        "--max-cost".to_string(),
        format!("{cap:.4}"),
    ];
    let mut cmd = Command::new(exe);
    cmd.arg("--home")
        .arg(&t.home)
        .arg("run")
        .arg(&t.flow)
        .args(args::with_own(&t.args, &own))
        .current_dir(&t.cwd)
        .env(super::ENV, &t.id)
        .env("AUTO_TAGS", tags)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(log_file);
    let far = far_apart(t, started_at);
    if let Some(ttl) = cache_ttl_for(far, crate::brands::claude::ttl_chosen()) {
        cmd.env(crate::brands::claude::CACHE_TTL, ttl);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return Ok(Some(failed(
                started_at,
                format!("couldn't start {}: {e}", exe.display()),
            )))
        }
    };
    let pid = child.id();
    t.run_pid = Some(pid);
    let mut stdout = child.stdout.take().context("the run's output")?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let watched = watch(home, t, &mut child);
    let status = child.wait().ok();
    let out = reader.join().unwrap_or_default();
    t.run_pid = None;
    let cut = match watched {
        Watched::Closed => return Ok(None),
        Watched::Finished(cut) => cut,
    };
    let (mut r, partial) = match from_report(&out) {
        Some(r) => (r, report_partial(&out)),
        None => from_history(home, t, pid, status, last_error(&log_path, log_start)),
    };
    // A run with no cost and no agent step that ran without reporting one
    // (its folder was gone, it couldn't start, it stopped before any
    // agent) cost nothing: its spend isn't partial.
    if partial {
        t.cost_partial = true;
    }
    r.started_at = started_at;
    r.finished_at = history::now_ms();
    if r.record.is_none() {
        r.record = r
            .run_id
            .as_deref()
            .and_then(|id| history::record_path(home, id))
            .map(|p| p.display().to_string());
    }
    if let Some(cut) = cut {
        r.interrupted = true;
        r.ok = false;
        r.reason = Some(cut.reason().to_string());
    }
    Ok(Some(r))
}

fn failed(started_at: u64, reason: String) -> TimerRun {
    TimerRun {
        started_at,
        finished_at: history::now_ms(),
        reason: Some(reason),
        ..TimerRun::default()
    }
}

/// Wait for the child, keeping the heartbeat. A stop request with `now`,
/// or the lifetime plus its grace running out, interrupts the run (then
/// harder, then kills it and its agents if it doesn't stop); a stop request
/// without `now` lets it finish.
fn watch(home: &Path, t: &mut Timer, child: &mut Child) -> Watched {
    let mut cut: Option<(Cut, u64)> = None;
    let mut level = 0;
    loop {
        if let Ok(Some(_)) = child.try_wait() {
            return Watched::Finished(cut.map(|(c, _)| c));
        }
        let now = history::now_ms();
        match cut {
            None => {
                if let Some(req) = super::stop_request(home, &t.id) {
                    let now_wanted = req.now;
                    t.stop = Some(req);
                    if now_wanted {
                        cut = Some((Cut::Stop, now));
                    }
                }
                if cut.is_none() && now >= t.deadline + super::grace_ms() {
                    log("the run outlived the timer's lifetime: interrupting it");
                    cut = Some((Cut::Lifetime, now));
                }
                if cut.is_some() {
                    interrupt(child.id(), 0);
                }
            }
            Some((_, at)) if level < 2 && now - at > STOP_GRACE_MS * (level + 1) => {
                level += 1;
                interrupt(child.id(), level);
            }
            Some(_) => {}
        }
        if !beat(home, t) {
            stop_child(child);
            return Watched::Closed;
        }
        std::thread::sleep(POLL);
    }
}

/// Stop the run at once (its record was closed): asked, then told, then
/// killed, giving it time to stop its agents at each step.
fn stop_child(child: &mut Child) {
    for (level, wait_ms) in [(0, 10_000), (1, 5_000), (2, 0)] {
        interrupt(child.id(), level);
        let until = history::now_ms() + wait_ms;
        while history::now_ms() < until {
            if let Ok(Some(_)) = child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Ask a run left behind by a dead timer process to stop (SIGINT; on
/// Windows its process tree is ended).
pub fn interrupt_pid(pid: u32) {
    interrupt(pid, 0);
}

/// Ask a child auto to stop. Level 0: SIGINT, so it stops its agents and
/// records the run as interrupted (resumable). Level 1: SIGTERM (the same,
/// for an auto that didn't react). Level 2: kill it — on Unix its agents
/// run in their own process groups and the SIGTERM handler has already
/// killed them; on Windows the whole process tree is ended at every level,
/// since there is no gentler signal to send.
fn interrupt(pid: u32, level: u64) {
    #[cfg(unix)]
    {
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return;
        };
        let sig = match level {
            0 => libc::SIGINT,
            1 => libc::SIGTERM,
            _ => libc::SIGKILL,
        };
        // SAFETY: plain syscall on a pid this module started (or checked).
        unsafe {
            libc::kill(pid, sig);
        }
    }
    #[cfg(windows)]
    {
        let _ = level;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (pid, level);
    }
}

/// The parts of a flow or chain report (`--json`) a timer keeps.
pub fn from_report(out: &str) -> Option<TimerRun> {
    let v: Value = serde_json::from_str(out.trim()).ok()?;
    let id = ["id", "run_id", "chain_id"]
        .iter()
        .find_map(|k| v[*k].as_str())
        .map(str::to_string);
    let ok = v["ok"].as_bool()?;
    Some(TimerRun {
        run_id: id,
        ok,
        reason: v["reason"].as_str().map(str::to_string).filter(|_| !ok),
        cost_usd: v["totals"]["usage"]["cost_usd"].as_f64(),
        timed_out: !ok && timed_out_in(&v),
        output: last_reply(&v).map(|o| cut(&o, OUTPUT_MAX)),
        ..TimerRun::default()
    })
}

/// The last reply of the run's last unit (a chain: of its last link).
fn last_reply(v: &Value) -> Option<String> {
    let flow = if v["kind"] == "chain" {
        v["links"].as_array()?.iter().rev().find_map(|l| {
            let r = &l["report"];
            (!r.is_null()).then_some(r)
        })?
    } else {
        v
    };
    let step = flow["units"].as_array()?.last()?["attempts"]
        .as_array()?
        .last()?["steps"]
        .as_array()?
        .last()?;
    step["output"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Some step of the report failed by timing out (`"error": "timed out"`).
fn timed_out_in(v: &Value) -> bool {
    match v {
        Value::Object(m) => m.iter().any(|(k, x)| {
            (k == "error" && x.as_str().is_some_and(|e| e.starts_with("timed out")))
                || timed_out_in(x)
        }),
        Value::Array(a) => a.iter().any(timed_out_in),
        _ => false,
    }
}

/// `s` cut to `max` characters (with `…` when cut).
fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

/// The report's cost leaves out an agent step: the report says so, or an
/// agent step ran without reporting a cost (an agent that reports none:
/// the report's own flag is only set when some other step reported one).
fn report_partial(out: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(out.trim()) else {
        return false;
    };
    let units: Vec<&Value> = if v["kind"] == "chain" {
        v["links"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l["report"]["units"].as_array())
            .flatten()
            .collect()
    } else {
        v["units"].as_array().into_iter().flatten().collect()
    };
    v["totals"]["cost_partial"].as_bool().unwrap_or(false) || ran_uncosted(units)
}

/// Some agent step in these unit reports (as JSON) ran without reporting
/// its cost ([`crate::exec::report::uncosted`]).
fn ran_uncosted<'a>(units: impl IntoIterator<Item = &'a Value>) -> bool {
    let units: Vec<crate::exec::report::UnitReport> = units
        .into_iter()
        .filter_map(|u| serde_json::from_value(u.clone()).ok())
        .collect();
    !crate::exec::report::uncosted(&units).is_empty()
}

/// The last line the run wrote to the timer's log (its error, when it
/// printed no report), skipping the timer's own `[time]` lines. Reads the
/// last 64 KB the run wrote.
fn last_error(log_path: &Path, from: u64) -> Option<String> {
    const TAIL: u64 = 64 * 1024;
    let mut f = std::fs::File::open(log_path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(from.max(len.saturating_sub(TAIL))))
        .ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    String::from_utf8_lossy(&bytes)
        .lines()
        .rev()
        .map(|l| crate::term::plain(l.trim()))
        .find(|l| !l.is_empty() && !l.starts_with('['))
}

/// A run that printed no report (interrupted, or auto stopped early):
/// find its top-level record (a chain's, not one of its links') in the
/// history by its tag and process id. True: its cost leaves out an agent
/// step (see [`report_partial`]); a run never recorded started no agent.
fn from_history(
    home: &Path,
    t: &Timer,
    pid: u32,
    status: Option<std::process::ExitStatus>,
    last_line: Option<String>,
) -> (TimerRun, bool) {
    let runs = super::store::runs_of(home, t);
    let rec = runs
        .iter()
        .find(|r| r.parent.is_none() && r.pid == Some(pid))
        .cloned();
    let partial = rec.as_ref().is_some_and(|top| {
        // A chain's units are in its links' records.
        let units = runs
            .iter()
            .filter(|r| r.id == top.id || r.parent.as_deref() == Some(top.id.as_str()))
            .flat_map(|r| &r.units);
        ran_uncosted(units)
    });
    let status = status.map_or(String::new(), |s| format!(" ({s})"));
    let why = match last_line {
        Some(line) => format!("the run ended without a report{status}: {line}"),
        None => format!("the run ended without a report{status}"),
    };
    let reason = rec.as_ref().and_then(|r| r.error.clone()).unwrap_or(why);
    let run = TimerRun {
        run_id: rec.as_ref().map(|r| r.id.clone()),
        ok: false,
        timed_out: reason.contains("timed out"),
        reason: Some(reason),
        cost_usd: rec.as_ref().and_then(|r| r.usage.cost_usd),
        ..TimerRun::default()
    };
    (run, partial)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_flow_and_chain_reports() {
        let r = from_report(
            r#"{"kind":"flow","id":"r1","ok":false,"reason":"check failed","totals":{"usage":{"cost_usd":0.25}},
                "units":[{"attempts":[{"steps":[{"output":"tried","error":"timed out"}]}]}]}"#,
        )
        .unwrap();
        assert_eq!(r.run_id.as_deref(), Some("r1"));
        assert!(!r.ok && r.timed_out);
        assert_eq!(r.reason.as_deref(), Some("check failed"));
        assert_eq!(r.cost_usd, Some(0.25));
        assert_eq!(r.output.as_deref(), Some("tried"));
        let c = from_report(
            r#"{"kind":"chain","chain_id":"c1","ok":true,"totals":{},
                "links":[{"report":{"units":[{"attempts":[{"steps":[{"output":"a"}]}]}]}},
                         {"report":{"units":[{"attempts":[{"steps":[{"output":"  triaged T-1  "}]}]}]}}]}"#,
        )
        .unwrap();
        assert_eq!(
            (c.run_id.as_deref(), c.ok, c.cost_usd),
            (Some("c1"), true, None)
        );
        assert_eq!(c.output.as_deref(), Some("triaged T-1"));
        assert!(!c.timed_out);
        assert!(from_report("not json").is_none());
        assert!(from_report("").is_none());
    }

    #[test]
    fn spend_is_partial_only_when_an_agent_ran_without_a_cost() {
        // Nothing ran: no cost, and nothing left out.
        assert!(!report_partial(
            r#"{"kind":"flow","ok":false,"totals":{},"units":[{"attempts":[]}]}"#
        ));
        // An agent that reports no cost ran a step.
        let uncosted = r#"{"kind":"flow","ok":true,"totals":{},
            "units":[{"attempts":[{"brand":"copilot","steps":[{"exit_code":0}]}]}]}"#;
        assert!(report_partial(uncosted));
        // Every step reported its cost.
        assert!(!report_partial(
            r#"{"kind":"flow","ok":true,"totals":{"usage":{"cost_usd":0.1}},
            "units":[{"attempts":[{"brand":"claude","steps":[{"exit_code":0,"usage":{"cost_usd":0.1}}]}]}]}"#
        ));
        // A chain: its links' units count.
        assert!(report_partial(
            r#"{"kind":"chain","ok":true,"totals":{},"links":[{"report":{"units":[]}},
            {"report":{"units":[{"attempts":[{"brand":"x","steps":[{"timed_out":true}]}]}]}}]}"#
        ));
        // The report's own flag.
        assert!(report_partial(
            r#"{"kind":"flow","ok":true,"totals":{"cost_partial":true}}"#
        ));
        assert!(!report_partial("not json"));
    }

    #[test]
    fn runs_far_apart_get_the_hour_long_cache_unless_one_was_chosen() {
        assert_eq!(cache_ttl_for(false, false), None);
        assert_eq!(cache_ttl_for(true, false), Some("1h"));
        assert_eq!(cache_ttl_for(true, true), None);
        let mut t = Timer {
            every_s: 60,
            ..Timer::default()
        };
        assert!(!far_apart(&t, 1_000_000));
        t.every_s = 300;
        assert!(far_apart(&t, 1_000_000));
        // `--if` at a short interval: far apart once every gap so far was.
        t.every_s = 60;
        t.if_cmd = Some("sh pending.sh".into());
        assert!(!far_apart(&t, 1_000_000), "no gap seen yet");
        let run = |started_at, finished_at| TimerRun {
            started_at,
            finished_at,
            ..TimerRun::default()
        };
        t.runs = vec![run(0, 10_000)];
        assert!(far_apart(&t, 10_000 + 300_000));
        assert!(!far_apart(&t, 10_000 + 60_000));
        t.runs.push(run(400_000, 410_000));
        assert!(far_apart(&t, 410_000 + 280_000));
        t.runs.push(run(700_000, 710_000));
        t.runs[2].started_at = 450_000; // one gap of 40 s
        assert!(!far_apart(&t, 710_000 + 600_000));
    }

    #[test]
    fn keeps_a_long_reply_short() {
        let long = "x".repeat(OUTPUT_MAX + 50);
        let c = cut(&long, OUTPUT_MAX);
        assert_eq!(c.chars().count(), OUTPUT_MAX + 1);
        assert!(c.ends_with('…'));
        assert_eq!(cut("short", OUTPUT_MAX), "short");
    }
}
