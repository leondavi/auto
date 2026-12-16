//! The few git facts a handover check needs, read with the `git` command
//! (no library). Everything here is read-only.

use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// The repository's top folder, or `dir` itself outside a repository.
pub fn root(dir: &Path) -> PathBuf {
    git(dir, &["rev-parse", "--show-toplevel"])
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.to_path_buf())
}

pub fn is_repo(dir: &Path) -> bool {
    git(dir, &["rev-parse", "--is-inside-work-tree"]).as_deref() == Some("true")
}

pub fn branch(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).filter(|b| !b.is_empty())
}

pub fn head(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "--short=12", "HEAD"])
}

/// Is `ancestor` an ancestor of (or equal to) HEAD?
pub fn is_ancestor(dir: &Path, ancestor: &str) -> bool {
    Command::new("git")
        .args(["merge-base", "--is-ancestor", ancestor, "HEAD"])
        .current_dir(dir)
        .status()
        .is_ok_and(|s| s.success())
}

/// Commits since `sha` (short form, one per line).
pub fn log_since(dir: &Path, sha: &str) -> Vec<String> {
    git(dir, &["log", "--oneline", &format!("{sha}..HEAD")])
        .map(|s| s.lines().map(String::from).collect())
        .unwrap_or_default()
}

/// Files changed in the working tree (tracked changes and untracked files),
/// outside auto's own `.auto/` folder.
pub fn changed_files(dir: &Path) -> Vec<String> {
    status_entries(dir)
        .into_iter()
        .map(|(_, p)| p)
        .filter(|p| !p.starts_with(".auto/"))
        .collect()
}

/// `git status` as (XY code, path) pairs, with paths unquoted (`-z`, no
/// `core.quotePath`) so names like `café.txt` come through as written.
fn status_entries(dir: &Path) -> Vec<(String, String)> {
    status_entries_in(dir, &[])
}

/// `status_entries` limited by pathspecs (`git status … -- <pathspecs>`).
fn status_entries_in(dir: &Path, pathspecs: &[String]) -> Vec<(String, String)> {
    let mut args = vec![
        "-c",
        "core.quotePath=false",
        "status",
        "--porcelain",
        "-z",
        "--untracked-files=all",
    ];
    if !pathspecs.is_empty() {
        args.push("--");
        args.extend(pathspecs.iter().map(String::as_str));
    }
    let Some(out) = git(dir, &args) else {
        return vec![];
    };
    let mut out_entries = Vec::new();
    let mut parts = out.split('\0').filter(|p| !p.is_empty());
    while let Some(entry) = parts.next() {
        let (Some(code), Some(path)) = (entry.get(..2), entry.get(3..)) else {
            continue;
        };
        if code.contains('R') || code.contains('C') {
            parts.next(); // the original path of a rename or copy
        }
        out_entries.push((code.to_string(), path.to_string()));
    }
    out_entries
}

/// A commit given by the person (`--since`): resolved to its full sha, so
/// it can never be read as an option by the git commands that use it.
pub fn commit(dir: &Path, rev: &str) -> Option<String> {
    if rev.starts_with('-') {
        return None;
    }
    git(
        dir,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ],
    )
}

/// Files that differ between `sha` and HEAD.
pub fn diff_names(dir: &Path, sha: &str) -> Vec<String> {
    git(dir, &["diff", "--name-only", &format!("{sha}..HEAD")])
        .map(|s| {
            s.lines()
                .filter(|p| !p.starts_with(".auto/"))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// `git diff --stat sha..HEAD` for the writer's prompt.
pub fn diff_stat(dir: &Path, sha: &str) -> String {
    git(dir, &["diff", "--stat", &format!("{sha}..HEAD")]).unwrap_or_default()
}

/// A fingerprint of the tree: HEAD plus the status listing, the diff and
/// the content of the files git has no diff for. It changes whenever
/// anything outside `.auto/` changes.
pub fn fingerprint(dir: &Path) -> String {
    fingerprint_without(dir, &[])
}

/// `fingerprint`, leaving out these paths as well (files or folders,
/// relative to `dir`, with `/` between components): it changes whenever
/// anything outside them and `.auto/` changes.
pub fn fingerprint_without(dir: &Path, leave_out: &[String]) -> String {
    let pathspecs = exclusions(leave_out);
    let filtered: String = status_entries_in(dir, &pathspecs)
        .into_iter()
        .filter(|(_, p)| !p.starts_with(".auto/"))
        .map(|(c, p)| format!("{c} {p}"))
        .collect::<Vec<_>>()
        .join("\n");
    let head = head(dir);
    let diff = match head {
        Some(_) => {
            let mut diff_args = vec!["diff", "HEAD"];
            if !pathspecs.is_empty() {
                diff_args.push("--");
                diff_args.extend(pathspecs.iter().map(String::as_str));
            }
            git(dir, &diff_args).unwrap_or_default()
        }
        None => String::new(),
    };
    // An untracked file lists as `??` however often it is edited, and with
    // no commit yet there is no diff at all: their content counts instead.
    // (Only appended when there is some, so a fingerprint taken by an
    // earlier version of a tree without such files still matches.)
    let mut text = format!("{filtered}\n{diff}");
    let contents = content_hashes(dir, &pathspecs, head.is_none());
    if !contents.is_empty() {
        text.push('\n');
        text.push_str(&contents);
    }
    format!("{}:{}", head.unwrap_or_default(), fnv(&text))
}

/// Each untracked, not ignored file (and with `tracked`, each tracked one)
/// outside `.auto/`, with a hash of its content (large files by size and
/// time, as [`crate::tree`] does), one per line; at most
/// [`crate::tree::LIMIT`] files.
fn content_hashes(dir: &Path, pathspecs: &[String], tracked: bool) -> String {
    let mut args = vec![
        "-c",
        "core.quotePath=false",
        "ls-files",
        "-z",
        "--others",
        "--exclude-standard",
    ];
    if tracked {
        args.push("--cached");
    }
    if !pathspecs.is_empty() {
        args.push("--");
        args.extend(pathspecs.iter().map(String::as_str));
    }
    let Some(out) = git(dir, &args) else {
        return String::new();
    };
    let mut paths: Vec<&str> = out
        .split('\0')
        .filter(|p| !p.is_empty() && !p.starts_with(".auto/"))
        .collect();
    paths.sort_unstable();
    paths.dedup();
    paths
        .into_iter()
        .take(crate::tree::LIMIT)
        .map(|p| format!("{p}\0{:016x}\n", crate::tree::hash_file(&dir.join(p))))
        .collect()
}

/// Pathspecs for the whole tree but `leave_out` (taken literally, so no
/// name is read as a glob); none when nothing is left out.
fn exclusions(leave_out: &[String]) -> Vec<String> {
    let leave_out: Vec<&String> = leave_out.iter().filter(|p| !p.is_empty()).collect();
    if leave_out.is_empty() {
        return vec![];
    }
    std::iter::once(".".to_string())
        .chain(leave_out.iter().map(|p| format!(":(exclude,literal){p}")))
        .collect()
}

/// FNV-1a 64 (stable across Rust versions, unlike `DefaultHasher`).
pub fn fnv(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}
