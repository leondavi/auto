//! Target files: patterns resolved to paths, large files named in the
//! prompt, and how paths are compared (case-folded on Windows).

use super::*;

/// Expand target patterns (paths, directories or globs) relative to `cwd`.
pub fn resolve_targets(
    cwd: &Path,
    patterns: &[String],
    warnings: &mut Vec<String>,
) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for raw in patterns {
        let expanded = crate::config::expand_tilde(raw);
        let full = absolutize(cwd, &expanded);
        // A path that exists is taken literally, even with `[`, `*` or `?`
        // in its name (handed-over files, `--each` units, odd file names).
        if raw.contains(['*', '?', '[']) && !full.exists() {
            // Escape the base folder so `[`/`*` in *its* name are literal;
            // only the user's pattern is a glob.
            let pattern = if expanded.is_absolute() {
                expanded.to_string_lossy().into_owned()
            } else {
                let base = glob::Pattern::escape(&cwd.to_string_lossy());
                format!("{base}{}{raw}", std::path::MAIN_SEPARATOR)
            };
            let mut matched = false;
            let mut unreadable = 0;
            let mut skipped = 0;
            // `*` and `**` don't go into hidden folders (`.venv`, `.git`)
            // or dependency and build folders unless the pattern names
            // them: `--each '**/*.py'` must not start an agent per file
            // of a virtual env.
            let options = glob::MatchOptions {
                require_literal_leading_dot: true,
                ..glob::MatchOptions::new()
            };
            // A folder the pattern names as a whole path part (`target/`
            // in `target/**/*.rs`; not `targets/`).
            let named = |dir: &str| raw.split(['/', '\\']).any(|part| part == dir);
            // Only the part the pattern matched counts: a project that
            // itself lives in a folder named `target` is still searched.
            let literal = {
                let upto = pattern.find(['*', '?', '[']).unwrap_or(pattern.len());
                let head = Path::new(&pattern[..upto]);
                let head = if pattern[..upto].ends_with(std::path::MAIN_SEPARATOR) {
                    head.to_path_buf()
                } else {
                    head.parent().map(Path::to_path_buf).unwrap_or_default()
                };
                head
            };
            for entry in
                glob::glob_with(&pattern, options).with_context(|| format!("bad glob '{raw}'"))?
            {
                match entry {
                    Ok(p) => {
                        let rel = p.strip_prefix(&literal).unwrap_or(&p);
                        let in_skipped = rel.components().any(|c| {
                            let c = c.as_os_str().to_string_lossy();
                            GLOB_SKIP.contains(&c.as_ref()) && !named(&c)
                        });
                        if in_skipped {
                            skipped += 1;
                        } else {
                            out.push(p);
                            matched = true;
                        }
                    }
                    // A folder it can't read (a root-owned volume): its
                    // files are left out, the rest of the run goes on.
                    Err(_) => unreadable += 1,
                }
            }
            if unreadable > 0 {
                warnings.push(format!(
                    "pattern '{raw}': {unreadable} folder(s) could not be read and were skipped"
                ));
            }
            if !matched {
                warnings.push(if skipped > 0 {
                    format!(
                        "pattern '{raw}' matched only files in dependency or build folders ({}), which are skipped — name the folder in the pattern to include them",
                        GLOB_SKIP.join(", ")
                    )
                } else {
                    format!("pattern '{raw}' matched no files")
                });
            } else if skipped > 0 {
                // Never silently: a project may have a package of that name.
                warnings.push(format!(
                    "pattern '{raw}': skipped {skipped} file{} in dependency or build folders ({}) — name the folder in the pattern to include them",
                    if skipped == 1 { "" } else { "s" },
                    GLOB_SKIP.join(", ")
                ));
            }
        } else {
            if !full.exists() {
                warnings.push(format!(
                    "'{raw}' does not exist yet (the agent may create it)"
                ));
            }
            out.push(full);
        }
    }
    // Keep the first occurrence of each path, preserving order.
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(p.clone()));
    Ok(out)
}

