//! Flow definitions: the JSON files under `flows/` that tie prompts, skills
//! and target files together into one runnable command.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::Autonomy;
use crate::dirspec::DirSpec;

/// How a retry of a failed attempt starts (see [`Flow::retry`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RetryMode {
    /// Back into the failed attempt's conversation, told what went wrong.
    #[default]
    Resume,
    /// A new conversation with the whole prompt.
    Fresh,
}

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

/// A kind of tool a flow's agent may load, brand-neutral (`"tools"`).
/// Each agent maps these to its own tool names ([`crate::brands::Brand::narrows_tools`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    /// Read and search files.
    Read,
    /// Create and change files.
    Edit,
    /// Run shell commands (the ones the autonomy and `allow_commands` permit).
    Shell,
    /// Fetch pages and search the web.
    Web,
    /// Start subagents.
    Agents,
    /// The agent CLI's own installed skills and commands (a flow's
    /// `skills` are delivered by auto either way).
    Skills,
    /// The agent CLI's configured MCP servers.
    Mcp,
}

impl Tool {
    pub const ALL: [Tool; 7] = [
        Tool::Read,
        Tool::Edit,
        Tool::Shell,
        Tool::Web,
        Tool::Agents,
        Tool::Skills,
        Tool::Mcp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Read => "read",
            Tool::Edit => "edit",
            Tool::Shell => "shell",
            Tool::Web => "web",
            Tool::Agents => "agents",
            Tool::Skills => "skills",
            Tool::Mcp => "mcp",
        }
    }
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
    /// File header: `"flow/1"` (see [`super::header`]). Optional: a file
    /// in a flows folder without one is a flow too.
    #[serde(rename = "auto", skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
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
    /// How a retry starts: `"resume"` (default) goes back into the failed
    /// attempt's conversation (forked where the agent CLI can), told only
    /// what went wrong; `"fresh"` starts a new conversation with the whole
    /// prompt. A fallback agent always starts fresh.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry: Option<RetryMode>,
    /// Brands to fall back to, in order, when the main one fails.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<String>,
    /// Kill an agent step after this many seconds (at least 1: a limit of
    /// 0 would stop every step at once).
    #[serde(
        default,
        deserialize_with = "positive_secs",
        skip_serializing_if = "Option::is_none"
    )]
    pub timeout: Option<u64>,
    /// Shell command that must succeed after the agent ran (tests, lint…);
    /// a failing check counts as a failed run (→ retry / fallback).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    /// Variables the prompts use as `{{name}}`, in declaration order:
    /// `"vars": {"out": {"required": true, "description": "…", "default": "…"}}`.
    #[serde(default, deserialize_with = "vars_from_map", skip_serializing)]
    pub vars: Vec<VarDecl>,
    /// Extra shell commands the agent may run without asking, brand-neutral
    /// (e.g. `"python3 *check_slides.py *"`); each agent maps them to its
    /// own allow-list flag.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub allow_commands: Vec<String>,
    /// The only tools the agent loads (least privilege): `["read", "edit"]`.
    /// Unset: the agent's full tool set, plus its own skills and MCP
    /// servers. Every tool an agent loads is described in its context on
    /// every turn, so a narrow list also makes each turn cheaper.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<Tool>>,
    /// Extra folders the agent may use besides its work folder (e.g. log
    /// folders), brand-neutral: each agent gets its own flag (`--add-dir`,
    /// `--include-directories=`). `{{placeholders}}` allowed; a relative
    /// path is relative to the work folder. Never the filesystem root, a
    /// top-level folder, the home folder or a credentials folder (`~/.ssh`…).
    /// An entry `{"path": "…", "read_only": true}` may only be read.
    #[serde(
        alias = "add_dirs",
        alias = "include_directories",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub dirs: Vec<DirSpec>,
    /// Files the flow must produce (paths with `{{placeholders}}`, relative
    /// to the work folder). After the agent runs, each must exist and have
    /// been written during the run, or the attempt fails.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    /// The flow edits its targets in place: if an attempt leaves every
    /// target file unchanged, it failed ("ok" with nothing done is not ok).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub must_edit: bool,
    /// Spending cap in US dollars for a run of this flow (`--max-cost`
    /// overrides it). For a chain, the cap of the whole chain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_cost: Option<f64>,
    /// `false`: refuse live notes (`auto note`) for runs of this flow.
    /// Notes are allowed by default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_notes: Option<bool>,
    /// In a chain, hand the next link checked findings (a KAT packet):
    /// `true` or `{"max_bytes": N}`. Off by default (see `kat.rs`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kat: Option<crate::kat::KatSpec>,
    /// A chain: run these flows one after another instead of prompts, each
    /// working on what the previous one handed over (see `chain.rs`).
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "links_from_list"
    )]
    pub chain: Vec<LinkRef>,

    /// Where this flow was loaded from (not serialized).
    #[serde(skip)]
    pub source: PathBuf,
    /// Top-level keys of the file that auto doesn't know (a typo such as
    /// `"tool"` would otherwise be ignored silently). See [`Flow::key_warnings`].
    #[serde(skip)]
    pub unknown_keys: Vec<String>,
}

