//! The handover files and their format: `brief.md` (source), `acceptance.md`
//! (target) and `answers.md` (source). Parsing is deliberately simple —
//! `## Section` headings and `- ` lines — so people and every agent can
//! write it, and auto can check it deterministically.

use std::collections::BTreeMap;
use std::path::Path;

use crate::catalog::frontmatter;

/// Sections a brief must have (non-empty), unless the `handover-brief`
/// skill names others in its `required_sections:` front matter.
pub const REQUIRED: [&str; 7] = [
    "Goal",
    "Current state",
    "Decisions",
    "Changed files",
    "Open tasks",
    "How to verify",
    "Gotchas",
];

/// The brief a source fills in. auto pre-fills the facts it knows.
pub fn template(
    id: &str,
    from: &str,
    resume: Option<&str>,
    branch: Option<&str>,
    head: Option<&str>,
    facts: &str,
) -> String {
    format!(
        "---\n\
auto_handover: 1\n\
id: {id}\n\
from: {from}\n\
resume: {resume}\n\
branch: {branch}\n\
head: {head}\n\
---\n\
# Handover: <one line: what this work is>\n\n\
## Goal\n<what we are trying to achieve, and why>\n\n\
## Current state\n<where the work stands right now>\n\n\
## Decisions\n<decisions made, and dead ends: what was tried and why it was dropped>\n\n\
## Changed files\n<one path per line, e.g. `- src/x.rs — added the parser`. Every changed or untracked file must be listed (or committed).>\n\n\
## Open tasks\n<numbered, e.g. `- [ ] T1: write the tests` — or `None`>\n\n\
## How to verify\n<one command per line: `- \\`cargo test\\` — expect: exit 0 — result: exit 0` (record the result you got)>\n\n\
## Running processes\n<optional: one `### name` block per live process (or `None`), with lines\n\
- pid: 1234\n- command: python train.py\n- log: runs/train.log\n- status: `tail -n 5 runs/train.log`\n- stop: `kill -INT 1234`\n- expect: running   (or finished)\n- quiet_ok: 30m\n- done when: …\n- then: …\n\
Start long jobs with `auto handover detach --name NAME --log FILE -- <command>` so they don't stop with your session.>\n\n\
## Gotchas\n<anything surprising the next agent must know — or `None`>\n\n\
<!-- facts auto gathered (you may delete this block):\n{facts}-->\n",
        resume = resume.unwrap_or(""),
        branch = branch.unwrap_or(""),
        head = head.unwrap_or(""),
    )
}

/// A parsed markdown file: front matter plus `## Section` bodies.
#[derive(Debug, Default)]
pub struct Doc {
    pub meta: BTreeMap<String, String>,
    pub title: String,
    pub sections: Vec<(String, String)>,
}

impl Doc {
    pub fn parse(raw: &str) -> Doc {
        let fm = frontmatter::parse(raw);
        let mut doc = Doc {
            meta: fm.meta,
            ..Doc::default()
        };
        let mut current: Option<(String, String)> = None;
        for line in fm.body.lines() {
            if let Some(t) = line.strip_prefix("# ") {
                if doc.title.is_empty() {
                    doc.title = t.trim().trim_start_matches("Handover:").trim().to_string();
                }
                continue;
            }
            if let Some(h) = line.strip_prefix("## ") {
                if let Some(done) = current.take() {
                    doc.sections.push(done);
                }
                current = Some((h.trim().to_string(), String::new()));
                continue;
            }
            if let Some((_, body)) = current.as_mut() {
                body.push_str(line);
                body.push('\n');
            }
        }
        if let Some(done) = current {
            doc.sections.push(done);
        }
        doc
    }

    /// A section's body (case-insensitive heading), with HTML comments and
    /// template placeholders (`<…>` lines) removed.
    pub fn section(&self, name: &str) -> Option<String> {
        self.sections
            .iter()
            .find(|(h, _)| h.eq_ignore_ascii_case(name))
            .map(|(_, b)| clean(b))
    }

    pub fn has(&self, name: &str) -> bool {
        self.section(name).is_some_and(|b| !b.trim().is_empty())
    }
}