/// Dependency and build folders a target pattern never goes into unless it
/// names them (hidden folders are left out by the glob itself).
pub(super) const GLOB_SKIP: &[&str] = &["node_modules", "target", "venv", "__pycache__"];

/// Whether a prompt template refers to its targets.
pub fn needs_target(body: &str) -> bool {
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("{{path}}") || compact.contains("{{files}}")
}

/// Whether `text` names a single target (`{{path}}`).
pub fn needs_one_target(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("{{path}}")
}

/// Where `flow` names a single target (`{{path}}`, the first one): a
/// prompt, an output, a folder, the check or a variable default it uses.
/// `None` when it names none (it uses `{{files}}`, or no target at all).
pub fn names_one_target(flow: &Flow, prompts: &[(String, String)]) -> Option<String> {
    let one = needs_one_target;
    if let Some((name, _)) = prompts.iter().find(|(_, body)| one(body)) {
        return Some(format!("the prompt '{name}'"));
    }
    if flow.outputs.iter().any(|o| one(o)) {
        return Some("an output".into());
    }
    if flow.dirs.iter().any(|d| one(&d.path)) {
        return Some("a folder".into());
    }
    if flow.check.as_deref().is_some_and(one) {
        return Some("the check".into());
    }
    flow.vars
        .iter()
        .find(|v| v.default.as_deref().is_some_and(one))
        .map(|v| format!("the default of variable {}", v.name))
}

/// Whether a run of `flow` needs a target: a prompt, an output, a folder,
/// the check or a variable default (one `given` doesn't replace) uses
/// `{{path}}` or `{{files}}`, which would be empty without one.
pub fn uses_targets(flow: &Flow, prompts: &[(String, String)], given: &[(String, String)]) -> bool {
    // Not the check: `pytest {{files}}` with no files runs the whole suite,
    // as it always did. A variable counts where these use it.
    let used = |name: &str| {
        let ph = format!("{{{{{name}}}}}");
        prompts.iter().any(|(_, body)| body.contains(&ph))
            || flow.outputs.iter().any(|o| o.contains(&ph))
            || flow.dirs.iter().any(|d| d.path.contains(&ph))
    };
    prompts.iter().any(|(_, body)| needs_target(body))
        || flow.outputs.iter().any(|o| needs_target(o))
        || flow.dirs.iter().any(|d| needs_target(&d.path))
        || flow.vars.iter().any(|v| {
            !given.iter().any(|(k, _)| *k == v.name)
                && v.default.as_deref().is_some_and(needs_target)
                && used(&v.name)
        })
}

/// Files at least this large are named in the prompt (`large_files`).
pub(super) const LARGE_FILE: u64 = 32 * 1024;
/// At most this many are named, the largest first.
pub(super) const LARGE_SHOWN: usize = 8;
/// How many entries the scan looks at before it stops (a huge folder must
/// not slow planning down).
pub(super) const LARGE_SCAN: usize = 5000;

/// The large files of each set of folders, found once per run (see
/// [`LargeFilesOnce`]): every unit of a run gets the same list, and the
/// scan isn't repeated for each of them.
pub(super) static LARGE_SEEN: std::sync::Mutex<LargeSeen> = std::sync::Mutex::new(LargeSeen {
    runs: 0,
    found: Vec::new(),
});

/// Large files with their sizes (see [`large_files`]).
pub(super) type Large = Vec<(String, u64)>;

/// Scanned folder sets and their large files, while runs are going.
pub(super) struct LargeSeen {
    runs: usize,
    found: Vec<(Vec<PathBuf>, Large)>,
}

/// While it lives, a run is going: [`large_files`] scans each set of
/// folders once and every plan gets the same answer. When the last run
/// ends, what was found is forgotten (the next run, a dry run or the UI
/// looks again).
pub struct LargeFilesOnce(());

impl LargeFilesOnce {
    pub fn begin() -> LargeFilesOnce {
        LARGE_SEEN.lock().unwrap_or_else(|e| e.into_inner()).runs += 1;
        LargeFilesOnce(())
    }
}

