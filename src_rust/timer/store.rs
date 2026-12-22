//! Where timers are kept and how they are read from outside their
//! process: the record files, stop requests, the flush log, pruning, and
//! [`settle`], which closes a record whose timer is dead (restarted, gone,
//! or silent past its lifetime) and never one that is alive and reporting.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use super::record::{EndReason, Flush, Pause, Request, Timer};
use super::{boot, HEARTBEAT_MS, KEEP_ENDED, KEEP_FLUSHES};
use crate::history;

/// `<runs_dir>/timers`.
pub fn dir(home: &Path) -> PathBuf {
    history::runs_dir(home).join("timers")
}

pub fn record_path(home: &Path, id: &str) -> PathBuf {
    dir(home).join(format!("{id}.json"))
}

pub fn stop_path(home: &Path, id: &str) -> PathBuf {
    dir(home).join(format!("{id}.stop"))
}

pub fn pause_path(home: &Path, id: &str) -> PathBuf {
    dir(home).join(format!("{id}.pause"))
}

pub fn log_path(home: &Path, id: &str) -> PathBuf {
    dir(home).join(format!("{id}.log"))
}

fn flushes_path(home: &Path) -> PathBuf {
    dir(home).join("flushes.jsonl")
}

/// Read one record as written (not settled).
pub fn read(home: &Path, id: &str) -> Option<Timer> {
    let text = fs::read_to_string(record_path(home, id)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Write a record; false when it couldn't be written.
pub fn write(home: &Path, t: &Timer) -> bool {
    let d = dir(home);
    if history::create_private_dir(&d).is_err() {
        return false;
    }
    history::write_atomic(&record_path(home, &t.id), t)
}

/// Every timer record, newest first, as written (not settled).
pub fn read_all(home: &Path) -> Vec<Timer> {
    let Ok(entries) = fs::read_dir(dir(home)) else {
        return Vec::new();
    };
    let mut out: Vec<Timer> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| fs::read_to_string(p).ok())
        .filter_map(|t| serde_json::from_str::<Timer>(&t).ok())
        .filter(|t| t.kind == "timer" && !t.id.is_empty())
        .collect();
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

/// What is true of a recorded timer now, from outside its process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liveness {
    /// Its process is alive and reporting (or it ended).
    Fine,
    /// Its process is alive but silent: the computer may have slept.
    Silent,
    /// Close it with this reason.
    Dead(EndReason),
}

/// Judge an active record from outside its process:
/// - alive and reporting ⇒ fine, whatever else (a clock change can move
///   the boot time);
/// - another boot ⇒ restarted; no process ⇒ lost;
/// - alive but silent past its deadline plus [`super::GRACE_MS`] ⇒ expired (it
///   slept through its lifetime, or its pid is another program's now);
/// - alive but silent ⇒ silent (the computer may be asleep).
pub fn liveness(t: &Timer, now: u64, same_boot: bool, alive: impl Fn(u32) -> bool) -> Liveness {
    if !t.active() {
        return Liveness::Fine;
    }
    let silent = now.saturating_sub(t.heartbeat_at) > HEARTBEAT_MS * 6;
    // A live process that keeps reporting is the timer, whatever the boot
    // time says (a clock change can move it); never close it from outside.
    if !silent && t.pid.is_some_and(&alive) {
        return Liveness::Fine;
    }
    if !same_boot {
        return Liveness::Dead(EndReason::Restarted);
    }
    let Some(pid) = t.pid else {
        // Never started reporting: give a starting process a moment.
        return if now.saturating_sub(t.created_at) > 30_000 {
            Liveness::Dead(EndReason::Lost)
        } else {
            Liveness::Fine
        };
    };
    if !alive(pid) {
        return Liveness::Dead(EndReason::Lost);
    }
    if now > t.deadline + super::grace_ms() {
        return Liveness::Dead(EndReason::Expired);
    }
    if silent {
        Liveness::Silent
    } else {
        Liveness::Fine
    }
}

/// The detail line for a timer closed from outside.
fn dead_detail(reason: EndReason) -> String {
    match reason {
        EndReason::Restarted => {
            "the computer restarted; timers never survive a restart".to_string()
        }
        EndReason::Expired => {
            "its lifetime ran out while its process was silent (the computer slept, or the process is gone)".to_string()
        }
        EndReason::Stopped | EndReason::Flushed => format!(
            "{} (its process had ended, or ended before it could record that)",
            reason.label()
        ),
        _ => "the timer process stopped without ending the timer (killed or crashed)".to_string(),
    }
}

/// A record as it is now. A dead timer is closed (and, with `write`,
/// recorded so: the dashboard reads without writing). A live but silent
/// one is marked not responding (never written).
pub fn settle(home: &Path, mut t: Timer, write_back: bool) -> Timer {
    if !t.active() {
        return t;
    }
    let now = history::now_ms();
    match liveness(
        &t,
        now,
        boot::same_boot(t.boot),
        crate::dashboard::background::alive,
    ) {
        Liveness::Fine => {}
        Liveness::Silent => t.not_responding = true,
        Liveness::Dead(reason) => {
            // The timer may have written its end (or a heartbeat) and
            // exited after this copy was read: the file wins.
            match read(home, &t.id) {
                Some(fresh) if !fresh.active() || fresh.heartbeat_at != t.heartbeat_at => {
                    return fresh;
                }
                Some(fresh) => t = fresh,
                None => {}
            }
            // A run its process left behind is stopped (once, by a reader
            // that may write: the dashboard only reads).
            if write_back {
                stop_orphan_run(home, &t);
            }
            // A stop or flush asked for before it died (or of a timer
            // already dead) still counts.
            if t.stop.is_none() {
                t.stop = stop_request(home, &t.id);
            }
            let reason = match &t.stop {
                Some(r) if reason == EndReason::Lost => r.reason,
                _ => reason,
            };
            t.close(reason, dead_detail(reason), now);
            if write_back {
                write(home, &t);
                let _ = fs::remove_file(stop_path(home, &t.id));
                let _ = fs::remove_file(pause_path(home, &t.id));
            }
        }
    }
    t
}

/// Interrupt the run a dead timer process left running (it would go on
/// with nobody to stop it, its spend never counted). Only a process that
/// is really that run: alive, and recorded in the history as a running
/// run of this timer with that process id.
fn stop_orphan_run(home: &Path, t: &Timer) {
    let Some(pid) = t.run_pid else {
        return;
    };
    if !crate::dashboard::background::alive(pid) {
        return;
    }
    let tag = t.tag();
    let is_its_run = history::all_runs(home).iter().any(|r| {
        r.pid == Some(pid) && r.tags.contains(&tag) && r.status == Some(history::Status::Running)
    });
    if is_its_run {
        super::run::interrupt_pid(pid);
    }
}

/// Every timer, settled, newest first.
pub fn all(home: &Path, write_back: bool) -> Vec<Timer> {
    read_all(home)
        .into_iter()
        .map(|t| settle(home, t, write_back))
        .collect()
}

/// One timer by its id, or a unique start or end of it.
pub fn find(home: &Path, query: &str) -> Result<Timer> {
    let q = query.trim();
    if q.is_empty() {
        bail!("give the timer's id (see `auto timer list`)");
    }
    if let Some(t) = history::valid_id(q).then(|| read(home, q)).flatten() {
        return Ok(settle(home, t, true));
    }
    let timers = all(home, true);
    let hits: Vec<&Timer> = timers
        .iter()
        .filter(|t| t.id.starts_with(q) || t.id.ends_with(q))
        .collect();
    match hits.as_slice() {
        [one] => Ok((*one).clone()),
        [] => bail!("no timer `{q}` (see `auto timer list --all`)"),
        many => bail!(
            "`{q}` matches {} timers: {}",
            many.len(),
            many.iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Ask a timer to stop (it reads the request within a second or two).
pub fn request_stop(home: &Path, id: &str, req: &Request) -> Result<()> {
    let path = stop_path(home, id);
    if !history::write_atomic(&path, req) {
        bail!("couldn't write {}", path.display());
    }
    Ok(())
}

/// Ask a timer to pause (it pauses after any run in progress).
pub fn request_pause(home: &Path, id: &str, pause: &Pause) -> Result<()> {
    let path = pause_path(home, id);
    if !history::write_atomic(&path, pause) {
        bail!("couldn't write {}", path.display());
    }
    Ok(())
}

/// Ask a paused timer to go on (no request: nothing to do).
pub fn request_resume(home: &Path, id: &str) -> Result<()> {
    match fs::remove_file(pause_path(home, id)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// The pause asked for a timer, if any.
pub fn pause_request(home: &Path, id: &str) -> Option<Pause> {
    let text = fs::read_to_string(pause_path(home, id)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The stop request waiting for a timer, if any.
pub fn stop_request(home: &Path, id: &str) -> Option<Request> {
    let text = fs::read_to_string(stop_path(home, id)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Append to the flush log, keeping its newest [`KEEP_FLUSHES`] lines.
pub fn log_flush(home: &Path, f: &Flush) -> Result<()> {
    let d = dir(home);
    history::create_private_dir(&d)?;
    let mut lines: Vec<String> = fs::read_to_string(flushes_path(home))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect();
    lines.push(serde_json::to_string(f)?);
    let start = lines.len().saturating_sub(KEEP_FLUSHES);
    let text = lines[start..].join("\n") + "\n";
    let tmp = flushes_path(home).with_extension(format!("jsonl.{}.tmp", std::process::id()));
    fs::write(&tmp, text)?;
    fs::rename(&tmp, flushes_path(home))?;
    Ok(())
}

/// The flush log, newest first.
pub fn flushes(home: &Path) -> Vec<Flush> {
    let mut out: Vec<Flush> = fs::read_to_string(flushes_path(home))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    out.reverse();
    out
}

/// Keep the newest [`KEEP_ENDED`] ended timers (with their logs) and
/// clear temp files an interrupted write left behind.
pub fn prune(home: &Path) {
    let d = dir(home);
    let Ok(entries) = fs::read_dir(&d) else {
        return;
    };
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    for e in entries.flatten() {
        let p = e.path();
        let is_tmp = p.extension().is_some_and(|x| x == "tmp");
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|m| m < hour_ago);
        if is_tmp && old {
            let _ = fs::remove_file(p);
        }
    }
    let ended: Vec<Timer> = read_all(home).into_iter().filter(|t| !t.active()).collect();
    for t in ended.iter().skip(KEEP_ENDED) {
        let _ = fs::remove_file(record_path(home, &t.id));
        let _ = fs::remove_file(log_path(home, &t.id));
        let _ = fs::remove_file(stop_path(home, &t.id));
        let _ = fs::remove_file(pause_path(home, &t.id));
    }
}
