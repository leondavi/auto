//! Live notes: guidance a person (or an agent) adds to a run while it runs,
//! with `auto note [RUN] "text"`.
//!
//! A note is one-way: it is attached to the work and delivered to the agent
//! doing it. There are no replies. Its status is about delivery only:
//! *waiting*, *delivered* or *not delivered*.
//!
//! - **Levels:** *soft* (the default) reaches the agent after its next tool
//!   call, or before it finishes; *now* refuses the agent's next tool call
//!   with the note as the reason; *hard* stops the agent and continues the
//!   same conversation with the note.
//! - **Delivery:** Claude Code gets per-run hooks (`--settings`) that call
//!   the hidden `auto __note-hook` command ([`hook`]). Every agent also gets
//!   the notes at natural pauses: when a step, unit, chain link or retry
//!   starts ([`deliver`]).
//! - **Storage:** `<runs_dir>/notes/<run-id>.json`, written under a lock
//!   ([`store`]). The running auto rewrites the run record every second, so
//!   notes never touch it until the run ends: then the recorder copies them
//!   into the record as `live_notes`.
//! - **The command:** [`command`] (`auto note`, `auto note --list`).

pub mod command;
pub mod deliver;
pub mod hook;
pub mod store;

use serde::{Deserialize, Serialize};

/// The longest note accepted, in bytes.
pub const MAX_TEXT: usize = 8 * 1024;
/// How many notes agents (`AUTO_DEPTH > 0`) may add to one run.
pub const AGENT_CAP: usize = 10;
/// The heading notes get in a prompt.
pub const HEADING: &str = "# Notes from the person running auto";
/// How one note starts when a hook hands it to Claude Code.
pub const PREFIX: &str = "Note from the person running auto: ";

/// How urgently a note reaches the agent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// After the agent's next tool call (or before it finishes).
    #[default]
    Soft,
    /// The agent's next tool call is refused with the note as the reason.
    Now,
    /// auto stops the agent and continues the conversation with the note.
    Hard,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Soft => "soft",
            Level::Now => "now",
            Level::Hard => "hard",
        }
    }
}

/// Where a note stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    #[default]
    #[serde(rename = "waiting")]
    Waiting,
    #[serde(rename = "delivered")]
    Delivered,
    /// The run ended before the note reached any agent.
    #[serde(rename = "not delivered")]
    NotDelivered,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Waiting => "waiting",
            Status::Delivered => "delivered",
            Status::NotDelivered => "not delivered",
        }
    }
}

/// One unit of a run: its position, and for a chain, the link it is in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnitKey {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<usize>,
    pub unit: usize,
}

/// One time a note reached an agent.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Delivery {
    /// The chain link (0-based), for a chain run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<usize>,
    /// The unit (0-based).
    pub unit: usize,
    /// When (milliseconds since the epoch).
    pub at: u64,
    /// How, in words: "after a tool call", "at the start of notes.md"…
    pub how: String,
}

impl Delivery {
    fn key(&self) -> UnitKey {
        UnitKey {
            link: self.link,
            unit: self.unit,
        }
    }
}

/// One note.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub id: u32,
    pub level: Level,
    pub text: String,
    /// `--file`: only the unit working on this file (absolute path).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub added_at: u64,
    /// For `now` and `hard`: the units that were running when it was added.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<UnitKey>,
    /// Added by an agent (`AUTO_DEPTH > 0`) rather than a person.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub from_agent: bool,
    pub deliveries: Vec<Delivery>,
    pub status: Status,
}

impl Note {
    /// Is this note meant for `unit`?
    pub fn applies_to(&self, unit: &UnitState) -> bool {
        if !self.units.is_empty() {
            return self.units.contains(&unit.key());
        }
        match &self.file {
            Some(file) => unit.targets.iter().any(|t| same_file(t, file)),
            None => true,
        }
    }

    /// Has this note already reached `unit`?
    pub fn delivered_to(&self, unit: UnitKey) -> bool {
        self.deliveries.iter().any(|d| d.key() == unit)
    }

    /// Record that the note reached `unit` (once per unit).
    pub fn mark(&mut self, unit: UnitKey, how: &str, at: u64) {
        if !self.delivered_to(unit) {
            self.deliveries.push(Delivery {
                link: unit.link,
                unit: unit.unit,
                at,
                how: how.to_string(),
            });
        }
        self.status = Status::Delivered;
    }
}

/// Two spellings of one file: equal as given, or once made canonical.
fn same_file(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// A unit the running auto has started, as `auto note` and the hooks see it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnitState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<usize>,
    pub unit: usize,
    /// Its label (the file, or the flow's name).
    pub label: String,
    /// Its target files (absolute).
    pub targets: Vec<String>,
    /// The agent working on it now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    /// The agent gets notes between tool calls (Claude Code's hooks).
    pub hooks: bool,
    /// An agent is working on it right now.
    pub running: bool,
    /// Why this unit takes no notes (its link's flow refuses them).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

impl UnitState {
    pub fn key(&self) -> UnitKey {
        UnitKey {
            link: self.link,
            unit: self.unit,
        }
    }
}

/// The notes file of one run.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotesFile {
    /// The run (for a chain: the chain run).
    pub run: String,
    /// Why this run takes no notes (its flow says `"live_notes": false`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
    pub units: Vec<UnitState>,
    pub notes: Vec<Note>,
}

impl NotesFile {
    /// The unit `key`, if it has started.
    pub fn unit(&self, key: UnitKey) -> Option<&UnitState> {
        self.units.iter().find(|u| u.key() == key)
    }

    /// Add or replace a unit's state.
    pub fn upsert(&mut self, unit: UnitState) {
        match self.units.iter_mut().find(|u| u.key() == unit.key()) {
            Some(u) => *u = unit,
            None => self.units.push(unit),
        }
    }

    /// The next free note id (1, 2, …).
    pub fn next_id(&self) -> u32 {
        self.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1
    }
}

/// The notes as the run ends: those that never reached an agent are "not
/// delivered".
pub fn settle(mut notes: Vec<Note>) -> Vec<Note> {
    for n in &mut notes {
        if n.status == Status::Waiting {
            n.status = Status::NotDelivered;
        }
    }
    notes
}

/// Notes as a prompt section: the heading, then each note.
pub fn prompt_block(texts: &[String]) -> String {
    let mut out = format!(
        "\n\n{HEADING}\n\nThe person running this flow added guidance while it ran. \
         Follow it; where a note differs from the instructions above, the note wins.\n"
    );
    for t in texts {
        out.push_str(&format!("\n- {}\n", t.trim()));
    }
    out
}

#[cfg(test)]
mod tests;
