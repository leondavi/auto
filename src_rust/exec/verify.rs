//! After an agent step: did it really succeed? The agent's own
//! `AUTO_FAILED:` marker, declared outputs, in-place edits (`must_edit`)
//! and the `--check` command.

use std::path::PathBuf;
use std::time::Duration;

use super::process;
use super::report::{CheckReport, OutputSize};
use crate::compose::Plan;

/// The line an agent ends its reply with to fail a step on purpose.
pub const FAILED_MARKER: &str = "AUTO_FAILED:";
/// How a failed attempt says its declared outputs are missing.
pub(super) const NOT_PRODUCED: &str = "expected output was not produced";
/// How a failed attempt says a `must_edit` flow changed nothing.
pub(super) const UNCHANGED: &str = "no target file was changed";

/// `AUTO_FAILED: <reason>` anywhere in the final message (last one wins).
pub(super) fn declared_failure(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .map(|l| l.trim().trim_start_matches(['*', '`', '>', ' ']))
        .find_map(|l| {
            l.strip_prefix(FAILED_MARKER)
                .map(|reason| reason.trim().trim_end_matches(['*', '`']).to_string())
        })
        // "AUTO_FAILED: none — the fix was made" is an agent saying it did
        // NOT fail (Haiku writes this now and then): not a failure.
        .filter(|r| !says_no_failure(r))
        .map(|r| {
            if r.is_empty() {
                "the agent reported that it could not complete the task".into()
            } else {
                r
            }
        })
}

/// A reason that says there was no failure: `none`, `n/a`, `no failure`,
/// `nothing` (alone or followed by punctuation and an explanation).
fn says_no_failure(reason: &str) -> bool {
    let r = reason.trim().to_ascii_lowercase();
    // The first word, up to punctuation or a space ("none —", "n/a.").
    let first: String = r
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '/')
        .collect();
    matches!(first.as_str(), "none" | "n/a" | "nothing") || r == "no" || r.starts_with("no failure")
}

/// A content fingerprint of every file under `targets` (files, or the
/// content files inside target folders: see [`crate::tree`]), to tell
/// whether an attempt changed anything.
pub(super) fn fingerprint(targets: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    crate::tree::fingerprint(targets)
}

/// The `must_edit` failure, naming what was checked: a chain link that
/// receives the previous link's `outputs` edits those, not the project, and
/// an agent that fixed the code instead is otherwise hard to tell from one
/// that did nothing.
pub(super) fn unchanged(targets: &[PathBuf]) -> String {
    const SHOWN: usize = 3;
    let mut names: Vec<String> = targets
        .iter()
        .take(SHOWN)
        .map(|p| p.display().to_string())
        .collect();
    if targets.len() > SHOWN {
        names.push(format!("{} more", targets.len() - SHOWN));
    }
    format!(
        "{UNCHANGED} (checked: {}) — this flow edits its targets in place",
        names.join(", ")
    )
}

/// How a failed attempt says a read-only folder was changed.
pub(super) const READ_ONLY_CHANGED: &str = "read-only folder changed";
/// The most changed files an attempt records under `read_only_changed`.
const RECORDED: usize = 200;

/// The read-only folders auto checks after each attempt: those the
/// agent's CLI can't keep read-only, and, when the flow's allowed commands
/// could reach them, every read-only folder. One the CLI enforces is never
/// walked.
pub(super) fn guarded_dirs(plan: &Plan) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = plan.unenforced.clone();
    if plan.commands_unchecked {
        for d in plan.steps.iter().flat_map(|s| &s.request.read_only_dirs) {
            if !out.contains(d) && !plan.skill_dirs.contains(d) {
                out.push(d.clone());
            }
        }
    }
    out
}

