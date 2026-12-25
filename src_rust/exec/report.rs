//! Results of a flow run: serialisable for `--json` / `--report`, printable
//! as a terminal summary, and renderable as Markdown for CI job summaries.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::term;
use crate::usage::Usage;

/// One agent invocation (one prompt step).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StepReport {
    pub label: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(skip_serializing_if = "is_false")]
    pub timed_out: bool,
    /// A hard note (`auto note --hard`) stopped the agent here; the step
    /// went on with the note, so this is not a failure.
    #[serde(skip_serializing_if = "is_false")]
    pub stopped_for_note: bool,
    /// The agent's CLI stopped itself at the run's cost cap; the cap was
    /// raised and the step went on in the same conversation, so this is not
    /// a failure (when the cap wasn't raised, the attempt failed instead).
    #[serde(skip_serializing_if = "is_false")]
    pub stopped_for_cost: bool,
    pub duration_ms: u64,
    /// The model the step asked for (flow, `--model` or the agent's
    /// settings); none: the agent CLI's own default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Usage::is_empty")]
    pub usage: Usage,
    /// The agent's final message (captured runs only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// End of stderr when the step failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The agent conversation this step ran in, and how to get back in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// What the conversation has cost in all, as the agent CLI reported it,
    /// when that includes earlier steps: Claude Code's cost for a resumed
    /// conversation counts the conversation it continued. `usage.cost_usd`
    /// is this step's own share.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_cost_usd: Option<f64>,
    /// The tokens every agent in the conversation (subagents included) has
    /// used in all, as the agent CLI reported them (Claude Code's
    /// `modelUsage`), when that includes earlier steps; `usage`'s tokens are
    /// this step's own share. Set only for a step that continued a
    /// conversation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_tokens: Option<Usage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    /// Tool calls the agent was refused because they needed an approval a
    /// headless run can't give (add them to the flow's `allow_commands`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub denied: Vec<String>,
}

/// The `--check` command after a successful attempt.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckReport {
    pub command: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// The end of the output (all of it when short).
    pub output: String,
    /// The whole output's size, when `output` is only its end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<OutputSize>,
    /// The first line reporting a failure before the end `output` shows
    /// (`line N: …`), when the output is longer than that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_failure: Option<String>,
    /// The lines after `first_failure` (at most 10, 800 characters): the
    /// compiler error's location, the failed test's assertion.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_context: Option<String>,
    /// A failed check's whole output, saved in the work folder for the
    /// retry (and the person) to search, when `output` is only its end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    /// The whole output, until it is saved (never recorded).
    #[serde(skip)]
    pub full: Option<String>,
}

/// How long a check's output was.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputSize {
    pub bytes: u64,
    pub lines: usize,
}

impl OutputSize {
    /// "84 KB in 2,100 lines".
    pub fn text(&self) -> String {
        let b = self.bytes;
        let size = if b < 1024 {
            format!("{b} bytes")
        } else if b < 1024 * 1024 {
            format!("{} KB", b.div_ceil(1024))
        } else {
            format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
        };
        let digits = self.lines.to_string();
        let mut lines = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                lines.push(',');
            }
            lines.push(c);
        }
        format!("{size} in {lines} lines")
    }
}

/// One try of the whole flow with one brand.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Attempt {
    pub brand: String,
    pub attempt: u32,
    pub ok: bool,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub steps: Vec<StepReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<CheckReport>,
    /// `auto resume --recheck`: no agent ran; the files were checked as
    /// they are (the check, `outputs` and `must_edit`).
    #[serde(skip_serializing_if = "is_false")]
    pub rechecked: bool,
    /// Files the attempt changed in read-only folders its agent's CLI
    /// can't keep read-only (checked after the steps; at most 200).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub read_only_changed: Vec<String>,
}

/// What [`UnitReport::failure`] says when a failed unit's attempts hold no
/// reason (possible only in records written by older versions).
pub const UNKNOWN_FAILURE: &str = "failed";

/// One unit of work: the flow over one target (`--each`) or all targets.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UnitReport {
    pub targets: Vec<String>,
    pub ok: bool,
    /// The brand that succeeded (or the last one tried).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Usage::is_empty")]
    pub usage: Usage,
    /// Why the unit failed, in short ([`UnitReport::failure`]), on failed
    /// units only, so readers of the JSON don't have to dig for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub attempts: Vec<Attempt>,
    /// Kept from the run `auto resume` continued: it succeeded there, so it
    /// wasn't run (or paid for) again.
    #[serde(skip_serializing_if = "is_false")]
    pub reused: bool,
}

