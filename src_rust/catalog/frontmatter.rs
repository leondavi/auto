//! Minimal YAML-style front-matter parsing for prompt and skill files.
//!
//! Only flat `key: value` pairs are supported — enough for `name` and
//! `description`, without pulling in a YAML dependency.

use std::collections::BTreeMap;

/// A markdown document split into its front-matter and body.
#[derive(Debug, Clone, Default)]
pub struct Document {
    pub meta: BTreeMap<String, String>,
    pub body: String,
}

impl Document {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.meta
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }
}

/// Split `raw` into front-matter (between leading `---` fences) and body.
/// Documents without front-matter are returned whole as the body.
pub fn parse(raw: &str) -> Document {
    // Normalise Windows line endings first so byte offsets stay correct.
    let normalized = raw
        .strip_prefix('\u{feff}')
        .unwrap_or(raw)
        .replace("\r\n", "\n");
    let text = normalized.as_str();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Document {
            meta: BTreeMap::new(),
            body: text.to_string(),
        };
    }

    let mut meta = BTreeMap::new();
    let mut consumed = text.find('\n').map_or(text.len(), |i| i + 1);
    for line in lines {
        consumed += line.len() + 1;
        if line.trim() == "---" {
            let body = text.get(consumed.min(text.len())..).unwrap_or("");
            return Document {
                meta,
                body: body.trim_start_matches('\n').to_string(),
            };
        }
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
            meta.insert(key.trim().to_string(), value.to_string());
        }
    }
    // Unterminated front-matter: treat the whole thing as body.
    Document {
        meta: BTreeMap::new(),
        body: text.to_string(),
    }
}

/// First non-empty, non-heading line of `body`, used as a fallback summary.
pub fn first_sentence(body: &str) -> String {
    body.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("```"))
        .unwrap_or("")
        .chars()
        .take(100)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_front_matter() {
        let doc = parse("---\nname: x\ndescription: \"Hello\"\n---\n\nBody here\n");
        assert_eq!(doc.get("name"), Some("x"));
        assert_eq!(doc.get("description"), Some("Hello"));
        assert_eq!(doc.body, "Body here\n");
    }

    #[test]
    fn handles_crlf_files() {
        let doc = parse("---\r\nname: x\r\ndescription: d\r\n---\r\nBody é\r\n");
        assert_eq!(doc.get("description"), Some("d"));
        assert_eq!(doc.body, "Body é\n");
    }

    #[test]
    fn no_front_matter_keeps_body() {
        let doc = parse("# Title\nText");
        assert!(doc.meta.is_empty());
        assert_eq!(first_sentence(&doc.body), "Text");
    }
}
