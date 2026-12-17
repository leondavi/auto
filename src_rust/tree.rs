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
//!
//! A read-only folder the agent's CLI can't protect is different: every
//! file in it counts, so it gets a [`Seal`] instead.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Most files whose content is hashed under one folder. Files past it are
/// compared by size and modification time instead (up to [`LISTED`]), so
/// an edit there is still seen without reading them all.
pub const LIMIT: usize = 20_000;
/// Most files listed under one folder at all.
const LISTED: usize = 200_000;

/// Folders skipped outside git (inside git, `.gitignore` decides).
const SKIP: [&str; 4] = [".git", "node_modules", "target", crate::exec::LOG_DIR];

/// The content files under `dir` (see the module docs), sorted.
pub fn files(dir: &Path) -> Vec<PathBuf> {
    // A folder git ignores as a whole (an `out/` folder, say) lists empty:
    // its files are its content all the same.
    let mut out = git_files(dir)
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| walk(dir));
    out.sort();
    out.truncate(LISTED);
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
        if files.len() >= LISTED {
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
            out.extend(files(t).into_iter().enumerate().map(|(i, f)| {
                // Past the limit, by size and time: no file read, but an
                // edit still shows (a false "no target file was changed"
                // costs a paid retry).
                let h = if i < LIMIT {
                    hash_file(&f)
                } else {
                    std::fs::symlink_metadata(&f).map_or(MISSING_STAT, |m| stat_hash(&m))
                };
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

/// What a read-only folder held before a step, for telling afterwards
/// whether the step changed it when the agent's CLI can't keep it
/// read-only. Every file counts, ignored by git or not (only `.git`
/// itself is left out: `git status` rewrites its index), each recorded by
/// size and modification time: nothing is read, so a large folder costs
/// one walk.
#[derive(Debug, Clone)]
pub struct Seal {
    pub dir: PathBuf,
    files: Vec<(PathBuf, u64)>,
    limit: usize,
    /// The folder holds more files than the limit ([`LIMIT`]): only the
    /// first ones, in path order, are compared.
    pub capped: bool,
}

/// A [`Seal`] of each folder in `dirs`.
pub fn seal(dirs: &[PathBuf]) -> Vec<Seal> {
    seal_up_to(dirs, LIMIT)
}

/// [`seal`], comparing at most `limit` files per folder.
pub(crate) fn seal_up_to(dirs: &[PathBuf], limit: usize) -> Vec<Seal> {
    dirs.iter()
        .map(|d| {
            let (files, capped) = stat_walk(d, limit);
            Seal {
                dir: d.clone(),
                files,
                limit,
                capped,
            }
        })
        .collect()
}

impl Seal {
    /// The files added, removed or written since the seal was taken.
    pub fn changed(&self) -> Vec<PathBuf> {
        changed(&self.files, &stat_walk(&self.dir, self.limit).0)
    }

    /// Take the folder as it is now, as the state to compare with next.
    pub fn retake(&mut self) {
        let (files, capped) = stat_walk(&self.dir, self.limit);
        self.files = files;
        self.capped = capped;
    }

    /// The most files compared (all of them unless [`Seal::capped`]).
    pub fn limit(&self) -> usize {
        self.limit
    }
}

/// Every file under `dir` (symlinks not followed) with a hash of its size
/// and modification time, in path order, at most `limit` of them; and
/// whether there were more.
/// Folders a read-only check leaves out: git's own, and caches written by
/// running code or tests there (Python's bytecode, test and lint caches).
const UNSEALED: &[&str] = &[
    ".git",
    crate::exec::LOG_DIR,
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
];

fn stat_walk(dir: &Path, limit: usize) -> (Vec<(PathBuf, u64)>, bool) {
    let mut files = Vec::new();
    let mut capped = false;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(p) = stack.pop() {
        // The folder itself may be a link to one; nothing inside is followed.
        let meta = if p == dir {
            std::fs::metadata(&p)
        } else {
            std::fs::symlink_metadata(&p)
        };
        let Ok(meta) = meta else {
            continue;
        };
        if meta.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&p) {
                let mut children: Vec<PathBuf> = rd
                    .flatten()
                    // `.git` (git status rewrites its index) and caches
                    // that running code or tests writes as a side effect.
                    .filter(|e| !UNSEALED.iter().any(|n| e.file_name() == *n))
                    .map(|e| e.path())
                    .collect();
                // Popped in path order, so the files kept under the limit
                // are the same ones every time.
                children.sort_by(|a, b| b.cmp(a));
                stack.extend(children);
            }
            continue;
        }
        if files.len() == limit {
            capped = true;
            break;
        }
        let hash = if meta.file_type().is_symlink() {
            let to = std::fs::read_link(&p).unwrap_or_default();
            fnv(to.as_os_str().as_encoded_bytes())
        } else if meta.is_file() {
            stat_hash(&meta)
        } else {
            SPECIAL
        };
        files.push((p, hash));
    }
    files.sort();
    (files, capped)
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

/// What a path that is neither a regular file nor a symlink hashes as
/// (a FIFO, a device, a socket, a folder): never opened, since reading a
/// FIFO or `/dev/zero` never ends.
const SPECIAL: u64 = 1;

/// FNV-1a over the file's bytes (stable across Rust versions), or over its
/// size and modification time when it is large; a fixed value for a file
/// that can't be read. A symlink hashes as where it points, plus its
/// target's content when that is a regular file; anything else that isn't
/// a regular file hashes as a fixed value, unread.
pub(crate) fn hash_file(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        let mut key = b"link:".to_vec();
        if let Ok(to) = std::fs::read_link(path) {
            key.extend_from_slice(to.as_os_str().as_encoded_bytes());
        }
        if let Some(target) = std::fs::metadata(path)
            .ok()
            .filter(std::fs::Metadata::is_file)
        {
            key.extend_from_slice(&content_hash(path, &target).to_le_bytes());
        }
        return fnv(&key);
    }
    if !meta.is_file() {
        return SPECIAL;
    }
    content_hash(path, &meta)
}

/// The hash of a regular file, by content or (large) by size and time.
fn content_hash(path: &Path, meta: &std::fs::Metadata) -> u64 {
    if meta.len() > CONTENT_LIMIT {
        return stat_hash(meta);
    }
    match std::fs::read(path) {
        Ok(bytes) => fnv(&bytes),
        Err(_) => 0,
    }
}

/// A hash of a file's size and modification time: any write changes it.
/// [`stat_hash`] of a file that is gone.
const MISSING_STAT: u64 = 0x9e37_79b9_7f4a_7c15;

fn stat_hash(meta: &std::fs::Metadata) -> u64 {
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let mut key = meta.len().to_le_bytes().to_vec();
    key.extend_from_slice(&mtime.to_le_bytes());
    fnv(&key)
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
    fn an_edit_past_the_content_limit_is_still_seen() {
        let dir = std::env::temp_dir().join(format!("auto-limit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for i in 0..=LIMIT {
            fs::write(dir.join(format!("f{i:05}.txt")), "x").unwrap();
        }
        let before = fingerprint(std::slice::from_ref(&dir));
        assert_eq!(before.len(), LIMIT + 1);
        // The last file in path order is past the limit.
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(dir.join(format!("f{LIMIT:05}.txt")), "changed").unwrap();
        let after = fingerprint(std::slice::from_ref(&dir));
        assert_eq!(changed(&before, &after).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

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

    /// A link to `/dev/zero` or a FIFO is never read: either would never
    /// end (reported as length 0, so not caught by the size limit).
    #[cfg(unix)]
    #[test]
    fn special_files_are_not_read() {
        let dir = std::env::temp_dir().join(format!("auto-tree-special-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.md"), "a").unwrap();
        std::os::unix::fs::symlink("/dev/zero", dir.join("zero")).unwrap();
        let made = Command::new("mkfifo")
            .arg(dir.join("pipe"))
            .status()
            .is_ok_and(|s| s.success());
        // On a thread, so a regression fails the test instead of hanging it.
        let (tx, rx) = std::sync::mpsc::channel();
        let d = dir.clone();
        std::thread::spawn(move || {
            let f = fingerprint(std::slice::from_ref(&d));
            let s = seal(std::slice::from_ref(&d));
            let stamp = crate::history::FileStamp::of(&d.join("zero"));
            let pipe = crate::history::FileStamp::of(&d.join("pipe"));
            let _ = tx.send((f, s[0].changed(), stamp, pipe));
        });
        let (f, changed_since, stamp, pipe) = rx
            .recv_timeout(std::time::Duration::from_secs(20))
            .expect("fingerprinting a special file hung");
        assert!(f.iter().any(|(p, _)| p.ends_with("zero")), "{f:?}");
        if made {
            assert!(f.iter().any(|(p, h)| p.ends_with("pipe") && *h == SPECIAL));
        }
        assert!(changed_since.is_empty());
        assert!(stamp.is_none() && pipe.is_none());
        // A link to a regular file still follows that file's content.
        std::os::unix::fs::symlink(dir.join("a.md"), dir.join("to-a")).unwrap();
        let before = hash_file(&dir.join("to-a"));
        fs::write(dir.join("a.md"), "b").unwrap();
        assert_ne!(before, hash_file(&dir.join("to-a")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_seal_sees_every_file_without_reading_it() {
        let dir = std::env::temp_dir().join(format!("auto-tree-seal-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("cache")).unwrap();
        fs::write(dir.join("data.csv"), "1,2").unwrap();
        fs::write(dir.join("cache/blob"), "x").unwrap();
        fs::write(dir.join(".gitignore"), "cache/\n").unwrap();
        git(&dir, &["init", "-q"]);
        let sealed = seal(std::slice::from_ref(&dir));
        assert!(!sealed[0].capped);
        // `git status` may rewrite the index: not a change.
        git(&dir, &["status"]);
        assert!(sealed[0].changed().is_empty(), "{:?}", sealed[0].changed());
        // A file git ignores is still part of a read-only folder.
        fs::write(dir.join("cache/blob"), "xy").unwrap();
        fs::write(dir.join("new.txt"), "n").unwrap();
        assert_eq!(
            sealed[0].changed(),
            vec![dir.join("cache/blob"), dir.join("new.txt")]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_seal_past_its_limit_compares_the_first_files_only() {
        let dir = std::env::temp_dir().join(format!("auto-tree-cap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("b")).unwrap();
        for f in ["a1", "a2", "b/c", "z"] {
            fs::write(dir.join(f), "x").unwrap();
        }
        let sealed = seal_up_to(std::slice::from_ref(&dir), 3);
        assert!(sealed[0].capped);
        assert_eq!(sealed[0].limit(), 3);
        // Past the limit: not compared.
        fs::write(dir.join("z"), "changed").unwrap();
        assert!(sealed[0].changed().is_empty());
        // Within it: seen.
        fs::write(dir.join("b/c"), "changed").unwrap();
        assert_eq!(sealed[0].changed(), vec![dir.join("b/c")]);
        let _ = fs::remove_dir_all(&dir);
    }
}
