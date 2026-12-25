//! KAT in a chain: which links hand findings on, what each link receives,
//! and gating what a producing link wrote. The packet itself — its shape,
//! the gate, freshness and rendering — lives in [`crate::kat`].
//!
//! - **Before a link runs:** a producing link is told how to write its
//!   findings; the link right after a producer receives them, looked at
//!   again just now ([`prepare`]). Before anything runs (`--dry-run`,
//!   [`super::check::plan_ahead`]) a placeholder stands in ([`predict`]).
//! - **After a producing link:** its final reply's `kat` block goes through
//!   the gate ([`collect`]); a refused or missing packet breaks the chain at
//!   that link, like a missing output file.
//! - **Resume:** links carried over keep their saved packets, so the link
//!   the resume starts at still receives its findings ([`resumed`]).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{Chain, LinkOutcome};
use crate::catalog::Flow;
use crate::compose::RunOptions;
use crate::history::ChainLink;
use crate::kat::{self, fresh, gate, quote::Roots, render, HandoffChain, Held, KatRecord};

/// File names inside a link's history folder.
const PACKET_FILE: &str = "kat.json";
const RAW_FILE: &str = "kat.raw.txt";
/// A trimmed packet's whole version, as checked (read with `auto kat show`).
pub(crate) const WHOLE_FILE: &str = "kat.whole.json";

/// The packet budget when link `i` hands findings on (`None`: it doesn't).
/// The link's own `"kat"` wins over its flow's. The last link has nobody
/// to hand findings to, so it is never asked for any (a flow with `"kat"`
/// can still end a chain).
pub fn budget(chain: &Chain, flows: &[&Flow], i: usize) -> Option<usize> {
    if i + 1 >= chain.links.len() {
        return None;
    }
    kat::produces(chain.links[i].kat.as_ref(), flows[i].kat.as_ref())
}

/// Link `i`'s prompts before anything has run: a producer's instructions,
/// and a placeholder where a receiver's findings will go.
pub fn predict(base: &mut RunOptions, chain: &Chain, flows: &[&Flow], i: usize) {
    if let Some(max_bytes) = budget(chain, flows, i) {
        base.kat_produce = Some(render::producer(max_bytes));
    }
    // Every packet the link may receive: from earlier links (if the links
    // in between change nothing), then from the link right before it.
    let mut parts: Vec<String> = (0..i.saturating_sub(1))
        .filter(|&j| budget(chain, flows, j).is_some())
        .map(|j| render::placeholder_through(j + 1, &flows[j].name))
        .collect();
    if i > 0 && budget(chain, flows, i - 1).is_some() {
        if continues(chain, i) {
            let mut update = parts.clone();
            update.push(render::placeholder_update(i, &flows[i - 1].name));
            base.kat_update = Some(update.join("\n"));
        }
        parts.push(render::placeholder(i, &flows[i - 1].name));
    }
    if !parts.is_empty() {
        base.kat_findings = Some(parts.join("\n"));
    }
}

/// Link `i`'s prompts for a real run: a producer's instructions, and the
/// findings the link before it handed over, looked at again now. Returns a
/// warning when a saved packet can't be read any more.
pub fn prepare(
    base: &mut RunOptions,
    chain: &Chain,
    flows: &[&Flow],
    i: usize,
    held: &HandoffChain,
) -> Option<String> {
    if let Some(max_bytes) = budget(chain, flows, i) {
        base.kat_produce = Some(render::producer(max_bytes));
    }
    let packets = held.for_link(i);
    let continues = continues(chain, i);
    let mut texts = Vec::new();
    // For a link whose agent continues the producer's conversation: that
    // packet as only what auto's check changed (the conversation ends
    // with the producer's own block).
    let mut updates = Vec::new();
    let mut problems = Vec::new();
    for packet in &packets {
        // Only the packet from the link right before is "the previous step";
        // earlier ones passed through links that changed nothing.
        let from = (kat::deliver_to(packet.link) != i)
            .then(|| (packet.link + 1, flows[packet.link].name.as_str()));
        match delivered(&packet.file, from, continues && from.is_none()) {
            Ok((text, whole, update)) => {
                updates.push(update.unwrap_or_else(|| text.clone()));
                texts.push(text);
                // The prompt points at the whole packet: its folder (this
                // handover's own, nothing else) must be readable by the agent.
                if let Some(dir) = whole.as_deref().and_then(Path::parent) {
                    base.dirs.push(crate::dirspec::DirSpec::read_only(
                        dir.display().to_string(),
                    ));
                }
            }
            Err(why) => problems.push(format!(
                "link {}'s findings could not be delivered to link {}: {why}",
                packet.link + 1,
                i + 1
            )),
        }
    }
    if updates != texts {
        base.kat_update = Some(updates.join("\n"));
    }
    if !texts.is_empty() {
        base.kat_findings = Some(texts.join("\n"));
    }
    (!problems.is_empty()).then(|| problems.join("; "))
}

