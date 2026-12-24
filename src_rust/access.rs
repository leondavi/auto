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
        Some("it holds credentials (such as ~/.ssh, ~/.aws or ~/.claude)")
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
    if root(dir) || root(&real) || above_a_home(&real, &home_dirs()) {
        Some("it is the filesystem root, or your home folder or above it")
    } else if holds_secrets(dir) {
        Some("it holds credentials (such as ~/.ssh, ~/.aws or ~/.claude)")
    } else {
        None
    }
}

/// Credential stores in the home folder. None of them, and no folder that
/// contains one (`~/.config` holds `~/.config/gcloud`), is ever shared.
/// The agent CLIs' own folders are among them: they hold logins, and an
/// agent that could write there could add a hook or an allow rule that
/// runs in every later session. A file here (`.netrc`) keeps the folder
/// that holds it from being shared.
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
    ".config/op",
    // credentials.toml, and `bin` is on the PATH.
    ".cargo",
    ".local/share/keyrings",
    "Library/Keychains",
    ".netrc",
    ".git-credentials",
    // Agent CLIs.
    ".claude",
    ".claude.json",
    ".codex",
    ".gemini",
    ".copilot",
    ".config/github-copilot",
];

pub fn holds_secrets(dir: &Path) -> bool {
    holds_secrets_in(dir, &home_dirs())
}

/// [`holds_secrets`] with the home folders given.
fn holds_secrets_in(dir: &Path, homes: &[PathBuf]) -> bool {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| normalize(p));
    // Judge the path as written and as resolved (a symlink to ~/.ssh).
    let (written, real) = (normalize(dir), canon(dir));
    homes.iter().any(|home| {
        SECRET_DIRS.iter().any(|s| {
            let secret = home.join(s);
            [normalize(&secret), canon(&secret)].iter().any(|secret| {
                [&written, &real]
                    .iter()
                    .any(|d| d.starts_with(secret) || secret.starts_with(d))
            })
        })
    })
}

/// Every folder that may be the user's home: [`crate::config::user_dir`],
/// plus `HOME` and `USERPROFILE` when they name others. On Windows they can
/// differ (Cygwin, MSYS, a `H:\` home drive), and credentials may sit in
/// either, so the guards treat both as home.
fn home_dirs() -> Vec<PathBuf> {
    home_dirs_from(crate::config::user_dir(), |k| std::env::var_os(k))
}

fn home_dirs_from(
    first: Option<PathBuf>,
    var: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = first.into_iter().collect();
    for k in ["HOME", "USERPROFILE"] {
        if let Some(dir) = var(k).filter(|v| !v.is_empty()).map(PathBuf::from) {
            if !out.contains(&dir) {
                out.push(dir);
            }
        }
    }
    out
}

/// Whether `real` (a resolved path) is one of `homes` or above one.
fn above_a_home(real: &Path, homes: &[PathBuf]) -> bool {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    homes.iter().any(|home| canon(home).starts_with(real))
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
    (top_level && !temp) || above_a_home(&real, &home_dirs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::user_dir_from as user_dir;
    use std::ffi::OsString;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
        move |k| {
            pairs
                .iter()
                .find(|(name, _)| *name == k)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn windows_home_is_the_user_profile_whatever_home_says() {
        let both = env(&[("HOME", "/h"), ("USERPROFILE", "/u")]);
        assert_eq!(user_dir(true, &both), Some(PathBuf::from("/u")));
        assert_eq!(user_dir(false, &both), Some(PathBuf::from("/h")));
        // Each falls back to the other; empty counts as unset.
        let only_home = env(&[("HOME", "/h"), ("USERPROFILE", "")]);
        assert_eq!(user_dir(true, &only_home), Some(PathBuf::from("/h")));
        let only_profile = env(&[("HOME", ""), ("USERPROFILE", "/u")]);
        assert_eq!(user_dir(false, &only_profile), Some(PathBuf::from("/u")));
        assert_eq!(user_dir(true, env(&[])), None);
    }

    #[test]
    fn both_home_folders_are_guarded() {
        let both = env(&[("HOME", "/h"), ("USERPROFILE", "/u")]);
        let homes = home_dirs_from(Some(PathBuf::from("/u")), &both);
        assert_eq!(homes, [PathBuf::from("/u"), PathBuf::from("/h")]);
        let same = env(&[("HOME", "/u"), ("USERPROFILE", "/u")]);
        assert_eq!(home_dirs_from(Some(PathBuf::from("/u")), same).len(), 1);
    }

    #[test]
    fn credentials_and_the_home_folder_of_either_home_are_never_shared() {
        let root = std::env::temp_dir().join(format!("auto-access-{}", std::process::id()));
        let (home, profile) = (root.join("home"), root.join("profile"));
        let ssh = profile.join(".ssh");
        std::fs::create_dir_all(&ssh).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let real = |p: &Path| std::fs::canonicalize(p).unwrap();

        // Only HOME known: the profile's credentials would slip through.
        assert!(!holds_secrets_in(&ssh, std::slice::from_ref(&home)));
        assert!(!above_a_home(&real(&profile), std::slice::from_ref(&home)));
        // Both known: the profile, its parent and its .ssh are refused.
        let homes = [home.clone(), profile.clone()];
        assert!(holds_secrets_in(&ssh, &homes));
        assert!(holds_secrets_in(&profile, &homes), "a folder holding .ssh");
        assert!(above_a_home(&real(&profile), &homes));
        assert!(above_a_home(&real(&root), &homes));
        // A project folder inside it is fine.
        let project = profile.join("project");
        std::fs::create_dir_all(&project).unwrap();
        assert!(!holds_secrets_in(&project, &homes));
        assert!(!above_a_home(&real(&project), &homes));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn agent_cli_logins_and_other_credential_stores_are_never_shared() {
        let home = PathBuf::from("/h");
        let homes = std::slice::from_ref(&home);
        for refused in [
            ".claude",
            ".claude/skills",
            ".codex",
            ".gemini",
            ".copilot",
            ".config/github-copilot",
            ".config/op",
            ".cargo",
            ".cargo/bin",
            ".local",
            ".local/share",
            ".local/share/keyrings",
        ] {
            assert!(holds_secrets_in(&home.join(refused), homes), "{refused}");
        }
        // A file credential keeps its folder (the home) from being shared,
        // not the folders beside it.
        assert!(holds_secrets_in(&home.join(".netrc"), homes));
        for fine in [
            ".local/bin",
            ".claude-projects",
            "work/.claude",
            "work/.cargo",
        ] {
            assert!(!holds_secrets_in(&home.join(fine), homes), "{fine}");
        }
    }
}