/// Every top-level key a flow file may have.
const KNOWN_KEYS: &[&str] = &[
    "auto",
    "name",
    "description",
    "prompts",
    "skills",
    "files",
    "brand",
    "model",
    "autonomy",
    "mode",
    "workdir",
    "extra_args",
    "retries",
    "retry",
    "fallback",
    "timeout",
    "check",
    "vars",
    "allow_commands",
    "tools",
    "dirs",
    "add_dirs",
    "include_directories",
    "outputs",
    "must_edit",
    "max_cost",
    "live_notes",
    "kat",
    "chain",
];

impl Flow {
    /// Load a flow from a JSON file, naming it after the file stem if needed.
    pub fn load(path: &Path) -> Result<Flow> {
        let raw =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let doc: serde_json::Value = serde_json::from_str(&raw)
            .with_context(|| format!("parsing flow {}", path.display()))?;
        match super::header::kind(&doc) {
            super::header::Kind::Flow | super::header::Kind::Unmarked => {}
            super::header::Kind::Kat => anyhow::bail!(
                "{} is a KAT packet (\"auto\": \"{}\"), not a flow",
                path.display(),
                super::header::KAT
            ),
            super::header::Kind::Unknown(h) => anyhow::bail!(super::header::unknown_message(&h)),
        }
        let unknown_keys: Vec<String> = doc
            .as_object()
            .map(|o| {
                o.keys()
                    .filter(|k| !KNOWN_KEYS.contains(&k.as_str()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let mut flow: Flow = serde_json::from_value(doc)
            .with_context(|| format!("parsing flow {}", path.display()))?;
        if flow.name.is_empty() {
            flow.name = stem(path);
        }
        flow.source = path.to_path_buf();
        flow.unknown_keys = unknown_keys;
        Ok(flow)
    }

    /// One warning per key auto doesn't know, with the nearest known key:
    /// the flow still loads (older files keep working), but a misspelt
    /// `"tool"` or `"max_costs"` must not be ignored without a word.
    pub fn key_warnings(&self) -> Vec<String> {
        self.unknown_keys
            .iter()
            .map(|k| {
                let hint = super::closest(k, KNOWN_KEYS)
                    .map(|near| format!(" (did you mean \"{near}\"?)"))
                    .unwrap_or_default();
                format!(
                    "flow '{}' has a key auto doesn't know, \"{k}\"{hint}: it is ignored",
                    self.name
                )
            })
            .collect()
    }
}

/// One link of a chain: a flow name, or a [`LinkSpec`] object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LinkRef {
    Named(String),
    Full(LinkSpec),
}

/// A chain link with options: `{"flow": "polish_docs", "check": "…",
/// "vars": {"out": "final.md"}, "brand": "codex", "model": "…"}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkSpec {
    pub flow: String,
    /// Shell command that must pass before the next link starts; it sees
    /// the handed-over files in `AUTO_TARGETS`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    /// Variables for this link only (they win over `--var`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub vars: std::collections::BTreeMap<String, String>,
    /// Agent for this link (`--brand` on the command line still wins).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Extra folders for this link's agent, on top of the chain's `dirs`.
    #[serde(
        default,
        alias = "add_dirs",
        alias = "include_directories",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub dirs: Vec<DirSpec>,
    /// Hand the next link checked findings (a KAT packet): `true` or
    /// `{"max_bytes": N}`. Wins over the flow's own `"kat"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kat: Option<crate::kat::KatSpec>,
    /// `"continue"`: this link's agent continues the previous link's
    /// conversation (Claude Code: a fork of it) instead of starting a new
    /// one, so it keeps what that agent already read. Only with the same
    /// agent, model and tools; otherwise the link starts a new one and
    /// auto says why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<LinkSession>,
}

/// Which conversation a chain link's agent works in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkSession {
    /// A new conversation (the default).
    New,
    /// The previous link's conversation, continued.
    Continue,
}

/// Every key a chain link object may have (aliases included).
const LINK_KEYS: &[&str] = &[
    "flow",
    "check",
    "vars",
    "brand",
    "model",
    "dirs",
    "add_dirs",
    "include_directories",
    "kat",
    "session",
];

/// `chain`, link by link, so a mistake names its link and key ("chain
/// link 2: unknown key \"chek\" (did you mean \"check\"?)") instead of
/// serde's "did not match any variant of untagged enum LinkRef".
fn links_from_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<LinkRef>, D::Error> {
    let list = Vec::<serde_json::Value>::deserialize(d)?;
    list.into_iter()
        .enumerate()
        .map(|(i, v)| link_from_value(i + 1, v).map_err(serde::de::Error::custom))
        .collect()
}

fn link_from_value(n: usize, v: serde_json::Value) -> Result<LinkRef, String> {
    use serde_json::Value;
    let map = match v {
        Value::String(name) => return Ok(LinkRef::Named(name)),
        Value::Object(map) => map,
        other => {
            return Err(format!(
                "chain link {n} must be a flow name or an object with \"flow\", not {other}"
            ))
        }
    };
    if let Some(k) = map.keys().find(|k| !LINK_KEYS.contains(&k.as_str())) {
        let hint = super::closest(k, LINK_KEYS)
            .map(|near| format!(" (did you mean \"{near}\"?)"))
            .unwrap_or_default();
        return Err(format!("chain link {n}: unknown key \"{k}\"{hint}"));
    }
    serde_json::from_value::<LinkSpec>(Value::Object(map.clone()))
        .map(LinkRef::Full)
        .map_err(|e| {
            // serde names no field for a wrong type: find the key that
            // fails on its own.
            let alone = |k: &String| {
                let mut one = serde_json::Map::new();
                one.insert("flow".into(), Value::String("x".into()));
                one.insert(k.clone(), map[k].clone());
                serde_json::from_value::<LinkSpec>(Value::Object(one)).is_err()
            };
            match map.keys().find(|k| alone(k)) {
                Some(k) => format!("chain link {n}, \"{k}\": {e}"),
                None => format!("chain link {n}: {e}"),
            }
        })
}

impl LinkRef {
    /// The link as a full spec (a bare name has no options).
    pub fn spec(&self) -> LinkSpec {
        match self {
            LinkRef::Named(flow) => LinkSpec {
                flow: flow.clone(),
                ..LinkSpec::default()
            },
            LinkRef::Full(spec) => spec.clone(),
        }
    }

