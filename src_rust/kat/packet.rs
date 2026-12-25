//! The packet an agent writes (`kat/1`): cargo recognition. A typed shape
//! the gate can check; unknown fields are refused, so a misspelt field
//! never silently drops evidence. Lists that are often written as plain
//! text (hypotheses, places to look) accept a string too.

use serde::{Deserialize, Serialize};

/// A packet as the producing agent writes it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Packet {
    /// `"kat/1"` (optional inside a reply block).
    #[serde(rename = "auto", default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    /// One or two sentences: where the work stands.
    pub summary: String,
    /// Observations, most important first, each with evidence.
    #[serde(default)]
    pub claims: Vec<Claim>,
    /// Inferences and suspicions: things to test, not facts.
    #[serde(default)]
    pub hypotheses: Vec<Hypothesis>,
    #[serde(default)]
    pub open_questions: Vec<String>,
    /// Where the next step should look first.
    #[serde(default)]
    pub next_focus: Vec<Focus>,
    /// What was not looked at in depth (not: irrelevant).
    #[serde(default)]
    pub not_examined: Vec<NotExamined>,
}

/// An observation and what supports it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub claim: String,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
}

/// One piece of evidence: a verbatim quote from a file (`exact`, with
/// optional `prefix`/`suffix` to tell repeated lines apart, as in W3C's
/// TextQuoteSelector), or text that must NOT be in the file (`absent`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absent: Option<String>,
    /// What the quote demonstrates, in a few words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shows: Option<String>,
}

/// A hypothesis: `"text"` or `{"claim": "…", "test": "…"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Hypothesis {
    Text(String),
    Full {
        claim: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        test: Option<String>,
    },
}

impl Hypothesis {
    pub fn new(claim: &str, test: Option<&str>) -> Hypothesis {
        Hypothesis::Full {
            claim: claim.to_string(),
            test: test.map(String::from),
        }
    }

    pub fn claim(&self) -> &str {
        match self {
            Hypothesis::Text(t) => t,
            Hypothesis::Full { claim, .. } => claim,
        }
    }

    pub fn test(&self) -> Option<&str> {
        match self {
            Hypothesis::Text(_) => None,
            Hypothesis::Full { test, .. } => test.as_deref(),
        }
    }
}

/// A place to look: `"src/x.rs"` or `{"path": "…", "why": "…"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Focus {
    Path(String),
    Full {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
    },
}

impl Focus {
    pub fn path(&self) -> &str {
        match self {
            Focus::Path(p) => p,
            Focus::Full { path, .. } => path,
        }
    }

    pub fn why(&self) -> Option<&str> {
        match self {
            Focus::Path(_) => None,
            Focus::Full { why, .. } => why.as_deref(),
        }
    }
}

/// Something not examined in depth: `"path"` or `{"path", "reason"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum NotExamined {
    Path(String),
    Full {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
}

impl NotExamined {
    pub fn path(&self) -> &str {
        match self {
            NotExamined::Path(p) => p,
            NotExamined::Full { path, .. } => path,
        }
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            NotExamined::Path(_) => None,
            NotExamined::Full { reason, .. } => reason.as_deref(),
        }
    }
}

/// Length caps per field (characters). Longer text is shortened, never
/// refused: a quote shortened at its end is still a quote.
pub mod caps {
    pub const SUMMARY: usize = 600;
    pub const TEXT: usize = 400;
    pub const QUOTE: usize = 600;
    pub const CONTEXT: usize = 200;
    pub const PATH: usize = 300;
    pub const ITEMS: usize = 20;
    pub const EVIDENCE: usize = 5;
}

/// Shorten `s` to `n` characters, keeping the start.
pub fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}

/// How a list cut to [`caps::ITEMS`] names what it lost: the first few
/// items by name, then how many more.
fn dropped_note(list: &str, items: &[String]) -> String {
    const NAMED: usize = 5;
    let mut names: Vec<String> = items
        .iter()
        .take(NAMED)
        .map(|i| format!("\"{}\"", cut(i, 60)))
        .collect();
    if items.len() > NAMED {
        names.push(format!("and {} more", items.len() - NAMED));
    }
    format!(
        "{list} past the first {} were cut: {}",
        caps::ITEMS,
        names.join(", ")
    )
}

/// Shorten `s` to `n` characters, keeping the end (a quote's `prefix`
/// must stay next to the quote).
pub fn cut_start(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n {
        s.to_string()
    } else {
        s.chars().skip(count - n).collect()
    }
}