/// Drop HTML comments and unfilled `<placeholder>` lines.
fn clean(body: &str) -> String {
    let mut out = String::new();
    let mut in_comment = false;
    for line in body.lines() {
        let t = line.trim();
        if in_comment {
            if t.contains("-->") {
                in_comment = false;
            }
            continue;
        }
        if t.starts_with("<!--") {
            in_comment = !t.contains("-->");
            continue;
        }
        if t.starts_with('<') && t.ends_with('>') && !t.starts_with("<http") {
            continue; // an unfilled template placeholder
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

fn is_none(text: &str) -> bool {
    let t = text.trim().trim_matches('.').to_ascii_lowercase();
    t == "none" || t == "n/a" || t == "-"
}

/// Bullet lines of a section (`- …` or `* …`), without the marker.
pub fn bullets(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter_map(|l| {
            l.strip_prefix("- ")
                .or_else(|| l.strip_prefix("* "))
                .or_else(|| {
                    // `1. item` / `1) item`
                    let digits = l.chars().take_while(char::is_ascii_digit).count();
                    (digits > 0)
                        .then(|| &l[digits..])
                        .and_then(|r| r.strip_prefix(". ").or_else(|| r.strip_prefix(") ")))
                })
        })
        .map(|l| l.trim().to_string())
        .collect()
}

/// The first `backticked` span of a line.
pub fn first_code(line: &str) -> Option<String> {
    let start = line.find('`')?;
    let rest = &line[start + 1..];
    let end = rest.find('`')?;
    Some(rest[..end].to_string()).filter(|s| !s.trim().is_empty())
}

/// Open tasks: `T1`, `T2`, … (`None` → no tasks; `None` is `Some(vec![])`).
/// Returns `None` when the section lists tasks without `Tn` numbers.
pub fn tasks(text: &str) -> Option<Vec<String>> {
    if is_none(text) {
        return Some(vec![]);
    }
    let list = bullets(text);
    if list.is_empty() {
        // Prose, not a list: the tasks can't be told apart.
        return None;
    }
    let mut out = Vec::new();
    for b in list {
        let item = b
            .trim_start_matches("[ ]")
            .trim_start_matches("[x]")
            .trim_start_matches("[X]")
            .trim();
        let id: String = item
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if id.len() >= 2 && id.starts_with('T') && id[1..].chars().all(|c| c.is_ascii_digit()) {
            out.push(id);
        } else {
            return None;
        }
    }
    Some(out)
}

/// Paths listed under *Changed files* (`None` → empty).
pub fn changed_files(text: &str) -> Vec<String> {
    if is_none(text) {
        return vec![];
    }
    bullets(text)
        .into_iter()
        .filter_map(|b| {
            let p = first_code(&b)
                .unwrap_or_else(|| b.split_whitespace().next().unwrap_or("").to_string());
            let p = p
                .trim()
                .trim_matches(|c| c == '`' || c == ',' || c == ':')
                .to_string();
            (!p.is_empty()).then_some(p)
        })
        .collect()
}

/// One *How to verify* entry.
#[derive(Debug, Clone, PartialEq)]
pub struct VerifyEntry {
    pub command: String,
    pub expect_exit: i32,
    pub contains: Option<String>,
    /// The result the agent recorded: `Some(exit code)`, or `None`.
    pub result_exit: Option<i32>,
    /// The source says it couldn't run it (`result: not run (why)`).
    pub not_run: bool,
}

pub fn verify_entries(text: &str) -> Vec<VerifyEntry> {
    bullets(text)
        .into_iter()
        .filter_map(|b| {
            let command = first_code(&b)?;
            // Read `expect` / `result` / `contains` after the command only
            // (`ls results/` must not count as a recorded result).
            let after = b
                .find('`')
                .map_or(0, |i| i + 1 + command.len() + 1)
                .min(b.len());
            let b = b[after..].to_string();
            let lower = b.to_ascii_lowercase();
            let num_after = |key: &str| -> Option<i32> {
                let i = lower.find(key)? + key.len();
                let rest = lower[i..].trim_start().trim_start_matches(':').trim_start();
                let rest = rest.trim_start_matches("exit").trim_start();
                if rest.starts_with("pass") || rest.starts_with("ok") {
                    return Some(0);
                }
                if rest.starts_with("fail") {
                    return Some(1);
                }
                rest.split(|c: char| !c.is_ascii_digit() && c != '-')
                    .next()?
                    .parse()
                    .ok()
            };
            let contains = lower.find("contains:").map(|i| {
                b[i + 9..]
                    .trim()
                    .trim_start_matches('"')
                    .split('"')
                    .next()
                    .unwrap_or("")
                    .to_string()
            });
            Some(VerifyEntry {
                command,
                expect_exit: num_after("expect").unwrap_or(0),
                contains: contains.filter(|c| !c.is_empty()),
                result_exit: num_after("result"),
                not_run: lower
                    .find("result")
                    .map(|i| lower[i + 6..].trim_start_matches([':', ' ']))
                    .is_some_and(|r| r.starts_with("not run") || r.starts_with("skipped")),
            })
        })
        .collect()
}

/// One block under *Running processes*.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcSpec {
    pub name: String,
    pub pid: Option<u32>,
    pub command: String,
    pub log: Option<String>,
    pub status: Option<String>,
    pub stop: Option<String>,
    pub expect: String,
    pub quiet_ok_s: u64,
    pub remote: bool,
}

pub fn processes(text: &str) -> Vec<ProcSpec> {
    if is_none(text) {
        return vec![];
    }
    let mut out: Vec<ProcSpec> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(name) = t.strip_prefix("### ") {
            out.push(ProcSpec {
                name: name.trim().to_string(),
                expect: "running".into(),
                quiet_ok_s: 30 * 60,
                ..ProcSpec::default()
            });
            continue;
        }
        let (Some(p), Some(item)) = (out.last_mut(), t.strip_prefix("- ")) else {
            continue;
        };
        let Some((k, v)) = item.split_once(':') else {
            continue;
        };
        let v = v.trim().to_string();
        let code = first_code(&v).unwrap_or_else(|| v.clone());
        match k.trim().to_ascii_lowercase().as_str() {
            "pid" => p.pid = v.split_whitespace().next().and_then(|n| n.parse().ok()),
            "command" => p.command = code,
            "log" => p.log = Some(code),
            "status" => p.status = Some(code),
            "stop" => p.stop = Some(code),
            "expect" => {
                p.expect = v
                    .split_whitespace()
                    .next()
                    .unwrap_or("running")
                    .to_ascii_lowercase()
            }
            "quiet_ok" => p.quiet_ok_s = duration_s(&v).unwrap_or(p.quiet_ok_s),
            "where" | "host" => p.remote = !v.starts_with("local") && !v.is_empty(),
            _ => {}
        }
    }
    out
}

/// `30m`, `2h`, `90s`, `45` (seconds).
pub fn duration_s(v: &str) -> Option<u64> {
    let v = v.trim();
    let (num, unit) = v.split_at(v.find(|c: char| !c.is_ascii_digit()).unwrap_or(v.len()));
    let n: u64 = num.parse().ok()?;
    Some(match unit.trim().chars().next() {
        Some('h') => n * 3600,
        Some('m') => n * 60,
        _ => n,
    })
}

/// Questions in the target's *Questions* section: `(id, text, assumption?)`.
pub fn questions(text: &str) -> Vec<(String, String, Option<String>)> {
    if is_none(text) {
        return vec![];
    }
    bullets(text)
        .into_iter()
        .enumerate()
        .map(|(i, b)| {
            let (id, rest) = match b.split_once(':') {
                Some((id, rest)) if id.trim().starts_with('Q') && id.trim().len() <= 4 => {
                    (id.trim().to_string(), rest.trim().to_string())
                }
                _ => (format!("Q{}", i + 1), b.clone()),
            };
            let assumption = rest
                .to_ascii_lowercase()
                .find("assumption:")
                .map(|j| rest[j + 11..].trim().to_string())
                .filter(|a| !a.is_empty());
            (id, rest, assumption)
        })
        .collect()
}

/// Answer ids in `answers.md` (`- Q1: …`).
pub fn answer_ids(raw: &str) -> Vec<String> {
    bullets(raw)
        .into_iter()
        .filter_map(|b| b.split_once(':').map(|(id, _)| id.trim().to_string()))
        .filter(|id| id.starts_with('Q'))
        .collect()
}

/// A stable short hash of a file's content (FNV-1a), `None` if unreadable.
pub fn sha(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(super::git::fnv(&text.replace("\r\n", "\n"))[..12].to_string())
}

/// Word prefixes of well-known keys and tokens, most specific first.
pub(super) const TOKEN_PREFIXES: [(&str, &str); 16] = [
    ("sk-ant-", "Anthropic key"),
    ("sk-", "API key"),
    ("ghp_", "GitHub token"),
    ("gho_", "GitHub token"),
    ("ghs_", "GitHub token"),
    ("ghu_", "GitHub token"),
    ("ghr_", "GitHub token"),
    ("github_pat_", "GitHub token"),
    ("glpat-", "GitLab token"),
    ("AKIA", "AWS key"),
    ("AIza", "Google API key"),
    ("xoxb-", "Slack token"),
    ("xoxp-", "Slack token"),
    ("xoxa-", "Slack token"),
    ("xoxr-", "Slack token"),
    ("xapp-", "Slack token"),
];

/// A JSON Web Token: three base64url parts joined by dots, the first two
/// JSON objects (so both start `eyJ`, base64 for `{"`).
pub(super) fn jwt(word: &str) -> bool {
    let parts: Vec<&str> = word.split('.').collect();
    let b64 = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '=')
    };
    parts.len() == 3
        && parts[0].starts_with("eyJ")
        && parts[1].starts_with("eyJ")
        && parts.iter().all(|p| b64(p))
        && word.len() >= 36
}

