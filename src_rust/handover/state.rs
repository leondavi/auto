//! A handover's state: `.auto/handovers/<id>/state.json`, written only by
//! auto (atomically). It is the single source of truth for which stage a
//! handover is in and what each check found; a copy goes to the run history
//! folder for the dashboard.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::git;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Draft,
    Released,
    Accepted,
    Cancelled,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Stage::Draft => "draft",
            Stage::Released => "released",
            Stage::Accepted => "accepted",
            Stage::Cancelled => "cancelled",
        }
    }

    pub fn open(self) -> bool {
        matches!(self, Stage::Draft | Stage::Released)
    }
}

/// One side of a handover: which agent, and the way back into it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Party {
    pub brand: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The native command back into the conversation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    /// The agent's process id (for the "tied to the session" check).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Event {
    pub stage: String,
    pub at: u64,
    pub by: String,
}

/// The result of one protocol step (R1…R5, A1…A5).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct StepResult {
    pub id: String,
    pub label: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// A running process as last observed (never supervised).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProcStatus {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    pub command: String,
    pub expect: String,
    pub alive: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_age_s: Option<u64>,
    /// `yes`, `no` or `unknown`: would it stop with the source agent?
    pub orphan_risk: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(rename = "where")]
    pub location: String,
    pub observed_at: u64,
}

/// A verify command auto ran (allow-listed), cached per tree fingerprint.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VerifyRun {
    pub command: String,
    pub fingerprint: String,
    pub ok: bool,
    pub exit: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Questions {
    pub open: usize,
    pub answered: usize,
    pub assumed: usize,
    pub waived: usize,
}

/// What should happen next, and who does it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Next {
    pub who: String,
    pub say: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub v: u32,
    pub id: String,
    /// A short name people can say ("take over amber-otter"); unique in the
    /// repository. Older records have none (the id works everywhere).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub title: String,
    pub repo: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub stage: Stage,
    pub from: Party,
    /// The conversation that wrote the brief, when it isn't the source
    /// itself (a fork of it, or another agent writing from the repository).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writer: Option<Party>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Party>,
    /// The commit work is compared against (`--since`), if given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brief_sha: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// Tree fingerprint at release (the freeze check compares against it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    pub timeline: Vec<Event>,
    /// The latest results of each side's checks.
    pub release: Vec<StepResult>,
    pub accept: Vec<StepResult>,
    pub processes: Vec<ProcStatus>,
    pub questions: Questions,
    pub waived: bool,
    pub verify_runs: Vec<VerifyRun>,
    pub next: Next,
    /// Run ids of the flow runs the driver made.
    pub runs: Vec<String>,
    pub checked_at: u64,
    pub created_at: u64,
    pub updated_at: u64,
}

/// Where a repository's handovers live: `<repo>/.auto/handovers`.
pub fn handovers_dir(repo: &Path) -> PathBuf {
    repo.join(".auto").join("handovers")
}

/// One handover's folder.
pub fn dir(repo: &Path, id: &str) -> PathBuf {
    handovers_dir(repo).join(id)
}

/// Make sure `.auto/` exists and ignores itself, so git never sees it.
pub fn ensure_folder(repo: &Path, id: &str) -> Result<PathBuf> {
    fs::create_dir_all(dir(repo, id))
        .with_context(|| format!("creating {}", dir(repo, id).display()))?;
    ensure_auto_ignored(repo)?;
    Ok(dir(repo, id))
}

/// `.auto/` exists and ignores itself (`.auto/.gitignore` = `*`).
pub fn ensure_auto_ignored(repo: &Path) -> Result<()> {
    let auto = repo.join(".auto");
    fs::create_dir_all(&auto).with_context(|| format!("creating {}", auto.display()))?;
    let ignore = auto.join(".gitignore");
    if !ignore.exists() {
        fs::write(
            &ignore,
            "# auto's working folder (handovers); not part of the project\n*\n",
        )
        .with_context(|| format!("writing {}", ignore.display()))?;
    }
    Ok(())
}

impl State {
    pub fn load(repo: &Path, id: &str) -> Result<State> {
        let path = dir(repo, id).join("state.json");
        let text =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
    }

