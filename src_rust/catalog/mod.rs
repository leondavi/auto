//! The catalog: everything auto knows how to run — flows, prompts and
//! skills — discovered from the directories named in the config.

pub mod builtin;
pub mod flow;
pub mod frontmatter;
pub mod header;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

pub use flow::{Flow, LinkRef, LinkSpec, Mode, PromptRef, RetryMode, Tool};

use crate::config::{DirKind, Workspace};

/// File extensions recognised as prompt files.
const PROMPT_EXTS: [&str; 3] = ["md", "txt", "prompt"];

/// A prompt template from `prompts/`.
#[derive(Debug, Clone)]
pub struct Prompt {
    pub name: String,
    pub description: String,
    pub body: String,
    pub path: PathBuf,
}

/// A skill from `skills/`: either `skills/<name>/SKILL.md` (with optional
/// resource files alongside) or a single `skills/<name>.md`.
#[derive(Debug, Clone)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub body: String,
    pub path: PathBuf,
    /// Directory holding the skill's resources, when it is a folder skill.
    pub dir: Option<PathBuf>,
}

/// One entry that failed to load, reported instead of aborting the listing.
#[derive(Debug, Clone)]
pub struct LoadIssue {
    pub path: PathBuf,
    pub message: String,
}

/// Everything discovered in the configured directories.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub flows: Vec<Flow>,
    pub prompts: Vec<Prompt>,
    pub skills: Vec<Skill>,
    pub issues: Vec<LoadIssue>,
    /// Built-ins (agent handover): found by name after the user's own,
    /// but not listed.
    pub builtin_flows: Vec<Flow>,
    pub builtin_skills: Vec<Skill>,
}

impl Catalog {
    /// Scan every configured folder. Folders are searched in order and the
    /// first definition of a name wins; broken entries go to `issues`.
    pub fn load(ws: &Workspace) -> Catalog {
        let mut cat = Catalog::default();
        for dir in ws.dirs(DirKind::Flows) {
            cat.load_flows(&dir);
        }
        for dir in ws.dirs(DirKind::Prompts) {
            cat.load_prompts(&dir);
        }
        for dir in ws.dirs(DirKind::Skills) {
            cat.load_skills(&dir);
        }
        cat.builtin_flows = builtin::flows();
        cat.builtin_skills = builtin::skills();
        cat.flows.sort_by(|a, b| a.name.cmp(&b.name));
        cat.prompts.sort_by(|a, b| a.name.cmp(&b.name));
        cat.skills.sort_by(|a, b| a.name.cmp(&b.name));
        cat
    }

    pub fn flow(&self, name: &str) -> Option<&Flow> {
        self.flows
            .iter()
            .find(|f| f.name == name)
            .or_else(|| self.builtin_flows.iter().find(|f| f.name == name))
    }

    pub fn prompt(&self, name: &str) -> Option<&Prompt> {
        self.prompts.iter().find(|p| p.name == name)
    }

    pub fn skill(&self, name: &str) -> Option<&Skill> {
        self.skills
            .iter()
            .find(|s| s.name == name)
            .or_else(|| self.builtin_skills.iter().find(|s| s.name == name))
    }

    /// Look up a flow, with a "did you mean" hint on failure.
    pub fn require_flow(&self, name: &str) -> Result<&Flow> {
        if let Some(flow) = self.flow(name) {
            return Ok(flow);
        }
        if let Some(issue) = self.issue_for(name) {
            return Err(crate::term::hinted(
                &format!("flow '{name}' can't be loaded: {}", issue.message),
                &format!("fix the file, then check it with `auto show {name}`"),
            ));
        }
        let names: Vec<&str> = self.flows.iter().map(|f| f.name.as_str()).collect();
        match closest(name, &names) {
            Some(hint) => bail!("no flow named '{name}' — did you mean '{hint}'?"),
            None => Err(crate::term::hinted(
                &format!("no flow named '{name}'"),
                "run `auto list` to see the flows (`auto list --json` for agents)",
            )),
        }
    }

    fn load_flows(&mut self, dir: &Path) {
        for path in entries(dir) {
            if path.extension().is_some_and(|e| e == "json") {
                match Flow::load(&path) {
                    Ok(flow) if !safe_name(&flow.name) => {
                        self.issue(&path, unsafe_name(&flow.name))
                    }
                    // An earlier folder already defined this name: it wins.
                    Ok(flow) if self.flow(&flow.name).is_some() => {}
                    Ok(flow) => self.flows.push(flow),
                    // A KAT packet kept next to the flows is not a broken flow.
                    Err(_) if header::is_kat_file(&path) => {}
                    Err(e) => self.issue(&path, format!("{e:#}")),
                }
            }
        }
    }

