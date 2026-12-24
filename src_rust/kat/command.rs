//! `auto kat check` and `auto kat show`: the gate and the delivery, run by
//! hand. Agents use `check` to test a packet before they hand it over;
//! people use both to see what a chain link received and why.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde_json::json;

use super::fresh::{self, Verdict};
use super::gate::{self, size, Admitted};
use super::quote::Roots;
use super::{extract, render};
use crate::term;

/// `auto kat check <file>`: run the gate on a packet (a JSON file, or a
/// saved agent reply ending with a ```` ```kat ```` block). Exit status 1
/// when the packet is refused.
pub fn check(file: &Path, roots: &[PathBuf], max_bytes: Option<usize>, json: bool) -> Result<()> {
    let text =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    // A reply with a block: the block. Otherwise the whole file.
    let raw = extract(&text).unwrap_or(text);
    let base = std::env::current_dir().context("reading current directory")?;
    let (first, rest) = match roots.split_first() {
        Some((first, rest)) => (first.clone(), rest.to_vec()),
        None => (base, vec![]),
    };
    let ctx = gate::GateCtx {
        roots: Roots::new(&first, &rest),
        max_bytes: max_bytes.unwrap_or(super::DEFAULT_MAX_BYTES),
        self_written: vec![],
        step_started: None,
    };
    match gate::admit(&raw, &ctx) {
        Ok(admitted) => {
            if json {
                let mut v = serde_json::to_value(&admitted)?;
                if let Some(map) = v.as_object_mut() {
                    map.shift_insert(0, "kind".into(), json!("kat_check"));
                }
                term::json(&v)?;
            } else {
                print_admitted(&admitted, &[]);
            }
            Ok(())
        }
        Err(refused) => {
            if json {
                let out = json!({"kind": "kat_check", "verdict": "refused", "reason": refused.reason, "notes": refused.notes});
                term::json(&out)?;
            } else {
                println!(
                    "{} kat/1 refused: {}",
                    term::red("✗"),
                    term::plain(&refused.reason)
                );
                for n in &refused.notes {
                    println!("  {}", term::muted(&term::plain(n)));
                }
            }
            bail!("the packet was refused")
        }
    }
}

/// `auto kat show <file>`: a saved packet (a link's `kat.json`), looked at
/// again now: what still holds, and the exact section the next link gets.
pub fn show(file: &Path, json: bool) -> Result<()> {
    let text =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let admitted: Admitted = serde_json::from_str(&text)
        .with_context(|| format!("{} is not a saved KAT packet", file.display()))?;
    let verdicts = fresh::look_all(&admitted);
    if json {
        let fresh: Vec<Vec<String>> = verdicts
            .iter()
            .map(|v| v.iter().map(Verdict::label).collect())
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"packet": admitted, "freshness": fresh}))?
        );
        return Ok(());
    }
    print_admitted(&admitted, &verdicts);
    println!("\n{}", term::muted("What the next link receives:"));
    println!("{}", next_link_text(file, &admitted, &verdicts));
    Ok(())
}

/// Exactly what the next link gets from a saved packet: within the budget,
/// and pointing at the whole packet when this one was trimmed.
pub(crate) fn next_link_text(
    file: &Path,
    admitted: &Admitted,
    verdicts: &[Vec<Verdict>],
) -> String {
    let moved = fresh::code_moved(admitted);
    let whole = file.with_file_name(crate::chain::WHOLE_KAT_FILE);
    let whole = (admitted.verdict == "trimmed" && whole.is_file()).then(|| fs_display(&whole));
    render::delivered_within(admitted, verdicts, Some(moved), whole.as_deref(), None)
}

/// A path as the delivered section names it: absolute, as in a run.
fn fs_display(p: &Path) -> String {
    std::path::absolute(p)
        .unwrap_or_else(|_| p.to_path_buf())
        .display()
        .to_string()
}

/// The gate's verdict, one line per piece of evidence.
fn print_admitted(a: &Admitted, verdicts: &[Vec<Verdict>]) {
    println!(
        "{} kat/1 {} · {} of {} · {} claims, {} hypotheses",
        term::green("✓"),
        a.verdict,
        size(a.bytes),
        size(a.max_bytes),
        a.claims.len(),
        a.hypotheses.len()
    );
    for (i, c) in a.claims.iter().enumerate() {
        println!("  {}. {}", i + 1, term::plain(&c.claim));
        for (j, e) in c.evidence.iter().enumerate() {
            let at = match e.lines {
                Some((from, to)) if from == to => format!("{}:{from}", e.path),
                Some((from, to)) => format!("{}:{from}-{to}", e.path),
                None => e.path.clone(),
            };
            let what = match (&e.exact, &e.absent) {
                (_, Some(t)) => format!("absent: \"{t}\""),
                (Some(q), _) => format!("\"{q}\""),
                _ => String::new(),
            };
            let many = if e.matches > 1 {
                format!(" ({} matches)", e.matches)
            } else {
                String::new()
            };
            let (mark, label) = match verdicts.get(i).and_then(|v| v.get(j)) {
                Some(v) if v.is_stale() => (term::red("✗"), format!(" [{}]", v.label())),
                Some(v) => (term::green("✓"), format!(" [{}]", v.label())),
                None if e.matches > 1 => (term::accent("~"), String::new()),
                None => (term::green("✓"), String::new()),
            };
            println!(
                "     {mark} {}  {}{many}{}",
                term::plain(&at),
                term::plain(&what),
                term::muted(&term::plain(&label))
            );
        }
    }
    for n in &a.notes {
        println!("  {} {}", term::muted("·"), term::muted(&term::plain(n)));
    }
}
