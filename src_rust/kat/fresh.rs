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
//! | changed, the quote is gone, its prefix (which stood before it) isn't | changed: was X, now Y |
//! | changed, the quote and its context are gone   | stale   |
//!
//! `absent` evidence is fresh while the text is still absent, stale once
//! it appears. New commits since the packet are reported for the whole
//! packet: the code may have moved on under it.

use std::path::Path;

use super::gate::{Admitted, Checked};
use super::quote::{self, Roots};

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

/// Look at one piece of evidence again. The file is reached through the
/// same rules as at admission (`roots`: inside the folders the producing
/// agent could read, never a credentials folder, a regular file), so a
/// saved packet can't be turned into a way to read something else.
pub fn look(e: &Checked, roots: &Roots) -> Verdict {
    let stale = |why: &str| Verdict::Stale { why: why.into() };
    let real = match roots.resolve(&e.file) {
        Ok(real) => real,
        Err(why) => return stale(&format!("the file can't be read any more ({why})")),
    };
    // The path now leads somewhere else (swapped for a link to another
    // file, even one inside the folders): not the file that was checked.
    if real != Path::new(&e.file) {
        return stale("the path now leads to a different file (not read)");
    }
    let Ok((bytes, cut_off)) = quote::read_capped(&real) else {
        return stale("the file can't be read any more");
    };
    if bytes.len() as u64 == e.size && crate::history::fnv_hex(&bytes) == e.hash {
        return Verdict::Fresh;
    }
    let norm = || quote::normalise(&String::from_utf8_lossy(&bytes));
    // Absence is judged on the whole file: a line appended to a log can be
    // exactly the thing that was absent.
    if let Some(text) = &e.absent {
        if cut_off {
            return stale("the file is now too large to show that something is absent");
        }
        return match quote::find(&norm(), text, None, None) {
            None => Verdict::Holds,
            Some(f) => Verdict::Stale {
                why: format!("it is no longer absent (line {})", f.lines.0),
            },
        };
    }
    // Only appended to (a log): the old content is still there, unchanged.
    let old = e.size as usize;
    if bytes.len() > old && crate::history::fnv_hex(&bytes[..old]) == e.hash {
        let lines = bytes[old..].iter().filter(|b| **b == b'\n').count();
        return Verdict::Grew { lines };
    }
    let norm = norm();
    let exact = e.exact.as_deref().unwrap_or_default();
    let found = quote::find(&norm, exact, e.prefix.as_deref(), e.suffix.as_deref())
        // Its context matched when checked and doesn't now: the line that
        // was quoted changed, and the same text elsewhere is another line
        // (a repeated log line), not this one moved.
        .filter(|f| !(e.context_held && f.context_ignored));
    match found {
        Some(f) => match e.lines {
            Some((from, _)) if from != f.lines.0 => Verdict::Moved {
                from,
                to: f.lines.0,
            },
            _ => Verdict::Holds,
        },
        // Its prefix tells where the quote was only if it stood right
        // before it when checked (else it was ignored then, and the line
        // after it was never the quote's).
        None => match e
            .prefix
            .as_deref()
            .filter(|_| e.context_held)
            .and_then(|p| line_after(&norm, p))
        {
            Some(now) => Verdict::Changed { now },
            None => stale("the quoted text is no longer in the file"),
        },
    }
}

/// What now stands where the quote used to start: the line of the first
/// character after its `prefix` (which may end the line before), for
/// "was X, now Y".
fn line_after(norm: &str, prefix: &str) -> Option<String> {
    let f = quote::find(norm, prefix, None, None)?;
    if f.count != 1 {
        return None;
    }
    let after = norm[f.span.1..]
        .char_indices()
        .find(|(_, c)| !c.is_whitespace())
        .map_or(norm.len(), |(i, _)| f.span.1 + i);
    let line = quote::line_at(norm, after);
    Some(crate::kat::packet::cut(
        &quote::lines(norm, (line, line)),
        160,
    ))
}

/// Every piece of evidence in a packet, in order (claims, then evidence),
/// reached through the folders saved with the packet.
pub fn look_all(a: &Admitted) -> Vec<Vec<Verdict>> {
    let roots = a.roots();
    a.claims
        .iter()
        .map(|c| c.evidence.iter().map(|e| look(e, &roots)).collect())
        .collect()
}

/// Has the repository the packet was made in moved on since?
pub fn code_moved(a: &Admitted) -> bool {
    match (&a.git_head, crate::handover::git::head(Path::new(&a.base))) {
        (Some(then), Some(now)) => *then != now,
        _ => false,
    }
}