/// The read-only folders an attempt changed: the failure to report and
/// the changed files to record (none: unchanged). Files under `own` (auto's
/// run history, the attempt's scratch folder) are auto's writes, not the
/// agent's.
pub(super) fn read_only_changed(
    seals: &[&crate::tree::Seal],
    plan: &Plan,
    brand: &str,
    own: &[&std::path::Path],
) -> Option<(String, Vec<String>)> {
    let real = |p: &std::path::Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let own: Vec<PathBuf> = own.iter().map(|p| real(p)).collect();
    let mut parts = Vec::new();
    let mut recorded = Vec::new();
    for seal in seals {
        let base = real(&seal.dir);
        // Folders the flow gave the agent to write in, and its outputs, may
        // sit inside a read-only folder (auto warned): writing there is the
        // agent's job, not a change to the read-only folder.
        let writable: Vec<&PathBuf> = plan
            .steps
            .iter()
            .flat_map(|s| &s.request.add_dirs)
            .chain(&plan.create_dirs)
            .filter(|d| d.starts_with(&seal.dir))
            .collect();
        let files: Vec<PathBuf> = seal
            .changed()
            .into_iter()
            .filter(|f| !writable.iter().any(|d| f.starts_with(d)) && !plan.outputs.contains(f))
            .filter(|f| {
                let at = f
                    .strip_prefix(&seal.dir)
                    .map_or_else(|_| f.clone(), |r| base.join(r));
                // auto's own folders inside a read-only folder; a
                // read-only folder that is itself one of them (a KAT
                // packet's folder in the run history) is checked whole.
                !own.iter()
                    .any(|o| at.starts_with(o) && !base.starts_with(o))
            })
            .collect();
        if files.is_empty() {
            continue;
        }
        parts.push(read_only_message(seal, plan, brand, &files));
        recorded.extend(files.iter().map(|f| f.display().to_string()));
    }
    if parts.is_empty() {
        return None;
    }
    recorded.truncate(RECORDED);
    Some((parts.join("; "), recorded))
}

/// One changed folder, for the attempt's error: which files, and why auto
/// had to check it itself.
fn read_only_message(
    seal: &crate::tree::Seal,
    plan: &Plan,
    brand: &str,
    files: &[PathBuf],
) -> String {
    const SHOWN: usize = 3;
    let mut names = files
        .iter()
        .take(SHOWN)
        .map(|f| f.strip_prefix(&seal.dir).unwrap_or(f).display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    if files.len() > SHOWN {
        names.push_str(&format!(" +{} more", files.len() - SHOWN));
    }
    let count = match files.len() {
        1 => "1 file".to_string(),
        n => format!("{n} files"),
    };
    let why = if plan.unenforced.contains(&seal.dir) {
        format!("{brand} can't keep it read-only")
    } else {
        format!("{brand} keeps file edits out of it, but not the commands the flow allows")
    };
    let capped = if seal.capped {
        format!(
            " (it holds more files than auto compares: checked the first {})",
            seal.limit()
        )
    } else {
        String::new()
    };
    format!(
        "{READ_ONLY_CHANGED}: {} ({count}: {names}) — {why}, so auto checked it after the step{capped}",
        seal.dir.display()
    )
}

/// What went wrong in a failed attempt, written for the next attempt's
/// prompt: the check and its output, a missing output, an untouched
/// target, or the agent's own reason. Capped so retries stay affordable.
pub fn attempt_feedback(a: &super::report::Attempt) -> String {
    let mut text = format!("Attempt {} by {} did not succeed. ", a.attempt, a.brand);
    if let Some(c) = a.check.as_ref().filter(|c| !c.ok) {
        let exit = c
            .exit_code
            .map_or(String::new(), |x| format!(" (exit {x})"));
        match &c.size {
            // Too long to show whole: its size, where all of it is, the
            // first failure the end doesn't show, then the end.
            Some(size) => {
                text.push_str(&format!(
                    "The check `{}` failed{exit}. Its output is {}, too long to show here whole.",
                    c.command,
                    size.text()
                ));
                if let Some(log) = &c.log {
                    text.push_str(&format!(
                        " All of it is in `{log}`: search it, or read the part you need, rather than reading it all."
                    ));
                }
                if let Some(first) = &c.first_failure {
                    text.push_str(&format!(
                        " The first line that reports a failure is {first}"
                    ));
                }
                text.push_str(&format!(
                    "\n\nThe end of its output:\n\n```\n{}\n```",
                    process::tail(&c.output, SHOWN)
                ));
            }
            None => text.push_str(&format!(
                "The check `{}` failed{exit}. Its output:\n\n```\n{}\n```",
                c.command,
                process::tail(&c.output, SHOWN)
            )),
        }
    } else if let Some(e) = &a.error {
        text.push_str(&format!("Reason: {e}"));
    } else if let Some(e) = a
        .steps
        .iter()
        .find(|s| !s.ok)
        .and_then(|s| s.error.as_deref())
    {
        text.push_str(&format!("Reason: {}", process::tail(e, 1200)));
    }
    text
}

/// Whether any file under `targets` (files, or files inside target
/// folders) was modified after `since`.
pub(super) fn modified_since(targets: &[PathBuf], since: std::time::SystemTime) -> bool {
    let mut stack: Vec<PathBuf> = targets.to_vec();
    let mut seen = 0;
    while let Some(p) = stack.pop() {
        seen += 1;
        if seen > 5000 {
            break; // enough to notice a change; don't walk a whole disk
        }
        if p.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&p) {
                stack.extend(rd.flatten().map(|e| e.path()));
            }
        } else if std::fs::metadata(&p)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t > since)
        {
            return true;
        }
    }
    false
}

