//! `auto --scan`: discover which agent CLIs are installed on this machine.
//!
//! Every known brand (built-in and custom) is looked up on `PATH` and in a
//! handful of common install locations that are often missing from `PATH`
//! in non-login shells. Versions are queried in parallel with a timeout so
//! a hanging CLI cannot stall the scan.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::brands::{self, Brand};
use crate::config::{expand_tilde, Config};

/// How long a single `--version` call may take.
const VERSION_TIMEOUT: Duration = Duration::from_secs(6);

/// Install locations checked in addition to `PATH`.
const EXTRA_DIRS: [&str; 8] = [
    "~/.local/bin",
    "~/.claude/local",
    "~/.npm-global/bin",
    "~/.bun/bin",
    "~/.cargo/bin",
    "~/.volta/bin",
    "/opt/homebrew/bin",
    "/usr/local/bin",
];

/// Windows install folders (environment-variable based) for npm & friends.
#[cfg(windows)]
fn windows_dirs() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    [
        env("APPDATA").map(|d| d.join("npm")),
        env("LOCALAPPDATA").map(|d| d.join("Programs")),
        env("USERPROFILE").map(|d| d.join(".local").join("bin")),
        env("USERPROFILE").map(|d| d.join("scoop").join("shims")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(not(windows))]
fn windows_dirs() -> Vec<PathBuf> {
    Vec::new()
}

/// Names to try for `binary` in a folder (Windows needs an extension).
fn candidates(binary: &str) -> Vec<String> {
    if cfg!(windows) && Path::new(binary).extension().is_none() {
        ["exe", "cmd", "bat"]
            .iter()
            .map(|ext| format!("{binary}.{ext}"))
            .collect()
    } else {
        vec![binary.to_string()]
    }
}

/// The outcome of looking for one brand.
#[derive(Debug, Clone)]
pub struct Detection {
    pub id: String,
    pub name: String,
    /// Binary name or configured path that was searched for.
    pub binary: String,
    /// Resolved executable, if found.
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub custom: bool,
}

impl Detection {
    pub fn found(&self) -> bool {
        self.path.is_some()
    }
}

/// Scan every brand known to `config`.
pub fn scan(config: &Config) -> Vec<Detection> {
    let handles: Vec<_> = brands::registry(config)
        .into_iter()
        .map(|brand| {
            let settings = config.brand(brand.id());
            thread::spawn(move || {
                detect(
                    brand.as_ref(),
                    &brands::binary_for(brand.as_ref(), &settings),
                )
            })
        })
        .collect();
    handles.into_iter().filter_map(|h| h.join().ok()).collect()
}

fn detect(brand: &dyn Brand, binary: &str) -> Detection {
    let path = locate(binary);
    let version = path
        .as_deref()
        .and_then(|p| query_version(p, &brand.version_args()));
    Detection {
        id: brand.id().to_string(),
        name: brand.display_name().to_string(),
        binary: binary.to_string(),
        path,
        version,
        custom: brand.is_custom(),
    }
}

/// Resolve a binary name or path to an executable file.
pub fn locate(binary: &str) -> Option<PathBuf> {
    let expanded = expand_tilde(binary);
    if binary.contains(['/', '\\']) {
        // An explicit path: accept it as given, or with a Windows extension.
        // A relative one is made absolute here, against the folder auto
        // runs in: the agent runs in its work folder, where `./bin/agent`
        // would name another file (or none).
        let absolute = |p: PathBuf| std::path::absolute(&p).unwrap_or(p);
        return std::iter::once(expanded.clone())
            .chain(
                candidates(&expanded.to_string_lossy())
                    .into_iter()
                    .map(PathBuf::from),
            )
            .map(absolute)
            .find(|p| is_executable(p));
    }
    if let Ok(found) = which::which(binary) {
        return Some(found);
    }
    EXTRA_DIRS
        .iter()
        .map(|dir| expand_tilde(dir))
        .chain(windows_dirs())
        .flat_map(|dir| {
            candidates(binary)
                .into_iter()
                .map(move |name| dir.join(name))
        })
        .find(|p| is_executable(p))
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Run `<path> <args>` and return the first meaningful output line.
fn query_version(path: &Path, args: &[String]) -> Option<String> {
    let mut child = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < VERSION_TIMEOUT => {
                thread::sleep(Duration::from_millis(40))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Some("(version check timed out)".into());
            }
        }
    }

    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    if out.trim().is_empty() {
        child.stderr.take()?.read_to_string(&mut out).ok()?;
    }
    out.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.chars().take(60).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locates_a_standard_binary() {
        assert!(locate("sh").is_some());
        assert!(locate("definitely-not-a-real-agent-cli").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_relative_path_is_made_absolute() {
        // `cargo test` runs in the crate's folder, where this script is.
        let found = locate("./scripts/install.sh").expect("found");
        assert!(found.is_absolute(), "{}", found.display());
        assert!(found.ends_with("scripts/install.sh"));
    }
}
