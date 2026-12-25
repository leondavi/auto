//! Finding a quoted piece of evidence in a file, and reading that file
//! safely. Agents quote well but count lines badly, so the agent gives the
//! words and auto works out where they are.
//!
//! - **Normalised, line by line:** CRLF, ANSI colour codes, curly quotes,
//!   non-breaking spaces and runs of spaces/tabs don't make a quote miss.
//!   Every line stays one line, so a match's line number is exact.
//! - **Across lines:** a space in the quote matches a line break, so a
//!   quote copied across two lines is found.
//! - **Copying slips:** a wrapped comment quoted without its `#` or `//`,
//!   `\t` or `\n` that JSON decoded, and an escaped string (`\"`) quoted
//!   with plain quotes are found too ([`Text::find`]).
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
    plain: Flat,
    /// The same text with comment markers taken off the start of each line,
    /// built on the first quote that misses `plain`.
    uncommented: std::cell::OnceCell<Flat>,
    /// The same text with the backslash taken out of `\"`, `\'` and `\\`
    /// (escaped strings in code), built on the first quote that misses the
    /// others.
    unescaped: std::cell::OnceCell<Flat>,
}

/// A text as one line, with where each of its bytes is in the normalised
/// text: 4 bytes each, not 8, since a text is at most [`MAX_READ`] (a large
/// log costs half the memory).
struct Flat {
    flat: String,
    at: Vec<u32>,
}

impl Text {
    pub fn new(norm: String) -> Text {
        let (flat, at) = flatten(&norm);
        Text {
            norm,
            plain: Flat { flat, at },
            uncommented: std::cell::OnceCell::new(),
            unescaped: std::cell::OnceCell::new(),
        }
    }

    /// [`find`] in this text.
    pub fn find(&self, exact: &str, prefix: Option<&str>, suffix: Option<&str>) -> Option<Found> {
        let pre = prefix.map(normalise_quote).filter(|p| !p.is_empty());
        let suf = suffix.map(normalise_quote).filter(|s| !s.is_empty());
        let (pre, suf) = (pre.as_deref(), suf.as_deref());
        let needle = normalise_quote(exact);
        if needle.is_empty() {
            return None;
        }
        // JSON turned the `\t` an agent typed into a tab; the code has the
        // two characters (likewise `\n`, `\r`, and `\b` and `\f`, as in
        // `C:\build`).
        let escaped = (exact.contains(['\t', '\n', '\r', '\u{8}', '\u{c}'])).then(|| {
            normalise_quote(
                &exact
                    .replace('\t', "\\t")
                    .replace('\n', "\\n")
                    .replace('\r', "\\r")
                    .replace('\u{8}', "\\b")
                    .replace('\u{c}', "\\f"),
            )
        });
        let tries = std::iter::once(&needle).chain(escaped.as_ref());
        if let Some(f) = tries
            .clone()
            .find_map(|n| find_flat(&self.norm, &self.plain, n, pre, suf))
        {
            return Some(f);
        }
        // A comment wrapped over lines, quoted without the `#` or `//` that
        // starts each of its lines.
        let uncommented = self.uncommented.get_or_init(|| uncomment(&self.norm));
        let bare = normalise_quote(
            &exact
                .split('\n')
                .map(|l| strip_marker(l.trim()))
                .collect::<Vec<_>>()
                .join(" "),
        );
        if let Some(f) = std::iter::once(&bare)
            .chain(tries.clone())
            .find_map(|n| find_flat(&self.norm, uncommented, n, pre, suf))
        {
            return Some(f);
        }
        // An escaped string in code (`echo "{\"ok\": 1}"`), quoted with
        // plain quotes: the agent's JSON decoded the backslashes away, or it
        // never wrote them.
        let unescaped = self.unescaped.get_or_init(|| unescape(&self.norm));
        { tries }.find_map(|n| find_flat(&self.norm, unescaped, n, pre, suf))
    }
}

/// Find `exact` in a normalised text. `None`: not there. A quote that
/// starts or ends with a letter or digit must start or end a word in the
/// text (`WINDOW=6` is not in `WINDOW=60`). When it misses, auto tries
/// again with tabs and line breaks written back as `\t`/`\n` (JSON decoded
/// them), with comment markers (`#`, `//`, `*`, `--`, `;`) taken off the
/// start of each line (a wrapped comment quoted without them), and with the
/// backslash taken out of the text's `\"`, `\'` and `\\` (an escaped string
/// quoted with plain quotes).
pub fn find(norm: &str, exact: &str, prefix: Option<&str>, suffix: Option<&str>) -> Option<Found> {
    Text::new(norm.to_string()).find(exact, prefix, suffix)
}