/// Declared outputs that don't exist, or weren't modified since `since`.
pub(super) fn missing_outputs(plan: &Plan, since: std::time::SystemTime) -> Vec<String> {
    plan.outputs
        .iter()
        .filter(|p| {
            let fresh = std::fs::metadata(p)
                .and_then(|m| m.modified())
                // Allow for coarse file-system timestamps.
                .is_ok_and(|t| t + Duration::from_secs(2) >= since);
            !fresh
        })
        .map(|p| p.display().to_string())
        .collect()
}

/// Fill a check command's `{{placeholders}}` safely: a value goes in as a
/// quoted shell argument (a file named `a;rm -rf x.md` stays one argument),
/// or escaped for the quotes it sits in (`"{{out}}/index.json"`), so it can
/// never run as a command. `{{files}}` is all targets as separate
/// arguments. Quotes written right around a placeholder (`"{{path}}"`) are
/// dropped — the value is quoted already.
pub(super) fn render_shell(cmd: &str, plan: &Plan) -> String {
    let mut vars: std::collections::BTreeMap<String, String> = plan.vars.clone();
    let files: Vec<String> = plan
        .targets
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    vars.insert("files".into(), files.join(" "));
    let mut cmd = cmd.to_string();
    for k in vars.keys() {
        for q in ['"', '\''] {
            cmd = cmd.replace(&format!("{q}{{{{{k}}}}}{q}"), &format!("{{{{{k}}}}}"));
        }
    }
    fill_shell(&cmd, |key, quote| {
        if key == "files" && quote == Quote::None {
            // All targets, one argument each.
            return Some(
                files
                    .iter()
                    .map(|f| shell_quote(f))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        vars.get(key).map(|v| quote_in(v, quote))
    })
}

/// The shell quoting a placeholder sits in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Quote {
    None,
    Single,
    Double,
}

/// Replace every known `{{key}}` in `cmd`, telling `fill` whether it sits
/// outside quotes or inside `'…'` / `"…"` (so `"{{out}}/index.json"` stays
/// one working path). Unknown placeholders are kept as written. cmd.exe
/// (Windows) has no single quotes.
///
/// A command substitution starts unquoted again, even inside double quotes:
/// in `"$(cat {{path}})"` or `` "`cat {{path}}`" `` the value is quoted as
/// an argument, because escaping it for `"…"` would let a `;` in a file name
/// end the command. Subshell parentheses and backticks are tracked for that.
fn fill_shell(cmd: &str, fill: impl Fn(&str, Quote) -> Option<String>) -> String {
    let mut out = String::with_capacity(cmd.len());
    let mut quote = Quote::None;
    // Open substitutions and subshells: the quoting outside each one, and
    // the character that closes it (`)` or a backtick).
    let mut open: Vec<(Quote, char)> = Vec::new();
    let sh = !cfg!(windows);
    let mut rest = cmd;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("{{") {
            if let Some(end) = rest[2..].find("}}") {
                let key = rest[2..2 + end].trim();
                if let Some(value) = fill(key, quote) {
                    out.push_str(&value);
                    rest = &rest[2 + end + 2..];
                    continue;
                }
            }
        }
        quote = match (quote, c) {
            (Quote::None, '\'') if sh => Quote::Single,
            (Quote::None, '"') => Quote::Double,
            (Quote::Single, '\'') | (Quote::Double, '"') => Quote::None,
            (Quote::Double, '$') if sh && rest[1..].starts_with('(') => {
                // `"$(`: take the `(` too, so it isn't counted twice.
                open.push((Quote::Double, ')'));
                out.push_str("$(");
                rest = &rest[2..];
                quote = Quote::None;
                continue;
            }
            (Quote::Double, '`') if sh => {
                open.push((Quote::Double, '`'));
                Quote::None
            }
            (Quote::None, '(') if sh => {
                open.push((Quote::None, ')'));
                Quote::None
            }
            (Quote::None, ')' | '`') if sh && open.last().is_some_and(|o| o.1 == c) => {
                open.pop().map_or(Quote::None, |o| o.0)
            }
            (Quote::None, '`') if sh => {
                open.push((Quote::None, '`'));
                Quote::None
            }
            (q, _) => q,
        };
        out.push(c);
        rest = &rest[c.len_utf8()..];
        // A backslash escapes the next character outside single quotes (sh).
        if c == '\\' && quote != Quote::Single && !cfg!(windows) {
            if let Some(next) = rest.chars().next() {
                out.push(next);
                rest = &rest[next.len_utf8()..];
            }
        }
    }
    out
}

