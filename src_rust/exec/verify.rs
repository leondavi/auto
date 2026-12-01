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

pub(super) fn run_check(
    cmd: &str,
    plan: &Plan,
    env: &[(String, String)],
    timeout: Option<Duration>,
) -> CheckReport {
    // Checks can use the same {{placeholders}} as prompts.
    let cmd = &crate::compose::render(cmd, &plan.vars);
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