/// Part of a word: a quote that ends on one must not stop inside a word.
fn wordy(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn find_flat(
    norm: &str,
    text: &Flat,
    needle: &str,
    pre: Option<&str>,
    suf: Option<&str>,
) -> Option<Found> {
    let (flat, at_norm) = (&text.flat, &text.at);
    if needle.is_empty() {
        return None;
    }
    let first_wordy = needle.chars().next().is_some_and(wordy);
    let last_wordy = needle.chars().next_back().is_some_and(wordy);
    let whole = |&i: &usize| {
        (!first_wordy || !flat[..i].chars().next_back().is_some_and(wordy))
            && (!last_wordy || !flat[i + needle.len()..].chars().next().is_some_and(wordy))
    };
    // Where it starts as whole words. After a match that isn't, look again
    // one character on: the whole-word match can overlap it (`0 0 0` in
    // `10 0 0 0`).
    let mut starts: Vec<usize> = Vec::new();
    let mut from = 0;
    while let Some(i) = flat[from..].find(needle).map(|i| i + from) {
        from = if whole(&i) {
            starts.push(i);
            i + needle.len()
        } else {
            i + flat[i..].chars().next().map_or(1, char::len_utf8)
        };
    }
    if starts.is_empty() {
        return None;
    }
    let fits = |&i: &usize| {
        let before = flat[..i].trim_end();
        let after = flat[i + needle.len()..].trim_start();
        pre.is_none_or(|p| before.ends_with(p)) && suf.is_none_or(|s| after.starts_with(s))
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

/// A line without the comment marker that starts it (`#`, `##`, `//`,
/// `///`, `//!`, `*`, `--`, `;`), when a space or the line's end follows.
fn strip_marker(line: &str) -> &str {
    let rest = if let Some(r) = line.strip_prefix("//") {
        r.strip_prefix(['/', '!']).unwrap_or(r)
    } else if let Some(r) = line.strip_prefix("--") {
        r
    } else if line.starts_with(['#', ';']) {
        line.trim_start_matches(['#', ';'])
    } else if let Some(r) = line.strip_prefix('*') {
        r
    } else {
        return line;
    };
    if rest.is_empty() {
        rest
    } else {
        rest.strip_prefix(' ').unwrap_or(line)
    }
}

/// A normalised text with each line's comment marker taken off, flattened,
/// with where each byte is in the original normalised text.
fn uncomment(norm: &str) -> Flat {
    let off = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    let mut bare = String::with_capacity(norm.len());
    let mut map: Vec<u32> = Vec::with_capacity(norm.len());
    let mut start = 0;
    for line in norm.split('\n') {
        let kept = strip_marker(line);
        let skip = line.len() - kept.len();
        bare.push_str(kept);
        map.extend((start + skip..start + line.len()).map(off));
        // The line break (none after the last line: it maps past the end).
        bare.push('\n');
        map.push(off(start + line.len()));
        start += line.len() + 1;
    }
    bare.pop();
    map.pop();
    let (flat, at) = flatten(&bare);
    let at = at.into_iter().map(|i| map[i as usize]).collect();
    Flat { flat, at }
}

/// A normalised text with the backslash taken out of `\"`, `\'` and `\\`,
/// flattened, with where each byte is in the original normalised text.
fn unescape(norm: &str) -> Flat {
    let off = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    let mut bare = String::with_capacity(norm.len());
    let mut map: Vec<u32> = Vec::with_capacity(norm.len());
    let mut chars = norm.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let (i, c) = match (c, chars.peek()) {
            ('\\', Some(&(j, n @ ('"' | '\'' | '\\')))) => {
                chars.next();
                (j, n)
            }
            _ => (i, c),
        };
        bare.push(c);
        map.extend((i..i + c.len_utf8()).map(off));
    }
    let (flat, at) = flatten(&bare);
    let at = at.into_iter().map(|i| map[i as usize]).collect();
    Flat { flat, at }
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
    fn a_quote_must_not_stop_inside_a_word() {
        let norm = normalise("WINDOW=60\nlimit=100 per client\ntimeout 300");
        assert!(find(&norm, "WINDOW=6", None, None).is_none());
        assert!(find(&norm, "limit=10", None, None).is_none());
        assert!(find(&norm, "imit=100 per", None, None).is_none());
        assert!(find(&norm, "timeout 30", None, None).is_none());
        assert_eq!(find(&norm, "WINDOW=60", None, None).unwrap().lines, (1, 1));
        assert_eq!(
            find(&norm, "timeout 300", None, None).unwrap().lines,
            (3, 3)
        );
        // Punctuation at either end needs no word boundary.
        assert!(find(&norm, "=100 per", None, None).is_some());
        // A later whole-word match still counts.
        let norm = normalise("MAX_RETRY_COUNT=1\nMAX_RETRY=3");
        let f = find(&norm, "MAX_RETRY", None, None).unwrap();
        assert_eq!((f.lines, f.count), ((2, 2), 1));
    }

    #[test]
    fn a_wrapped_comment_quoted_without_its_markers_is_found() {
        // docs/benchmarks/kat/tasks/t5_throttle/repo/lib/clientid.sh
        let text = "# The limiter's bucket for a client id. Ids are case-insensitive, and some\n\
# SDKs append a release suffix after a dash (\"mobile-ios\" -> \"mobile\"), which\n\
# must not count as a separate client.\n\
bucket_of() {\n";
        let norm = normalise(text);
        let f = find(
            &norm,
            "some SDKs append a release suffix after a dash",
            None,
            None,
        )
        .unwrap();
        assert_eq!((f.lines, f.count), ((1, 2), 1));
        assert_eq!(
            &norm[f.span.0..f.span.1],
            "some\n# SDKs append a release suffix after a dash"
        );
        let f = find(
            &norm,
            "which must not count as a separate client.",
            None,
            None,
        )
        .unwrap();
        assert_eq!(f.lines, (2, 3));
        // Quoted with the line break and markers, or starting at a marker.
        let f = find(&norm, "# SDKs append a release suffix after a dash (\"mobile-ios\" -> \"mobile\"), which\n# must not", None, None).unwrap();
        assert_eq!(f.lines, (2, 3));
        // Other markers, and a blank comment line in between.
        let norm = normalise("x = 1 // the cache is\n// rebuilt on every\n//\n// start\n");
        assert_eq!(
            find(&norm, "the cache is rebuilt on every start", None, None)
                .unwrap()
                .lines,
            (1, 4)
        );
        let norm =
            normalise("/* first part\n * second part\n */\n-- sql says\n-- more\n; ini\n; too");
        assert_eq!(
            find(&norm, "first part second part", None, None)
                .unwrap()
                .lines,
            (1, 2)
        );
        assert_eq!(
            find(&norm, "sql says more", None, None).unwrap().lines,
            (4, 5)
        );
        assert_eq!(find(&norm, "ini too", None, None).unwrap().lines, (6, 7));
        // Code that only looks like a marker is not stripped.
        let norm = normalise("value = 3\n*ptr = 4\n#include <x>");
        assert!(find(&norm, "value = 3 ptr = 4", None, None).is_none());
        assert!(find(&norm, "ptr = 4 include", None, None).is_none());
    }

    #[test]
    fn json_decoded_escapes_match_the_backslashes_in_code() {
        let norm = normalise(
            "BEGIN { x = 1 }\n{ gsub(/^[ \\t]+|[ \\t]+$/, \"\", $2); print \"a\\nb\" }\n",
        );
        // The agent typed `\t` and `\n` inside JSON: they arrive as a tab and a line break.
        let f = find(&norm, "gsub(/^[ \t]+|[ \t]+$/, \"\", $2)", None, None).unwrap();
        assert_eq!(f.lines, (2, 2));
        let f = find(&norm, "print \"a\nb\" }", None, None).unwrap();
        assert_eq!(f.lines, (2, 2));
        // A real line break between lines still matches as before.
        let f = find(&norm, "x = 1 }\n{ gsub", None, None).unwrap();
        assert_eq!(f.lines, (1, 2));
    }

    #[test]
    fn a_whole_word_match_that_overlaps_a_partial_one_is_found() {
        // The first place `0 0 0` appears starts inside `10`; the whole-word
        // one starts a character later, overlapping it.
        let norm = normalise("grid:\n10 0 0 0\n");
        let f = find(&norm, "0 0 0", None, None).unwrap();
        assert_eq!((f.lines, f.count), ((2, 2), 1));
        assert_eq!(&norm[f.span.0..f.span.1], "0 0 0");
        let norm = normalise("retry retry retry_count=3");
        assert!(find(&norm, "retry retry", None, None).is_some());
    }

    #[test]
    fn quotes_of_escaped_strings_in_code_are_found() {
        // The code escapes its inner quotes; the agent's JSON decoded them
        // (or it never wrote the backslashes): `"` where the file has `\"`.
        let norm = normalise(
            "log() {\n  echo \"{\\\"level\\\": \\\"$1\\\", \\\"msg\\\": \\\"$2\\\"}\"\n}\nWIN = \"C:\\\\build\\\\out\"\n",
        );
        let f = find(&norm, r#"echo "{"level": "$1", "msg": "$2"}""#, None, None).unwrap();
        assert_eq!(f.lines, (2, 2));
        assert!(norm[f.span.0..f.span.1].starts_with("echo \"{\\\"level"));
        assert!(norm[f.span.0..f.span.1].ends_with("\\\"}\""));
        // `\\` in code, quoted with one backslash.
        let f = find(&norm, r#"WIN = "C:\build\out""#, None, None).unwrap();
        assert_eq!(f.lines, (4, 4));
        // JSON's `\b` and `\f` are characters too: written back as typed.
        let f = find(&norm, "WIN = \"C:\u{8}uild\\out\"", None, None).unwrap();
        assert_eq!(f.lines, (4, 4));
        // Still not a partial word, and not a different string.
        assert!(find(&norm, r#"echo "{"level": "$1", "msg": "$3"}""#, None, None).is_none());
    }

    #[test]
    fn short_quotes_are_not_evidence() {
        assert!(!long_enough("ok"));
        assert!(long_enough("loss=nan at step 30"));
    }
}
