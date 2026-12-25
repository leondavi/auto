//! The gate (kinesin's neck linker: what commits a step). auto, not the
//! agent, decides whether a packet may travel:
//!
//! - **accepted:** it parsed, and every claim kept has evidence auto found.
//! - **trimmed:** it was over its byte budget (kinesin's stall force), so
//!   the least important parts were left out, each one named.
//! - **refused:** it isn't a packet, or even its core doesn't fit.
//!
//! On the way a claim can be *demoted* to a hypothesis, never silently
//! dropped: its quote wasn't found, its file couldn't be read, or it only
//! cites a file the same step wrote (self-citation proves nothing). The
//! gate never judges whether a quote proves its claim.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::packet::{caps, cut, Evidence, Focus, Hypothesis, NotExamined, Packet};
use super::quote::{self, Roots};

/// What the gate needs besides the packet.
#[derive(Debug, Clone, Default)]
pub struct GateCtx {
    pub roots: Roots,
    pub max_bytes: usize,
    /// Files the producing step wrote (its outputs, and targets it
    /// changed), canonical: they can't support its own claims.
    pub self_written: Vec<PathBuf>,
    /// When the producing step started: other files changed since then get
    /// a note (a test log the step produced is fine evidence; it's said).
    pub step_started: Option<SystemTime>,
}

/// A packet the gate let through, as saved and delivered.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Admitted {
    #[serde(rename = "auto")]
    pub header: String,
    /// `accepted` or `trimmed`.
    pub verdict: String,
    pub bytes: usize,
    pub max_bytes: usize,
    /// When it was admitted (ms since the epoch).
    pub admitted_at: u64,
    /// The work folder relative paths started from (and whose repository
    /// "new commits since" is about).
    #[serde(default)]
    pub base: String,
    /// The folders evidence could come from (canonical). Looking again on
    /// delivery goes through them too.
    #[serde(default)]
    pub roots: Vec<String>,
    /// The repository's commit when it was admitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_head: Option<String>,
    pub summary: String,
    pub claims: Vec<CheckedClaim>,
    #[serde(default)]
    pub hypotheses: Vec<Hypothesis>,
    #[serde(default)]
    pub open_questions: Vec<String>,
    #[serde(default)]
    pub next_focus: Vec<Focus>,
    #[serde(default)]
    pub not_examined: Vec<NotExamined>,
    /// Demotions and trims, in plain words.
    #[serde(default)]
    pub notes: Vec<String>,
}

/// A claim whose evidence auto checked.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CheckedClaim {
    pub claim: String,
    pub evidence: Vec<Checked>,
}

/// One piece of evidence as auto found it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Checked {
    /// As shown: relative to the work folder when inside it.
    pub path: String,
    /// The canonical file.
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shows: Option<String>,
    /// Where the quote is (1-based, inclusive); `None` for `absent`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<(usize, usize)>,
    /// How many places match.
    #[serde(default)]
    pub matches: usize,
    /// The matched lines as they read (normalised, shortened).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quoted: String,
    /// The file when it was checked.
    pub size: u64,
    pub hash: String,
    /// The file changed while the producing step ran.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub changed_during_step: bool,
    /// `prefix`/`suffix` matched next to the quote when it was checked, so
    /// on delivery the same quote elsewhere, without them, is not "moved".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub context_held: bool,
}

/// Why a packet may not travel.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    pub reason: String,
    pub notes: Vec<String>,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

/// Gating: check a packet (the text of a ```` ```kat ```` block, or a JSON
/// file) and decide whether it may travel.
pub fn admit(raw: &str, ctx: &GateCtx) -> Result<Admitted, Refused> {
    admit_whole(raw, ctx).map(|g| g.packet)
}

/// What the gate let through, and (when it had to cut the packet to its
/// budget) the whole packet as checked, so what was cut stays readable:
/// the next step is told where (`auto kat show <file>`).
pub struct Gated {
    pub packet: Admitted,
    pub whole: Option<Admitted>,
}

