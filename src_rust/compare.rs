//! `auto compare`: run one flow on several agents side by side and compare
//! quality, cost and time.
//!
//! Each agent works on its **own copy** of the target files (kept under
//! `auto-compare/<flow>-<time>/<agent>/` for inspection), so results never
//! clobber each other or the originals. Quality signals:
//! - what changed (files, lines added/removed),
//! - an optional `--check` command (tests, lint) per result,
//! - an optional `--judge` agent scoring every result 1–10 — results are
//!   shown to the judge anonymised as "Candidate A, B, …" to avoid bias.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::Serialize;

use crate::brands;
use crate::catalog::{self, Catalog, Flow};
use crate::compose::{self, RunOptions};
use crate::config::Workspace;
use crate::exec::{self, report, ExecOptions, Observer};
use crate::term;
use crate::usage::{find_json_object, Usage};

/// Default folder (under the current folder) for comparison results.
const OUTPUT_DIR: &str = "auto-compare";

/// Options for one comparison.
#[derive(Debug, Clone, Default)]
pub struct CompareOptions {
    pub brands: Vec<String>,
    pub paths: Vec<String>,
    pub vars: Vec<(String, String)>,
    pub check: Option<String>,
    pub judge: Option<String>,
    pub timeout: Option<Duration>,
    pub keep: Option<PathBuf>,
    /// `--max-cost` (else the flow's `max_cost`): the cap of the whole
    /// comparison, every agent and the judge.
    pub max_cost: Option<f64>,
    /// `--dry-run`: each agent's plan, nothing run.
    pub dry_run: bool,
    /// The cap's budget, shared by every agent (set by the handler).
    pub budget: Option<std::sync::Arc<exec::budget::Budget>>,
}

/// One agent's result.
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub brand: String,
    pub ok: bool,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Usage::is_empty")]
    pub usage: Usage,
    pub files_changed: usize,
    pub lines_added: usize,
    pub lines_removed: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_ok: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Where this agent's copy of the files lives.
    pub dir: PathBuf,
}

/// The whole comparison.
#[derive(Debug, Clone, Serialize)]
pub struct Comparison {
    pub flow: String,
    pub dir: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub judge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best: Option<String>,
    pub entries: Vec<Entry>,
    /// Tokens and cost of the judge's own call (part of the run's spend).
    #[serde(skip_serializing_if = "Usage::is_empty")]
    pub judge_usage: Usage,
}