impl UnitReport {
    /// The command that reopens this unit's last agent conversation.
    pub fn resume(&self) -> Option<&str> {
        self.attempts
            .iter()
            .rev()
            .flat_map(|a| a.steps.iter().rev())
            .find_map(|s| s.resume.as_deref())
    }

    /// Every tool call refused for want of an approval, across attempts.
    pub fn denied(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for d in self
            .attempts
            .iter()
            .flat_map(|a| &a.steps)
            .flat_map(|s| &s.denied)
        {
            if !out.contains(&d.as_str()) {
                out.push(d);
            }
        }
        out
    }

    /// Final message of the successful attempt's last step, if captured.
    pub fn output(&self) -> Option<&str> {
        self.attempts
            .iter()
            .rev()
            .find(|a| a.ok)?
            .steps
            .last()?
            .output
            .as_deref()
    }

    /// Short reason for a failed unit. Falls back to [`UNKNOWN_FAILURE`]
    /// only when the attempts hold no reason at all (old records).
    pub fn failure(&self) -> String {
        let Some(last) = self.decisive_attempt() else {
            return "no agent was started".into();
        };
        // A fallback agent that couldn't even start (not installed) is
        // said after the failure that sent the unit to it, not instead.
        let then = self
            .attempts
            .last()
            .filter(|a| !std::ptr::eq(*a, last))
            .and_then(|a| a.error.as_deref())
            .map(|e| format!(" (then: {e})"))
            .unwrap_or_default();
        format!("{}{then}", Self::reason(last))
    }

    /// The attempt that decided the unit: the last one that ran an agent
    /// or a check. A fallback agent that isn't installed adds an attempt
    /// with neither, which must not hide why the real one failed.
    pub fn decisive_attempt(&self) -> Option<&Attempt> {
        self.attempts
            .iter()
            .rev()
            .find(|a| !a.steps.is_empty() || a.check.is_some())
            .or_else(|| self.attempts.last())
    }

    fn reason(last: &Attempt) -> String {
        if let Some(e) = &last.error {
            return e.clone();
        }
        if let Some(c) = last.check.as_ref().filter(|c| !c.ok) {
            // The last line of output is usually the reason.
            let why = c
                .output
                .lines()
                .rev()
                .map(str::trim)
                .find(|l| !l.is_empty());
            return match why {
                Some(line) => format!("check `{}` failed: {line}", c.command),
                None => format!("check `{}` failed", c.command),
            };
        }
        last.steps
            .iter()
            .find(|s| !s.ok && !s.stopped_for_note && !s.stopped_for_cost)
            .and_then(|s| s.error.clone())
            .unwrap_or_else(|| UNKNOWN_FAILURE.into())
    }
}

/// " · 3 tool calls refused" (in 2 of 5 runs), or nothing.
pub fn refused_text(t: &Totals) -> String {
    match (t.refused, t.refused_units) {
        (0, _) => String::new(),
        (n, u) if t.units > 1 => format!(
            " · {n} tool call{} refused (in {u} of {} runs)",
            if n == 1 { "" } else { "s" },
            t.units
        ),
        (n, _) => format!(" · {n} tool call{} refused", if n == 1 { "" } else { "s" }),
    }
}

/// Totals across all units.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Totals {
    pub units: usize,
    pub ok: usize,
    pub failed: usize,
    /// Tool calls the agents were refused for want of an approval (each
    /// unit's repeats counted once). Only Claude Code reports them.
    #[serde(skip_serializing_if = "is_zero")]
    pub refused: usize,
    /// Units with at least one refused tool call.
    #[serde(skip_serializing_if = "is_zero")]
    pub refused_units: usize,
    #[serde(skip_serializing_if = "Usage::is_empty")]
    pub usage: Usage,
    /// `usage.cost_usd` leaves out steps whose agent reported no cost
    /// ([`uncosted`]): the run cost more than it says.
    #[serde(skip_serializing_if = "is_false")]
    pub cost_partial: bool,
}