/// Link `i` asks to continue the previous link's conversation (whether it
/// can is settled when it runs: if not, it gets the whole packet).
fn continues(chain: &Chain, i: usize) -> bool {
    chain.links[i].session == Some(crate::catalog::flow::LinkSession::Continue)
}

/// A saved packet, looked at again and rendered for the next prompt.
#[cfg(all(test, unix))]
pub fn deliver(file: &Path) -> Result<String, String> {
    delivered(file, None, false).map(|(text, _, _)| text)
}

/// What a link that continues the producer's conversation receives.
#[cfg(all(test, unix))]
pub fn deliver_update(file: &Path) -> Result<String, String> {
    delivered(file, None, true).map(|(_, _, update)| update.unwrap_or_default())
}

/// [`deliver`], plus the whole packet's file when the packet was trimmed;
/// `from` titles a packet that passed through links that changed nothing.
/// Never over the packet's budget. With `update`, also the packet as only
/// what auto's check changed in it, for a link that continues the
/// producer's conversation (see [`render::update`]).
#[allow(clippy::type_complexity)]
fn delivered(
    file: &Path,
    from: Option<(usize, &str)>,
    update: bool,
) -> Result<(String, Option<std::path::PathBuf>, Option<String>), String> {
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let admitted: gate::Admitted =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    let verdicts = fresh::look_all(&admitted);
    let moved = fresh::code_moved(&admitted);
    let whole = file.with_file_name(WHOLE_FILE);
    let whole = (admitted.verdict == "trimmed" && whole.is_file()).then_some(whole);
    let shown = whole.as_ref().map(|w| w.display().to_string());
    let text = render::delivered_within(&admitted, &verdicts, Some(moved), shown.as_deref(), from);
    // The continuing agent wrote the whole block: what the check changed in
    // all of it, from the whole packet when the budget cut this one (whose
    // gate notes may be folded into one line, and whose cut claims weren't
    // looked at again).
    let update = update.then(|| {
        let whole_packet = whole
            .as_ref()
            .and_then(|w| fs::read_to_string(w).ok())
            .and_then(|t| serde_json::from_str::<gate::Admitted>(&t).ok());
        match whole_packet {
            Some(w) => render::update(&w, &fresh::look_all(&w), Some(moved)),
            None => render::update(&admitted, &verdicts, Some(moved)),
        }
    });
    Ok((text, whole, update))
}

/// What a producing link needs for its packet to be gated.
pub struct Producer<'a> {
    pub home: &'a Path,
    pub chain_id: Option<&'a str>,
    pub index: usize,
    pub max_bytes: usize,
    /// When the link's agent started (files changed since get a note).
    pub started: SystemTime,
    /// `auto resume --recheck`: the earlier run this resumes, and what it
    /// recorded of the link's findings (their raw block is gated again).
    pub earlier: Option<(&'a str, Option<&'a KatRecord>)>,
}

