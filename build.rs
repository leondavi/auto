//! Build script: decide the version string auto reports.
//!
//! A release build (the commit is tagged `v<version>`) reports the plain
//! version, e.g. `0.3.1`. Any other build reports `0.3.1-dev (abc1234)`, so
//! a build from `main` is never mistaken for the published release of the
//! same number. Without git (a source tarball) the plain version is used.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

fn main() {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let tag = format!("v{version}");
    // GitHub Actions builds of a tag push say so directly.
    let ci_tag = std::env::var("GITHUB_REF_TYPE").ok().as_deref() == Some("tag")
        && std::env::var("GITHUB_REF_NAME").ok().as_deref() == Some(tag.as_str());
    let shown = match git(&["rev-parse", "--short", "HEAD"]) {
        _ if ci_tag => version,
        None => version,
        Some(sha) => {
            let tags = git(&["tag", "--points-at", "HEAD"]).unwrap_or_default();
            if tags.lines().any(|t| t.trim() == tag) {
                version
            } else {
                format!("{version}-dev ({sha})")
            }
        }
    };
    println!("cargo:rustc-env=AUTO_VERSION={shown}");
    // Re-run when the checked-out commit or the tags change. Ask git for
    // the paths: in a worktree `.git` is a file, and refs may be packed.
    // `logs/HEAD` changes on every commit, checkout and reset.
    for name in ["HEAD", "logs/HEAD", "packed-refs", "refs/tags"] {
        if let Some(path) = git(&["rev-parse", "--git-path", name]) {
            if std::path::Path::new(&path).exists() {
                println!("cargo:rerun-if-changed={path}");
            }
        }
    }
    println!("cargo:rerun-if-env-changed=GITHUB_REF_NAME");
    println!("cargo:rerun-if-env-changed=GITHUB_REF_TYPE");
}
