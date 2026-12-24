//! The running side of live notes: what the engine ([`crate::exec`]) asks
//! while a flow runs. It keeps the notes file's list of units current (so
//! `auto note` knows what is running and which agent gets notes how),
//! hands out notes at natural pauses, gives Claude Code its hooks, and says
//! when a hard note asks to stop an agent.
//!
//! Nothing here may break a run: a notes file that can't be read or
//! written means no notes, never a failed unit.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use super::store::Store;
use super::{Level, Note, NotesFile, UnitKey, UnitState};
use crate::catalog::Flow;

/// Longest wait for the notes file's lock from the running auto.
const LOCK_WAIT: Duration = Duration::from_secs(2);
/// The environment variable listing the runs an agent is inside (its own
/// and every auto run around it), comma-separated: `auto note --hard`
/// refuses to stop one of them from inside.
pub const RUNS_ENV: &str = "AUTO_RUNS";

/// Which recorded run a flow run is (from its history recorder).
#[derive(Debug, Clone, Default)]
pub struct RunIds {
    pub id: String,
    /// The chain run, for a chain's link…
    pub parent: Option<String>,
    /// …and its position (0-based).
    pub link: Option<usize>,
    /// The history folder.
    pub runs_dir: PathBuf,
    /// `flow`, `chain` or `compare`.
    pub kind: String,
    pub tags: Vec<String>,
}

/// Why `flow` takes no notes, if it doesn't.
pub fn refusal(flow: &Flow) -> Option<String> {
    (flow.live_notes == Some(false))
        .then(|| format!("flow '{}' sets \"live_notes\": false", flow.name))
}

/// Start a run's notes file (a flow run of its own, or a chain): from now
/// on `auto note` can add notes to it, unless `refused` says why not.
pub fn open_run(runs_dir: &Path, id: &str, refused: Option<String>) -> bool {
    let Some(store) = Store::new(runs_dir, id) else {
        return false;
    };
    let file = NotesFile {
        run: id.to_string(),
        refused,
        ..NotesFile::default()
    };
    store.create(&file).is_ok()
}

/// A flow run's connection to its notes.
#[derive(Debug)]
pub struct Channel {
    store: Store,
    link: Option<usize>,
    /// Why this flow takes no notes (it still says so to `auto note`).
    refused: Option<String>,
    /// The auto binary, for Claude Code's hooks.
    exe: Option<PathBuf>,
    /// [`RUNS_ENV`] for the agents of this run.
    ancestry: String,
    /// The notes file as last read, by modification time and size, so the
    /// stop check reads the file only when it changed.
    cache: Mutex<Option<((SystemTime, u64), NotesFile)>>,
}

impl Channel {
    /// Connect a flow run to its notes: its own file, or its chain's. `None`
    /// for runs that never take notes (comparisons, agent handovers) and
    /// when the file can't be written.
    pub fn open(ids: &RunIds, flow: &Flow) -> Option<Channel> {
        if ids.kind != "flow" || ids.tags.iter().any(|t| t.starts_with("handover:")) {
            return None;
        }
        let key = ids.parent.clone().unwrap_or_else(|| ids.id.clone());
        let refused = refusal(flow);
        if ids.parent.is_none() && !open_run(&ids.runs_dir, &key, refused.clone()) {
            return None;
        }
        let store = Store::new(&ids.runs_dir, &key)?;
        let chain_refused = store.read()?.refused;
        let mut ancestry: Vec<String> = std::env::var(RUNS_ENV)
            .unwrap_or_default()
            .split(',')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        ancestry.push(key);
        if ids.parent.is_some() {
            ancestry.push(ids.id.clone());
        }
        Some(Channel {
            store,
            link: ids.link,
            refused: refused.or(chain_refused),
            exe: std::env::current_exe().ok(),
            ancestry: ancestry.join(","),
            cache: Mutex::new(None),
        })
    }

    /// Whether this run's agents get notes at all.
    pub fn allowed(&self) -> bool {
        self.refused.is_none()
    }

    fn key(&self, unit: usize) -> UnitKey {
        UnitKey {
            link: self.link,
            unit,
        }
    }

    /// Change the file, ignoring failures (a run never fails over notes).
    fn update<R: Default>(&self, f: impl FnOnce(&mut NotesFile) -> R) -> R {
        self.store.update(LOCK_WAIT, f).unwrap_or_default()
    }

    /// A unit started (its label and absolute targets).
    pub fn unit_started(&self, unit: usize, label: &str, targets: &[PathBuf]) {
        let state = UnitState {
            link: self.link,
            unit,
            label: label.to_string(),
            targets: targets.iter().map(|t| t.display().to_string()).collect(),
            running: true,
            refused: self.refused.clone(),
            ..UnitState::default()
        };
        self.update(|f| f.upsert(state));
    }

