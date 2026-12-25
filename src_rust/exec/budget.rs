//! Cost limits: `--max-cost USD` (or `"max_cost"` in a flow or chain).
//!
//! - Only when a cap is set — without one nothing is counted or asked.
//! - Before every paid agent step, the run's spend so far is compared with
//!   the cap. An agent CLI that can stop itself at a cost (Claude Code's
//!   `--max-budget-usd`) is given what is left, so the cap holds inside a
//!   step too; a step stopped there goes on in its conversation while the
//!   run has money left (or the cap is raised), up to three times. With
//!   `--jobs N`, each running step is given what is left, so N steps
//!   together can still go over. Other agents' steps always finish, so a
//!   run can end slightly over its cap.
//! - Reaching the cap in a terminal pauses and asks: raise the cap by the
//!   `--raise-cost` step (or by a typed amount), or stop. Without a
//!   terminal (CI, agents, `--json`) it stops.
//! - Stopping fails the remaining work with "cost limit reached" (no
//!   retries or fallback after that); a chain can be resumed later with a
//!   higher cap.
//! - Cost comes from what the agent CLI reports ([`Brand::reports_cost`]:
//!   Claude Code only; Gemini and Codex report tokens without a price). An
//!   agent that reports none can't be counted — auto says so before the
//!   run (and in `--dry-run`) rather than pretend.
//!
//! [`Brand::reports_cost`]: crate::brands::Brand::reports_cost

use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

use crate::term;
use crate::usage::Usage;

/// The budget for a run: the cap from `--max-cost` (else the flow's
/// `max_cost`); `None` when there is no cap. `--raise-cost` needs a cap.
pub fn from_options(
    max_cost: Option<f64>,
    flow_max_cost: Option<f64>,
    raise_cost: Option<f64>,
    quiet: bool,
) -> anyhow::Result<Option<Arc<Budget>>> {
    match (max_cost.or(flow_max_cost), raise_cost) {
        (Some(cap), _) if !(cap > 0.0 && cap.is_finite()) => {
            anyhow::bail!("a cost cap must be more than $0 (got {cap})")
        }
        (Some(cap), raise) => Ok(Some(Budget::new(cap, raise, quiet))),
        (None, Some(_)) => {
            anyhow::bail!("--raise-cost only applies with a cost cap — add --max-cost")
        }
        (None, None) => Ok(None),
    }
}

/// A run's spending cap, shared by every unit, attempt and chain link.
#[derive(Debug)]
pub struct Budget {
    state: Mutex<State>,
    /// How much "yes" raises the cap by (default: the original cap).
    raise: f64,
    /// Ask before stopping (a person is at the terminal).
    interactive: bool,
}

#[derive(Debug)]
struct State {
    cap: f64,
    spent: f64,
    stopped: bool,
    /// Agents already reported as not telling their cost.
    unpriced: HashSet<String>,
}