/// Run the comparison.
/// `observer` sees one unit per agent (index = the agent's position).
pub fn compare(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    opts: &CompareOptions,
    observer: &dyn Observer,
) -> Result<Comparison> {
    if flow.is_chain() {
        bail!("compare runs one flow on several agents; {} is a chain — compare its flows one at a time", flow.name);
    }
    if opts.brands.len() < 2 {
        bail!("compare needs at least two agents, e.g. --brands claude,gemini");
    }
    let mut brand_ids = Vec::new();
    for b in &opts.brands {
        let brand = brands::find(&ws.config, b).with_context(|| format!("unknown brand '{b}'"))?;
        if !brand_ids.contains(&brand.id().to_string()) {
            brand_ids.push(brand.id().to_string());
        }
    }

    let cwd = std::env::current_dir().context("reading current directory")?;
    let patterns = if opts.paths.is_empty() {
        &flow.files
    } else {
        &opts.paths
    };
    let mut warnings = Vec::new();
    // Results of earlier comparisons are never targets themselves.
    let originals: Vec<PathBuf> = compose::resolve_targets(&cwd, patterns, &mut warnings)?
        .into_iter()
        .filter(|p| !p.components().any(|c| c.as_os_str() == OUTPUT_DIR))
        .collect();
    for w in &warnings {
        term::warn(w);
    }
    let root = opts.keep.clone().unwrap_or_else(|| {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        cwd.join(OUTPUT_DIR).join(format!("{}-{stamp}", flow.name))
    });

    // Give every agent its own copy of the targets.
    let mut workspaces = Vec::new();
    for id in &brand_ids {
        let dir = root.join(id);
        let copies = copy_targets(&cwd, &originals, &dir, &root)?;
        workspaces.push((id.clone(), dir, copies));
    }
    term::dim(&format!(
        "Comparing {} on {} — results kept in {}",
        flow.name,
        brand_ids.join(", "),
        root.display()
    ));

    // Run all agents in parallel (threads borrow the shared inputs).
    let (cwd, originals) = (&cwd, &originals);
    let entries: Vec<Entry> = thread::scope(|scope| {
        let handles: Vec<_> = workspaces
            .iter()
            .enumerate()
            .map(|(slot, (id, dir, copies))| {
                scope.spawn(move || {
                    eprintln!("{} {} started", term::accent("◆"), id);
                    let observer = Slot {
                        inner: observer,
                        index: slot,
                        label: id,
                    };
                    let entry = run_one(
                        ws, cat, flow, opts, id, dir, copies, cwd, originals, &observer,
                    );
                    let mark = if entry.ok {
                        term::green("✓")
                    } else {
                        term::red("✗")
                    };
                    eprintln!(
                        "{mark} {} finished in {}",
                        id,
                        report::secs(entry.duration_ms)
                    );
                    entry
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });

    let mut cmp = Comparison {
        flow: flow.name.clone(),
        dir: root,
        judge: opts.judge.clone(),
        best: None,
        entries,
        judge_usage: Usage::default(),
    };
    if let Some(judge) = &opts.judge {
        let budget = opts.budget.as_ref();
        if budget.is_some_and(|b| b.stopped() || b.remaining() <= 0.0) {
            term::warn("the cost cap is reached: the results are not judged");
        } else {
            if let Err(e) = judge_results(ws, cat, flow, judge, &mut cmp, opts.timeout) {
                term::warn(&format!("judging failed: {e:#}"));
            }
            if let Some(b) = budget.filter(|_| !cmp.judge_usage.is_empty()) {
                b.add(&cmp.judge_usage, judge);
            }
        }
    }
    cmp.best = best(&cmp.entries);
    Ok(cmp)
}

/// `auto compare --dry-run`: each agent's plan (its prompt and command)
/// for the flow's targets, nothing run or copied. A real comparison gives
/// each agent its own copy of the targets.
pub fn dry_run(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    opts: &CompareOptions,
    json: bool,
) -> Result<()> {
    if flow.is_chain() {
        bail!("compare runs one flow on several agents; {} is a chain — compare its flows one at a time", flow.name);
    }
    let mut ids: Vec<String> = Vec::new();
    for b in &opts.brands {
        let brand = brands::find(&ws.config, b).with_context(|| format!("unknown brand '{b}'"))?;
        if !ids.iter().any(|i| i == brand.id()) {
            ids.push(brand.id().to_string());
        }
    }
    let checks = exec::checks_of(flow.check.as_deref(), opts.check.as_deref());
    let mut plans = Vec::new();
    for id in &ids {
        let base = RunOptions {
            paths: opts.paths.clone(),
            vars: opts.vars.clone(),
            brand: Some(id.clone()),
            ..RunOptions::default()
        };
        let plan = compose::plan(ws, cat, flow, &base)
            .map_err(|e| crate::actions::explain_missing(e, &opts.paths))?;
        plans.push(plan);
    }
    let cap = opts.max_cost.or(flow.max_cost);
    if json {
        let plans = plans
            .iter()
            .map(|p| exec::dry_run_json(ws, p, &checks))
            .collect::<Result<Vec<_>>>()?;
        return term::json(&serde_json::json!({
            "kind": "compare_dry_run",
            "flow": flow.name,
            "brands": ids,
            "judge": opts.judge,
            "max_cost": cap,
            "plans": plans,
        }));
    }
    term::dim(&format!(
        "dry run: each agent would work on its own copy of the targets (under ./{OUTPUT_DIR}/){}{}",
        opts.judge
            .as_ref()
            .map(|j| format!(", then {j} judges the results"))
            .unwrap_or_default(),
        cap.map(|c| format!(", all within ${c:.2}"))
            .unwrap_or_default(),
    ));
    for plan in &plans {
        println!();
        exec::dry_run(ws, plan)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_one(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    opts: &CompareOptions,
    brand: &str,
    dir: &Path,
    copies: &[PathBuf],
    cwd: &Path,
    originals: &[PathBuf],
    observer: &dyn Observer,
) -> Entry {
    let base = RunOptions {
        paths: copies.iter().map(|p| p.display().to_string()).collect(),
        vars: opts.vars.clone(),
        brand: Some(brand.to_string()),
        workdir: Some(dir.to_path_buf()),
        ..RunOptions::default()
    };
    let x = ExecOptions {
        capture: true,
        quiet: true,
        retries: Some(0),
        no_fallback: true,
        timeout: opts.timeout,
        check: opts.check.clone(),
        budget: opts.budget.clone(),
        ..ExecOptions::default()
    };
    let (ok, duration_ms, usage, output, error, check_ok) =
        match exec::run_observed(ws, cat, flow, &base, &x, observer) {
            Ok(r) => {
                let unit = &r.units[0];
                let check = unit
                    .attempts
                    .last()
                    .and_then(|a| a.check.as_ref())
                    .map(|c| c.ok);
                let error = (!unit.ok).then(|| unit.failure());
                (
                    unit.ok,
                    unit.duration_ms,
                    unit.usage,
                    unit.output().map(str::to_string),
                    error,
                    check,
                )
            }
            Err(e) => (
                false,
                0,
                Usage::default(),
                None,
                Some(format!("{e:#}")),
                None,
            ),
        };
    let (files_changed, lines_added, lines_removed) = diff_stats(cwd, originals, dir);
    Entry {
        brand: brand.to_string(),
        ok,
        duration_ms,
        usage,
        files_changed,
        lines_added,
        lines_removed,
        check_ok,
        score: None,
        reason: None,
        error,
        output,
        dir: dir.to_path_buf(),
    }
}

/// Presents one agent's run to the outer observer as unit `index`, labelled
/// with the agent's id (each agent's run has exactly one unit).
struct Slot<'a> {
    inner: &'a dyn Observer,
    index: usize,
    label: &'a str,
}

impl Observer for Slot<'_> {
    fn unit_started(&self, _index: usize, _label: &str) {
        self.inner.unit_started(self.index, self.label);
    }
    fn attempt_started(&self, _index: usize, brand: &str, attempt: u32) {
        self.inner.attempt_started(self.index, brand, attempt);
    }
    fn unit_finished(&self, _index: usize, _label: &str, unit: &exec::report::UnitReport) {
        self.inner.unit_finished(self.index, self.label, unit);
    }
}

/// Where a target is copied inside an agent's folder: same relative path
/// as under the current folder, or just its name when it lives elsewhere.
fn relative(cwd: &Path, target: &Path) -> PathBuf {
    target
        .strip_prefix(cwd)
        .map(Path::to_path_buf)
        .unwrap_or_else(|_| target.file_name().map(PathBuf::from).unwrap_or_default())
}

/// Copy every target into `dir`, never descending into `skip` (the
/// comparison's own output folder, which may live inside a target).
fn copy_targets(
    cwd: &Path,
    originals: &[PathBuf],
    dir: &Path,
    skip: &Path,
) -> Result<Vec<PathBuf>> {
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut out = Vec::new();
    for src in originals {
        let dest = dir.join(relative(cwd, src));
        copy_tree(src, &dest, skip)?;
        out.push(dest);
    }
    Ok(out)
}

fn copy_tree(src: &Path, dest: &Path, skip: &Path) -> Result<()> {
    if src.starts_with(skip) || src.file_name().is_some_and(|n| n == OUTPUT_DIR) {
        return Ok(());
    }
    if src.is_dir() {
        fs::create_dir_all(dest)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_tree(&entry.path(), &dest.join(entry.file_name()), skip)?;
        }
    } else if src.is_file() {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dest).with_context(|| format!("copying {}", src.display()))?;
    }
    Ok(())
}

/// Every file under `path` (or `path` itself), relative to `base`,
/// skipping compare output folders.
fn files_under(base: &Path, path: &Path, out: &mut Vec<PathBuf>) {
    if path.file_name().is_some_and(|n| n == OUTPUT_DIR) {
        return;
    }
    if path.is_dir() {
        if let Ok(rd) = fs::read_dir(path) {
            for e in rd.flatten() {
                files_under(base, &e.path(), out);
            }
        }
    } else if path.is_file() {
        out.push(path.strip_prefix(base).unwrap_or(path).to_path_buf());
    }
}

/// (files changed, lines added, lines removed) between the originals and
/// an agent's folder, including files the agent created.
fn diff_stats(cwd: &Path, originals: &[PathBuf], dir: &Path) -> (usize, usize, usize) {
    let mut before: HashMap<PathBuf, String> = HashMap::new();
    for src in originals {
        let mut files = Vec::new();
        let rel_root = relative(cwd, src);
        files_under(src, src, &mut files);
        for f in files {
            let rel = if src.is_dir() {
                rel_root.join(&f)
            } else {
                rel_root.clone()
            };
            let full = if src.is_dir() {
                src.join(&f)
            } else {
                src.clone()
            };
            before.insert(rel, fs::read_to_string(full).unwrap_or_default());
        }
    }
    let mut after = Vec::new();
    files_under(dir, dir, &mut after);
    let (mut changed, mut added, mut removed) = (0, 0, 0);
    for rel in &after {
        let new = fs::read_to_string(dir.join(rel)).unwrap_or_default();
        let old = before.get(rel).map(String::as_str).unwrap_or("");
        if new != old {
            changed += 1;
            let (a, r) = line_delta(old, &new);
            added += a;
            removed += r;
        }
    }
    // Files the agent deleted.
    for (rel, old) in &before {
        if !after.contains(rel) {
            changed += 1;
            removed += old.lines().count();
        }
    }
    (changed, added, removed)
}

/// Lines added / removed, counting lines as a multiset (order-insensitive
/// but robust and cheap — good enough for a comparison table).
pub fn line_delta(old: &str, new: &str) -> (usize, usize) {
    let mut counts: HashMap<&str, isize> = HashMap::new();
    for l in old.lines() {
        *counts.entry(l).or_default() -= 1;
    }
    for l in new.lines() {
        *counts.entry(l).or_default() += 1;
    }
    let added = counts
        .values()
        .filter(|c| **c > 0)
        .map(|c| *c as usize)
        .sum();
    let removed = counts
        .values()
        .filter(|c| **c < 0)
        .map(|c| c.unsigned_abs())
        .sum();
    (added, removed)
}

/// Ask a judge agent to score every result, anonymised.
fn judge_results(
    ws: &Workspace,
    cat: &Catalog,
    flow: &Flow,
    judge: &str,
    cmp: &mut Comparison,
    timeout: Option<Duration>,
) -> Result<()> {
    let task = catalog::resolve_prompts(cat, flow)?
        .into_iter()
        .map(|(_, body)| body)
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut prompt = format!(
        "You are judging several AI agents that each performed the same task on their own copy \
         of the files. Score each candidate from 1 (poor) to 10 (excellent) for correctness, \
         quality and how well it followed the task. Be strict and consistent.\n\n## The task\n\n{}\n{}\n",
        flow.description,
        task.trim()
    );
    let labels: Vec<char> = ('A'..='Z').take(cmp.entries.len()).collect();
    for (label, e) in labels.iter().zip(&cmp.entries) {
        prompt.push_str(&format!(
            "\n## Candidate {label}\n\nStatus: {}\n",
            if e.ok { "completed" } else { "failed" }
        ));
        if let Some(out) = &e.output {
            prompt.push_str(&format!("Final message:\n{}\n", clip(out, 1500)));
        }
        let mut files = Vec::new();
        files_under(&e.dir, &e.dir, &mut files);
        let mut budget = 12_000;
        for f in files {
            let text = fs::read_to_string(e.dir.join(&f)).unwrap_or_default();
            let shown = clip(&text, budget.min(4000));
            budget = budget.saturating_sub(shown.len());
            prompt.push_str(&format!("\nFile `{}`:\n```\n{shown}\n```\n", f.display()));
            if budget == 0 {
                break;
            }
        }
    }
    prompt.push_str(
        "\nReply with ONLY JSON: {\"scores\": [{\"candidate\": \"A\", \"score\": 7, \"reason\": \"one sentence\"}, …]}",
    );
    eprintln!("{} judging with {judge}…", term::accent("◆"));
    let workdir = cmp.dir.clone();
    let (text, usage) = exec::ask(
        ws,
        judge,
        &prompt,
        &workdir,
        timeout.unwrap_or(Duration::from_secs(600)),
    )?;
    cmp.judge_usage = usage; // counted even if the reply turns out unusable
    let value = find_json_object(&text).context("the judge did not return JSON scores")?;
    let scores = value["scores"]
        .as_array()
        .context("the judge's reply has no `scores` list")?;
    for s in scores {
        let label = candidate_label(s["candidate"].as_str().unwrap_or(""));
        let Some(i) = label.and_then(|l| labels.iter().position(|x| *x == l)) else {
            continue;
        };
        cmp.entries[i].score = s["score"].as_f64();
        cmp.entries[i].reason = s["reason"].as_str().map(str::to_string);
    }
    Ok(())
}

/// "A", "Candidate B", "candidate c" → the candidate letter.
fn candidate_label(raw: &str) -> Option<char> {
    let t = raw.trim();
    let t = match t.get(..9) {
        Some(head) if head.eq_ignore_ascii_case("candidate") => t[9..].trim(),
        _ => t,
    };
    let mut chars = t.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => Some(c.to_ascii_uppercase()),
        _ => None,
    }
}

fn clip(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut cut = max;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}\n… (truncated)", &text[..cut])
}

