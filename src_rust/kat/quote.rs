//! Finding a quoted piece of evidence in a file, and reading that file
//! safely. Agents quote well but count lines badly, so the agent gives the
//! words and auto works out where they are.
//!
//! - **Normalised, line by line:** CRLF, ANSI colour codes, curly quotes,
//!   non-breaking spaces and runs of spaces/tabs don't make a quote miss.
//!   Every line stays one line, so a match's line number is exact.
//! - **Across lines:** a space in the quote matches a line break, so a
//!   quote copied across two lines is found.
//! - **Context:** `prefix`/`suffix` tell repeated lines apart; when they
//!   don't match next to the quote, the quote alone still counts.
//! - **Reading:** only regular files inside the allowed folders (after
//!   following symlinks), never in a credentials folder, at most
//!   [`MAX_READ`] bytes. A file outside is never opened, so the gate can't
//!   be used to probe it.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Largest file the gate reads.
pub const MAX_READ: u64 = 8 * 1024 * 1024;
/// Shortest quote that counts as evidence (after normalising).
pub const MIN_QUOTE: usize = 8;

/// One line, normalised: no ANSI codes, straight quotes, single spaces,
/// trimmed.
fn normalise_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.trim_end_matches('\r').chars().peekable();
    let mut space = false;
    while let Some(c) = chars.next() {
        // ANSI escape: ESC [ … final byte (@ to ~).
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for d in chars.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
            }
            continue;
        }
        let c = match c {
            '\u{2018}' | '\u{2019}' | '\u{201b}' | '\u{2032}' => '\'',
            '\u{201c}' | '\u{201d}' | '\u{201f}' | '\u{2033}' => '"',
            '\u{a0}' | '\t' | '\r' => ' ',
            c => c,
        };
        if c == ' ' {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.push(c);
    }
    out
}

