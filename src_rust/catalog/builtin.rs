//! Built-in flows and skills that ship inside auto (agent handover). They
//! are looked up after the user's own folders, so a user file with the same
//! name wins, and they stay out of listings and bulk exports.

use std::path::PathBuf;

use super::frontmatter;
use super::{Flow, Skill};

const FLOWS: [(&str, &str); 2] = [
    ("handover", include_str!("builtin/handover.json")),
    ("takeover", include_str!("builtin/takeover.json")),
];

const SKILLS: [(&str, &str); 1] = [("handover-brief", include_str!("builtin/handover-brief.md"))];

/// The source path shown for built-ins.
pub fn source(name: &str) -> PathBuf {
    PathBuf::from(format!("builtin:{name}"))
}

pub fn flows() -> Vec<Flow> {
    FLOWS
        .iter()
        .filter_map(|(name, json)| {
            let mut f: Flow = serde_json::from_str(json).ok()?;
            f.name = (*name).to_string();
            f.source = source(name);
            Some(f)
        })
        .collect()
}

pub fn skills() -> Vec<Skill> {
    SKILLS
        .iter()
        .map(|(name, raw)| {
            let doc = frontmatter::parse(raw);
            Skill {
                name: (*name).to_string(),
                description: doc.get("description").unwrap_or_default().to_string(),
                body: doc.body,
                path: source(name),
                dir: None,
            }
        })
        .collect()
}

/// A built-in skill's raw text (front matter included).
pub fn skill_raw(name: &str) -> Option<&'static str> {
    SKILLS.iter().find(|(n, _)| *n == name).map(|(_, raw)| *raw)
}

#[cfg(test)]
mod tests {
    #[test]
    fn built_ins_parse() {
        let f = super::flows();
        assert_eq!(f.len(), 2);
        assert!(f.iter().all(|f| !f.prompts.is_empty()
            && f.allow_commands
                .iter()
                .any(|c| c.starts_with("auto handover"))));
        assert_eq!(super::skills()[0].name, "handover-brief");
    }
}