/// [`admit`], keeping the whole packet when it was trimmed.
pub fn admit_whole(raw: &str, ctx: &GateCtx) -> Result<Gated, Refused> {
    forget_loaded();
    let result = admit_whole_inner(raw, ctx);
    forget_loaded();
    result
}

fn admit_whole_inner(raw: &str, ctx: &GateCtx) -> Result<Gated, Refused> {
    let refuse = |reason: String| Refused {
        reason,
        notes: vec![],
    };
    let (parsed, repairs) = match parse(raw.trim()) {
        Ok((p, what)) => (Ok(p), what),
        Err(e) => (Err(e), vec![]),
    };
    let mut packet: Packet = parsed.map_err(|e| {
        // serde can't name the field for a list item of the wrong shape.
        let hint = if e.to_string().contains("untagged enum") {
            " (hypotheses are \"text\" or {\"claim\", \"test\"}; next_focus items are \"path\" or \
             {\"path\", \"why\"}; not_examined items are \"path\" or {\"path\", \"reason\"})"
        } else {
            ""
        };
        refuse(format!("not a kat/1 packet: {e}{hint}"))
    })?;
    if let Some(h) = packet
        .header
        .as_deref()
        .filter(|h| *h != crate::catalog::header::KAT)
    {
        return Err(refuse(crate::catalog::header::unknown_message(h)));
    }
    if packet.summary.trim().is_empty() {
        return Err(refuse("the packet has no summary".into()));
    }
    let mut notes = packet.cap();
    if !repairs.is_empty() {
        notes.insert(
            0,
            format!(
                "the block was not strict JSON; auto read it anyway ({})",
                repairs.join("; ")
            ),
        );
    }

    let mut claims = Vec::new();
    // Demoted claims go first, in their order: they were the producer's
    // claims, so they outlast its own guesses when the packet is trimmed.
    let mut demoted = Vec::new();
    for c in &packet.claims {
        let mut kept = Vec::new();
        let mut why_not = Vec::new();
        for e in &c.evidence {
            match check(e, ctx) {
                Ok(checked) => kept.push(checked),
                Err(why) => why_not.push(format!("{}: {why}", e.path.trim())),
            }
        }
        if kept.is_empty() {
            let why = if c.evidence.is_empty() {
                "no evidence".to_string()
            } else {
                why_not.join("; ")
            };
            notes.push(format!(
                "demoted to a hypothesis: \"{}\" ({why})",
                cut(&c.claim, 80)
            ));
            demoted.push(Hypothesis::new(&c.claim, None));
        } else {
            for w in why_not {
                notes.push(format!(
                    "evidence left out for \"{}\": {w}",
                    cut(&c.claim, 60)
                ));
            }
            claims.push(CheckedClaim {
                claim: c.claim.clone(),
                evidence: kept,
            });
        }
    }
    let hypotheses: Vec<Hypothesis> = demoted
        .into_iter()
        .chain(packet.hypotheses.iter().cloned())
        .collect();
    // Places to look that aren't in the allowed folders become questions
    // (never a reason to refuse the packet).
    let mut open_questions = packet.open_questions.clone();
    let mut next_focus = Vec::new();
    for f in &packet.next_focus {
        if ctx.roots.contains(f.path()) {
            next_focus.push(f.clone());
        } else {
            open_questions.push(format!(
                "Look at {}? (outside the allowed folders, so not checked)",
                cut(f.path(), caps::PATH)
            ));
        }
    }
    let not_examined: Vec<NotExamined> = packet
        .not_examined
        .iter()
        .map(|n| NotExamined::Full {
            path: cut(n.path(), caps::PATH),
            reason: n.reason().map(|r| cut(r, caps::TEXT)),
        })
        .collect();

    let mut admitted = Admitted {
        header: crate::catalog::header::KAT.into(),
        verdict: "accepted".into(),
        bytes: 0,
        max_bytes: ctx.max_bytes,
        admitted_at: crate::history::now_ms(),
        git_head: crate::handover::git::head(&ctx.roots.base),
        base: ctx.roots.base.display().to_string(),
        roots: ctx
            .roots
            .allowed
            .iter()
            .map(|r| r.display().to_string())
            .collect(),
        summary: packet.summary.trim().to_string(),
        claims,
        hypotheses,
        open_questions,
        next_focus,
        not_examined,
        notes,
    };
    let mut whole = admitted.clone();
    fit(&mut admitted)?;
    let whole = (admitted.verdict == "trimmed").then(|| {
        whole.bytes = rendered_bytes(&whole);
        whole.notes.push(format!(
            "{} to the {} budget: every quote checked the same way",
            super::render::WHOLE_NOTE_START,
            size(whole.max_bytes)
        ));
        whole
    });
    Ok(Gated {
        packet: admitted,
        whole,
    })
}