/// The agents (ids) of steps that ran to an exit in `units` without
/// reporting a cost (Copilot, custom agents; Gemini and Codex report
/// tokens only), or that timed out before they could (Claude Code prints
/// its cost when it ends), in the order they first appear. Kept units ran
/// in an earlier run. A step a note stopped is left out: the step that
/// continued it reports the conversation's cost, its part included.
pub fn uncosted<'a>(units: impl IntoIterator<Item = &'a UnitReport>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in units
        .into_iter()
        .filter(|u| !u.reused)
        .flat_map(|u| &u.attempts)
    {
        let unpriced = a.steps.iter().any(|s| {
            (s.exit_code.is_some() || s.timed_out)
                && s.usage.cost_usd.is_none()
                && !s.stopped_for_note
        });
        if unpriced && !out.contains(&a.brand) {
            out.push(a.brand.clone());
        }
    }
    out
}

/// " (partial: copilot reports no cost)", or nothing. An agent that does
/// report its cost is in the list because a step of it didn't get to
/// (it timed out): " (partial: claude didn't report every step's cost)".
pub fn partial_text(brands: &[String]) -> String {
    let config = crate::config::Config::default();
    let (some, none): (Vec<&String>, Vec<&String>) = brands
        .iter()
        .partition(|b| crate::brands::find(&config, b).is_some_and(|brand| brand.reports_cost()));
    let join = |list: &[&String]| {
        list.iter()
            .map(|b| b.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut parts = Vec::new();
    match none.as_slice() {
        [] => {}
        [one] => parts.push(format!("{one} reports no cost")),
        many => parts.push(format!("{} report no cost", join(many))),
    }
    if !some.is_empty() {
        parts.push(format!("{} didn't report every step's cost", join(&some)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" (partial: {})", parts.join("; "))
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)]
pub(crate) fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The whole run.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    /// `"flow"`; a chain's report says `"chain"`. Both reports share
    /// `kind`, `id`, `status`, `ok`, `reason`, `totals` and `resume`.
    pub kind: &'static str,
    pub flow: String,
    /// The run's `--tag`s.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The run's id in the run history (when history is on); the same as
    /// `run_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// `"done"` or `"error"`, the values of the run history's record.
    pub status: &'static str,
    pub ok: bool,
    /// On a failed run: why, on one line (as `failure_summary`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub duration_ms: u64,
    pub totals: Totals,
    pub units: Vec<UnitReport>,
    /// The run's id in the run history (when history is on).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    /// On a failed run: the command that continues it, keeping the units
    /// that worked (`auto resume <id>`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    /// The run this one continued (`auto resume`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumed_from: Option<String>,
    /// Notes added while it ran (`auto note`), with where they went.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub live_notes: Vec<crate::notes::Note>,
    /// What didn't go as asked but didn't stop the run: a captured run's
    /// plan warnings (a placeholder nothing fills, a folder not shared),
    /// and for `auto resume --continue` the units that started fresh
    /// instead, and why.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl Report {
    pub fn new(flow: &str, units: Vec<UnitReport>, elapsed: Duration) -> Report {
        // Kept units were paid for by the run they came from.
        let usage = units
            .iter()
            .filter(|u| !u.reused)
            .fold(Usage::default(), |acc, u| acc.add(u.usage));
        let ok = units.iter().filter(|u| u.ok).count();
        let refused: Vec<usize> = units
            .iter()
            .filter(|u| !u.reused)
            .map(|u| u.denied().len())
            .filter(|&n| n > 0)
            .collect();
        let mut report = Report {
            kind: "flow",
            id: None,
            status: if ok == units.len() { "done" } else { "error" },
            reason: None,
            tags: vec![],
            flow: flow.to_string(),
            ok: ok == units.len(),
            duration_ms: ms(elapsed),
            totals: Totals {
                units: units.len(),
                ok,
                failed: units.len() - ok,
                refused: refused.iter().sum(),
                refused_units: refused.len(),
                cost_partial: usage.cost_usd.is_some() && !uncosted(&units).is_empty(),
                usage,
            },
            units,
            run_id: None,
            resume: None,
            resumed_from: None,
            live_notes: Vec::new(),
            warnings: Vec::new(),
        };
        report.reason = report.failure_summary();
        report
    }

    /// Tokens, cache and cost, saying when the cost leaves steps out.
    fn usage_line(&self) -> String {
        let mut text = usage_text(&self.totals.usage);
        if self.totals.cost_partial {
            text.push_str(&partial_text(&uncosted(&self.units)));
        }
        text
    }

    /// Set the run's history id (`id` and `run_id`).
    pub fn set_id(&mut self, id: Option<String>) {
        self.id.clone_from(&id);
        self.run_id = id;
    }

    /// Why the run failed, on one line: how many units failed and the first
    /// failed unit's reason (preferring one the cost cap didn't cause, since
    /// the cap is reported on its own). `None` when the run succeeded.
    pub fn failure_summary(&self) -> Option<String> {
        if self.ok {
            return None;
        }
        let head = format!(
            "{} of {} runs failed",
            self.totals.failed, self.totals.units
        );
        let failed: Vec<(&UnitReport, String)> = self
            .units
            .iter()
            .filter(|u| !u.ok)
            .map(|u| (u, u.reason.clone().unwrap_or_else(|| u.failure())))
            .collect();
        let first = failed
            .iter()
            .find(|(_, why)| !why.contains("cost limit reached"))
            .or(failed.first());
        let Some((u, why)) = first else {
            return Some(head);
        };
        let why = one_line(why, 240);
        Some(if self.totals.units == 1 || u.targets.is_empty() {
            format!("{head}: {why}")
        } else {
            format!("{head}; {}: {why}", short_targets(&u.targets))
        })
    }

    /// One-line status per unit plus totals, for the terminal (stderr).
    pub fn print_summary(&self) {
        if self.units.len() > 1 || !self.ok {
            eprintln!();
            for u in &self.units {
                let what = if u.targets.is_empty() {
                    "(no targets)".to_string()
                } else {
                    short_targets(&u.targets)
                };
                let brand = u.brand.as_deref().unwrap_or("—");
                if u.reused {
                    eprintln!(
                        "  {} {what}  {}",
                        term::green("✓"),
                        term::muted("kept from the earlier run")
                    );
                } else if u.ok && u.attempts.iter().all(|a| a.rechecked) {
                    eprintln!(
                        "  {} {what}  {}",
                        term::green("✓"),
                        term::muted("rechecked, no agent")
                    );
                } else if u.ok {
                    let refused = match u.denied().len() {
                        0 => String::new(),
                        n => format!(" · {n} refused"),
                    };
                    eprintln!(
                        "  {} {what}  {}",
                        term::green("✓"),
                        term::muted(&format!("{brand} · {}{refused}", secs(u.duration_ms)))
                    );
                } else {
                    eprintln!("  {} {what}  {}", term::red("✗"), term::muted(&u.failure()));
                }
            }
        }
        let usage = self.usage_line();
        let kept = self.units.iter().filter(|u| u.reused).count();
        let line = format!(
            "{} of {} ok{}{} · {}{}",
            self.totals.ok,
            self.totals.units,
            if kept > 0 {
                format!(" ({kept} kept)")
            } else {
                String::new()
            },
            refused_text(&self.totals),
            secs(self.duration_ms),
            if usage.is_empty() {
                String::new()
            } else {
                format!(" · {usage}")
            }
        );
        let mark = if self.ok {
            term::green("✓")
        } else {
            term::red("✗")
        };
        eprintln!(
            "\n{mark} {} {}",
            term::silver(&self.flow),
            term::muted(&line)
        );
        // The way back into each agent conversation (never lose it).
        let lines: Vec<&str> = self.units.iter().filter_map(UnitReport::resume).collect();
        match lines.as_slice() {
            [] => {}
            [one] => eprintln!("  {} {one}", term::muted("conversation:")),
            many => {
                eprintln!("  {}", term::muted("conversations:"));
                for l in many.iter().take(5) {
                    eprintln!("    {l}");
                }
            }
        }
    }

    /// GitHub-flavoured Markdown for CI job summaries.
    pub fn markdown(&self) -> String {
        let mut md = format!(
            "### {} auto · `{}`\n\n**{} of {} ok**{} · {}{}\n\n",
            if self.ok { "✅" } else { "❌" },
            self.flow,
            self.totals.ok,
            self.totals.units,
            refused_text(&self.totals),
            secs(self.duration_ms),
            match self.usage_line() {
                u if u.is_empty() => String::new(),
                u => format!(" · {u}"),
            }
        );
        md.push_str("| | Targets | Agent | Time | Tokens in / out | Cost | Note |\n|---|---|---|---|---|---|---|\n");
        for u in &self.units {
            md.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} |\n",
                if u.ok { "✅" } else { "❌" },
                short_targets(&u.targets).replace('|', "\\|"),
                u.brand.as_deref().unwrap_or("—"),
                secs(u.duration_ms),
                tokens(&u.usage),
                cost(&u.usage),
                if !u.ok {
                    u.failure().replace('|', "\\|").replace('\n', " ")
                } else if u.denied().is_empty() {
                    String::new()
                } else {
                    format!("blocked: {}", u.denied().join(", "))
                        .replace('|', "\\|")
                        .replace('\n', " ")
                },
            ));
        }
        md
    }
}

