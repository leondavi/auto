//! The flow lock: what a timer approved, so it never runs something else.
//!
//! When a timer starts, the flow is resolved by name (with the flows of a
//! chain or `--then`) and every file that decides what runs is hashed: the
//! flow files, their named prompts, their skills (every file of a skill
//! folder) and the auto config. Before each run the same resolution is
//! done again. A different file winning the name (a new flow in an earlier
//! folder, a flow shadowing a built-in), a changed or missing file, or a
//! flow that no longer resolves ends the timer (`flow_changed`).

use std::path::Path;

use anyhow::Result;

use super::Locked;
use crate::catalog::{Catalog, Flow, LinkRef, PromptRef};
use crate::config::Workspace;

/// Files of one skill folder hashed at most (a huge folder is cut here).
const MAX_SKILL_FILES: usize = 500;

/// A flow a timer's runs use, and the agent a chain link pins.
pub struct Used<'a> {
    pub flow: &'a Flow,
    pub brand: Option<String>,
}

/// The flows a run of `flow` (with `--then`) uses: the flow itself, then
/// its chain links, then the `--then` flows. Names that don't resolve are
/// left out (the caller reports them).
pub fn used<'a>(cat: &'a Catalog, flow: &'a Flow, then: &[String]) -> Vec<Used<'a>> {
    let mut out = vec![Used { flow, brand: None }];
    if flow.is_chain() {
        for link in &flow.chain {
            let spec = LinkRef::spec(link);
            if let Some(f) = cat.flow(&spec.flow) {
                out.push(Used {
                    flow: f,
                    brand: spec.brand,
                });
            }
        }
    }
    out.extend(then.iter().filter_map(|n| cat.flow(n)).map(|f| Used {
        flow: f,
        brand: None,
    }));
    out
}

/// The cap one run may spend at most by the flows themselves, decided as
/// a chain run decides it (`chain::cost`): a chain's own `max_cost`, else
/// the sum of its links' caps when every link has one (no cap when one
/// has none), or the flow's own. The timer passes the lower of this and
/// what is left of its own cap.
pub fn per_run_cap(used: &[Used]) -> Option<f64> {
    let first = used.first()?.flow;
    if first.is_chain() && first.max_cost.is_some() {
        return first.max_cost;
    }
    // A chain file's links follow it; with `--then`, the flow is a link too.
    let links = if first.is_chain() { &used[1..] } else { used };
    if links.is_empty() {
        return None;
    }
    links.iter().map(|u| u.flow.max_cost).sum()
}

/// Resolve `name` (and `then`) in `ws` now and lock what it uses.
pub fn lock(ws: &Workspace, name: &str, then: &[String]) -> Result<Vec<Locked>> {
    let cat = Catalog::load(ws);
    let flow = cat.require_flow(name)?;
    Ok(locked(ws, &cat, &used(&cat, flow, then)))
}

/// One entry per file (or built-in) that decides what the runs do.
pub fn locked(ws: &Workspace, cat: &Catalog, used: &[Used]) -> Vec<Locked> {
    let mut out: Vec<Locked> = Vec::new();
    let mut add = |path: String, hash: String| {
        if !out.iter().any(|l| l.path == path) {
            out.push(Locked { path, hash });
        }
    };
    for u in used {
        let f = u.flow;
        if f.source.as_os_str().is_empty() {
            add(format!("built-in flow {}", f.name), "built-in".into());
        } else {
            add(f.source.display().to_string(), hash_file(&f.source));
        }
        for p in &f.prompts {
            if let PromptRef::Named(name) = p {
                match cat.prompt(name) {
                    Some(prompt) => add(prompt.path.display().to_string(), hash_file(&prompt.path)),
                    None => add(format!("prompt {name}"), "missing".into()),
                }
            }
        }
        for name in &f.skills {
            match cat.skill(name) {
                Some(skill) if skill.path.as_os_str().is_empty() => {
                    add(format!("built-in skill {name}"), "built-in".into())
                }
                Some(skill) => {
                    add(skill.path.display().to_string(), hash_file(&skill.path));
                    if let Some(dir) = &skill.dir {
                        let (files, cut) = files_in(dir);
                        for file in files {
                            add(file.display().to_string(), hash_file(&file));
                        }
                        if cut {
                            // Said in the lock, so a reader knows files
                            // past the cut aren't watched.
                            add(
                                format!(
                                    "{} (only its first {MAX_SKILL_FILES} files are locked)",
                                    dir.display()
                                ),
                                "truncated".into(),
                            );
                        }
                    }
                }
                None => add(format!("skill {name}"), "missing".into()),
            }
        }
    }
    let config = ws.home.join(crate::config::CONFIG_FILE);
    add(config.display().to_string(), hash_file(&config));
    out
}

/// What differs between the lock taken at the start and one taken now:
/// the first file that changed, appeared or went missing.
pub fn differs(then: &[Locked], now: &[Locked]) -> Option<String> {
    for l in then {
        match now.iter().find(|n| n.path == l.path) {
            Some(n) if n.hash == l.hash => {}
            Some(_) => return Some(format!("{} changed", l.path)),
            None => {
                return Some(format!(
                    "{} is no longer used (another file now wins its name)",
                    l.path
                ))
            }
        }
    }
    now.iter()
        .find(|n| !then.iter().any(|l| l.path == n.path))
        .map(|n| format!("{} is used now (it wasn't when the timer started)", n.path))
}

fn hash_file(path: &Path) -> String {
    std::fs::read(path).map_or_else(|_| "missing".to_string(), |b| crate::history::fnv_hex(&b))
}

/// Every regular file under `dir`, sorted, at most [`MAX_SKILL_FILES`]
/// (`true` with them when there were more). The walk is in sorted order,
/// so the same folder always gives the same files. Symbolic links are
/// followed: a linked file is locked by what it points to (wherever that
/// is: the agent reads it through the link), a linked folder only when it
/// lies inside the skill folder (never a walk out to the rest of the disk,
/// nor around a loop).
fn files_in(dir: &Path) -> (Vec<std::path::PathBuf>, bool) {
    let root = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    seen.insert(root.clone());
    // Depth first, in name order: folders are pushed in reverse.
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        let mut paths: Vec<std::path::PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        let mut folders = Vec::new();
        for p in paths {
            // Follows links (`DirEntry::file_type` would not).
            let Ok(meta) = std::fs::metadata(&p) else {
                continue;
            };
            if meta.is_dir() {
                let Ok(real) = p.canonicalize() else { continue };
                if real.starts_with(&root) && seen.insert(real) {
                    folders.push(p);
                }
            } else if meta.is_file() {
                if out.len() >= MAX_SKILL_FILES {
                    out.sort();
                    return (out, true);
                }
                out.push(p);
            }
        }
        stack.extend(folders.into_iter().rev());
    }
    out.sort();
    (out, false)
}