impl Packet {
    /// Apply the length caps (in place). Returns what was shortened.
    pub fn cap(&mut self) -> Vec<String> {
        use caps::*;
        let mut notes = Vec::new();
        let mut note = |what: &str| {
            if !notes.iter().any(|n: &String| n == what) {
                notes.push(what.to_string());
            }
        };
        if self.summary.chars().count() > SUMMARY {
            self.summary = cut(&self.summary, SUMMARY);
            note("the summary was shortened");
        }
        // Name what each list loses, so the next step knows what is missing.
        let dropped: [(&str, Vec<String>); 5] = [
            (
                "claims",
                self.claims
                    .iter()
                    .skip(ITEMS)
                    .map(|c| c.claim.clone())
                    .collect(),
            ),
            (
                "hypotheses",
                self.hypotheses
                    .iter()
                    .skip(ITEMS)
                    .map(|h| h.claim().to_string())
                    .collect(),
            ),
            (
                "open questions",
                self.open_questions.iter().skip(ITEMS).cloned().collect(),
            ),
            (
                "where to look",
                self.next_focus
                    .iter()
                    .skip(ITEMS)
                    .map(|f| f.path().to_string())
                    .collect(),
            ),
            (
                "not examined",
                self.not_examined
                    .iter()
                    .skip(ITEMS)
                    .map(|n| n.path().to_string())
                    .collect(),
            ),
        ];
        for (list, items) in dropped.iter().filter(|(_, items)| !items.is_empty()) {
            note(&dropped_note(list, items));
        }
        self.claims.truncate(ITEMS);
        self.hypotheses.truncate(ITEMS);
        self.open_questions.truncate(ITEMS);
        self.next_focus.truncate(ITEMS);
        self.not_examined.truncate(ITEMS);
        for c in &mut self.claims {
            c.claim = cut(&c.claim, TEXT);
            if c.evidence.len() > EVIDENCE {
                c.evidence.truncate(EVIDENCE);
                note("claims keep at most 5 pieces of evidence");
            }
            for e in &mut c.evidence {
                e.path = cut(&e.path, PATH);
                e.exact = e.exact.as_deref().map(|q| cut_quote(q, QUOTE));
                e.absent = e.absent.as_deref().map(|q| cut_quote(q, QUOTE));
                e.prefix = e.prefix.as_deref().map(|q| cut_start(q, CONTEXT));
                e.suffix = e.suffix.as_deref().map(|q| cut_plain(q, CONTEXT));
                e.shows = e.shows.as_deref().map(|s| cut(s, TEXT));
            }
        }
        for h in &mut self.hypotheses {
            *h = Hypothesis::new(
                &cut(h.claim(), TEXT),
                h.test().map(|t| cut(t, TEXT)).as_deref(),
            );
        }
        for q in &mut self.open_questions {
            *q = cut(q, TEXT);
        }
        for f in &mut self.next_focus {
            *f = Focus::Full {
                path: cut(f.path(), PATH),
                why: f.why().map(|w| cut(w, TEXT)),
            };
        }
        notes
    }
}

/// Shorten without an ellipsis (a quote must stay verbatim).
fn cut_plain(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// A quote shortened to `n` characters at a space when it has one: a quote
/// ending inside a word doesn't match (the check wants whole words).
fn cut_quote(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let cut = cut_plain(s, n + 1);
    match cut.rfind(char::is_whitespace) {
        Some(i) if i > 0 => cut[..i].trim_end().to_string(),
        _ => cut_plain(s, n),
    }
}

/// A findings block that is almost JSON, made strict: the slips agents
/// make writing JSON by hand that have only one reading. Inside strings, a
/// backslash before a character JSON can't escape (`\d` in a regex, `\U` in
/// a Windows path) stands for itself, and a real line break or tab is
/// written as `\n` or `\t`; a comma before a closing `}` or `]` is left
/// out. `None` when nothing needed repairing; otherwise the text and what
/// was repaired, in words.
pub fn repair(raw: &str) -> Option<(String, Vec<&'static str>)> {
    let mut out = String::with_capacity(raw.len() + 16);
    let mut fixed: Vec<&'static str> = Vec::new();
    let mut note = |what: &'static str| {
        if !fixed.contains(&what) {
            fixed.push(what);
        }
    };
    let mut in_string = false;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if in_string {
            match c {
                '"' => in_string = false,
                '\\' => match chars.peek() {
                    Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't' | 'u') => {
                        out.push(c);
                        out.extend(chars.next());
                        continue;
                    }
                    _ => {
                        note("a backslash JSON can't escape (kept as a backslash)");
                        out.push_str("\\\\");
                        continue;
                    }
                },
                '\n' | '\r' | '\t' => {
                    note("a line break or tab typed inside a string");
                    out.push_str(match c {
                        '\n' => "\\n",
                        '\r' => "\\r",
                        _ => "\\t",
                    });
                    continue;
                }
                _ => {}
            }
        } else if c == '"' {
            in_string = true;
        } else if c == ',' {
            let mut ahead = chars.clone();
            while ahead.next_if(|n| n.is_whitespace()).is_some() {}
            if matches!(ahead.peek(), Some('}' | ']')) {
                note("a comma before a closing bracket");
                continue;
            }
        }
        out.push(c);
    }
    (!fixed.is_empty()).then_some((out, fixed))
}
