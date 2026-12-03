//! What to say when a headless agent was refused a tool call.
//!
//! Claude Code checks every part of a compound command (`a && b`, `a; b`,
//! `a | b`) on its own: read-only commands such as `grep` or `wc` pass, and
//! every other part needs an `allow_commands` entry. It reports the whole
//! command as refused, so the warning names the parts no pattern of the
//! flow allows yet, and suggests the narrowest entry for each: a tool's
//! subcommand is kept (`git -C * log *`, never a bare `git *` that would
//! also allow `git push`), shell keywords are skipped, and an entry that
//! can change things is pointed out.

use crate::term;

/// The terminal warning for tool calls a headless agent was refused.
pub fn warning(denied: &[String], allowed: &[String]) -> String {
    let mut out = format!(
        "{} the agent was refused {} that needed approval (nobody can approve in a headless run):",
        term::paint("!", term::palette::AMBER, true),
        if denied.len() == 1 {
            "a tool call".to_string()
        } else {
            format!("{} tool calls", denied.len())
        }
    );
    for d in denied.iter().take(5) {
        out.push_str(&format!("\n    {d}"));
    }
    if denied.len() > 5 {
        out.push_str(&format!("\n    … and {} more", denied.len() - 5));
    }
    let commands: Vec<&str> = denied.iter().filter_map(|d| shell_command(d)).collect();
    let compound = commands.iter().any(|c| split(c).len() > 1);
    let mut missing: Vec<String> = Vec::new();
    let mut risky: Vec<String> = Vec::new();
    for part in commands.iter().flat_map(|c| split(c)) {
        if allowed.iter().any(|p| glob(p, &part)) {
            continue;
        }
        if let Some(s) = suggest(&part) {
            if s.changes && !risky.contains(&s.pattern) {
                risky.push(s.pattern.clone());
            }
            if !missing.contains(&s.pattern) {
                missing.push(s.pattern);
            }
        }
    }
    if compound {
        out.push_str(&format!(
            "\n  {}",
            term::muted(
                "a command joined with &&, ; or | is allowed only when every part is: \
                 read-only commands such as grep or wc pass on their own, the rest each need an entry"
            )
        ));
    }
    let mut folders: Vec<String> = Vec::new();
    for f in denied.iter().filter_map(|d| file_folder(d)) {
        if !folders.contains(&f) {
            folders.push(f);
        }
    }
    let quoted = |items: &[String]| {
        items
            .iter()
            .map(|p| format!("\"{p}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut hints = Vec::new();
    if !missing.is_empty() {
        hints.push(format!(
            "to allow them, add to the flow's \"allow_commands\": {}",
            quoted(&missing)
        ));
    }
    if !risky.is_empty() {
        hints.push(format!(
            "careful: {} can change or delete things; allow it only if the flow is meant to",
            quoted(&risky)
        ));
    }
    if !folders.is_empty() {
        hints.push(format!(
            "to give the agent a folder outside its work folder, add it to the flow's \"dirs\" (or pass --dir): {}",
            quoted(&folders)
        ));
    }
    if hints.is_empty() {
        hints.push(
            "allow the commands the flow needs with \"allow_commands\" (e.g. \"python3 -I *\")"
                .into(),
        );
    }
    for h in hints {
        out.push_str(&format!("\n  {}", term::muted(&h)));
    }
    out
}

/// The folder of a file the agent was refused (`Read(/x/logs/app.log)` →
/// `/x/logs`): Claude Code refuses files outside the folders it was given.
fn file_folder(denied: &str) -> Option<String> {
    let path = ["Read(", "Edit(", "MultiEdit(", "Write(", "NotebookEdit("]
        .iter()
        .find_map(|t| denied.strip_prefix(t))?
        .strip_suffix(')')?
        .trim();
    let path = std::path::Path::new(path);
    if !path.is_absolute() {
        return None;
    }
    path.parent().map(|p| p.display().to_string())
}

/// The command inside a refused `Bash(…)` call (Claude Code's format).
fn shell_command(denied: &str) -> Option<&str> {
    denied
        .strip_prefix("Bash(")
        .and_then(|rest| rest.strip_suffix(')'))
        .map(str::trim)
        .filter(|c| !c.is_empty())
}

/// The parts of a shell command, split at `&&`, `||`, `;` and `|` outside
/// quotes. Good enough to name the programs; not a shell parser.
pub fn split(command: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), _) if c == q => {
                quote = None;
                cur.push(c);
            }
            (Some(_), '\\') => {
                cur.push(c);
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            (Some(_), _) => cur.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                cur.push(c);
            }
            (None, '\\') => {
                cur.push(c);
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            (None, ';') => parts.push(std::mem::take(&mut cur)),
            (None, '&') if chars.peek() == Some(&'&') => {
                chars.next();
                parts.push(std::mem::take(&mut cur));
            }
            (None, '|') => {
                if chars.peek() == Some(&'|') {
                    chars.next();
                }
                parts.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Shell words that aren't programs: keywords, grouping, and builtins that
/// only steer the shell. They never need an `allow_commands` entry.
const NOT_PROGRAMS: &[&str] = &[
    "for", "in", "do", "done", "if", "then", "else", "elif", "fi", "while", "until", "case",
    "esac", "select", "function", "time", "!", "{", "}", "[[", "]]", "cd", "pushd", "popd",
    "export", "set", "unset", "local", "source", ".", "true", "false", "exit", "return", "break",
    "continue", "shift", "eval", "exec",
];

/// Tools whose subcommand decides what they do (`git log` reads, `git
/// push` writes): an entry for them always keeps the subcommand.
const SUBCOMMAND_TOOLS: &[&str] = &[
    "git",
    "gh",
    "npm",
    "pnpm",
    "yarn",
    "cargo",
    "go",
    "pip",
    "pip3",
    "uv",
    "docker",
    "kubectl",
    "terraform",
    "dotnet",
    "mvn",
    "gradle",
];

/// Commands (or their start) that can change or delete things, so an entry
/// for them is pointed out rather than suggested silently.
const CHANGES: &[&str] = &[
    "git push",
    "git reset",
    "git clean",
    "git checkout",
    "git switch",
    "git rebase",
    "git merge",
    "git commit",
    "git rm",
    "git mv",
    "git restore",
    "git stash",
    "git branch",
    "git tag",
    "git am",
    "git apply",
    "git cherry-pick",
    "git revert",
    "git pull",
    "gh api",
    "gh pr merge",
    "gh pr close",
    "gh repo delete",
    "gh release",
    "gh workflow run",
    "gh run cancel",
    "gh run rerun",
    "gh secret",
    "gh variable",
    "docker rm",
    "docker run",
    "kubectl delete",
    "kubectl apply",
    "terraform apply",
    "terraform destroy",
    "npm publish",
    "cargo publish",
    "rm",
    "mv",
    "dd",
    "chmod",
    "chown",
];

/// A suggested `allow_commands` entry.
struct Suggestion {
    pattern: String,
    /// It can change or delete things (see [`CHANGES`]).
    changes: bool,
}

/// The narrowest useful `allow_commands` entry for one refused command:
/// - a tool with subcommands keeps them, and its leading options (`git -C
///   <dir> log --oneline` → `git -C * log *`; `gh run list` → `gh run
///   list`); it is never reduced to a bare `git *` or `gh *`;
/// - Python keeps `-I` (`python3 -I *`, the isolated mode auto's examples
///   use); any other program becomes `<program> *`;
/// - a command with no arguments left is suggested exactly as it was;
/// - shell keywords, subshell brackets and `VAR=value` prefixes are skipped.
fn suggest(part: &str) -> Option<Suggestion> {
    let part = part
        .trim()
        .trim_start_matches(['(', '{', '!'])
        .trim_end_matches([')', '}'])
        .trim();
    let words: Vec<&str> = part
        .split_whitespace()
        .skip_while(|w| w.contains('=') && !w.starts_with('-'))
        .collect();
    let (&program, rest) = words.split_first()?;
    if NOT_PROGRAMS.contains(&program) {
        return None;
    }
    let mut pattern = vec![program.to_string()];
    let mut head = vec![program];
    let mut i = 0;
    if program.starts_with("python") && rest.first() == Some(&"-I") {
        pattern.push("-I".into());
        i = 1;
    } else if SUBCOMMAND_TOOLS.contains(&program) {
        // Options before the subcommand; `-C <dir>` / `-c <key=value>`
        // take a value, which is left open.
        while let Some(w) = rest.get(i).filter(|w| w.starts_with('-')) {
            pattern.push((*w).to_string());
            if matches!(*w, "-C" | "-c") && i + 1 < rest.len() {
                pattern.push("*".into());
                i += 1;
            }
            i += 1;
        }
        // `gh` commands have two levels (`gh run list`), except `gh api`.
        let levels = if program == "gh" && rest.get(i) != Some(&"api") {
            2
        } else {
            1
        };
        for _ in 0..levels {
            if let Some(w) = rest.get(i).filter(|w| !w.starts_with('-')) {
                pattern.push((*w).to_string());
                head.push(w);
                i += 1;
            }
        }
    }
    let head = head.join(" ");
    let changes = CHANGES
        .iter()
        .any(|c| head == *c || head.starts_with(&format!("{c} ")));
    if i < rest.len() {
        pattern.push("*".into());
    }
    Some(Suggestion {
        pattern: pattern.join(" "),
        changes,
    })
}

/// Does `text` match an `allow_commands` glob (`*` = any characters)?
pub fn glob(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ti < t.len() {
        if pi < p.len() && p[pi] != '*' && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_compound_commands_outside_quotes() {
        assert_eq!(
            split("grep -c ERROR a.log && python3 -I -c 'print(1; 2)' | wc -l"),
            vec![
                "grep -c ERROR a.log",
                "python3 -I -c 'print(1; 2)'",
                "wc -l"
            ]
        );
        assert_eq!(split("a; b || c"), vec!["a", "b", "c"]);
        assert_eq!(split("echo \"x && y\""), vec!["echo \"x && y\""]);
        assert_eq!(split("ls"), vec!["ls"]);
    }

    #[test]
    fn suggestions_are_the_narrowest_entry() {
        let s = |c: &str| suggest(c).map(|s| (s.pattern, s.changes));
        let p = |c: &str| s(c).map(|(p, _)| p);
        // Tools keep their subcommand (and options before it): never a bare `git *`.
        assert_eq!(
            p("git -C /repo log --oneline -5").as_deref(),
            Some("git -C * log *")
        );
        assert_eq!(p("git status").as_deref(), Some("git status"));
        assert_eq!(p("gh run list --limit 5").as_deref(), Some("gh run list *"));
        assert_eq!(
            p("gh api repos/a/b/actions/runs").as_deref(),
            Some("gh api *")
        );
        assert_eq!(
            p("npm test -- --watch=false").as_deref(),
            Some("npm test *")
        );
        // Other programs: the program and `*`; Python keeps -I.
        assert_eq!(p("jq .name a.json").as_deref(), Some("jq *"));
        assert_eq!(p("python3 -I check.py").as_deref(), Some("python3 -I *"));
        assert_eq!(p("FOO=1 make build").as_deref(), Some("make *"));
        // Shell keywords and subshells aren't programs.
        for word in ["for f in *.md", "do echo $f", "done", "(cd src", "cd /repo"] {
            assert_eq!(p(word), None, "{word}");
        }
        assert_eq!(p("git log -1)").as_deref(), Some("git log *"));
        // What can change things is pointed out.
        assert_eq!(s("git push origin main"), Some(("git push *".into(), true)));
        assert_eq!(s("git log"), Some(("git log".into(), false)));
        assert_eq!(s("rm -rf build"), Some(("rm *".into(), true)));
        let w = warning(&["Bash(git -C /r push origin)".into()], &[]);
        assert!(
            w.contains("careful") && w.contains("\"git -C * push *\""),
            "{w}"
        );
    }

    #[test]
    fn globs_match_like_allow_commands() {
        assert!(glob("python3 -I *", "python3 -I -c 'print(7)'"));
        assert!(glob("grep *", "grep -c ERROR logs/app.log"));
        assert!(!glob("grep *", "python3 -c x"));
        assert!(glob("*check.py *", "python3 tools/check.py a.md"));
    }

    #[test]
    fn names_only_the_parts_not_allowed_yet() {
        let w = warning(
            &["Bash(grep -c ERROR a.log && python3 -I -c 'print(7)')".into()],
            &["grep *".into()],
        );
        assert!(w.contains("every part"), "{w}");
        assert!(w.contains("\"python3 -I *\""), "{w}");
        assert!(!w.contains("\"grep *\""), "already allowed: {w}");

        let simple = warning(&["Bash(npm test)".into()], &[]);
        assert!(!simple.contains("every part"));
        assert!(simple.contains("\"npm test\""), "{simple}");

        // Not a shell call: the generic hint.
        let other = warning(&["WebFetch(https://x)".into()], &[]);
        assert!(other.contains("e.g. \"python3 -I *\""));

        // A file outside the agent's folders: point at `dirs`, not commands.
        // (An absolute path on this system: Windows paths start with a drive.)
        let logs = std::env::temp_dir().join("logs");
        let file = warning(&[format!("Read({})", logs.join("app.log").display())], &[]);
        assert!(file.contains("\"dirs\""), "{file}");
        assert!(file.contains(&format!("\"{}\"", logs.display())), "{file}");
        assert!(!file.contains("allow_commands"), "{file}");
    }

    #[test]
    fn suggestions_skip_env_assignments() {
        let p = |c: &str| suggest(c).map(|s| s.pattern);
        assert_eq!(p("FOO=1 make test").as_deref(), Some("make *"));
        assert_eq!(p("python3 x.py").as_deref(), Some("python3 *"));
    }
}