    fn load_prompts(&mut self, dir: &Path) {
        for path in entries(dir) {
            let ext_ok = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| PROMPT_EXTS.contains(&e));
            if !path.is_file() || !ext_ok {
                continue;
            }
            match fs::read_to_string(&path) {
                Ok(raw) => {
                    let doc = frontmatter::parse(&raw);
                    let name = doc
                        .get("name")
                        .map_or_else(|| flow::stem(&path), str::to_string);
                    if !safe_name(&name) {
                        self.issue(&path, unsafe_name(&name));
                        continue;
                    }
                    if self.prompt(&name).is_some() {
                        continue;
                    }
                    self.prompts.push(Prompt {
                        name,
                        description: doc
                            .get("description")
                            .map_or_else(|| frontmatter::first_sentence(&doc.body), str::to_string),
                        body: doc.body,
                        path,
                    });
                }
                Err(e) => self.issue(&path, e.to_string()),
            }
        }
    }

    fn load_skills(&mut self, dir: &Path) {
        for path in entries(dir) {
            let (file, skill_dir) = if path.is_dir() {
                match skill_file_in(&path) {
                    Some(f) => (f, Some(path.clone())),
                    None => continue,
                }
            } else if path.extension().is_some_and(|e| e == "md") {
                (path.clone(), None)
            } else {
                continue;
            };
            match fs::read_to_string(&file) {
                Ok(raw) => {
                    let doc = frontmatter::parse(&raw);
                    let fallback = if skill_dir.is_some() {
                        path.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    } else {
                        flow::stem(&path)
                    };
                    let name = doc.get("name").map_or(fallback, str::to_string);
                    if !safe_name(&name) {
                        self.issue(&file, unsafe_name(&name));
                        continue;
                    }
                    if self.skill(&name).is_some() {
                        continue;
                    }
                    self.skills.push(Skill {
                        name,
                        description: doc
                            .get("description")
                            .map_or_else(|| frontmatter::first_sentence(&doc.body), str::to_string),
                        body: doc.body,
                        path: file,
                        dir: skill_dir,
                    });
                }
                Err(e) => self.issue(&file, e.to_string()),
            }
        }
    }

    /// The load problem of a flow file named `<name>.json`, if it was
    /// skipped (it doesn't parse, or its name is unsafe).
    pub fn issue_for(&self, name: &str) -> Option<&LoadIssue> {
        self.issues.iter().find(|i| {
            i.path.extension().is_some_and(|e| e == "json")
                && i.path.file_stem().is_some_and(|s| s == name)
                && i.path
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|d| d != "prompts" && d != "skills")
        })
    }

    fn issue(&mut self, path: &Path, message: String) {
        self.issues.push(LoadIssue {
            path: path.to_path_buf(),
            message,
        });
    }
}

/// Names become file and folder names (`auto export`, `auto new`), so a
/// name from a file someone else wrote must not be able to point anywhere
/// else: no path separators, no `..`, no drive prefix, no leading dot.
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 100
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':' | '\0') || c.is_control())
}

fn unsafe_name(name: &str) -> String {
    format!("skipped: the name '{name}' can't be used (no '/', '\\', ':', '..' or leading '.')")
}

/// Resolve every prompt of a flow to its text.
pub fn resolve_prompts(cat: &Catalog, flow: &Flow) -> Result<Vec<(String, String)>> {
    flow.prompts
        .iter()
        .map(|p| match p {
            PromptRef::Named(name) => cat
                .prompt(name)
                .map(|found| (name.clone(), found.body.clone()))
                .with_context(|| {
                    format!("flow '{}' references unknown prompt '{name}'", flow.name)
                }),
            PromptRef::Inline { inline } => Ok(("inline".to_string(), inline.clone())),
        })
        .collect()
}

/// Resolve every skill of a flow.
pub fn resolve_skills<'a>(cat: &'a Catalog, flow: &Flow) -> Result<Vec<&'a Skill>> {
    flow.skills
        .iter()
        .map(|name| {
            cat.skill(name)
                .with_context(|| format!("flow '{}' references unknown skill '{name}'", flow.name))
        })
        .collect()
}

/// Sorted directory entries, ignoring hidden files; empty if `dir` is missing.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    !p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// The main file of a folder skill: `SKILL.md`, `skill.md` or `README.md`.
fn skill_file_in(dir: &Path) -> Option<PathBuf> {
    ["SKILL.md", "skill.md", "README.md"]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

/// Closest name by edit distance, if reasonably close.
pub fn closest<'a>(needle: &str, haystack: &[&'a str]) -> Option<&'a str> {
    haystack
        .iter()
        .map(|h| (levenshtein(needle, h), *h))
        .filter(|(d, h)| *d <= (h.len().max(needle.len()) / 3).max(2))
        .min_by_key(|(d, _)| *d)
        .map(|(_, h)| h)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_escape_a_folder_are_refused() {
        for bad in ["../x", "a/b", "a\\b", "..", ".hidden", "c:x", ""] {
            assert!(!safe_name(bad), "{bad}");
        }
        for ok in [
            "shape_slide",
            "Polish Docs",
            "v1.2-notes",
            "action-item-checklist",
        ] {
            assert!(safe_name(ok), "{ok}");
        }
    }

    #[test]
    fn suggests_close_names() {
        assert_eq!(
            closest("shape_slid", &["shape_slide", "review"]),
            Some("shape_slide")
        );
        assert_eq!(closest("zzzzzz", &["shape_slide"]), None);
    }
}

#[cfg(test)]
mod header_tests {
    use super::*;

    #[test]
    fn the_header_decides_and_unmarked_flows_still_load() {
        let dir = std::env::temp_dir().join(format!("auto-header-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("old.json"), r#"{"prompts":["p"]}"#).unwrap();
        fs::write(dir.join("new.json"), r#"{"auto":"flow/1","prompts":["p"]}"#).unwrap();
        fs::write(dir.join("packet.json"), r#"{"auto":"kat/1","summary":"s"}"#).unwrap();
        fs::write(
            dir.join("future.json"),
            r#"{"auto":"flow/2","prompts":["p"]}"#,
        )
        .unwrap();
        let mut cat = Catalog::default();
        cat.load_flows(&dir);
        assert!(cat.flow("old").is_some() && cat.flow("new").is_some());
        assert!(cat.flow("packet").is_none(), "a KAT packet is not a flow");
        assert!(cat.issues.iter().all(|i| !i.path.ends_with("packet.json")));
        assert!(cat
            .issues
            .iter()
            .any(|i| i.path.ends_with("future.json") && i.message.contains("newer version")));
        let _ = fs::remove_dir_all(&dir);
    }
}
