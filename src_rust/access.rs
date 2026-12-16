//! Which folders auto may hand to an agent. An agent can only reach its
//! work folder plus the folders auto gives it (targets, outputs, path
//! variables, `dirs`); these rules decide which of those are safe to give.
//! The filesystem root, top-level folders, the home folder (or above) and
//! credential stores are never given.

use std::path::{Path, PathBuf};

use crate::compose::normalize;

/// Why `dir` must never be handed to an agent, if it mustn't.
pub fn unshareable(dir: &Path) -> Option<&'static str> {
    if too_broad(dir) {
        Some("it is the filesystem root, a top-level folder, or your home folder or above it")
    } else if holds_secrets(dir) {
        Some("it holds credentials (such as ~/.ssh, ~/.aws or ~/.gnupg)")
    } else {
        None
    }
}

/// Why a work folder is never one: the filesystem root, the home folder
/// or above it, or a folder of credentials. Unlike a folder auto shares,
/// a top-level folder is fine (`/app`, `/workspace` in a container,
/// `D:\\project`): it is where the work is, not a path that went wrong.
pub fn unsafe_workdir(dir: &Path) -> Option<&'static str> {
    use std::path::Component;
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let real = canon(dir);
    let root = |p: &Path| !p.components().any(|c| matches!(c, Component::Normal(_)));
    if root(dir)
        || root(&real)
        || crate::config::user_dir().is_some_and(|home| canon(&home).starts_with(&real))
    {
        Some("it is the filesystem root, or your home folder or above it")
    } else if holds_secrets(dir) {
        Some("it holds credentials (such as ~/.ssh, ~/.aws or ~/.gnupg)")
    } else {
        None
    }
}

/// Credential stores in the home folder. None of them, and no folder that
/// contains one (`~/.config` holds `~/.config/gcloud`), is ever shared.
const SECRET_DIRS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".kube",
    ".docker",
    ".password-store",
    ".config/gcloud",
    ".config/gh",
    "Library/Keychains",
];

pub fn holds_secrets(dir: &Path) -> bool {
    let Some(home) = crate::config::user_dir() else {
        return false;
    };
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| normalize(p));
    // Judge the path as written and as resolved (a symlink to ~/.ssh).
    let (written, real) = (normalize(dir), canon(dir));
    SECRET_DIRS.iter().any(|s| {
        let secret = home.join(s);
        [normalize(&secret), canon(&secret)].iter().any(|secret| {
            [&written, &real]
                .iter()
                .any(|d| d.starts_with(secret) || secret.starts_with(d))
        })
    })
}

/// Folders too broad to hand to an agent: the filesystem root, any
/// top-level folder (`/etc`, `/Volumes`, `C:\Windows`) except the system
/// temp folder, and the user's home folder or anything above it.
pub fn too_broad(dir: &Path) -> bool {
    use std::path::Component;
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let depth = |p: &Path| {
        p.components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count()
    };
    let real = canon(dir);
    // Judge the path as written and as resolved (macOS: /etc → /private/etc).
    let top_level = depth(dir) <= 1 || depth(&real) <= 1;
    let temp = [
        std::env::temp_dir(),
        PathBuf::from("/tmp"),
        PathBuf::from("/var/tmp"),
    ]
    .iter()
    .any(|t| canon(t) == real);
    (top_level && !temp)
        || crate::config::user_dir().is_some_and(|home| canon(&home).starts_with(&real))
}
