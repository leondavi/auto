//! The dashboard's copy of each agent handover: `<runs_dir>/handovers/<id>.json`.
//! It is the handover's small `state.json` (stages, check results, process
//! status, resume lines — no brief text), written whenever a handover command
//! runs. Best effort: a sandboxed agent may not reach this folder, and the
//! next command run from outside the sandbox catches up.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{enabled, runs_dir, valid_id};

/// Keep at most this many handover records.
const KEEP: usize = 200;

fn dir(home: &Path) -> PathBuf {
    runs_dir(home).join("handovers")
}

/// Write (or replace) one handover record. Returns whether it was written.
pub fn save(home: &Path, id: &str, record: &Value) -> bool {
    if !enabled() || !valid_id(id) {
        return false;
    }
    let d = dir(home);
    if fs::create_dir_all(&d).is_err() {
        return false;
    }
    let Ok(text) = serde_json::to_string(record) else {
        return false;
    };
    let tmp = d.join(format!("{id}.json.{}.tmp", std::process::id()));
    let ok =
        fs::write(&tmp, text).is_ok() && fs::rename(&tmp, d.join(format!("{id}.json"))).is_ok();
    if ok {
        prune(&d);
    }
    ok
}

fn files(d: &Path) -> Vec<PathBuf> {
    let mut f: Vec<PathBuf> = fs::read_dir(d)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect()
        })
        .unwrap_or_default();
    f.sort();
    f
}

fn prune(d: &Path) {
    let f = files(d);
    if f.len() > KEEP {
        for old in &f[..f.len() - KEEP] {
            let _ = fs::remove_file(old);
        }
    }
}

/// Every handover record, newest first.
pub fn list(home: &Path) -> Vec<Value> {
    let mut out: Vec<Value> = files(&dir(home))
        .into_iter()
        .filter_map(|p| fs::read_to_string(p).ok())
        .filter_map(|t| serde_json::from_str(&t).ok())
        .collect();
    out.reverse();
    out
}

/// One handover record.
pub fn get(home: &Path, id: &str) -> Option<Value> {
    if !valid_id(id) {
        return None;
    }
    let text = fs::read_to_string(dir(home).join(format!("{id}.json"))).ok()?;
    serde_json::from_str(&text).ok()
}
