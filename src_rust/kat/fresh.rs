//! On delivery (and on `auto resume`, maybe hours later), auto looks at
//! every piece of evidence again and says what it finds, so the next agent
//! knows what still holds. This is auto's own addition: a kinesin never
//! checks its cargo on arrival.
//!
//! | The cited file…                               | Verdict |
//! |-----------------------------------------------|---------|
//! | is byte-for-byte the same                     | fresh   |
//! | only grew (the old bytes are an exact prefix) | grew: holds as of then; N newer lines |
//! | changed, the quote is still there             | holds (same lines) or moved (other lines) |
//! | changed, the quote is gone, its prefix isn't  | changed: was X, now Y |
//! | changed, the quote and its context are gone   | stale   |
//!
//! `absent` evidence is fresh while the text is still absent, stale once
//! it appears. New commits since the packet are reported for the whole
//! packet: the code may have moved on under it.

use super::gate::{Admitted, Checked};
use super::quote;

/// What auto found when it looked again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Fresh,
    /// The file only grew: `lines` newer lines.
    Grew {
        lines: usize,
    },
    /// Changed elsewhere; the quote is where it was.
    Holds,
    Moved {
        from: usize,
        to: usize,
    },
    /// The quote's line now reads differently.
    Changed {
        now: String,
    },
    /// Gone (or the file is), with why.
    Stale {
        why: String,
    },
}

impl Verdict {
    pub fn label(&self) -> String {
        match self {
            Verdict::Fresh => "fresh".into(),
            Verdict::Grew { lines } => format!("holds as of then; {lines} newer lines since"),
            Verdict::Holds => "holds (the file changed elsewhere)".into(),
            Verdict::Moved { from, to } => format!("holds, moved from line {from} to {to}"),
            Verdict::Changed { .. } => "changed".into(),
            Verdict::Stale { why } => format!("stale, re-verify: {why}"),
        }
    }

    pub fn is_stale(&self) -> bool {
        matches!(self, Verdict::Stale { .. } | Verdict::Changed { .. })
    }
}

/// Look at one piece of evidence again.
pub fn look(e: &Checked) -> Verdict {
    let stale = |why: &str| Verdict::Stale { why: why.into() };
    let path = std::path::Path::new(&e.file);
    let Ok((bytes, _)) = quote::read_capped(path) else {
        return stale("the file is gone or can't be read");
    };
    if bytes.len() as u64 == e.size && crate::history::fnv_hex(&bytes) == e.hash {
        return Verdict::Fresh;
    }
    // Only appended to (a log): the old content is still there, unchanged.
    let old = e.size as usize;
    if bytes.len() > old && crate::history::fnv_hex(&bytes[..old]) == e.hash {
        let lines = bytes[old..].iter().filter(|b| **b == b'\n').count();
        return Verdict::Grew { lines };
    }
    let norm = quote::normalise(&String::from_utf8_lossy(&bytes));
    if let Some(text) = &e.absent {
        return match quote::find(&norm, text, None, None) {
            None => Verdict::Holds,
            Some(f) => Verdict::Stale {
                why: format!("it is no longer absent (line {})", f.lines.0),
            },
        };
    }
    let exact = e.exact.as_deref().unwrap_or_default();
    match quote::find(&norm, exact, e.prefix.as_deref(), e.suffix.as_deref()) {
        Some(f) => match e.lines {
            Some((from, _)) if from != f.lines.0 => Verdict::Moved {
                from,
                to: f.lines.0,
            },
            _ => Verdict::Holds,
        },
        None => match e.prefix.as_deref().and_then(|p| line_after(&norm, p)) {
            Some(now) => Verdict::Changed { now },
            None => stale("the quoted text is no longer in the file"),
        },
    }
}

/// The line where `prefix` now sits (the quote's old neighbourhood), for
/// "was X, now Y".
fn line_after(norm: &str, prefix: &str) -> Option<String> {
    let f = quote::find(norm, prefix, None, None)?;
    if f.count != 1 {
        return None;
    }
    let line = quote::lines(norm, (f.lines.1, f.lines.1));
    Some(crate::kat::packet::cut(&line, 300))
}

/// Every piece of evidence in a packet, in order (claims, then evidence).
pub fn look_all(a: &Admitted) -> Vec<Vec<Verdict>> {
    a.claims
        .iter()
        .map(|c| c.evidence.iter().map(look).collect())
        .collect()
}

/// Has the repository moved on since the packet was admitted?
pub fn code_moved(a: &Admitted, base: &std::path::Path) -> bool {
    match (&a.git_head, crate::handover::git::head(base)) {
        (Some(then), Some(now)) => *then != now,
        _ => false,
    }
}
