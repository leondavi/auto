//! Flow definitions: the JSON files under `flows/` that tie prompts, skills
//! and target files together into one runnable command.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::Autonomy;

/// How multiple prompts in one flow are executed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// All prompts are joined into a single agent invocation.
    #[default]
    Combined,
    /// Each prompt runs as its own invocation, in order, stopping on failure.
    Sequential,
}

/// A prompt reference: either the name of a file in `prompts/` or inline text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PromptRef {
    Named(String),
    Inline { inline: String },
}

impl PromptRef {
    /// Short human label for listings.
    pub fn label(&self) -> String {
        match self {
            PromptRef::Named(name) => name.clone(),
            PromptRef::Inline { inline } => {
                let head: String = inline.chars().take(40).collect();
                format!("\"{head}…\"")
            }
        }
    }
}

/// A flow as stored on disk. Example:
///
/// ```json
/// {
///   "description": "Shape a slide deck to the house conventions",
///   "prompts": ["shape_slide"],
///   "skills": ["slide-conventions"],
///   "files": ["decks/*.md"]
/// }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flow {
    /// Flow name; defaults to the file stem when omitted.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub description: String,
    /// Prompts to send, in order.
    pub prompts: Vec<PromptRef>,
    /// Skills to load before the prompts.
    pub skills: Vec<String>,
    /// Default target files, directories or glob patterns. `--path`
    /// replaces these.
    pub files: Vec<String>,
    /// Pin a brand for this flow (overrides `default_brand`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    /// Pin a model for this flow.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Override the configured autonomy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autonomy: Option<Autonomy>,
    pub mode: Mode,
    /// Working directory for the agent (relative to the invoking cwd).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workdir: Option<String>,
    /// Extra arguments passed to the agent CLI.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
    /// Retry a failed run this many times (default 0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retries: Option<u32>,
    /// Brands to fall back to, in order, when the main one fails.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<String>,
    /// Kill an agent step after this many seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    /// Shell command that must succeed after the agent ran (tests, lint…);
    /// a failing check counts as a failed run (→ retry / fallback).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,

    /// Where this flow was loaded from (not serialized).
    #[serde(skip)]
    pub source: PathBuf,
}

impl Flow {
    /// Load a flow from a JSON file, naming it after the file stem if needed.
    pub fn load(path: &Path) -> Result<Flow> {
        let raw =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let mut flow: Flow = serde_json::from_str(&raw)
            .with_context(|| format!("parsing flow {}", path.display()))?;
        if flow.name.is_empty() {
            flow.name = stem(path);
        }
        flow.source = path.to_path_buf();
        Ok(flow)
    }
}

/// File stem as an owned string.
pub fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_refs_accept_names_and_inline_text() {
        let flow: Flow = serde_json::from_str(
            r#"{"prompts":["a",{"inline":"do the thing"}],"mode":"sequential"}"#,
        )
        .unwrap();
        assert_eq!(flow.prompts[0], PromptRef::Named("a".into()));
        assert_eq!(
            flow.prompts[1],
            PromptRef::Inline {
                inline: "do the thing".into()
            }
        );
        assert_eq!(flow.mode, Mode::Sequential);
    }
}