pub fn ms(d: Duration) -> u64 {
    d.as_millis() as u64
}

pub fn secs(ms: u64) -> String {
    format!("{:.1}s", ms as f64 / 1000.0)
}

pub fn tokens(u: &Usage) -> String {
    match (u.input_tokens, u.output_tokens) {
        (None, None) => "—".into(),
        (i, o) => format!(
            "{} / {}",
            i.map_or("?".into(), compact),
            o.map_or("?".into(), compact)
        ),
    }
}

/// "cache 9.8k read, 1.2k written": what part of the input the provider's
/// prompt cache served, and what it had to write (the costlier part).
pub fn cache_text(u: &Usage) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(r) = u.cache_read_tokens {
        parts.push(format!("{} read", compact(r)));
    }
    if let Some(w) = u.cache_write_tokens {
        parts.push(format!("{} written", compact(w)));
    }
    (!parts.is_empty()).then(|| format!("cache {}", parts.join(", ")))
}

pub fn cost(u: &Usage) -> String {
    u.cost_usd.map_or("—".into(), |c| format!("${c:.4}"))
}

pub fn usage_text(u: &Usage) -> String {
    let mut parts = Vec::new();
    if u.input_tokens.is_some() || u.output_tokens.is_some() {
        parts.push(format!("{} tokens", tokens(u)));
    }
    if let Some(c) = cache_text(u) {
        parts.push(c);
    }
    if let Some(c) = u.cost_usd {
        parts.push(format!("${c:.4}"));
    }
    parts.join(" · ")
}