/// Lines that look like secrets, masked for display: `line 4: GitHub token (ghp_…)`.
pub fn secrets(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.contains("PRIVATE KEY-----") {
            out.push(format!("line {}: a private key", n + 1));
            continue;
        }
        let hit = line
            .split(|c: char| c.is_whitespace() || "\"'`=:,()".contains(c))
            .find_map(|w| {
                if jwt(w) {
                    return Some(format!(
                        "line {}: looks like a JSON web token (eyJ…)",
                        n + 1
                    ));
                }
                TOKEN_PREFIXES
                    .iter()
                    .find(|(p, _)| w.starts_with(p) && w.len() >= p.len() + 16)
                    .map(|(p, kind)| format!("line {}: looks like a {kind} ({p}…)", n + 1))
            });
        if let Some(h) = hit {
            out.push(h);
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if let Some((k, v)) = line.split_once('=') {
            if secretish(k) && v.trim().len() >= 8 && !v.contains('<') && !upper.contains("XXX") {
                out.push(format!("line {}: {} has a value (…)", n + 1, k.trim()));
                continue;
            }
        }
        if let Some(key) = yaml_secret(line) {
            out.push(format!("line {}: {key} has a value (…)", n + 1));
        }
    }
    out
}

/// Does a setting's name say it holds a secret (`GITHUB_TOKEN`, `password`)?
fn secretish(key: &str) -> bool {
    let key = key.trim().to_ascii_uppercase();
    ["SECRET", "TOKEN", "PASSWORD", "API_KEY"]
        .iter()
        .any(|s| key.contains(s))
}