/// Best entry: succeeded, passed its check, highest score, then cheapest
/// (only when both costs are known: a CLI that reports no cost is not
/// "free"), then fastest.
fn best(entries: &[Entry]) -> Option<String> {
    entries
        .iter()
        .filter(|e| e.ok && e.check_ok != Some(false))
        .max_by(|a, b| {
            let score = |e: &Entry| e.score.unwrap_or(0.0);
            let cost = match (a.usage.cost_usd, b.usage.cost_usd) {
                (Some(x), Some(y)) => y.total_cmp(&x), // cheaper is better
                _ => std::cmp::Ordering::Equal,
            };
            score(a)
                .total_cmp(&score(b))
                .then(cost)
                .then(b.duration_ms.cmp(&a.duration_ms))
        })
        .map(|e| e.brand.clone())
}

impl Comparison {
    /// Rows for the table: (agent, result, time, tokens, cost, changes, check, score).
    fn rows(&self) -> Vec<[String; 8]> {
        self.entries
            .iter()
            .map(|e| {
                [
                    e.brand.clone(),
                    if e.ok { "ok".into() } else { "failed".into() },
                    report::secs(e.duration_ms),
                    report::tokens(&e.usage),
                    report::cost(&e.usage),
                    format!(
                        "{} files +{} −{}",
                        e.files_changed, e.lines_added, e.lines_removed
                    ),
                    match e.check_ok {
                        Some(true) => "pass".into(),
                        Some(false) => "fail".into(),
                        None => "—".into(),
                    },
                    e.score.map_or("—".into(), |s| format!("{s:.1}/10")),
                ]
            })
            .collect()
    }

