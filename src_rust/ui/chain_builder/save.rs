//! Saving a chain: the name check, the exact file text, and writing it
//! once the user has seen and approved it.
//!
//! A new chain goes to `<flows folder>/<name>.json`. An edited chain keeps
//! its file and every field the builder doesn't show (`files`, `vars`,
//! `dirs`, `max_cost`, …): only `description` and `chain` are replaced.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::{ChainBuilder, Saved};
use crate::catalog::{Catalog, Flow, LinkRef, LinkSpec};
use crate::config::{DirKind, Workspace};

/// The file a save will write, shown for approval first.
#[derive(Debug, Clone)]
pub struct Review {
    pub path: PathBuf,
    pub text: String,
    /// Writes a new file (else it replaces the chain's own file).
    pub new_file: bool,
    /// Fields of the existing file that are kept as they are.
    pub kept: Vec<String>,
    pub scroll: u16,
    /// Why writing failed, shown in the review.
    pub error: Option<String>,
}

impl Review {
    /// What saving `b` (with its chosen name and description) would write.
    pub fn new(ws: &Workspace, b: &ChainBuilder) -> Result<Review, String> {
        let same_file = b.editing.as_ref().filter(|s| s.name == b.name);
        let original = b.editing.as_ref().map(|s| s.raw.as_str());
        let text = file_text(original, &b.name, &b.description, &b.links)?;
        let path = match (&b.editing, same_file) {
            (_, Some(s)) => s.path.clone(),
            // Saved under a new name: next to the original.
            (Some(s), None) => sibling(&s.path, &b.name),
            (None, _) => ws
                .primary_dir(DirKind::Flows)
                .join(format!("{}.json", b.name)),
        };
        Ok(Review {
            path,
            text,
            new_file: same_file.is_none(),
            kept: original.map(kept_fields).unwrap_or_default(),
            scroll: 0,
            error: None,
        })
    }

    /// Write the approved file. A new file never replaces an existing one,
    /// and a chain's own file is only replaced if nobody changed it since
    /// the builder opened it.
    pub fn write(&self, editing: Option<&Saved>) -> Result<(), String> {
        if self.new_file && self.path.exists() {
            return Err(format!("{} already exists", self.path.display()));
        }
        if let Some(saved) = editing.filter(|_| !self.new_file) {
            let now = fs::read_to_string(&saved.path).unwrap_or_default();
            if now != saved.raw {
                return Err(format!(
                    "{} changed since you opened it: close the builder and open it again",
                    short_path(&saved.path)
                ));
            }
        }
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
        }
        fs::write(&self.path, &self.text)
            .map_err(|e| format!("writing {}: {e}", self.path.display()))
    }
}

/// Is `name` usable for a new chain (or the one being edited)? Flow names
/// use only a-z, 0-9, `_` or `-`, like `auto new` and the Create tab.
pub fn check_name(name: &str, cat: &Catalog, editing: Option<&Saved>) -> Result<(), String> {
    if name.is_empty() {
        return Err("give the chain a name".into());
    }
    if !crate::authoring::valid_name(name) {
        return Err(format!(
            "'{name}' can't be a name: use only a-z, 0-9, _ or -"
        ));
    }
    let own = editing.is_some_and(|s| s.name == name);
    if !own && cat.flow(name).is_some() {
        return Err(format!("a flow named '{name}' already exists"));
    }
    Ok(())
}

/// The chain file's text: `original` (if editing) with its `description`
/// and `chain` replaced, and a `name` field, if it has one, set to `name`.
/// Checked to load as a flow before anyone sees it.
pub fn file_text(
    original: Option<&str>,
    name: &str,
    description: &str,
    links: &[LinkSpec],
) -> Result<String, String> {
    let mut map = match original {
        Some(raw) => match serde_json::from_str::<Value>(raw) {
            Ok(Value::Object(map)) => map,
            _ => return Err("the chain's file isn't a JSON object any more".into()),
        },
        // A new chain file starts with its header.
        None => {
            let mut map = Map::new();
            map.insert(
                crate::catalog::header::KEY.into(),
                crate::catalog::header::FLOW.into(),
            );
            map
        }
    };
    if map.contains_key("name") {
        map.insert("name".into(), Value::String(name.to_string()));
    }
    map.insert("description".into(), Value::String(description.to_string()));
    let chain: Vec<LinkRef> = links.iter().map(link_ref).collect();
    let chain = serde_json::to_value(chain).map_err(|e| e.to_string())?;
    map.insert("chain".into(), chain);
    let text = serde_json::to_string_pretty(&Value::Object(map)).map_err(|e| e.to_string())? + "\n";
    serde_json::from_str::<Flow>(&text).map_err(|e| format!("not a valid chain: {e}"))?;
    Ok(text)
}

/// A link as written: a bare flow name unless it has options.
fn link_ref(spec: &LinkSpec) -> LinkRef {
    if super::own_options(spec).is_some() {
        LinkRef::Full(spec.clone())
    } else {
        LinkRef::Named(spec.flow.clone())
    }
}

/// Fields of the original file the save keeps untouched.
fn kept_fields(raw: &str) -> Vec<String> {
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Object(map)) => map
            .keys()
            .filter(|k| !matches!(k.as_str(), "name" | "description" | "chain"))
            .cloned()
            .collect(),
        _ => vec![],
    }
}

/// `flows/name.json`: the file and its folder, enough to recognise it.
pub fn short_path(path: &Path) -> String {
    let mut parts: Vec<String> = path
        .components()
        .rev()
        .take(2)
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.reverse();
    parts.join("/")
}

/// `<folder of path>/<name>.json`.
fn sibling(path: &Path, name: &str) -> PathBuf {
    path.parent()
        .unwrap_or(Path::new("."))
        .join(format!("{name}.json"))
}