/// A value placed inside the given quoting, so it stays literal there.
fn quote_in(value: &str, quote: Quote) -> String {
    match quote {
        Quote::None => shell_quote(value),
        // Close the quote, add an escaped ', reopen.
        Quote::Single => value.replace('\'', "'\\''"),
        // cmd.exe can't escape a " inside quotes (paths never contain one).
        Quote::Double if cfg!(windows) => value.replace('"', ""),
        Quote::Double => {
            let mut s = String::with_capacity(value.len());
            for c in value.chars() {
                if matches!(c, '\\' | '"' | '$' | '`') {
                    s.push('\\');
                }
                s.push(c);
            }
            s
        }
    }
}

/// One shell argument: `'it'\''s'` (`"…"` on Windows).
fn shell_quote(s: &str) -> String {
    if cfg!(windows) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// The first value a check's placeholders would put in the command that
/// holds a `%`. cmd.exe (Windows) expands `%NAME%` even inside the quotes
/// around a value, and has no escape for it there, so such a value could
/// turn into another one (or into the contents of a variable).
pub(super) fn percent_value(cmd: &str, plan: &Plan) -> Option<String> {
    let mut found = None;
    for key in crate::compose::unresolved(cmd, &std::collections::BTreeMap::new()) {
        let values: Vec<String> = if key == "files" {
            plan.targets
                .iter()
                .map(|p| p.display().to_string())
                .collect()
        } else {
            plan.vars.get(&key).cloned().into_iter().collect()
        };
        if let Some(v) = values.into_iter().find(|v| v.contains('%')) {
            found = Some(v);
            break;
        }
    }
    found
}

pub(super) fn run_check(
    cmd: &str,
    plan: &Plan,
    env: &[(String, String)],
    timeout: Option<Duration>,
) -> CheckReport {
    if cfg!(windows) {
        if let Some(value) = percent_value(cmd, plan) {
            return CheckReport {
                command: render_shell(cmd, plan),
                ok: false,
                output: format!(
                    "the check was not run: `{value}` goes into it, and cmd.exe would expand the % in it \
                     (there is no way to keep it literal there) — rename the file or change the value, \
                     or read it from the environment in the check (%AUTO_TARGETS%, %AUTO_VAR_<NAME>%)"
                ),
                ..CheckReport::default()
            };
        }
    }
    let cmd = &render_shell(cmd, plan);
    match process::run_shell(cmd, &plan.workdir, env, timeout) {
        Ok(r) => {
            // As much as a retry is shown inline (`attempt_feedback`): a
            // compiler error or a reviewer's list of gaps rarely fits in
            // less. Longer output is kept whole, to save for the retry.
            let all = format!("{}{}", r.stdout, r.stderr);
            let mut output = process::tail(&all, SHOWN);
            let (size, first_failure, full) = if all.trim().chars().count() > SHOWN {
                let trimmed = all.trim();
                (
                    Some(OutputSize {
                        bytes: trimmed.len() as u64,
                        lines: trimmed.lines().count(),
                    }),
                    first_failure(trimmed, SHOWN),
                    Some(all),
                )
            } else {
                (None, None, None)
            };
            // A killed check's output just stops: its last line must say why.
            if r.timed_out {
                let limit = timeout.map_or(String::new(), |t| format!(" after {}s", t.as_secs()));
                output = format!("{output}\ntimed out{limit}")
                    .trim_start()
                    .to_string();
            }
            CheckReport {
                command: cmd.to_string(),
                ok: r.success,
                exit_code: r.exit_code,
                output,
                size,
                first_failure,
                log: None,
                full,
            }
        }
        Err(e) => CheckReport {
            command: cmd.to_string(),
            ok: false,
            exit_code: None,
            output: format!("{e:#}"),
            ..CheckReport::default()
        },
    }
}

/// How much of a check's output a retry is shown inline (its end).
const SHOWN: usize = 2000;

/// The folder in a work folder where a failed check's whole output is
/// saved for the retry, when it is longer than a retry is shown. It holds
/// a `.gitignore` of `*`, so git (and with it `must_edit`, a chain's
/// handover and KAT) never counts it as the agent's work.
pub const LOG_DIR: &str = ".auto-logs";

/// Words that mark a line reporting a failure, in most test runners,
/// compilers and linters (lower case).
const FAILURE_WORDS: [&str; 7] = [
    "error",
    "fail",
    "panicked",
    "assert",
    "exception",
    "traceback",
    "fatal",
];

/// The first line reporting a failure before the last `shown` characters
/// (which the retry sees anyway): `line N: …`. A summary saying nothing
/// failed ("0 failed", "no errors") doesn't count.
fn first_failure(text: &str, shown: usize) -> Option<String> {
    let cut = text.len().saturating_sub(
        text.char_indices()
            .rev()
            .nth(shown.saturating_sub(1))
            .map_or(0, |(i, _)| text.len() - i),
    );
    let mut at = 0;
    for (n, line) in text.lines().enumerate() {
        if at >= cut {
            return None;
        }
        at += line.len() + 1;
        let low = line.to_lowercase();
        let quiet = [
            "0 failed",
            "0 errors",
            "failed: 0",
            "errors: 0",
            "no errors",
            "0 error",
        ]
        .iter()
        .any(|w| low.contains(w));
        if !quiet && FAILURE_WORDS.iter().any(|w| low.contains(w)) {
            let line: String = line.trim().chars().take(300).collect();
            return Some(format!("line {}: {line}", n + 1));
        }
    }
    None
}

/// Save a failed check's whole output for the retry: `.auto-logs/<flow>-<unit>.log`
/// in the work folder. Returns the path, or `None` when it can't be saved.
pub(super) fn save_log(plan: &Plan, unit: usize, full: &str) -> Option<String> {
    let dir = plan.workdir.join(LOG_DIR);
    std::fs::create_dir_all(&dir).ok()?;
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, GITIGNORE).ok()?;
    }
    let path = dir.join(log_name(plan, unit));
    std::fs::write(&path, full).ok()?;
    Some(path.display().to_string())
}