impl Budget {
    /// A cap of `cap` USD; `raise` is the step offered when it's reached.
    /// `quiet` (JSON output) means nobody can be asked.
    pub fn new(cap: f64, raise: Option<f64>, quiet: bool) -> Arc<Budget> {
        let interactive = !quiet && crate::term::interactive();
        Arc::new(Budget {
            state: Mutex::new(State {
                cap,
                spent: 0.0,
                stopped: false,
                unpriced: HashSet::new(),
            }),
            raise: raise.filter(|r| *r > 0.0).unwrap_or(cap),
            interactive,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What is left of the cap (never below zero).
    pub fn remaining(&self) -> f64 {
        let s = self.lock();
        (s.cap - s.spent).max(0.0)
    }

    /// Stop the run for its cost (no more steps, retries or fallbacks).
    pub fn stop(&self) {
        self.lock().stopped = true;
    }

    /// Has the run been stopped for its cost?
    pub fn stopped(&self) -> bool {
        self.lock().stopped
    }

    /// Count a finished step's cost (an agent that reports none is said
    /// once: `--max-cost` can't count it).
    pub fn add(&self, usage: &Usage, brand: &str) {
        let mut s = self.lock();
        match usage.cost_usd {
            Some(cost) => s.spent += cost,
            None => {
                if s.unpriced.insert(brand.to_string()) {
                    term::warn(&format!(
                        "{brand} doesn't report what a run costs — --max-cost can't count its steps"
                    ));
                }
            }
        }
    }

    /// A step of `brand`, an agent that reports its cost, was stopped
    /// before it could (timed out or killed): its spend is unknown, but no
    /// more than the in-step cap it was given (`given`), so it counts as
    /// that much. Without one (a CLI that can't stop itself at a cost),
    /// nothing can be counted, and auto says so.
    pub fn charge_unreported(&self, brand: &str, given: Option<f64>, timed_out: bool) {
        let how = if timed_out { "timed out" } else { "was killed" };
        let mut s = self.lock();
        match given.filter(|g| g.is_finite() && *g > 0.0) {
            Some(amount) => {
                s.spent += amount;
                term::warn(&format!(
                    "a {brand} step {how} before it reported its cost: --max-cost counts it as the ${} it was allowed to spend",
                    usd(amount)
                ));
            }
            None => term::warn(&format!(
                "a {brand} step {how} before it reported its cost: --max-cost couldn't count it"
            )),
        }
    }

    /// `brand` reports no cost, and the run already said so (at its start):
    /// don't say it again after its first step.
    pub fn said_unpriced(&self, brand: &str) {
        self.lock().unpriced.insert(brand.to_string());
    }

    /// May the next paid step start? `Err` explains why not. Asks the user
    /// (under `print_lock`, so parallel units ask one at a time).
    pub fn admit(&self, print_lock: &Mutex<()>) -> Result<(), String> {
        let _guard = print_lock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let (spent, cap, stopped) = {
                let s = self.lock();
                (s.spent, s.cap, s.stopped)
            };
            let reason = format!(
                "cost limit reached: ${} spent of the ${} cap (--max-cost)",
                usd(spent),
                usd(cap)
            );
            if stopped {
                return Err(reason);
            }
            if spent < cap {
                return Ok(());
            }
            let raise_by = if self.interactive {
                ask(spent, cap, self.raise)
            } else {
                None
            };
            let mut s = self.lock();
            match raise_by {
                Some(more) => s.cap += more,
                None => {
                    s.stopped = true;
                    return Err(reason);
                }
            }
        }
    }
}

/// Ask whether to raise the cap. `Some(amount)` to go on, `None` to stop.
fn ask(spent: f64, cap: f64, step: f64) -> Option<f64> {
    eprint!(
        "\n{} cost limit: this run has spent ${} of its ${} cap.\n  raise it by ${} to ${}? [y = yes, an amount, or n = stop] ",
        term::accent("◆"),
        usd(spent),
        usd(cap),
        usd(step),
        usd(cap + step)
    );
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer).ok()?;
    parse_answer(&answer, step)
}

/// Dollars for a cost message: `1.25`, or up to four decimals under 10
/// cents (`0.0046`, `0.005`), so a small cap doesn't read "$0.00 spent of
/// the $0.01 cap".
pub fn usd(v: f64) -> String {
    if !(v > 0.0 && v < 0.1) {
        return format!("{v:.2}");
    }
    let mut s = format!("{v:.4}");
    while s.ends_with('0') && s.len() > "0.00".len() {
        s.pop();
    }
    s
}

/// `y` → the default step; `2.5` or `$2.5` → that amount; anything else → stop.
fn parse_answer(answer: &str, step: f64) -> Option<f64> {
    let a = answer.trim().trim_start_matches('$').to_lowercase();
    match a.as_str() {
        "y" | "yes" => Some(step),
        _ => a.parse::<f64>().ok().filter(|v| *v > 0.0 && v.is_finite()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget(cap: f64) -> Arc<Budget> {
        Arc::new(Budget {
            state: Mutex::new(State {
                cap,
                spent: 0.0,
                stopped: false,
                unpriced: HashSet::new(),
            }),
            raise: cap,
            interactive: false,
        })
    }

    #[test]
    fn stops_once_the_cap_is_reached() {
        let lock = Mutex::new(());
        let b = budget(1.0);
        assert!(b.admit(&lock).is_ok());
        b.add(
            &Usage {
                cost_usd: Some(0.6),
                ..Usage::default()
            },
            "claude",
        );
        assert!(b.admit(&lock).is_ok(), "under the cap");
        b.add(
            &Usage {
                cost_usd: Some(0.5),
                ..Usage::default()
            },
            "claude",
        );
        let why = b.admit(&lock).unwrap_err();
        assert!(why.contains("$1.10 spent of the $1.00 cap"), "{why}");
        // Once stopped, stays stopped (no retries or fallback after it).
        assert!(b.admit(&lock).is_err());
    }

    #[test]
    fn small_caps_and_spends_read_with_their_cents() {
        let lock = Mutex::new(());
        let b = budget(0.005);
        b.add(
            &Usage {
                cost_usd: Some(0.0046),
                ..Usage::default()
            },
            "claude",
        );
        assert!(b.admit(&lock).is_ok());
        b.add(
            &Usage {
                cost_usd: Some(0.0012),
                ..Usage::default()
            },
            "claude",
        );
        let why = b.admit(&lock).unwrap_err();
        assert!(why.contains("$0.0058 spent of the $0.005 cap"), "{why}");
        assert_eq!(usd(2.0), "2.00");
        assert_eq!(usd(0.1), "0.10");
        assert_eq!(usd(0.04), "0.04");
        assert_eq!(usd(0.0), "0.00");
    }

    #[test]
    fn answers_raise_or_stop() {
        assert_eq!(parse_answer("y\n", 2.0), Some(2.0));
        assert_eq!(parse_answer("$1.5", 2.0), Some(1.5));
        assert_eq!(parse_answer("n", 2.0), None);
        assert_eq!(parse_answer("", 2.0), None);
        assert_eq!(parse_answer("-3", 2.0), None);
    }
}