    /// Write atomically (temp file + rename).
    pub fn save(&mut self, repo: &Path) -> Result<()> {
        self.updated_at = crate::history::now_ms();
        let folder = dir(repo, &self.id);
        fs::create_dir_all(&folder)?;
        let path = folder.join("state.json");
        let tmp = folder.join(format!("state.json.{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_string_pretty(self)? + "\n")
            .with_context(|| format!("writing {}", tmp.display()))?;
        fs::rename(&tmp, &path).with_context(|| format!("writing {}", path.display()))?;
        Ok(())
    }

    pub fn brief_path(&self, repo: &Path) -> PathBuf {
        dir(repo, &self.id).join("brief.md")
    }

    pub fn event(&mut self, stage: &str, by: &str) {
        self.timeline.push(Event {
            stage: stage.into(),
            at: crate::history::now_ms(),
            by: by.into(),
        });
    }
}

/// Every handover in a repository, newest first.
pub fn all(repo: &Path) -> Vec<State> {
    let here = repo.display().to_string();
    let mut out: Vec<State> = fs::read_dir(handovers_dir(repo))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    // Only handovers made here: a folder copied or committed
                    // from elsewhere is ignored (and ids never become paths
                    // outside `.auto/handovers`).
                    if !crate::history::valid_id(&name) {
                        return None;
                    }
                    State::load(repo, &name)
                        .ok()
                        .filter(|s| s.id == name && s.repo == here)
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

/// The handover a command is about: the one named, else the only open one.
pub fn resolve(repo: &Path, id: Option<&str>) -> Result<State> {
    if let Some(id) = id {
        let all = all(repo);
        let hits: Vec<&State> = all
            .iter()
            .filter(|s| s.name == id || s.id == id || s.id.starts_with(id) || s.id.ends_with(id))
            .collect();
        return match hits.as_slice() {
            [one] => Ok((*one).clone()),
            [] => bail!("no handover '{id}' in {}", repo.display()),
            many => bail!(
                "'{id}' matches {} handovers: {}",
                many.len(),
                many.iter()
                    .map(|s| s.label())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
    }
    let open: Vec<State> = all(repo).into_iter().filter(|s| s.stage.open()).collect();
    match open.len() {
        1 => Ok(open.into_iter().next().unwrap_or_default()),
        0 => bail!("no open handover here — start one with `auto handover new`"),
        n => bail!(
            "{n} open handovers here — pick one with --id: {}",
            open.iter()
                .map(|s| format!("{} ({}, {})", s.label(), s.stage.label(), s.title))
                .collect::<Vec<_>>()
                .join("; ")
        ),
    }
}

/// Record who is acting on one side, keeping what is already known: a
/// session and resume line the driver assigned survive a caller that can't
/// tell its own (Gemini, Copilot).
pub fn merge(slot: &mut Option<Party>, me: &Party) {
    match slot {
        Some(p) if p.brand == me.brand => {
            if me.session.is_some() {
                p.session = me.session.clone();
                p.resume = me.resume.clone();
            }
            if me.pid.is_some() {
                p.pid = me.pid;
            }
        }
        Some(p) if p.session.is_some() => {}
        _ => *slot = Some(me.clone()),
    }
}

impl State {
    /// What people call it: the name, else the id.
    pub fn label(&self) -> String {
        if self.name.is_empty() {
            self.id.clone()
        } else {
            self.name.clone()
        }
    }
}

const ADJ: [&str; 32] = [
    "amber", "brave", "calm", "clever", "coral", "crisp", "eager", "gentle", "golden", "happy",
    "ivory", "jade", "keen", "lucky", "mellow", "misty", "noble", "olive", "proud", "quiet",
    "rapid", "ruby", "sandy", "silver", "smart", "steady", "sunny", "swift", "tidy", "violet",
    "warm", "witty",
];
const NOUN: [&str; 32] = [
    "badger", "beacon", "bison", "cedar", "comet", "crane", "falcon", "fern", "finch", "harbor",
    "heron", "lark", "lynx", "maple", "meadow", "otter", "owl", "panda", "pine", "quail", "raven",
    "river", "robin", "sparrow", "summit", "tiger", "tulip", "walrus", "willow", "wren", "yak",
    "zebra",
];

/// A short name not used by another handover in this repository.
pub fn new_name(repo: &Path) -> String {
    let taken: Vec<String> = all(repo).into_iter().map(|s| s.name).collect();
    let pick = |salt: usize| {
        let b = crate::ids::uuid_v4().into_bytes();
        let n = usize::from(b[0]) * 256 + usize::from(b[1]) + salt;
        format!(
            "{}-{}",
            ADJ[n % ADJ.len()],
            NOUN[(n / ADJ.len()) % NOUN.len()]
        )
    };
    for salt in 0..64 {
        let name = pick(salt);
        if !taken.contains(&name) {
            return name;
        }
    }
    format!("{}-{}", pick(0), taken.len() + 1)
}

/// The repository a handover command works in (git top level of the cwd).
pub fn repo_here() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    git::root(&cwd)
}