/// The packet in a findings block: strict JSON first; else the same block
/// with the slips agents make by hand repaired ([`super::packet::repair`]),
/// and text after the packet's closing `}` left out (prose written inside
/// the fence). Each is said in the notes, so a regex's `\d` doesn't cost a
/// whole retry. What can't be read either way is refused with the strict
/// parser's error.
fn parse(raw: &str) -> Result<(Packet, Vec<&'static str>), serde_json::Error> {
    let strict = match serde_json::from_str::<Packet>(raw) {
        Ok(p) => return Ok((p, vec![])),
        Err(e) => e,
    };
    let (text, mut what) =
        super::packet::repair(raw).map_or_else(|| (raw.to_string(), vec![]), |(t, w)| (t, w));
    if let Ok(p) = serde_json::from_str::<Packet>(&text) {
        return Ok((p, what));
    }
    let mut values = serde_json::Deserializer::from_str(&text).into_iter::<Packet>();
    match values.next() {
        Some(Ok(p)) if !text[values.byte_offset()..].trim().is_empty() => {
            what.push("text after the packet's closing brace (left out)");
            Ok((p, what))
        }
        _ => Err(strict),
    }
}

/// One piece of evidence: is it what it says?
fn check(e: &Evidence, ctx: &GateCtx) -> Result<Checked, String> {
    let (exact, absent) = (e.exact.as_deref(), e.absent.as_deref());
    match (exact, absent) {
        (Some(_), Some(_)) => return Err("give `exact` or `absent`, not both".into()),
        (None, None) => return Err("no `exact` quote (or `absent` text)".into()),
        _ => {}
    }
    let q = exact.or(absent).unwrap_or_default();
    if !quote::long_enough(q) {
        return Err(format!(
            "the quote is too short to be evidence (at least {} characters)",
            quote::MIN_QUOTE
        ));
    }
    let real = ctx.roots.resolve(&e.path)?;
    if ctx.self_written.iter().any(|w| real.starts_with(w)) {
        return Err("it was written by this same step, so it can't support its own claim".into());
    }
    let loaded = load(&real)?;
    let (bytes, cut_off, norm) = (&loaded.bytes, loaded.cut_off, &loaded.text.norm);
    let mut checked = Checked {
        path: ctx.roots.show(&real),
        file: real.display().to_string(),
        exact: e.exact.clone(),
        prefix: e.prefix.clone(),
        suffix: e.suffix.clone(),
        absent: e.absent.clone(),
        shows: e.shows.clone(),
        size: bytes.len() as u64,
        hash: loaded.hash.clone(),
        changed_during_step: changed_since(&real, ctx.step_started),
        ..Checked::default()
    };
    if let Some(text) = absent {
        if cut_off {
            return Err("the file is too large to show that something is absent".into());
        }
        if let Some(f) = loaded.text.find(text, None, None) {
            return Err(format!(
                "it says this is absent, but it is there (line {})",
                f.lines.0
            ));
        }
        return Ok(checked);
    }
    let found = loaded
        .text
        .find(q, e.prefix.as_deref(), e.suffix.as_deref())
        .ok_or_else(|| {
            if cut_off {
                format!(
                    "the quote is not in the first {} of the file (auto reads no further) — quote a line from early in it, or cite a smaller file",
                    size(quote::MAX_READ as usize)
                )
            } else {
                "the quote is not in the file".to_string()
            }
        })?;
    checked.lines = Some(found.lines);
    checked.matches = found.count;
    checked.context_held = (e.prefix.is_some() || e.suffix.is_some()) && !found.context_ignored;
    checked.quoted = cut(&quote::lines(norm, found.lines), 300);
    Ok(checked)
}

