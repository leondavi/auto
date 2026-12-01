//! Starter content: written by `auto init`, and automatically the first time
//! an installed copy runs with the per-user home (`~/.auto`). The files are
//! embedded from the repository's own examples so the two never drift apart.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::config::{self, DirKind, Workspace};

/// `(folder kind, relative path, contents)` for every starter file.
pub const FILES: &[(DirKind, &str, &str)] = &[
    (
        DirKind::Flows,
        "meeting_action_items.json",
        include_str!("../flows/meeting_action_items.json"),
    ),
    (
        DirKind::Prompts,
        "extract_action_items.md",
        include_str!("../prompts/extract_action_items.md"),
    ),
    (
        DirKind::Skills,
        "action-item-checklist/SKILL.md",
        include_str!("../skills/action-item-checklist/SKILL.md"),
    ),
    (
        DirKind::Flows,
        "polish_docs.json",
        include_str!("../flows/polish_docs.json"),
    ),
    (
        DirKind::Prompts,
        "proofread.md",
        include_str!("../prompts/proofread.md"),
    ),
    (
        DirKind::Prompts,
        "tighten.md",
        include_str!("../prompts/tighten.md"),
    ),
    (
        DirKind::Skills,
        "friendly-docs.md",
        include_str!("../skills/friendly-docs.md"),
    ),
    (
        DirKind::Flows,
        "shape_slide.json",
        include_str!("../flows/shape_slide.json"),
    ),
    (
        DirKind::Prompts,
        "shape_slide.md",
        include_str!("../prompts/shape_slide.md"),
    ),
    (
        DirKind::Skills,
        "slide-conventions/SKILL.md",
        include_str!("../skills/slide-conventions/SKILL.md"),
    ),
];

/// Write every starter file that does not exist yet into the first folder
/// of its kind. Returns the files created.
pub fn write_starters(ws: &Workspace) -> Result<Vec<PathBuf>> {
    let mut created = Vec::new();
    for (kind, rel, content) in FILES {
        let path = ws.primary_dir(*kind).join(rel);
        if path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        fs::write(&path, content).with_context(|| format!("writing {}", path.display()))?;
        created.push(path);
    }
    Ok(created)
}

/// First run of an installed copy: create `~/.auto` with the default config
/// and the starter flows. Does nothing for repo checkouts or existing homes.
/// Returns true when the home was just created.
pub fn ensure_user_home(ws: &mut Workspace) -> Result<bool> {
    let is_user_home = config::user_home().is_some_and(|h| h == ws.home);
    if !is_user_home || ws.home.exists() {
        return Ok(false);
    }
    fs::create_dir_all(&ws.home).with_context(|| format!("creating {}", ws.home.display()))?;
    ws.save()?;
    write_starters(ws)?;
    Ok(true)
}
