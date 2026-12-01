//! After an agent step: did it really succeed? The agent's own
//! `AUTO_FAILED:` marker, declared outputs, in-place edits (`must_edit`)
//! and the `--check` command.

use std::path::PathBuf;
use std::time::Duration;

use super::process;
use super::report::CheckReport;
use crate::compose::Plan;

/// The line an agent ends its reply with to fail a step on purpose.
pub const FAILED_MARKER: &str = "AUTO_FAILED:";

/// `AUTO_FAILED: <reason>` anywhere in the final message (last one wins).
pub(super) fn declared_failure(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .map(|l| l.trim().trim_start_matches(['*', '`', '>', ' ']))
        .find_map(|l| {
            l.strip_prefix(FAILED_MARKER)
                .map(|reason| reason.trim().trim_end_matches(['*', '`']).to_string())
        })
        .map(|r| {
            if r.is_empty() {
                "the agent reported that it could not complete the task".into()
            } else {
                r
            }
        })
}

/// A content fingerprint of every file under `targets` (files, or files
/// inside target folders), to tell whether an attempt changed anything.
pub(super) fn fingerprint(targets: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    use std::hash::{Hash, Hasher};
    let mut files = Vec::new();
    let mut stack: Vec<PathBuf> = targets.to_vec();
    while let Some(p) = stack.pop() {
        if files.len() >= 5000 {
            break; // enough to notice a change; don't hash a whole disk
        }
        if p.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&p) {
                stack.extend(rd.flatten().map(|e| e.path()));
            }
        } else {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            std::fs::read(&p).ok().hash(&mut h);
            files.push((p, h.finish()));
        }
    }
    files.sort();
    files
}

/// What went wrong in a failed attempt, written for the next attempt's
/// prompt: the check and its output, a missing output, an untouched
/// target, or the agent's own reason. Capped so retries stay affordable.
pub(super) fn attempt_feedback(a: &super::report::Attempt) -> String {
    let mut text = format!("Attempt {} by {} did not succeed. ", a.attempt, a.brand);
    if let Some(c) = a.check.as_ref().filter(|c| !c.ok) {
        let exit = c
            .exit_code
            .map_or(String::new(), |x| format!(" (exit {x})"));
        text.push_str(&format!(
            "The check `{}` failed{exit}. Its output:\n\n```\n{}\n```",
            c.command,
            process::tail(&c.output, 2000)
        ));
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

/// Fill a check command's `{{placeholders}}` safely: every value goes in as
/// a quoted shell argument (a file named `a;rm -rf x.md` stays one
/// argument), and `{{files}}` is all targets as separate arguments. Quotes
/// written around a placeholder (`"{{path}}"`) are dropped — the value is
/// quoted already.
pub(super) fn render_shell(cmd: &str, plan: &Plan) -> String {
    let mut vars: std::collections::BTreeMap<String, String> = plan
        .vars
        .iter()
        .map(|(k, v)| (k.clone(), shell_quote(v)))
        .collect();
    vars.insert(
        "files".into(),
        plan.targets
            .iter()
            .map(|p| shell_quote(&p.display().to_string()))
            .collect::<Vec<_>>()
            .join(" "),
    );
    let mut cmd = cmd.to_string();
    for k in vars.keys() {
        for q in ['"', '\''] {
            cmd = cmd.replace(&format!("{q}{{{{{k}}}}}{q}"), &format!("{{{{{k}}}}}"));
        }
    }
    crate::compose::render(&cmd, &vars)
}

/// One shell argument: `'it'\''s'` (`"…"` on Windows).
fn shell_quote(s: &str) -> String {
    if cfg!(windows) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

pub(super) fn run_check(
    cmd: &str,
    plan: &Plan,
    env: &[(String, String)],
    timeout: Option<Duration>,
) -> CheckReport {
    let cmd = &render_shell(cmd, plan);
    match process::run_shell(cmd, &plan.workdir, env, timeout) {
        Ok(r) => CheckReport {
            command: cmd.to_string(),
            ok: r.success,
            exit_code: r.exit_code,
            output: process::tail(&format!("{}{}", r.stdout, r.stderr), 600),
        },
        Err(e) => CheckReport {
            command: cmd.to_string(),
            ok: false,
            exit_code: None,
            output: format!("{e:#}"),
        },
    }
}