/// A cited file as the gate reads it: once per gate run however many
/// quotes cite it (a large log quoted 100 times was read 100 times).
struct Loaded {
    bytes: Vec<u8>,
    cut_off: bool,
    text: quote::Text,
    hash: String,
}

thread_local! {
    static LOADED: std::cell::RefCell<std::collections::HashMap<PathBuf, std::rc::Rc<Loaded>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn load(real: &Path) -> Result<std::rc::Rc<Loaded>, String> {
    if let Some(l) = LOADED.with(|c| c.borrow().get(real).cloned()) {
        return Ok(l);
    }
    let (bytes, cut_off) = quote::read_capped(real)?;
    let text = quote::Text::new(quote::normalise(&String::from_utf8_lossy(&bytes)));
    let hash = crate::history::fnv_hex(&bytes);
    let l = std::rc::Rc::new(Loaded {
        bytes,
        cut_off,
        text,
        hash,
    });
    LOADED.with(|c| c.borrow_mut().insert(real.to_path_buf(), l.clone()));
    Ok(l)
}

/// Forget the files read: each gate run reads them as they are now.
fn forget_loaded() {
    LOADED.with(|c| c.borrow_mut().clear());
}

fn changed_since(file: &Path, since: Option<SystemTime>) -> bool {
    let Some(since) = since else {
        return false;
    };
    std::fs::metadata(file)
        .and_then(|m| m.modified())
        .is_ok_and(|m| m >= since)
}

/// The size this packet takes in the next prompt, with room kept for what
/// delivery adds: a freshness label per quote and the "new commits" line.
/// (A "changed" quote also gets a was/now pair, each cut to
/// [`super::render::WAS_NOW`] characters.)
pub fn rendered_bytes(a: &Admitted) -> usize {
    let quotes: usize = a.claims.iter().map(|c| c.evidence.len()).sum();
    let whole = if a.verdict == "trimmed" {
        WHOLE_RESERVE
    } else {
        0
    };
    super::render::delivered(a, &[], None).len()
        + DELIVERY_RESERVE_PER_QUOTE * quotes
        + DELIVERY_RESERVE
        + whole
}

/// What the gate counts besides the agent's own words: the section's
/// framing (title, what it is, the fence) and the room kept for the "new
/// commits" line. Each quote costs [`QUOTE_RESERVE`] more.
pub fn framing_bytes() -> usize {
    rendered_bytes(&Admitted {
        verdict: "accepted".into(),
        ..Admitted::default()
    })
}

/// Room kept per quote for its freshness label (see [`framing_bytes`]).
pub const QUOTE_RESERVE: usize = DELIVERY_RESERVE_PER_QUOTE;

/// Room kept, in a trimmed packet, for the line that says where the whole
/// packet is (a history path).
const WHOLE_RESERVE: usize = 320;

/// Room kept per quote for its freshness label.
const DELIVERY_RESERVE_PER_QUOTE: usize = 72;
/// Room kept for the "new commits since" line.
const DELIVERY_RESERVE: usize = 120;

/// How many hypotheses and where-to-look entries outlast every claim but
/// the first: they are what makes the next step act on a lead the previous
/// one only suspected (and a where-to-look entry is just a path and why).
const KEPT_LEADS: usize = 3;
/// How many claims outlast those leads: a reviewer's must-fix list is its
/// first claims, the most useful part of its packet.
const KEPT_CLAIMS: usize = 3;

/// Load-dependent detachment: over budget, leave out the least important
/// parts (each named), in this order: what each quote shows, extra
/// evidence, what wasn't examined, where to look and hypotheses past the
/// first three, the gate's own notes (folded into one line), claims past
/// the first three (from the end), the first three where-to-look entries
/// and hypotheses, the second and third claims, and only then open
/// questions. Open questions go last
/// because they are short and a dropped one is a decision the next step
/// makes without knowing it was open. Refused when even the summary and one
/// claim don't fit.
fn fit(a: &mut Admitted) -> Result<(), Refused> {
    let mut trimmed: Vec<String> = Vec::new();
    let mut own_notes = a.notes.len();
    loop {
        // Measured with the "not included" note in place: it is delivered
        // too, so it counts against the budget.
        a.notes.truncate(own_notes);
        if !trimmed.is_empty() {
            a.verdict = "trimmed".into();
            a.notes.push(format!(
                "not included (over the {} budget): {}",
                size(a.max_bytes),
                trimmed.join("; ")
            ));
        }
        a.bytes = rendered_bytes(a);
        if a.bytes <= a.max_bytes {
            break;
        }
        if let Some(e) = a
            .claims
            .iter_mut()
            .rev()
            .flat_map(|c| c.evidence.iter_mut())
            .find(|e| e.shows.is_some())
        {
            e.shows = None;
            note_once(&mut trimmed, "what each quote shows");
        } else if let Some(c) = a.claims.iter_mut().rev().find(|c| c.evidence.len() > 1) {
            c.evidence.truncate(1);
            note_once(&mut trimmed, "extra evidence (one quote per claim kept)");
        } else if a.not_examined.pop().is_some() {
            note_once(&mut trimmed, "parts of the not-examined list");
        } else if let Some(f) = (a.next_focus.len() > KEPT_LEADS)
            .then(|| a.next_focus.pop())
            .flatten()
        {
            trimmed.push(format!("where to look \"{}\"", cut(f.path(), 60)));
        } else if let Some(h) = (a.hypotheses.len() > KEPT_LEADS)
            .then(|| a.hypotheses.pop())
            .flatten()
        {
            trimmed.push(format!("hypothesis \"{}\"", cut(h.claim(), 60)));
        } else if own_notes > 1 {
            // The gate's own notes (demotions, evidence left out) count
            // too: one line instead of many before any claim goes.
            a.notes.truncate(own_notes);
            let n = own_notes;
            a.notes = vec![format!(
                "{n} notes from the gate (claims demoted to hypotheses, evidence left out) are not shown here; `auto kat check` on the saved reply lists them"
            )];
            own_notes = 1;
        } else if a.claims.len() > KEPT_CLAIMS {
            let c = a.claims.pop().unwrap_or_default();
            trimmed.push(format!("claim \"{}\"", cut(&c.claim, 60)));
        } else if let Some(f) = a.next_focus.pop() {
            trimmed.push(format!("where to look \"{}\"", cut(f.path(), 60)));
        } else if let Some(h) = a.hypotheses.pop() {
            trimmed.push(format!("hypothesis \"{}\"", cut(h.claim(), 60)));
        } else if a.claims.len() > 1 {
            let c = a.claims.pop().unwrap_or_default();
            trimmed.push(format!("claim \"{}\"", cut(&c.claim, 60)));
        } else if let Some(q) = a.open_questions.pop() {
            trimmed.push(format!("open question \"{}\"", cut(&q, 60)));
        } else {
            return Err(Refused {
                reason: format!(
                    "the packet doesn't fit its budget of {} even with one claim ({} bytes) — narrow the step's task, or raise \"max_bytes\"",
                    size(a.max_bytes),
                    a.bytes
                ),
                notes: a.notes[..own_notes].to_vec(),
            });
        }
    }
    Ok(())
}

fn note_once(list: &mut Vec<String>, what: &str) {
    if !list.iter().any(|x| x == what) {
        list.push(what.to_string());
    }
}

/// `9.8 KB`.
pub fn size(bytes: usize) -> String {
    format!("{:.1} KB", bytes as f64 / 1024.0)
}

impl Admitted {
    /// The folders this packet's evidence may be read from, as saved.
    pub fn roots(&self) -> Roots {
        Roots {
            base: PathBuf::from(&self.base),
            allowed: self.roots.iter().map(PathBuf::from).collect(),
        }
    }
}