/// Gate what a producing link wrote. The record says what happened; a
/// refused packet's record has no `file`, and the raw text is kept either
/// way so the refusal can be looked at (`auto kat check <raw file>`).
pub fn collect(p: &Producer, outcome: &LinkOutcome) -> KatRecord {
    let folder = match p.chain_id {
        Some(id) => kat::folder(p.home, id, p.index),
        // No run history: a private folder for this process, made once
        // (never a guessable path in a shared temp folder).
        None => {
            static NO_HISTORY: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
            NO_HISTORY
                .get_or_init(|| crate::exec::private_temp_dir("auto-kat").ok())
                .as_ref()
                .map_or_else(PathBuf::new, |d| d.join(p.index.to_string()))
        }
    };
    let refused = |reason: String, raw: Option<String>| KatRecord {
        verdict: "refused".into(),
        raw,
        max_bytes: p.max_bytes,
        notes: vec![reason],
        ..KatRecord::default()
    };
    let Some(plan) = &outcome.plan else {
        return refused("the link did not run".into(), None);
    };
    let raw = if outcome.rechecked {
        // Nobody ran, so there is no new reply: the block the agent wrote
        // last time is gated again, as the files are now.
        match earlier_raw(p) {
            Some(raw) => raw,
            None => {
                let why = p
                    .earlier
                    .and_then(|(_, rec)| rec)
                    .and_then(|r| r.notes.first())
                    .map(|n| format!(" ({n})"))
                    .unwrap_or_default();
                return refused(
                    format!(
                        "re-checked by hand, but the findings this link wrote last time weren't kept{why}, so there are none to check again — resume without --recheck to run its agent again"
                    ),
                    None,
                );
            }
        }
    } else {
        let Some(reply) = final_reply(outcome) else {
            return refused("the agent's final reply was not captured".into(), None);
        };
        let Some(raw) = kat::extract(&reply) else {
            return refused(
                "the agent's final reply has no ```kat block (it was asked to end with one)".into(),
                None,
            );
        };
        raw
    };
    let raw_file = save(&folder, RAW_FILE, &raw);
    let ctx = gate::GateCtx {
        roots: roots_of(plan),
        max_bytes: p.max_bytes,
        self_written: self_written(plan, &outcome.changed_files),
        step_started: Some(p.started),
    };
    match gate::admit_whole(&raw, &ctx) {
        Ok(gate::Gated {
            packet: admitted,
            whole,
        }) => {
            let claims_dropped = whole
                .as_ref()
                .map_or(0, |w| w.claims.len().saturating_sub(admitted.claims.len()));
            if let Some(w) = whole {
                let json = serde_json::to_string_pretty(&w).unwrap_or_default() + "\n";
                save(&folder, WHOLE_FILE, &json);
            }
            let json = serde_json::to_string_pretty(&admitted).unwrap_or_default() + "\n";
            match save(&folder, PACKET_FILE, &json) {
                Some(file) => KatRecord {
                    verdict: admitted.verdict.clone(),
                    file: Some(file),
                    raw: raw_file,
                    bytes: admitted.bytes,
                    max_bytes: admitted.max_bytes,
                    claims: admitted.claims.len(),
                    hypotheses: admitted.hypotheses.len(),
                    claims_dropped,
                    notes: admitted.notes.clone(),
                },
                None => refused(
                    format!("the packet could not be saved in {}", folder.display()),
                    raw_file,
                ),
            }
        }
        Err(r) => {
            let mut rec = refused(r.reason, raw_file);
            rec.notes.extend(r.notes);
            rec
        }
    }
}

/// The raw findings block a link wrote in the run a recheck resumes: where
/// its record says, else where that run keeps it.
fn earlier_raw(p: &Producer) -> Option<String> {
    let (id, rec) = p.earlier?;
    rec.and_then(|r| r.raw.as_ref())
        .and_then(|f| fs::read_to_string(f).ok())
        .or_else(|| fs::read_to_string(kat::folder(p.home, id, p.index).join(RAW_FILE)).ok())
        .filter(|raw| !raw.trim().is_empty())
}

/// The packets carried over by a resume: the chain holds the last one a
/// reused link handed on, exactly as if those links had just run. Each is
/// copied into this run's own history folder (and the link's record points
/// at the copy), so pruning the earlier run can't take it away.
pub fn resumed(
    links: &mut [ChainLink],
    start: usize,
    home: &Path,
    chain_id: Option<&str>,
) -> HandoffChain {
    let mut held = HandoffChain::default();
    for (i, link) in links.iter_mut().enumerate().take(start) {
        let Some(file) = saved_packet(link) else {
            continue;
        };
        let copy = chain_id.and_then(|id| {
            let text = fs::read_to_string(&file).ok()?;
            let folder = kat::folder(home, id, i);
            copy_whole(&file, &folder);
            save(&folder, PACKET_FILE, &text)
        });
        let file = match (copy, link.findings.as_mut()) {
            (Some(copy), Some(rec)) => {
                rec.file = Some(copy.clone());
                // The raw block too, so neither points at the earlier run.
                let raw = rec.raw.as_ref().and_then(|r| fs::read_to_string(r).ok());
                if let (Some(text), Some(id)) = (raw, chain_id) {
                    rec.raw = save(&kat::folder(home, id, i), RAW_FILE, &text).or(rec.raw.take());
                }
                PathBuf::from(copy)
            }
            _ => file,
        };
        held.step(Held { link: i, file });
    }
    // Which earlier links changed nothing, so their packets pass through.
    for (i, link) in links.iter().enumerate().take(start) {
        held.ran(i, link.untouched.then_some(false));
    }
    held
}

