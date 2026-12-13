//! What a folder target holds, for telling whether a run changed it, and
//! which files: `must_edit`, a chain link's "changed nothing", the stamp a
//! chain keeps of a handed-over folder, and the files a KAT producer can't
//! cite because it wrote them.
//!
//! In a git work tree the content is the tracked files plus the untracked
//! ones git doesn't ignore: build output, logs and `.git` itself are left
//! out, so running `cargo build` or `git status` isn't an edit, and a test
//! log a step wrote stays citable (KAT notes it instead). Elsewhere every
//! file counts, except in `.git`, `node_modules` and `target`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Most files looked at under one folder. A folder this large is noticed
/// as changed or not, but files past the limit are not compared.
pub const LIMIT: usize = 20_000;

/// Folders skipped outside git (inside git, `.gitignore` decides).
const SKIP: [&str; 3] = [".git", "node_modules", "target"];

/// The content files under `dir` (see the module docs), sorted.
pub fn files(dir: &Path) -> Vec<PathBuf> {
    // A folder git ignores as a whole (an `out/` folder, say) lists empty:
    // its files are its content all the same.
    let mut out = git_files(dir)
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| walk(dir));
    out.sort();
    out.truncate(LIMIT);
    out
}

/// `git ls-files`: tracked, plus untracked and not ignored. `None` outside
/// a work tree (or without git).
fn git_files(dir: &Path) -> Option<Vec<PathBuf>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut files: Vec<PathBuf> = text
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(|p| dir.join(p))
        .collect();
    files.dedup();
    Some(files)
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(p) = stack.pop() {
        if files.len() >= LIMIT {
            break;
        }
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&p) {
                stack.extend(
                    rd.flatten()
                        .filter(|e| !SKIP.iter().any(|s| e.file_name() == *s))
                        .map(|e| e.path()),
                );
            }
        } else {
            files.push(p);
        }
    }
    files
}

/// A content hash of every file under `targets` (files as they are,
/// folders expanded as [`files`] does), sorted by path. A file that can't
/// be read hashes as missing, so a deleted file shows up as changed.
pub fn fingerprint(targets: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    for t in targets {
        if t.is_dir() {
            out.extend(files(t).into_iter().map(|f| {
                let h = hash_file(&f);
                (f, h)
            }));
        } else {
            out.push((t.clone(), hash_file(t)));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The files whose content differs between two fingerprints: changed,
/// added or removed.
pub fn changed(before: &[(PathBuf, u64)], after: &[(PathBuf, u64)]) -> Vec<PathBuf> {
    use std::collections::BTreeMap;
    let a: BTreeMap<&PathBuf, u64> = before.iter().map(|(p, h)| (p, *h)).collect();
    let b: BTreeMap<&PathBuf, u64> = after.iter().map(|(p, h)| (p, *h)).collect();
    let mut out: Vec<PathBuf> = a
        .keys()
        .chain(b.keys())
        .filter(|p| a.get(*p) != b.get(*p))
        .map(|p| (*p).clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Files larger than this are fingerprinted by size and modification
/// time instead of content: a run fingerprints its targets several times,
/// and reading a folder of large assets whole each time costs seconds and
/// the largest file's size in memory. Any write changes the time.
const CONTENT_LIMIT: u64 = 8 * 1024 * 1024;

/// FNV-1a over the file's bytes (stable across Rust versions), or over its
/// size and modification time when it is large; a fixed value for a file
/// that can't be read.
fn hash_file(path: &Path) -> u64 {
    let Ok(meta) = std::fs::metadata(path) else {
        return 0;
    };
    if meta.len() > CONTENT_LIMIT {
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        let mut key = meta.len().to_le_bytes().to_vec();
        key.extend_from_slice(&mtime.to_le_bytes());
        return fnv(&key);
    }
    match std::fs::read(path) {
        Ok(bytes) => fnv(&bytes),
        Err(_) => 0,
    }
}

pub fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_large_file_is_fingerprinted_by_size_and_time() {
        let dir = std::env::temp_dir().join(format!("auto-tree-large-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let big = dir.join("asset.bin");
        fs::write(&big, vec![0u8; (CONTENT_LIMIT + 1) as usize]).unwrap();
        let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let stamp = |t| {
            fs::File::options()
                .write(true)
                .open(&big)
                .unwrap()
                .set_modified(t)
                .unwrap()
        };
        stamp(when);
        let before = fingerprint(std::slice::from_ref(&dir));
        // Same size, same time: unchanged without reading it.
        assert!(changed(&before, &fingerprint(std::slice::from_ref(&dir))).is_empty());
        // A write moves the time: changed.
        stamp(when + std::time::Duration::from_secs(1));
        assert_eq!(
            changed(&before, &fingerprint(std::slice::from_ref(&dir))),
            vec![big]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    fn git(dir: &Path, args: &[&str]) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .is_ok_and(|o| o.status.success())
    }

    #[test]
    fn build_output_and_git_internals_are_not_content() {
        let dir = std::env::temp_dir().join(format!("auto-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::create_dir_all(dir.join("target/debug")).unwrap();
        fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(dir.join("target/debug/app"), "bin").unwrap();
        // Outside git: the usual heavy folders are skipped.
        let plain = files(&dir);
        assert_eq!(plain, vec![dir.join("src/main.rs")], "{plain:?}");
        if git(&dir, &["init", "-q"]) {
            fs::write(dir.join(".gitignore"), "target/\n*.log\n").unwrap();
            fs::write(dir.join("gate.log"), "ok").unwrap();
            fs::write(dir.join("notes.md"), "new").unwrap();
            let listed = files(&dir);
            assert!(listed.contains(&dir.join("notes.md")), "{listed:?}");
            assert!(listed.contains(&dir.join("src/main.rs")));
            assert!(!listed.iter().any(|p| p.starts_with(dir.join("target"))));
            assert!(!listed.contains(&dir.join("gate.log")));
            assert!(!listed.iter().any(|p| p.starts_with(dir.join(".git"))));
        }
        let before = fingerprint(std::slice::from_ref(&dir));
        fs::write(dir.join("src/main.rs"), "fn main() { run() }\n").unwrap();
        fs::write(dir.join("target/debug/app"), "rebuilt").unwrap();
        let after = fingerprint(std::slice::from_ref(&dir));
        assert_eq!(changed(&before, &after), vec![dir.join("src/main.rs")]);
        let _ = fs::remove_dir_all(&dir);
    }
}