impl Drop for LargeFilesOnce {
    fn drop(&mut self) {
        let mut seen = LARGE_SEEN.lock().unwrap_or_else(|e| e.into_inner());
        seen.runs = seen.runs.saturating_sub(1);
        if seen.runs == 0 {
            seen.found.clear();
        }
    }
}

/// [`large_files`], found once per run while one is going. When the
/// targets are files, only those of them that are large: the rest of the
/// folder isn't what the agent works on.
pub(super) fn large_files_once(workdir: &Path, targets: &[PathBuf]) -> Vec<(String, u64)> {
    if !targets.is_empty() && targets.iter().all(|t| !t.is_dir()) {
        return large_targets(workdir, targets);
    }
    let roots = large_roots(workdir, targets);
    {
        let seen = LARGE_SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if seen.runs == 0 {
            drop(seen);
            return large_files(workdir, &roots);
        }
        if let Some((_, found)) = seen.found.iter().find(|(r, _)| *r == roots) {
            return found.clone();
        }
    }
    let found = large_files(workdir, &roots);
    let mut seen = LARGE_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.runs > 0 && !seen.found.iter().any(|(r, _)| *r == roots) {
        seen.found.push((roots, found.clone()));
    }
    found
}

/// The folders [`large_files`] looks in: the work folder, then target
/// folders outside it (sorted).
pub(super) fn large_roots(workdir: &Path, targets: &[PathBuf]) -> Vec<PathBuf> {
    let mut outside: Vec<PathBuf> = targets
        .iter()
        .filter(|t| !t.starts_with(workdir) && t.is_dir())
        .cloned()
        .collect();
    outside.sort();
    outside.dedup();
    let mut roots = vec![workdir.to_path_buf()];
    roots.extend(outside);
    roots
}

/// The target files that are large (and not binary), as [`large_files`]
/// lists them.
pub(super) fn large_targets(workdir: &Path, targets: &[PathBuf]) -> Vec<(String, u64)> {
    let mut found: Vec<(String, u64)> = targets
        .iter()
        .filter(|t| !binary(t))
        .filter_map(|t| {
            let meta = std::fs::metadata(t).ok()?;
            (meta.is_file() && meta.len() >= LARGE_FILE).then(|| (shown(workdir, t), meta.len()))
        })
        .collect();
    largest(&mut found);
    found
}

/// Files an agent doesn't read as text (images, archives, compiled
/// code, media, fonts, databases): never listed as large.
fn binary(path: &Path) -> bool {
    const BINARY: [&str; 44] = [
        "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "icns", "tif", "tiff", "psd", "pdf",
        "zip", "gz", "tgz", "bz2", "xz", "zst", "7z", "rar", "tar", "jar", "class", "so", "dylib",
        "dll", "exe", "bin", "o", "a", "lib", "wasm", "pyc", "mp3", "mp4", "mov", "wav", "ogg",
        "ttf", "otf", "woff", "woff2", "sqlite", "db",
    ];
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| BINARY.contains(&e.to_ascii_lowercase().as_str()))
}

/// A path as the list shows it: relative to the work folder when inside.
fn shown(workdir: &Path, path: &Path) -> String {
    path.strip_prefix(workdir)
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.display().to_string())
}

/// Largest first (then by name, so the prompt stays the same), at most
/// [`LARGE_SHOWN`].
fn largest(found: &mut Vec<(String, u64)>) {
    found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    found.dedup_by(|a, b| a.0 == b.0);
    found.truncate(LARGE_SHOWN);
}

/// The files of `paths` (inside `dir`) git ignores (none outside a work
/// tree, or without git): `git check-ignore`, run once for all of them,
/// on paths relative to `dir` (an absolute one through a symlink, such as
/// macOS's `/tmp`, would be "outside the repository").
fn git_ignored(dir: &Path, paths: &[PathBuf]) -> Vec<PathBuf> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    if paths.is_empty() {
        return Vec::new();
    }
    let Ok(mut child) = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["check-ignore", "-z", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Vec::new();
    };
    if let Some(mut stdin) = child.stdin.take() {
        for p in paths {
            let rel = p.strip_prefix(dir).unwrap_or(p);
            let _ = stdin.write_all(rel.to_string_lossy().as_bytes());
            let _ = stdin.write_all(b"\0");
        }
    }
    let Ok(out) = child.wait_with_output() else {
        return Vec::new();
    };
    // 0: some are ignored; 1: none; anything else: not a work tree.
    if out.status.code() != Some(0) {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(|p| dir.join(p))
        .collect()
}