    /// Print the comparison table.
    pub fn print(&self) {
        let head = [
            "Agent",
            "Result",
            "Time",
            "Tokens in/out",
            "Cost",
            "Changes",
            "Check",
            "Score",
        ];
        let rows = self.rows();
        let widths: Vec<usize> = (0..head.len())
            .map(|i| {
                rows.iter()
                    .map(|r| r[i].chars().count())
                    .chain([head[i].len()])
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let line = |cells: &[String]| {
            cells
                .iter()
                .zip(&widths)
                .map(|(c, w)| format!("{c:<w$}"))
                .collect::<Vec<_>>()
                .join("  ")
        };
        println!(
            "\n{} {}\n",
            term::accent("◆"),
            term::accent(&format!("{} — side by side", self.flow))
        );
        println!("  {}", term::muted(&line(&head.map(String::from))));
        for (row, e) in rows.iter().zip(&self.entries) {
            let star = if self.best.as_deref() == Some(&e.brand) {
                term::accent(" ★")
            } else {
                String::new()
            };
            let text = line(row);
            println!(
                "  {}{star}",
                if e.ok {
                    term::silver(&text)
                } else {
                    term::red(&text)
                }
            );
        }
        for e in &self.entries {
            if let Some(r) = &e.reason {
                println!("  {} {}", term::muted(&format!("{}:", e.brand)), r);
            }
            if let Some(err) = &e.error {
                println!("  {} {}", term::red(&format!("{}:", e.brand)), err);
            }
        }
        if let Some(b) = &self.best {
            println!("\n  {} best: {}", term::accent("★"), term::accent(b));
        }
        println!("  {} {}", term::muted("results:"), self.dir.display());
    }

    /// Markdown table for CI summaries.
    pub fn markdown(&self) -> String {
        let mut md = format!("### auto compare · `{}`\n\n| Agent | Result | Time | Tokens in / out | Cost | Changes | Check | Score |\n|---|---|---|---|---|---|---|---|\n", self.flow);
        for (row, e) in self.rows().iter().zip(&self.entries) {
            let name = if self.best.as_deref() == Some(&e.brand) {
                format!("**{}** ★", row[0])
            } else {
                row[0].clone()
            };
            md.push_str(&format!("| {name} | {} |\n", row[1..].join(" | ")));
        }
        md
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_delta_counts_changes() {
        assert_eq!(line_delta("a\nb\nc\n", "a\nB\nc\nd\n"), (2, 1));
        assert_eq!(line_delta("", "x\n"), (1, 0));
    }

    fn entry(brand: &str, ok: bool, score: Option<f64>, cost: f64) -> Entry {
        Entry {
            brand: brand.into(),
            ok,
            duration_ms: 1000,
            usage: Usage {
                cost_usd: Some(cost),
                ..Usage::default()
            },
            files_changed: 1,
            lines_added: 1,
            lines_removed: 0,
            check_ok: None,
            score,
            reason: None,
            error: None,
            output: None,
            dir: PathBuf::new(),
        }
    }

    #[test]
    fn best_prefers_score_then_cost() {
        let e = vec![
            entry("a", true, Some(7.0), 0.5),
            entry("b", true, Some(9.0), 0.9),
            entry("c", false, Some(10.0), 0.1),
        ];
        assert_eq!(best(&e).as_deref(), Some("b"));
        let e = vec![entry("a", true, None, 0.5), entry("b", true, None, 0.2)];
        assert_eq!(best(&e).as_deref(), Some("b"));
        assert_eq!(candidate_label("Candidate B"), Some('B'));
        assert_eq!(candidate_label(" c "), Some('C'));
        assert_eq!(candidate_label("Cand"), None);
    }

    #[test]
    fn diff_stats_sees_edits_and_new_files() {
        let root = std::env::temp_dir().join(format!("auto-cmp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/a.md"), "one\ntwo\n").unwrap();
        let originals = vec![root.join("src/a.md")];
        let dir = root.join("out/claude");
        copy_targets(&root, &originals, &dir, &root.join("out")).unwrap();
        fs::write(dir.join("src/a.md"), "one\nTWO\nthree\n").unwrap();
        fs::write(dir.join("new.md"), "x\n").unwrap();
        assert_eq!(diff_stats(&root, &originals, &dir), (2, 3, 1));
    }

    #[test]
    fn copying_a_folder_skips_its_own_output_inside_it() {
        let root = std::env::temp_dir().join(format!("auto-cmp-self-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.md"), "x").unwrap();
        let out = root.join(OUTPUT_DIR).join("run");
        let dir = out.join("claude");
        let copies = copy_targets(&root, std::slice::from_ref(&root), &dir, &out).unwrap();
        assert_eq!(copies.len(), 1);
        assert!(dir.join("a.md").exists());
        assert!(!dir.join(OUTPUT_DIR).exists());
    }
}
