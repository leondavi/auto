//! KAT — Kinesin-inspired Agent Transport.
//!
//! A chain link can hand the next link a short, checked note of what it
//! found (a *packet*), next to — never instead of — the files it hands
//! over. An agent writes the packet; auto decides whether it may travel,
//! and when it is delivered auto looks at the evidence again and says
//! what changed.
//!
//! The design borrows the runtime rules of kinesin, the motor protein that
//! walks cargo along a cell's microtubules. They are rules here, not a
//! metaphor:
//!
//! | Kinesin                                   | KAT in auto                                                        | Where |
//! |-------------------------------------------|--------------------------------------------------------------------|-------|
//! | Microtubule track, binding sites 8 nm apart | The chain; a packet only lands at a link boundary                 | `chain` |
//! | Plus-end directed (dynein walks back)     | Forward only: to the next link, and past links that changed nothing | [`deliver_to`] |
//! | Two heads, one always bound               | [`HandoffChain`]: the last accepted packet stays put while the next is made | [`HandoffChain`] |
//! | One ATP per step                          | One producer run plus one pass of the gate                         | [`gate::admit`] |
//! | Neck linker commits the step              | The gate: accepted, trimmed or refused                             | [`gate`] |
//! | Adaptors recognise specific cargo         | A typed packet; evidence only from the allowed folders             | [`packet`], [`gate`] |
//! | Autoinhibition: no cargo, motor off       | Off by default (`"kat": true` turns it on)                         | [`KatSpec`] |
//! | Processivity: many steps without falling off | Many checked steps along one chain, and through `auto resume`  | [`HandoffChain`] |
//! | Stall force; detachment under load        | A byte budget: trim the least important part, else refuse          | [`gate`] |
//!
//! What kinesin does not do, and KAT adds: it checks that every quoted
//! piece of evidence is really in its file ([`quote`]), and on delivery it
//! looks again and reports fresh / grew / moved / changed / stale
//! ([`fresh`]). It never judges whether a quote *proves* a claim; the
//! next agent is told so ([`render`]).

pub mod command;
pub mod fresh;
pub mod gate;
pub mod packet;
pub mod quote;
pub mod render;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The default packet budget (rendered size), in bytes.
pub const DEFAULT_MAX_BYTES: usize = 12 * 1024;
/// The smallest budget a flow may set: auto's own framing takes about a
/// kilobyte, and a packet with one claim must still fit (a budget below it
/// refused every packet, failing every attempt of the link).
pub const MIN_MAX_BYTES: usize = 3 * 1024;
/// The largest budget a flow may set.
pub const MAX_MAX_BYTES: usize = 256 * 1024;

/// `"kat"` on a flow or a chain link: `true`, `false` or
/// `{"max_bytes": N}`. Off unless set (autoinhibition).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum KatSpec {
    On(bool),
    Options {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_bytes: Option<usize>,
    },
}

impl KatSpec {
    pub fn enabled(&self) -> bool {
        !matches!(self, KatSpec::On(false))
    }

    pub fn max_bytes(&self) -> usize {
        match self {
            KatSpec::Options { max_bytes: Some(n) } => (*n).clamp(MIN_MAX_BYTES, MAX_MAX_BYTES),
            _ => DEFAULT_MAX_BYTES,
        }
    }
}

/// The packet budget of a link that produces one: the link's own `"kat"`
/// wins over its flow's. `None`: the link produces no packet.
pub fn produces(link: Option<&KatSpec>, flow: Option<&KatSpec>) -> Option<usize> {
    link.or(flow)
        .filter(|k| k.enabled())
        .map(KatSpec::max_bytes)
}

/// Directionality: a packet travels forward, from the link that made it to
/// the one right after. It travels further only through links that changed
/// none of their files (read-only reviewers, say): a link that edits may
/// change the very files the evidence points at, so carrying a packet past
/// it would deliver stale cargo. Each delivery is looked at again anyway
/// (`fresh`), so a quote that drifted is marked, never trusted silently.
pub fn deliver_to(producer: usize) -> usize {
    producer + 1
}