/// 12345 → "12.3k".
fn compact(n: u64) -> String {
    if n >= 10_000 {
        let k = format!("{:.1}", n as f64 / 1000.0);
        format!("{}k", k.strip_suffix(".0").unwrap_or(&k))
    } else {
        n.to_string()
    }
}

/// Up to two target names, then "+N more".
/// `text` on one line (whitespace collapsed), cut to `max` characters.
pub fn one_line(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let cut: String = flat.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

fn short_targets(targets: &[String]) -> String {
    let names: Vec<String> = targets
        .iter()
        .map(|t| {
            std::path::Path::new(t)
                .file_name()
                .map_or(t.clone(), |n| n.to_string_lossy().into_owned())
        })
        .collect();
    match names.len() {
        0 => "—".into(),
        1 | 2 => names.join(", "),
        n => format!("{}, {} +{} more", names[0], names[1], n - 2),
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(ok: bool, cost: f64) -> UnitReport {
        UnitReport {
            targets: vec!["/x/a.md".into()],
            ok,
            brand: Some("claude".into()),
            duration_ms: 1500,
            usage: Usage {
                input_tokens: Some(100),
                output_tokens: Some(20),
                cost_usd: Some(cost),
                ..Usage::default()
            },
            reason: None,
            reused: false,
            attempts: vec![],
        }
    }

    #[test]
    fn totals_and_markdown() {
        let r = Report::new(
            "f",
            vec![unit(true, 0.01), unit(false, 0.02)],
            Duration::from_secs(3),
        );
        assert!(!r.ok);
        assert_eq!((r.totals.ok, r.totals.failed), (1, 1));
        assert_eq!(r.totals.usage.input_tokens, Some(200));
        let md = r.markdown();
        assert!(md.contains("**1 of 2 ok**"));
        assert!(md.contains("| ✅ | a.md | claude | 1.5s | 100 / 20 | $0.0100 |"));
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["totals"]["failed"], 1);
    }

    /// A unit whose one step ran with `brand` and `model`, costing `cost`.
    fn ran(brand: &str, model: Option<&str>, cost: Option<f64>) -> UnitReport {
        let usage = Usage {
            cost_usd: cost,
            input_tokens: Some(10),
            ..Usage::default()
        };
        UnitReport {
            ok: true,
            brand: Some(brand.into()),
            usage,
            attempts: vec![Attempt {
                brand: brand.into(),
                attempt: 1,
                ok: true,
                steps: vec![StepReport {
                    ok: true,
                    exit_code: Some(0),
                    model: model.map(str::to_string),
                    usage,
                    ..StepReport::default()
                }],
                ..Attempt::default()
            }],
            ..UnitReport::default()
        }
    }

    #[test]
    fn a_cost_that_leaves_out_steps_is_marked_partial() {
        let mixed = Report::new(
            "f",
            vec![
                ran("claude", Some("opus"), Some(0.5)),
                ran("copilot", None, None),
            ],
            Duration::ZERO,
        );
        assert!(mixed.totals.cost_partial);
        assert_eq!(
            mixed.usage_line(),
            "20 / ? tokens · $0.5000 (partial: copilot reports no cost)"
        );
        let json = serde_json::to_value(&mixed).unwrap();
        assert_eq!(json["totals"]["cost_partial"], true);
        assert_eq!(json["units"][0]["attempts"][0]["steps"][0]["model"], "opus");
        assert!(json["units"][1]["attempts"][0]["steps"][0]
            .get("model")
            .is_none());
        // A Claude Code step that timed out before it printed its cost.
        let mut timed_out = ran("claude", None, None);
        timed_out.attempts[0].steps[0].exit_code = None;
        timed_out.attempts[0].steps[0].timed_out = true;
        let r = Report::new(
            "f",
            vec![ran("claude", None, Some(0.5)), timed_out],
            Duration::ZERO,
        );
        assert!(r.totals.cost_partial);
        assert_eq!(
            r.usage_line(),
            "20 / ? tokens · $0.5000 (partial: claude didn't report every step's cost)"
        );
        // Every step priced, or none: nothing partial to say.
        for units in [
            vec![ran("claude", None, Some(0.1))],
            vec![ran("gemini", None, None)],
        ] {
            let r = Report::new("f", units, Duration::ZERO);
            assert!(!r.totals.cost_partial);
            let json = serde_json::to_value(&r).unwrap();
            assert!(json["totals"].get("cost_partial").is_none());
        }
    }

    /// A failed unit whose (only) attempt failed with `error`.
    fn failed(target: &str, error: &str) -> UnitReport {
        let mut u = unit(false, 0.0);
        u.targets = vec![target.into()];
        u.attempts = vec![Attempt {
            brand: "claude".into(),
            attempt: 1,
            ok: false,
            duration_ms: 1,
            error: Some(error.into()),
            steps: vec![],
            check: None,
            rechecked: false,
            read_only_changed: Vec::new(),
        }];
        u
    }

    #[test]
    fn a_failed_run_says_why() {
        let one = Report::new(
            "f",
            vec![failed("/x/a.md", "exit code 1:\n  boom\n")],
            Duration::ZERO,
        );
        assert_eq!(
            one.failure_summary().as_deref(),
            Some("1 of 1 runs failed: exit code 1: boom")
        );

        // Several units: name the one the reason belongs to, and prefer a
        // reason the cost cap didn't cause (the cap is reported on its own).
        let many = Report::new(
            "f",
            vec![
                unit(true, 0.0),
                failed(
                    "/x/b.md",
                    "cost limit reached: $1.00 spent of the $1.00 cap",
                ),
                failed("/x/c.md", "no target file was changed"),
            ],
            Duration::ZERO,
        );
        assert_eq!(
            many.failure_summary().as_deref(),
            Some("2 of 3 runs failed; c.md: no target file was changed")
        );

        let ok = Report::new("f", vec![unit(true, 0.0)], Duration::ZERO);
        assert_eq!(ok.failure_summary(), None);
    }

    #[test]
    fn one_line_collapses_and_cuts() {
        assert_eq!(one_line("a\n  b\tc ", 10), "a b c");
        assert_eq!(one_line("abcdefghij", 5), "abcd…");
        assert_eq!(one_line("ééééé", 5), "ééééé");
    }
}