    /// An attempt started with `brand`; `hooks` when it gets notes between
    /// tool calls.
    pub fn attempt_started(&self, unit: usize, brand: &str, hooks: bool) {
        let key = self.key(unit);
        self.update(|f| {
            if let Some(u) = f.units.iter_mut().find(|u| u.key() == key) {
                u.brand = Some(brand.to_string());
                u.hooks = hooks;
                u.running = true;
            }
        });
    }

    /// The unit is done (whatever the outcome).
    pub fn unit_finished(&self, unit: usize) {
        let key = self.key(unit);
        self.update(|f| {
            if let Some(u) = f.units.iter_mut().find(|u| u.key() == key) {
                u.running = false;
                u.hooks = false;
            }
        });
    }

    /// The notes for an agent starting now on `unit`, marked delivered
    /// (`how`: "at the start of …"). With `all`, also those the unit had
    /// before (a new conversation knows none of them); without, only those
    /// it hasn't had yet.
    pub fn at_pause(&self, unit: usize, how: &str, all: bool) -> Vec<String> {
        self.pause(unit, how, all, None)
    }

    /// [`Channel::at_pause`] for a chain link whose agent continues the
    /// previous link's conversation: the notes that conversation already
    /// had (delivered to the previous link) aren't sent again, only marked.
    pub fn at_pause_continuing(&self, unit: usize, how: &str) -> Vec<String> {
        let earlier = self
            .link
            .and_then(|l| l.checked_sub(1))
            // The conversation a link leaves is its one unit's.
            .map(|l| UnitKey {
                link: Some(l),
                unit: 0,
            });
        self.pause(unit, how, false, earlier)
    }

    fn pause(&self, unit: usize, how: &str, all: bool, earlier: Option<UnitKey>) -> Vec<String> {
        if !self.allowed() {
            return Vec::new();
        }
        let key = self.key(unit);
        let now = crate::history::now_ms();
        let texts = self.update(|f| {
            let state = unit_or_bare(f, key);
            let mut texts = Vec::new();
            for n in f.notes.iter_mut() {
                if n.applies_to(&state) && (all || !n.delivered_to(key)) {
                    if earlier.is_some_and(|e| n.delivered_to(e)) {
                        n.mark(key, "already in the conversation it continues", now);
                        continue;
                    }
                    n.mark(key, how, now);
                    texts.push(n.text.clone());
                }
            }
            texts
        });
        self.forget_cache();
        texts
    }

    /// Does a hard note ask to stop the agent working on `unit`? Cheap: the
    /// file is read again only when it changed.
    pub fn stop_requested(&self, unit: usize) -> bool {
        if !self.allowed() {
            return false;
        }
        let key = self.key(unit);
        self.with_current(|f| f.notes.iter().any(|n| wants_stop(n, key)))
            .unwrap_or(false)
    }

    /// Claude Code's `--settings` JSON for `unit`, when notes reach it.
    pub fn hook_settings(&self, unit: usize) -> Option<String> {
        if !self.allowed() {
            return None;
        }
        let exe = self.exe.as_ref()?;
        Some(super::hook::settings_json(
            exe,
            self.store.path(),
            self.key(unit),
        ))
    }

    /// Environment for this run's agents.
    pub fn env(&self) -> Vec<(String, String)> {
        vec![(RUNS_ENV.to_string(), self.ancestry.clone())]
    }

    /// Run `f` on the file as it is now, re-reading only when it changed.
    fn with_current<R>(&self, f: impl FnOnce(&NotesFile) -> R) -> Option<R> {
        let meta = std::fs::metadata(self.store.path()).ok()?;
        let stamp = (meta.modified().ok()?, meta.len());
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.as_ref().is_none_or(|(s, _)| *s != stamp) {
            *cache = Some((stamp, self.store.read()?));
        }
        cache.as_ref().map(|(_, file)| f(file))
    }

    fn forget_cache(&self) {
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// A hard note for `unit` that hasn't reached it yet.
fn wants_stop(n: &Note, unit: UnitKey) -> bool {
    n.level == Level::Hard && n.units.contains(&unit) && !n.delivered_to(unit)
}

/// The unit's recorded state, or just its key when it isn't recorded.
fn unit_or_bare(f: &NotesFile, key: UnitKey) -> UnitState {
    f.unit(key).cloned().unwrap_or(UnitState {
        link: key.link,
        unit: key.unit,
        ..UnitState::default()
    })
}

/// Whether the agent's arguments already carry a `--settings` (the user's
/// own): auto then adds none, and notes reach the agent only at pauses.
pub fn user_settings(args: &[String]) -> bool {
    args.iter()
        .any(|a| a == "--settings" || a.starts_with("--settings="))
}