/// Hand-over-hand: accepted packets stay bound while the next link prepares
/// its own. A refused packet never replaces one, so a resume still has the
/// last good one. A link that changed files releases every packet made
/// before it (they no longer travel past it).
#[derive(Debug, Clone, Default)]
pub struct HandoffChain {
    /// Accepted packets, oldest first.
    pub packets: Vec<Held>,
    /// Links known to have changed none of their files.
    pub unchanged: Vec<usize>,
}

/// A packet held by the chain: which link made it, and where it is saved.
#[derive(Debug, Clone)]
pub struct Held {
    pub link: usize,
    pub file: PathBuf,
}

impl HandoffChain {
    /// Step forward: the new packet joins the ones held.
    pub fn step(&mut self, held: Held) {
        self.packets.retain(|h| h.link != held.link);
        self.packets.push(held);
    }

    /// Record whether link `i` changed any of its files (`None`: unknown,
    /// treated as changed).
    pub fn ran(&mut self, i: usize, changed: Option<bool>) {
        if changed == Some(false) {
            if !self.unchanged.contains(&i) {
                self.unchanged.push(i);
            }
        } else {
            self.unchanged.retain(|l| *l != i);
        }
    }

    /// The packets for link `i`, oldest first: the one the link right
    /// before it made, and earlier ones whose every later link (before `i`)
    /// changed nothing.
    pub fn for_link(&self, i: usize) -> Vec<&Held> {
        self.packets
            .iter()
            .filter(|h| {
                h.link < i
                    && (deliver_to(h.link) == i
                        || (h.link + 1..i).all(|l| self.unchanged.contains(&l)))
            })
            .collect()
    }
}

/// What a chain link's record says about its packet (in the run history).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KatRecord {
    /// `accepted`, `trimmed`, `refused`, or `none` (a link re-checked by
    /// hand: its agent didn't run, so it wrote no findings).
    pub verdict: String,
    /// The saved, checked packet (absent when refused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Where the agent's block is saved as it wrote it (`kat.raw.txt`; kept
    /// even when refused, to look at with `auto kat check`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    #[serde(default)]
    pub bytes: usize,
    #[serde(default)]
    pub max_bytes: usize,
    #[serde(default)]
    pub claims: usize,
    #[serde(default)]
    pub hypotheses: usize,
    /// Claims the budget cut (the whole packet has them all).
    #[serde(default, skip_serializing_if = "crate::exec::report::is_zero")]
    pub claims_dropped: usize,
    /// Demotions, trims and the reason for a refusal, in plain words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// `<history>/<chain id>.handover/<link>/`: the packet lives next to the
/// link's handover snapshot, so it is cleaned up with its run.
pub fn folder(home: &Path, chain_id: &str, link: usize) -> PathBuf {
    crate::chain::snapshot_dir(home, chain_id, link)
}

/// The text inside the last ```` ```kat ```` block of `reply` (an agent's
/// final message). Only the last block counts, so a block that appeared
/// earlier — quoted from a file the agent read — can't plant a packet.
pub fn extract(reply: &str) -> Option<String> {
    let lines: Vec<&str> = reply.lines().collect();
    let open = lines.iter().rposition(|l| opening_fence(l).is_some())?;
    let (fence_char, fence_len) = opening_fence(lines[open])?;
    // The block ends at a line of at least as many of the same fence
    // characters (Markdown's rule), or at the end of the reply.
    let body: Vec<&str> = lines[open + 1..]
        .iter()
        .take_while(|l| {
            let t = l.trim();
            !(t.len() >= fence_len && t.chars().all(|c| c == fence_char))
        })
        .copied()
        .collect();
    let text = body.join("\n");
    (!text.trim().is_empty()).then_some(text)
}

/// ```` ```kat ```` or `~~~kat` (any longer fence too): the fence
/// character and how many of them open the block.
fn opening_fence(line: &str) -> Option<(char, usize)> {
    let t = line.trim_start();
    let fence_char = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let rest = t.trim_start_matches(fence_char);
    let fence_len = t.len() - rest.len();
    (fence_len >= 3 && rest.trim().eq_ignore_ascii_case("kat")).then_some((fence_char, fence_len))
}
