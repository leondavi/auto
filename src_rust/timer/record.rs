//! A timer's record and its parts, as written to `<history>/timers/<id>.json`
//! (and the flush log's lines), with the few things a record says about
//! itself: whether it is active, its state in one line, who may stop it.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Where a timer is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Between runs (or before the first one).
    #[default]
    Waiting,
    /// A run of the flow is in progress.
    Running,
    /// Paused (`auto timer pause`): no run starts until it is resumed.
    /// Its lifetime keeps counting.
    Paused,
    Ended,
}

/// Why a timer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// It made all its runs (`--times`).
    Done,
    /// `--until` passed.
    Until,
    /// Its lifetime (`--for`) ran out.
    Expired,
    /// Its spending cap (`--max-cost`) was reached.
    Cost,
    /// `--max-failures` failed runs in a row.
    Failures,
    /// `auto timer stop` (or the UI).
    Stopped,
    /// `auto timer flush` (or the UI).
    Flushed,
    /// The flow, a prompt or the auto config changed after it started.
    FlowChanged,
    /// The computer restarted (timers never survive a reboot).
    Restarted,
    /// The timer process is gone (killed or crashed).
    Lost,
    /// The timer couldn't run the flow at all (auto missing, say).
    Error,
}

impl EndReason {
    pub fn label(self) -> &'static str {
        match self {
            EndReason::Done => "done",
            EndReason::Until => "until met",
            EndReason::Expired => "expired",
            EndReason::Cost => "cost cap",
            EndReason::Failures => "runs failed",
            EndReason::Stopped => "stopped",
            EndReason::Flushed => "flushed",
            EndReason::FlowChanged => "flow changed",
            EndReason::Restarted => "computer restarted",
            EndReason::Lost => "timer process gone",
            EndReason::Error => "error",
        }
    }

    /// Ended as planned (its count, or its condition), not cut short.
    pub fn ok(self) -> bool {
        matches!(self, EndReason::Done | EndReason::Until)
    }
}

/// How a timer ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct End {
    pub reason: EndReason,
    /// Unix milliseconds.
    pub at: u64,
    /// One line: what exactly happened.
    pub detail: String,
}

/// One run of the flow.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimerRun {
    /// The run's id in the run history (absent when it couldn't start).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub started_at: u64,
    pub finished_at: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// Its agent step hit its `--timeout`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub timed_out: bool,
    /// Interrupted: by `auto timer stop --now` or a flush, or because it
    /// outlived the timer's lifetime.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub interrupted: bool,
    /// What the run's agent replied last, cut to [`OUTPUT_MAX`] characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// The run's record in the run history (all of it: every unit, attempt
    /// and check).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
}

/// How much of a run's last reply a timer keeps (characters).
pub const OUTPUT_MAX: usize = 1000;

/// The last `--if` or `--until` command a timer ran, and what came of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Probe {
    pub cmd: String,
    /// Unix milliseconds.
    pub at: u64,
    pub passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub timed_out: bool,
    /// The end of its output, when it failed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub output: String,
}

/// Who approved a timer, or asked to stop or flush it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// Someone answered yes at a terminal.
    Terminal,
    /// A person in `auto ui`.
    Ui,
    /// The `--yes` flag (approving a timer without a terminal).
    Yes,
    /// A stop from the timer's own folder (needs no approval).
    Folder,
}

impl By {
    /// Who that was, in words.
    pub fn who(self) -> &'static str {
        match self {
            By::Terminal => "a person at a terminal",
            By::Ui => "a person in auto ui",
            By::Yes => "--yes",
            By::Folder => "a request from the timer's folder",
        }
    }
}

/// Who asked for a stop or a flush, and from where.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// `stopped` or `flushed`.
    pub reason: EndReason,
    /// Interrupt the run in progress instead of letting it finish.
    pub now: bool,
    /// Unix milliseconds.
    pub at: u64,
    pub by: By,
    /// The folder the request came from.
    pub from: String,
    /// The flush this stop belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flush_id: Option<String>,
}

/// A pause asked for (`auto timer pause`), as the timer process read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pause {
    /// Unix milliseconds: when it was asked for.
    pub at: u64,
    pub by: By,
    /// The folder it was asked from.
    pub from: String,
}

/// One pause in a timer's life.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Paused {
    /// Unix milliseconds: when the timer paused (after any run in
    /// progress), and when it was resumed (absent while paused).
    pub paused_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumed_at: Option<u64>,
    pub by: By,
}

/// One file the timer's flow depends on, and its hash when it started.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Locked {
    pub path: String,
    pub hash: String,
}