/// The unit's saved check output, once its agent has had it: removed
/// before the next check runs. The folder goes too when nothing else is
/// in it, never with another unit's log inside (`remove_dir` refuses a
/// folder that isn't empty, and the `.gitignore` is put back then).
pub(super) fn forget_log(plan: &Plan, unit: usize) {
    let dir = plan.workdir.join(LOG_DIR);
    if std::fs::remove_file(dir.join(log_name(plan, unit))).is_err() {
        return;
    }
    let only_ignore = std::fs::read_dir(&dir)
        .map(|rd| rd.flatten().all(|e| e.file_name() == ".gitignore"))
        .unwrap_or(false);
    if only_ignore {
        let ignore = dir.join(".gitignore");
        let _ = std::fs::remove_file(&ignore);
        if std::fs::remove_dir(&dir).is_err() {
            let _ = std::fs::write(&ignore, GITIGNORE);
        }
    }
}

/// What the log folder's `.gitignore` says: ignore everything in it.
const GITIGNORE: &str = "# auto: check output kept for retries\n*\n";

fn log_name(plan: &Plan, unit: usize) -> String {
    let flow: String = plan
        .flow
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{flow}-{}.log", unit + 1)
}

/// Words agent CLIs use when the account (not the task) is out of usage:
/// Claude Code's `usage_limit_reached` and "You've hit your weekly limit",
/// OpenAI's `insufficient_quota`, Google's `RESOURCE_EXHAUSTED`, …
const USAGE_LIMIT_MARKERS: [&str; 6] = [
    "usage_limit_reached",
    "hit your weekly limit",
    "hit your usage limit",
    "insufficient_quota",
    "resource_exhausted",
    "quota exceeded",
];