/// The largest files (at least [`LARGE_FILE`]) under `roots` (the work
/// folder first), largest first: paths relative to the work folder where
/// they are inside it. Hidden folders, build or dependency folders, binary
/// files and files git ignores are skipped, and the scan is bounded.
/// Folders are read in name order, so a folder too big to scan whole gives
/// the same answer every time (the prompt, and with it the agent's prompt
/// cache, stays the same).
pub(super) fn large_files(workdir: &Path, roots: &[PathBuf]) -> Vec<(String, u64)> {
    const SKIP: [&str; 8] = [
        "node_modules",
        "target",
        "dist",
        "build",
        "__pycache__",
        "vendor",
        ".venv",
        "venv",
    ];
    let mut found: Vec<(PathBuf, u64)> = Vec::new();
    let mut seen = 0usize;
    'roots: for root in roots {
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut entries: Vec<std::fs::DirEntry> = entries.flatten().collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            let mut subdirs = Vec::new();
            for e in entries {
                seen += 1;
                if seen > LARGE_SCAN {
                    break 'roots;
                }
                let name = e.file_name();
                let name = name.to_string_lossy();
                let Ok(meta) = e.metadata() else { continue };
                if meta.is_dir() {
                    if !name.starts_with('.') && !SKIP.contains(&name.as_ref()) {
                        subdirs.push(e.path());
                    }
                } else if meta.is_file()
                    && meta.len() >= LARGE_FILE
                    && !name.starts_with('.')
                    && !binary(Path::new(name.as_ref()))
                {
                    found.push((e.path(), meta.len()));
                }
            }
            // Popped in name order.
            stack.extend(subdirs.into_iter().rev());
        }
    }
    // Build output, caches and other generated files the project ignores.
    let mut by_root: Vec<PathBuf> = Vec::new();
    for root in roots {
        let inside: Vec<PathBuf> = found
            .iter()
            .filter(|(p, _)| p.starts_with(root) && !by_root.iter().any(|r| p.starts_with(r)))
            .map(|(p, _)| p.clone())
            .collect();
        let ignored = git_ignored(root, &inside);
        found.retain(|(p, _)| !ignored.contains(p));
        by_root.push(root.clone());
    }
    let mut found: Vec<(String, u64)> = found
        .into_iter()
        .map(|(p, n)| (shown(workdir, &p), n))
        .collect();
    largest(&mut found);
    found
}

/// `142 KB`, `3.4 MB`.
pub(super) fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

/// How a path is compared with others: as written, or case-folded on
/// Windows, whose file systems ignore case (`c:\proj` is `C:\Proj`).
pub(super) fn path_key(p: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(p.as_os_str().to_string_lossy().to_lowercase())
    }
    #[cfg(not(windows))]
    {
        p.to_path_buf()
    }
}

/// `p` is `dir` or inside it (see [`path_key`]).
pub(super) fn within(p: &Path, dir: &Path) -> bool {
    path_key(p).starts_with(path_key(dir))
}

/// `a` and `b` name the same path (see [`path_key`]).
pub(super) fn same_path(a: &Path, b: &Path) -> bool {
    path_key(a) == path_key(b)
}

pub(super) fn absolutize(base: &Path, p: &Path) -> PathBuf {
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    };
    normalize(&joined)
}

/// Remove `.` and `..` without touching the disk, so `/w2/../w1` is seen as
/// `/w1` (folder-access checks compare paths lexically).
pub(crate) fn normalize(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(c);
                }
            }
            other => out.push(other),
        }
    }
    out
}