/// A timer, as recorded.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Timer {
    pub kind: String,
    pub id: String,
    pub flow: String,
    pub description: String,
    /// The folder it runs in (and was started from).
    pub cwd: String,
    pub home: String,
    /// The child run's arguments after the flow name (timer options and
    /// report options removed; `--json`, the tag and the cap are added per
    /// run).
    pub args: Vec<String>,
    /// The `--then` flows (locked with the flow).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub then: Vec<String>,
    pub every_s: u64,
    pub delay_s: u64,
    pub times: u32,
    pub lifetime_s: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub if_cmd: Option<String>,
    pub max_failures: u32,
    pub max_cost: f64,
    /// The most one run may spend by the flows' own caps (see
    /// [`super::lock::per_run_cap`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow_max_cost: Option<f64>,
    /// How it was approved (absent: never approved, so never served).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<By>,
    pub created_at: u64,
    pub deadline: u64,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<End>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// The process of the run in progress (the child `auto run`), so a
    /// reader can stop it if the timer process dies mid-run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boot: Option<u64>,
    pub heartbeat_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_at: Option<u64>,
    /// Ticks so far (runs plus ticks `--if` skipped).
    pub ticks: u32,
    pub skipped: u32,
    pub runs: Vec<TimerRun>,
    pub spent: f64,
    /// Some run's cost wasn't reported (an agent that reports none).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cost_partial: bool,
    pub fails_in_a_row: u32,
    pub fingerprint: Vec<Locked>,
    /// Set when a stop or flush was asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<Request>,
    /// Every pause, oldest first; the last one has no `resumed_at` while
    /// the timer is paused.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pauses: Vec<Paused>,
    /// The last `--if`/`--until` command it ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_probe: Option<Probe>,
    /// Writes of the record that failed in a row (the timer process's own
    /// count; never written).
    #[serde(skip)]
    pub write_failures: u32,
    /// Shown only, never written: the heartbeat stopped but the process is
    /// alive (the computer may be asleep).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_responding: bool,
}

impl Timer {
    pub fn active(&self) -> bool {
        self.status != Status::Ended
    }

    /// The tag on every run it starts.
    pub fn tag(&self) -> String {
        super::tag_of(&self.id)
    }

    /// End it now: `reason`, with one line of detail.
    pub fn close(&mut self, reason: EndReason, detail: String, now: u64) {
        self.status = Status::Ended;
        self.next_at = None;
        self.end = Some(End {
            reason,
            at: now,
            detail,
        });
    }

    /// `up to 4 runs, every 15m, within 2h`.
    pub fn schedule_line(&self) -> String {
        let every = if self.every_s > 0 {
            format!(", every {}", super::duration::show(self.every_s))
        } else {
            String::new()
        };
        format!(
            "up to {} run(s){every}, within {}",
            self.times,
            super::duration::show(self.lifetime_s)
        )
    }

    /// Runs left before its count is reached.
    pub fn runs_left(&self) -> u32 {
        self.times.saturating_sub(self.runs.len() as u32)
    }

    /// One line for listings: `waiting · 2 of 6 runs · $0.31 of $2`.
    pub fn state_line(&self) -> String {
        let state = match (&self.end, self.status, self.not_responding) {
            (Some(e), _, _) => format!("ended: {}", e.reason.label()),
            (None, _, true) => "not responding (asleep?)".to_string(),
            (None, Status::Running, _) => "running".to_string(),
            (None, Status::Paused, _) => "paused".to_string(),
            _ => "waiting".to_string(),
        };
        let skipped = if self.skipped > 0 {
            format!(" ({} skipped)", self.skipped)
        } else {
            String::new()
        };
        format!(
            "{state} · {} of {} runs{skipped} · ${} of ${}{}",
            self.runs.len(),
            self.times,
            super::spent_usd(self.spent),
            super::trim_usd(self.max_cost),
            if self.cost_partial { " (partial)" } else { "" }
        )
    }

    /// Started from `here`, or from a folder inside it.
    pub fn belongs_to(&self, here: &Path) -> bool {
        super::inside(Path::new(&self.cwd), here)
    }

    /// `here` is the timer's own folder or a folder inside it: a caller
    /// working there may stop it without asking (stopping only ends
    /// spending). A folder above it (`/`, the home folder) is not.
    pub fn owned_from(&self, here: &Path) -> bool {
        super::inside(here, Path::new(&self.cwd))
    }
}