/// A failed step that stopped because the agent's account reached a usage
/// limit, worded so the person knows it isn't the task: the agent's own
/// message (e.g. when the limit resets), and what to do.
pub(super) fn usage_limit(stdout: &str, stderr: &str, message: Option<&str>) -> Option<String> {
    let hit = |s: &str| {
        let s = s.to_ascii_lowercase();
        USAGE_LIMIT_MARKERS.iter().any(|m| s.contains(m))
    };
    // Only where an agent reports its own state: the end of stderr, its
    // final message, and the last line of stdout (its final result event).
    // Not the tool output earlier in stdout, which may be about quotas
    // because the task is.
    let last_line = stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default();
    let stderr_end = super::process::tail(stderr, 2000);
    if !(hit(last_line) || hit(&stderr_end) || message.is_some_and(hit)) {
        return None;
    }
    // The agent's own words, when it gave a short one ("… resets Dec 6 at 1pm").
    let said = message
        .map(str::trim)
        .filter(|m| !m.is_empty() && m.len() <= 200 && hit(m))
        .map(|m| format!(" ({m})"))
        .unwrap_or_default();
    Some(format!(
        "the agent's account reached a usage limit{said} — this is not a problem with the task: \
         continue later with `auto resume`, or use another agent (--brand / --fallback)"
    ))
}

#[cfg(test)]
mod usage_limit_tests {
    use super::usage_limit;

    #[test]
    fn an_account_limit_is_named_as_such() {
        let stdout = r#"{"type":"result","is_error":true,"api_error":"usage_limit_reached","result":"You've hit your weekly limit · resets Dec 6 at 1pm (Europe/Dublin)"}"#;
        let why = usage_limit(
            stdout,
            "",
            Some("You've hit your weekly limit · resets Dec 6 at 1pm (Europe/Dublin)"),
        )
        .unwrap();
        assert!(why.starts_with(
            "the agent's account reached a usage limit (You've hit your weekly limit"
        ));
        assert!(why.contains("auto resume"));
        assert!(usage_limit("", "Error: RESOURCE_EXHAUSTED: quota", None).is_some());
        assert!(usage_limit("tests failed: 3", "exit 1", None).is_none());
    }
}

#[cfg(test)]
mod usage_limit_scope_tests {
    use super::usage_limit;

    #[test]
    fn tool_output_about_quotas_is_not_an_account_limit() {
        // A failing task about quotas: the words appear in the agent's tool
        // output, not in its final result.
        let stdout = "{\"type\":\"tool_result\",\"content\":\"Error: quota exceeded for bucket\"}\n{\"type\":\"result\",\"is_error\":true,\"result\":\"tests failed\"}";
        assert!(usage_limit(stdout, "", Some("tests failed")).is_none());
    }
}

#[cfg(all(test, windows))]
mod windows_tests;
