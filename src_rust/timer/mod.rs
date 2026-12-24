//! Timers: run a flow again and again, bounded, without an agent waiting.
//!
//! `auto <flow> --every 15m --times 6 --max-cost 2 --yes` starts a small
//! detached auto process (`auto timer serve <id>`) that runs the flow as an
//! ordinary child run (`auto <flow> … --json`, tagged `timer:<id>`), waits,
//! and runs it again — at most `--times` runs (default 1), within `--for`
//! (lifetime), under one `--max-cost` for the whole timer, and stopping
//! after `--max-failures` failed runs in a row. `--until CMD` ends it early
//! when the command passes; `--if CMD` skips a tick (no agent) unless the
//! command passes. Every child run is a normal run: checks, retries, KAT,
//! the run history and `auto resume` all apply.
//!
//! - State: `<runs_dir>/timers/<id>.json`, written by the timer process
//!   only (a reader writes it just once, to close a timer whose process is
//!   gone). Stop requests: `<id>.stop`; a pause: `<id>.pause`. Log: `<id>.log`. Flushes:
//!   `flushes.jsonl`. Ended timers stay listed, so an agent can see what
//!   happened, including whether its timers were flushed.
//! - Never survives a reboot: nothing is registered with launchd, systemd,
//!   cron or Task Scheduler, and a record from an earlier boot (or whose
//!   process is gone) is closed when read ([`settle`]).
//! - The flow is locked when the timer starts ([`lock`]): if what its name
//!   resolves to, its prompts, its skills or the auto config change, the
//!   timer ends instead of running what nobody approved.
//! - Who may do what: see [`command`] (creating needs approval; stopping a
//!   timer of this folder doesn't; flushing needs a person at a terminal).

pub mod args;
pub mod boot;
pub mod command;
pub mod create;
pub mod duration;
pub mod lock;
pub mod preview;
mod record;
mod run;
pub mod serve;
mod store;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

#[cfg(test)]
pub use record::End;
pub use record::{
    By, EndReason, Flush, Locked, Pause, Paused, Probe, Request, Status, Summary, Timer, TimerRun,
    OUTPUT_MAX,
};
pub use store::{
    all, dir, find, flushes, log_flush, log_path, pause_path, pause_request, prune, read,
    request_pause, request_resume, request_stop, settle, stop_path, stop_request, write, Cache,
};
#[cfg(test)]
pub use store::{liveness, Liveness};

/// Most runs one timer may make.
pub const MAX_TIMES: u32 = 100;
/// Longest lifetime of a timer (seconds).
pub const MAX_LIFETIME: u64 = 24 * 3600;
/// Shortest wait between runs (seconds); debug builds can lower it with
/// `AUTO_TEST_TIMER_MIN_SECS` for tests.
pub const MIN_EVERY: u64 = 60;
/// Timers that may be active at once in one run-history folder. That
/// folder is shared by every project of the user (the per-user history
/// folder, unless `AUTO_HISTORY_DIR` points elsewhere), so the limit is
/// for all of them together, not per project. Ended timers don't count.
pub const MAX_ACTIVE: usize = 5;

/// Where the limit is counted, and how full it is: for previews, errors
/// and the `--json` of `list` and `status`, so an agent sees the limit
/// before it hits it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Slots {
    /// Timers active now in this run-history folder (every project's).
    pub active: usize,
    pub max_active: usize,
    /// The run-history folder they are counted in.
    pub history_dir: String,
}

/// The run-history folder timers are kept and counted in.
pub fn history_dir(home: &Path) -> String {
    crate::history::runs_dir(home).display().to_string()
}

/// [`Slots`] as they stand now.
pub fn slots(home: &Path) -> Slots {
    Slots {
        active: all(home, true).iter().filter(|t| t.active()).count(),
        max_active: MAX_ACTIVE,
        history_dir: history_dir(home),
    }
}
/// Ended timer records kept (older ones are pruned).
pub const KEEP_ENDED: usize = 200;
/// Flush log lines kept.
pub const KEEP_FLUSHES: usize = 200;
/// Default number of failed runs in a row that stops a timer.
pub const DEFAULT_MAX_FAILURES: u32 = 2;
/// Heartbeat interval of the timer process (milliseconds).
pub const HEARTBEAT_MS: u64 = 5_000;
/// A live process whose heartbeat stopped this long ago is "not responding"
/// (the computer may be asleep); it is closed only past its deadline plus
/// this grace (its process id may belong to another program by then).
pub const GRACE_MS: u64 = 5 * 60_000;
/// Environment variable naming the timer a process runs under.
pub const ENV: &str = "AUTO_TIMER";

/// [`GRACE_MS`], or what a debug build's test variable says.
pub fn grace_ms() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("AUTO_TEST_TIMER_GRACE_MS")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        return ms;
    }
    GRACE_MS
}

/// [`MIN_EVERY`], or what a debug build's test variable says.
pub fn min_every() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("AUTO_TEST_TIMER_MIN_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        return secs;
    }
    MIN_EVERY
}

/// `path` is `dir` or inside it (Windows: ignoring case).
pub fn inside(path: &Path, dir: &Path) -> bool {
    if cfg!(windows) {
        let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        low(path).starts_with(low(dir))
    } else {
        path.starts_with(dir)
    }
}

/// `2`, `2.5`, `0.25`.
pub fn trim_usd(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Money spent: `0.31`, or `0.0046` under 10 cents, so a cheap timer
/// doesn't read `$0.00`.
pub fn spent_usd(v: f64) -> String {
    if v > 0.0 && v < 0.1 {
        format!("{v:.4}")
    } else {
        format!("{v:.2}")
    }
}

pub fn tag_of(id: &str) -> String {
    format!("timer:{id}")
}

/// Whether a run was started by a timer (its tags).
pub fn is_timer_run(tags: &[String]) -> bool {
    tags.iter().any(|t| t.starts_with("timer:"))
}