/// A YAML-style `token: value` line with a real-looking value: the key a
/// plain name (`- password:` too, not a path such as `src/token.rs:`), the
/// value one word of at least 8 characters with a letter and a digit or
/// symbol (not prose, `required`, a URL, a `${VAR}` or a `<placeholder>`).
fn yaml_secret(line: &str) -> Option<&str> {
    let (k, v) = line.split_once(':')?;
    let key = k
        .trim()
        .trim_start_matches("- ")
        .trim()
        .trim_matches(['"', '\'']);
    let plain = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !plain || !secretish(key) {
        return None;
    }
    let value = v.trim().trim_matches(['"', '\'']);
    let looks_real = value.len() >= 8
        && !value.contains(char::is_whitespace)
        && !value.contains("://")
        && !value.starts_with(['$', '{', '<', '*', '&', '!'])
        && !value.contains('<')
        && !value.to_ascii_uppercase().contains("XXX")
        && value.chars().any(|c| c.is_ascii_alphabetic())
        && value.chars().any(|c| !c.is_ascii_alphabetic());
    looks_real.then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections_tasks_and_verify() {
        let raw = template(
            "h1",
            "claude",
            Some("claude --resume x"),
            Some("main"),
            Some("abc"),
            "facts",
        );
        let d = Doc::parse(&raw);
        // The template's placeholders don't count as content.
        assert!(!d.has("Goal"));
        let filled = raw
            .replace(
                "<what we are trying to achieve, and why>",
                "Ship the parser",
            )
            .replace(
                "<numbered, e.g. `- [ ] T1: write the tests` — or `None`>",
                "- [ ] T1: tests\n- [ ] T2: docs",
            );
        let d = Doc::parse(&filled);
        assert_eq!(d.section("Goal").unwrap(), "Ship the parser");
        assert_eq!(
            tasks(&d.section("Open tasks").unwrap()).unwrap(),
            ["T1", "T2"]
        );
        assert!(
            tasks("- [ ] write tests").is_none(),
            "unnumbered tasks are rejected"
        );
        let v = verify_entries(
            "- `cargo test` — expect: exit 0 — result: exit 0\n- `npm run lint` — result: fail",
        );
        assert_eq!(
            v[0],
            VerifyEntry {
                command: "cargo test".into(),
                expect_exit: 0,
                contains: None,
                result_exit: Some(0),
                not_run: false
            }
        );
        assert_eq!(v[1].result_exit, Some(1));
        assert_eq!(
            changed_files("- `src/a.rs` — x\n- docs/b.md: y"),
            ["src/a.rs", "docs/b.md"]
        );
    }

    #[test]
    fn parses_process_blocks() {
        let p = processes("### train\n- pid: 42\n- command: `python train.py`\n- log: runs/t.log\n- quiet_ok: 2h\n### old\n- expect: finished");
        assert_eq!(p.len(), 2);
        assert_eq!(
            (p[0].pid, p[0].command.as_str(), p[0].quiet_ok_s),
            (Some(42), "python train.py", 7200)
        );
        assert_eq!(p[1].expect, "finished");
    }

    #[test]
    fn finds_and_masks_secrets() {
        let hits = secrets("ok line\ntoken ghp_abcdefghijklmnopqrstuvwxyz\nGITHUB_TOKEN=abcdef123456\nAPI_KEY=<your key>");
        assert_eq!(hits.len(), 2);
        assert!(hits[0].contains("GitHub token (ghp_…)") && !hits[0].contains("abcdef"));
    }

    #[test]
    fn finds_more_token_shapes_and_yaml_settings() {
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
        for (text, kind) in [
            (
                "gh auth: gho_abcdefghijklmnopqrstuvwx",
                "GitHub token (gho_…)",
            ),
            ("GH=ghs_abcdefghijklmnopqrstuvwx", "GitHub token (ghs_…)"),
            ("ghu_abcdefghijklmnopqrstuvwx", "GitHub token (ghu_…)"),
            ("ghr_abcdefghijklmnopqrstuvwx", "GitHub token (ghr_…)"),
            ("glpat-abcdefghijklmnopqrst", "GitLab token (glpat-…)"),
            ("slack xoxp-1234567890-abcdefghij", "Slack token (xoxp-…)"),
            ("xoxa-2-1234567890-abcdefghij", "Slack token (xoxa-…)"),
            (&format!("Authorization: Bearer {jwt}"), "JSON web token"),
            ("token: s3cr3t-v4lue-123", "token has a value"),
            ("  - password: 'hunter2hunter2'", "password has a value"),
            ("api_key: \"AbCd1234EfGh\"", "api_key has a value"),
        ] {
            let hits = secrets(text);
            assert_eq!(hits.len(), 1, "{text}: {hits:?}");
            assert!(hits[0].contains(kind), "{text}: {hits:?}");
            assert!(!hits[0].contains("abcdefgh") && !hits[0].contains("s3cr3t"));
        }
        // Prose, placeholders, references and paths are not secrets.
        for text in [
            "Password: must be at least 8 characters",
            "- password: required",
            "token: <your token>",
            "token: ${{ secrets.GITHUB_TOKEN }}",
            "token: $GITHUB_TOKEN",
            "token_url: https://example.com/oauth/token",
            "max_tokens: 100000000",
            "- src/token.rs: fix_v2_hash",
            "password.rs: fix_v2_hash",
            "see eyJ.notreally.atoken and v1.2.3",
            "token: xxxxxxxx1",
        ] {
            assert!(secrets(text).is_empty(), "{text}: {:?}", secrets(text));
        }
    }
}