    pub fn flow(&self) -> &str {
        match self {
            LinkRef::Named(f) => f,
            LinkRef::Full(spec) => &spec.flow,
        }
    }
}

impl Flow {
    /// Is this flow a chain of other flows?
    pub fn is_chain(&self) -> bool {
        !self.chain.is_empty()
    }
}

/// A declared flow variable (`--var name=value`, `{{name}}` in prompts).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VarDecl {
    #[serde(skip)]
    pub name: String,
    pub required: bool,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// `true`: the value is a file or folder path (made absolute and
    /// reachable for the agent). `false`: it never is, whatever it looks
    /// like (`origin/main`, `feature/x`). Unset: auto decides from the
    /// value (see `compose::path_value`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<bool>,
}

/// A number of seconds that must be at least 1 (`timeout`).
fn positive_secs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    match Option::<u64>::deserialize(d)? {
        Some(0) => Err(serde::de::Error::custom(
            "\"timeout\" is seconds per agent step and must be at least 1 (leave it out for no limit)",
        )),
        secs => Ok(secs),
    }
}

/// `vars` is a JSON object (name → declaration); keep its order.
fn vars_from_map<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<VarDecl>, D::Error> {
    let map = serde_json::Map::<String, serde_json::Value>::deserialize(d)?;
    map.into_iter()
        .map(|(name, v)| {
            let mut decl: VarDecl = match v {
                // Shorthand: "out": "description"
                serde_json::Value::String(desc) => VarDecl {
                    description: desc,
                    ..VarDecl::default()
                },
                other => serde_json::from_value(other).map_err(serde::de::Error::custom)?,
            };
            decl.name = name;
            Ok(decl)
        })
        .collect()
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

    #[test]
    fn a_timeout_of_zero_is_refused() {
        let err = serde_json::from_str::<Flow>(r#"{"prompts":["p"],"timeout":0}"#)
            .unwrap_err()
            .to_string();
        assert!(err.contains("at least 1"), "{err}");
        let flow: Flow = serde_json::from_str(r#"{"prompts":["p"],"timeout":60}"#).unwrap();
        assert_eq!(flow.timeout, Some(60));
        let flow: Flow = serde_json::from_str(r#"{"prompts":["p"]}"#).unwrap();
        assert_eq!(flow.timeout, None);
    }

    #[test]
    fn vars_keep_declaration_order() {
        let flow: Flow = serde_json::from_str(
            r#"{"prompts":["p"],"vars":{"zeta":{"required":true,"description":"z"},"alpha":"shorthand","mid":{"default":"x"}}}"#,
        )
        .unwrap();
        let names: Vec<&str> = flow.vars.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["zeta", "alpha", "mid"]);
        assert!(flow.vars[0].required);
        assert_eq!(flow.vars[1].description, "shorthand");
        assert_eq!(flow.vars[2].default.as_deref(), Some("x"));
    }

    #[test]
    fn a_bad_chain_link_names_its_place_and_key() {
        let err = |chain: &str| {
            serde_json::from_str::<Flow>(&format!(r#"{{"chain":{chain}}}"#))
                .unwrap_err()
                .to_string()
        };
        let e = err(r#"["a",{"flow":"b","chek":"true"}]"#);
        assert!(
            e.contains(r#"chain link 2: unknown key "chek" (did you mean "check"?)"#),
            "{e}"
        );
        let e = err(r#"["a",{"flow":"b","session":"later"}]"#);
        assert!(e.contains(r#"chain link 2, "session""#), "{e}");
        assert!(err(r#"[{"check":"x"}]"#).contains("chain link 1: missing field `flow`"));
        assert!(err(r#"["a",3]"#).contains("chain link 2 must be a flow name"));
        // Good links still load, aliases included.
        let flow: Flow = serde_json::from_str(
            r#"{"chain":["a",{"flow":"b","add_dirs":["../logs"],"session":"continue"}]}"#,
        )
        .unwrap();
        assert_eq!(flow.chain[0], LinkRef::Named("a".into()));
        assert_eq!(flow.chain[1].spec().session, Some(LinkSession::Continue));
    }
}