/// A link's saved packet, if the gate let one through.
fn saved_packet(link: &ChainLink) -> Option<PathBuf> {
    let rec = link.findings.as_ref()?;
    deliverable(rec)
        .then(|| rec.file.as_ref().map(PathBuf::from))
        .flatten()
}

/// The gate let the packet through, and it was saved.
pub fn deliverable(rec: &KatRecord) -> bool {
    matches!(rec.verdict.as_str(), "accepted" | "trimmed") && rec.file.is_some()
}

/// A packet from an earlier run, carried into this one: copied into this
/// run's own history folder (packet and raw block), so pruning the earlier
/// run can't take it away. Freshness is judged again on delivery.
pub fn carry(mut rec: KatRecord, home: &Path, chain_id: Option<&str>, index: usize) -> KatRecord {
    let Some(id) = chain_id else {
        return rec;
    };
    let folder = kat::folder(home, id, index);
    if let Some(from) = rec.file.clone() {
        copy_whole(Path::new(&from), &folder);
    }
    if let Some(text) = rec.file.as_ref().and_then(|f| fs::read_to_string(f).ok()) {
        rec.file = save(&folder, PACKET_FILE, &text).or(rec.file.take());
    }
    if let Some(text) = rec.raw.as_ref().and_then(|f| fs::read_to_string(f).ok()) {
        rec.raw = save(&folder, RAW_FILE, &text).or(rec.raw.take());
    }
    rec
}

/// A trimmed packet's whole version travels with it: from beside `packet`
/// into `folder`, where the copied packet will be.
fn copy_whole(packet: &Path, folder: &Path) {
    let whole = packet.with_file_name(WHOLE_FILE);
    if let Ok(text) = fs::read_to_string(&whole) {
        save(folder, WHOLE_FILE, &text);
    }
}

/// The agent's final message: the last step of the last attempt (the one
/// that succeeded) of the link's run.
fn final_reply(outcome: &LinkOutcome) -> Option<String> {
    let report = outcome.report.as_ref()?;
    let attempt = report.units.last()?.attempts.last()?;
    attempt.steps.iter().rev().find_map(|s| s.output.clone())
}

/// What this link wrote: its declared outputs (files or folders), and the
/// target files whose content it changed (compared before and after the
/// run, not by modification time). They can't support its own claims.
fn self_written(plan: &crate::compose::Plan, changed: &[PathBuf]) -> Vec<PathBuf> {
    plan.outputs
        .iter()
        .chain(changed)
        .filter_map(|f| fs::canonicalize(f).ok())
        .collect()
}

/// Write `text` to `folder/name`; the file's path, or `None`.
fn save(folder: &Path, name: &str, text: &str) -> Option<String> {
    if folder.as_os_str().is_empty() {
        return None; // no private folder to keep it in
    }
    fs::create_dir_all(folder).ok()?;
    let file = folder.join(name);
    fs::write(&file, text).ok()?;
    Some(file.display().to_string())
}

/// Evidence may come from wherever the agent could read: its work folder
/// and every folder auto gave it (as resolved by compose).
fn roots_of(plan: &crate::compose::Plan) -> Roots {
    // Read-only folders (`--read-dir`, `{"read_only": true}`) are kept apart
    // from `add_dirs`, but the agent reads them all the same: logs to
    // investigate usually come in exactly that way.
    let given: Vec<PathBuf> = plan
        .steps
        .first()
        .map(|s| {
            s.request
                .add_dirs
                .iter()
                .chain(&s.request.read_only_dirs)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    Roots::new(&plan.workdir, &given)
}

/// Gating inside each attempt of a producing link: no block, or a packet
/// the gate refuses, fails the attempt with the reason, so the link's
/// `retries` and `fallback` get another try, told what was wrong. (The
/// packet that passes is gated again by [`collect`], with what the whole
/// run changed, and saved.)
pub fn reply_gate(plan: &crate::compose::Plan, max_bytes: usize) -> crate::exec::ReplyGate {
    let ctx = gate::GateCtx {
        roots: roots_of(plan),
        max_bytes,
        self_written: self_written(plan, &[]),
        step_started: None,
    };
    crate::exec::ReplyGate(std::sync::Arc::new(move |reply: &str| {
        let raw = kat::extract(reply).ok_or_else(|| {
            format!(
                "{} the final reply has no ```kat block — end it with one, as the prompt describes",
                crate::exec::FINDINGS_REFUSED
            )
        })?;
        gate::admit(&raw, &ctx)
            .map(|_| ())
            .map_err(|r| format!("{} {}", crate::exec::FINDINGS_REFUSED, r.reason))
    }))
}