/// A file's text, normalised: one entry per line, joined with `\n`.
pub fn normalise(text: &str) -> String {
    text.split('\n')
        .map(normalise_line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// A quote, normalised as one line (its own line breaks become spaces).
pub fn normalise_quote(q: &str) -> String {
    normalise_line(&q.replace(['\n', '\r'], " "))
}

/// Where a quote was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// First and last line (1-based) of the chosen match.
    pub lines: (usize, usize),
    /// How many places match (after context narrowed them, if it did).
    pub count: usize,
    /// `prefix`/`suffix` were given but didn't match next to the quote.
    pub context_ignored: bool,
    /// Byte offsets of the chosen match in the normalised text.
    pub span: (usize, usize),
}

/// A normalised text made ready for many [`Text::find`] calls: flattening
/// a large log once instead of once per quote.
pub struct Text {
    pub norm: String,
    flat: String,
    /// Where each byte of `flat` is in `norm`: 4 bytes each, not 8, since a
    /// text is at most [`MAX_READ`] (a large log costs half the memory).
    at: Vec<u32>,
}

impl Text {
    pub fn new(norm: String) -> Text {
        let (flat, at) = flatten(&norm);
        Text { norm, flat, at }
    }

    /// [`find`] in this text.
    pub fn find(&self, exact: &str, prefix: Option<&str>, suffix: Option<&str>) -> Option<Found> {
        find_flat(&self.norm, &self.flat, &self.at, exact, prefix, suffix)
    }
}

/// Find `exact` in a normalised text. `None`: not there.
pub fn find(norm: &str, exact: &str, prefix: Option<&str>, suffix: Option<&str>) -> Option<Found> {
    let (flat, at_norm) = flatten(norm);
    find_flat(norm, &flat, &at_norm, exact, prefix, suffix)
}

fn find_flat(
    norm: &str,
    flat: &str,
    at_norm: &[u32],
    exact: &str,
    prefix: Option<&str>,
    suffix: Option<&str>,
) -> Option<Found> {
    let needle = normalise_quote(exact);
    if needle.is_empty() {
        return None;
    }
    let starts: Vec<usize> = flat.match_indices(&needle).map(|(i, _)| i).collect();
    if starts.is_empty() {
        return None;
    }
    let pre = prefix.map(normalise_quote).filter(|p| !p.is_empty());
    let suf = suffix.map(normalise_quote).filter(|s| !s.is_empty());
    let fits = |&i: &usize| {
        let before = flat[..i].trim_end();
        let after = flat[i + needle.len()..].trim_start();
        pre.as_deref().is_none_or(|p| before.ends_with(p))
            && suf.as_deref().is_none_or(|s| after.starts_with(s))
    };
    let narrowed: Vec<usize> = starts.iter().copied().filter(fits).collect();
    let wanted_context = pre.is_some() || suf.is_some();
    let (chosen, context_ignored) = if narrowed.is_empty() {
        (starts, wanted_context)
    } else {
        (narrowed, false)
    };
    let at = at_norm[chosen[0]] as usize;
    let end = at_norm[chosen[0] + needle.len() - 1] as usize + 1;
    Some(Found {
        lines: (line_at(norm, at), line_at(norm, end.saturating_sub(1))),
        count: chosen.len(),
        context_ignored,
        span: (at, end),
    })
}

/// `norm` as one line: each run of line breaks becomes one space (lines are
/// already trimmed, so a blank line between two others must not leave two
/// spaces a quote can't match). With it, where each of its bytes is in
/// `norm`, for line numbers and spans.
fn flatten(norm: &str) -> (String, Vec<u32>) {
    // Offsets past u32 (a text over 4 GB, never read by the gate) saturate.
    let off = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    let mut flat = String::with_capacity(norm.len());
    let mut at = Vec::with_capacity(norm.len());
    let mut gap = false;
    for (i, c) in norm.char_indices() {
        if c == '\n' {
            gap = true;
            continue;
        }
        if gap && !flat.is_empty() {
            flat.push(' ');
            at.push(off(i - 1));
        }
        gap = false;
        flat.push(c);
        at.extend((i..i + c.len_utf8()).map(off));
    }
    (flat, at)
}

/// The line (1-based) holding byte `offset` of a normalised text. Counts on
/// bytes, so an offset inside a multi-byte character (the last byte of a
/// quote ending in "é") is fine.
pub fn line_at(norm: &str, offset: usize) -> usize {
    let offset = offset.min(norm.len());
    norm.as_bytes()[..offset]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

/// Is a quote long enough to be evidence?
pub fn long_enough(q: &str) -> bool {
    normalise_quote(q).chars().count() >= MIN_QUOTE
}

/// Lines `from..=to` (1-based) of a normalised text, for showing.
pub fn lines(norm: &str, (from, to): (usize, usize)) -> String {
    norm.split('\n')
        .skip(from.saturating_sub(1))
        .take(to.saturating_sub(from) + 1)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The folders evidence may come from (resolved once).
#[derive(Debug, Clone, Default)]
pub struct Roots {
    /// Where relative paths start.
    pub base: PathBuf,
    /// Canonical allowed folders.
    pub allowed: Vec<PathBuf>,
}

impl Roots {
    /// `base` (the work folder) and `extra` folders (a link's `dirs`).
    pub fn new(base: &Path, extra: &[PathBuf]) -> Roots {
        let canon = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let mut allowed = vec![canon(base)];
        for d in extra {
            let c = canon(d);
            if !allowed.contains(&c) {
                allowed.push(c);
            }
        }
        Roots {
            base: base.to_path_buf(),
            allowed,
        }
    }

    /// The canonical file a path names, if it may be read: inside an
    /// allowed folder (after following symlinks), not in a credentials
    /// folder, a regular file. Never opens anything outside.
    pub fn resolve(&self, path: &str) -> Result<PathBuf, String> {
        let p = Path::new(path.trim());
        let joined = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.base.join(p)
        };
        let real = fs::canonicalize(&joined).map_err(|_| "file not found".to_string())?;
        if !self.allowed.iter().any(|a| real.starts_with(a)) {
            return Err("outside the allowed folders (not read)".into());
        }
        if crate::access::holds_secrets(&real) {
            return Err("in a credentials folder (not read)".into());
        }
        let meta = fs::metadata(&real).map_err(|e| e.to_string())?;
        if !meta.is_file() {
            return Err("not a regular file (not read)".into());
        }
        Ok(real)
    }

    /// Is `path` inside the allowed folders (lexically; it may not exist)?
    pub fn contains(&self, path: &str) -> bool {
        let p = Path::new(path.trim());
        let joined = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.base.join(p)
        };
        let real = resolve_existing(&crate::compose::normalize(&joined));
        self.allowed.iter().any(|a| real.starts_with(a)) && !crate::access::holds_secrets(&real)
    }

    /// `path` as shown to people: relative to the work folder when inside.
    pub fn show(&self, real: &Path) -> String {
        let base = fs::canonicalize(&self.base).unwrap_or_else(|_| self.base.clone());
        real.strip_prefix(&base)
            .map(|r| r.display().to_string())
            .unwrap_or_else(|_| real.display().to_string())
    }
}

/// A file's bytes (at most [`MAX_READ`]), and whether it was cut.
pub fn read_capped(real: &Path) -> Result<(Vec<u8>, bool), String> {
    let f = fs::File::open(real).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    f.take(MAX_READ + 1)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    let cut = buf.len() as u64 > MAX_READ;
    buf.truncate(MAX_READ as usize);
    Ok((buf, cut))
}

/// A path that may not exist yet (a file the next step should create),
/// resolved through its nearest existing folder, so it compares with the
/// canonical allowed folders (`/var` is `/private/var` on macOS; Windows
/// paths gain `\\?\`).
fn resolve_existing(p: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(real) = fs::canonicalize(&cur) {
            return rest.iter().rev().fold(real, |acc, part| acc.join(part));
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                cur = parent.to_path_buf();
            }
            _ => return p.to_path_buf(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalising_keeps_lines_and_ignores_cosmetics() {
        let text = "a\r\n  \u{1b}[31mred\u{1b}[0m   text \u{201c}q\u{201d}\n\tlast";
        assert_eq!(normalise(text), "a\nred text \"q\"\nlast");
    }

    #[test]
    fn finds_quotes_with_lines_across_breaks_and_by_context() {
        let norm = normalise(
            "one\nalign_offset=37px after reinit\ntwo\nalign_offset=37px after reinit\nend",
        );
        let f = find(&norm, "align_offset=37px", None, None).unwrap();
        assert_eq!((f.lines, f.count), ((2, 2), 2));
        let f = find(&norm, "align_offset=37px", Some("two"), None).unwrap();
        assert_eq!((f.lines, f.count, f.context_ignored), ((4, 4), 1, false));
        let f = find(&norm, "align_offset=37px", Some("nowhere"), None).unwrap();
        assert!(f.context_ignored && f.count == 2);
        // A quote copied across a line break.
        let f = find(&norm, "after reinit two", None, None).unwrap();
        assert_eq!(f.lines, (2, 3));
        assert!(find(&norm, "align_offset=38px", None, None).is_none());
    }

    #[test]
    fn quotes_ending_in_a_multibyte_character_are_found() {
        let norm = normalise("menu\nle prix du café\nfin");
        let f = find(&norm, "le prix du café", None, None).unwrap();
        assert_eq!(f.lines, (2, 2));
    }

    #[test]
    fn a_quote_across_a_blank_line_is_found_on_the_right_lines() {
        let norm =
            normalise("intro\nfirst paragraph ends here\n\n   \nsecond paragraph starts\nend");
        let f = find(&norm, "ends here\n\nsecond paragraph", None, None).unwrap();
        assert_eq!(f.lines, (2, 5));
        assert_eq!(&norm[f.span.0..f.span.1], "ends here\n\n\nsecond paragraph");
        let f = find(
            &norm,
            "second paragraph starts end",
            Some("ends here"),
            None,
        )
        .unwrap();
        assert_eq!((f.lines, f.context_ignored), ((5, 6), false));
    }

    #[test]
    fn short_quotes_are_not_evidence() {
        assert!(!long_enough("ok"));
        assert!(long_enough("loss=nan at step 30"));
    }
}