/// One line of the flush log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flush {
    pub id: String,
    pub at: u64,
    pub by: By,
    pub from: String,
    /// `this folder` or `all`.
    pub scope: String,
    pub now: bool,
    pub timers: Vec<String>,
}

/// What an agent asks of a timer while it works: how many runs are done,
/// passed, failed (and of those, timed out), and left; how much time and
/// money are left; when the next run is; and how it ended.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    /// Always `timer`: what `status`, `stop`, `pause`, `resume` and `wait`
    /// print about a timer (`show` prints the whole record).
    pub kind: &'static str,
    pub id: String,
    pub flow: String,
    pub cwd: String,
    pub status: Status,
    /// Its process is alive but silent (the computer may be asleep).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_responding: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<End>,
    /// The stop or flush asked for (who, when, from where), if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<Request>,
    /// Paused now, and since when (Unix milliseconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused_since: Option<u64>,
    /// Every pause and resume.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pauses: Vec<Paused>,
    pub runs: RunCounts,
    pub time: TimeLeft,
    pub cost: CostLeft,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_run: Option<TimerRun>,
    /// The last `--if`/`--until` command and what came of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_probe: Option<Probe>,
    /// Its schedule: the wait between runs (0: one run) and its lifetime.
    pub every_s: u64,
    pub lifetime_s: u64,
}

/// A timer's runs, counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RunCounts {
    /// Its count (`--times`).
    pub times: u32,
    /// Runs finished.
    pub done: u32,
    pub ok: u32,
    /// Runs that failed, the ones that timed out or were interrupted included.
    pub failed: u32,
    /// Failed runs whose agent step hit its `--timeout`.
    pub timed_out: u32,
    /// Runs a stop request (or the lifetime) interrupted.
    pub interrupted: u32,
    /// Ticks `--if` skipped (no run).
    pub skipped: u32,
    /// Runs left before its count is reached (0 once it ended).
    pub left: u32,
}

/// A timer's time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TimeLeft {
    pub started_at: u64,
    pub deadline: u64,
    /// Seconds of its lifetime left (0 once past it, or ended).
    pub left_s: u64,
    /// Its lifetime ran out (it ended `expired`, or is past its deadline).
    pub expired: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_at: Option<u64>,
    /// Seconds until the next run (0: due now).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_in_s: Option<u64>,
}

/// A timer's money (as the agents reported it).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CostLeft {
    pub spent: f64,
    pub cap: f64,
    pub left: f64,
    /// Some run's agent reports no cost: `spent` leaves it out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
}

impl Timer {
    /// Its [`Summary`] as of `now` (Unix milliseconds).
    pub fn summary(&self, now: u64) -> Summary {
        let count =
            |f: &dyn Fn(&TimerRun) -> bool| self.runs.iter().filter(|r| f(r)).count() as u32;
        let active = self.active();
        // A paused timer has no next run until it is resumed.
        let scheduled = active && self.status != Status::Paused;
        let expired = self
            .end
            .as_ref()
            .is_some_and(|e| e.reason == EndReason::Expired)
            || (active && now >= self.deadline);
        Summary {
            kind: "timer",
            id: self.id.clone(),
            flow: self.flow.clone(),
            cwd: self.cwd.clone(),
            status: self.status,
            not_responding: self.not_responding,
            end: self.end.clone(),
            stop: self.stop.clone(),
            paused_since: (self.status == Status::Paused)
                .then(|| self.pauses.last().map(|p| p.paused_at))
                .flatten(),
            pauses: self.pauses.clone(),
            runs: RunCounts {
                times: self.times,
                done: self.runs.len() as u32,
                ok: count(&|r| r.ok),
                failed: count(&|r| !r.ok),
                timed_out: count(&|r| r.timed_out),
                interrupted: count(&|r| r.interrupted),
                skipped: self.skipped,
                left: if active { self.runs_left() } else { 0 },
            },
            time: TimeLeft {
                started_at: self.created_at,
                deadline: self.deadline,
                left_s: if active {
                    self.deadline.saturating_sub(now) / 1000
                } else {
                    0
                },
                expired,
                next_at: self.next_at.filter(|_| scheduled),
                next_in_s: self
                    .next_at
                    .filter(|_| scheduled)
                    .map(|n| n.saturating_sub(now) / 1000),
            },
            cost: CostLeft {
                spent: self.spent,
                cap: self.max_cost,
                left: (self.max_cost - self.spent).max(0.0),
                partial: self.cost_partial,
            },
            last_run: self.runs.last().cloned(),
            last_probe: self.last_probe.clone(),
            every_s: self.every_s,
            lifetime_s: self.lifetime_s,
        }
    }
}
