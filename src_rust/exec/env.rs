//! What an agent process is given: the PATH (with this auto on it), the
//! `AUTO_*` environment and the target list.

use super::*;

/// Agents run `auto …` themselves (e.g. `auto handover check`), and must
/// get this auto, not another one on the PATH (an older install, or an
/// unrelated tool of the same name). With `shim`, a folder holding only a
/// link to this auto (see [`auto_shim`]), that folder goes first on the
/// PATH: it can shadow nothing else, unlike putting auto's own folder
/// (`/opt/homebrew/bin`, say) before the user's `python` or `node` shims.
/// Without one, this auto's folder is appended when no `auto` is on the
/// PATH. `None`: leave PATH alone.
pub fn path_with_auto() -> Option<String> {
    path_for_agents(None)
}

pub(super) fn path_for_agents(shim: Option<&std::path::Path>) -> Option<String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<std::path::PathBuf> = std::env::split_paths(&path).collect();
    match shim {
        Some(dir) => dirs.insert(0, dir.to_path_buf()),
        None => {
            if which::which("auto").is_ok() {
                return None;
            }
            dirs.push(std::env::current_exe().ok()?.parent()?.to_path_buf());
        }
    }
    std::env::join_paths(dirs)
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

/// A `bin` folder in `scratch` holding only `auto`, a link to this auto
/// (a symbolic link; a hard link on Windows, which needs no privilege).
/// `None` when it can't be made.
pub(super) fn auto_shim(scratch: &Scratch) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = scratch.0.join("bin");
    std::fs::create_dir(&dir).ok()?;
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&exe, dir.join("auto"));
    #[cfg(windows)]
    let made = std::fs::hard_link(&exe, dir.join("auto.exe"));
    #[cfg(not(any(unix, windows)))]
    let made: std::io::Result<()> = Err(std::io::ErrorKind::Unsupported.into());
    made.ok().map(|()| dir)
}

/// Variables a parent agent (auto run from inside Claude Code) passes down
/// that would make a different agent look like that parent: removed from
/// that agent's environment.
pub(super) fn identity_env(brand: &str) -> &'static [&'static str] {
    if brand == "claude" {
        return &[];
    }
    &[
        "CLAUDE_CODE_SESSION_ID",
        "CLAUDE_PID",
        "CLAUDECODE",
        "AI_AGENT",
    ]
}

/// The longest `AUTO_TARGETS` value (bytes); see [`env_for`].
pub(super) const TARGETS_ENV_MAX: usize = 64 * 1024;

/// Environment for agents and checks: the flow, its targets, the auto
/// home, the PATH (see [`path_with_auto`]) and every flow variable as
/// `AUTO_VAR_<NAME>` (upper-cased, other characters → `_`). `scratch`,
/// the attempt's private folder, holds the full target list when it is
/// too long for one variable, and the link to this auto.
pub(crate) fn env_for(plan: &Plan, scratch: Option<&Scratch>) -> Vec<(String, String)> {
    let targets: Vec<String> = plan
        .targets
        .iter()
        .map(|t| t.display().to_string())
        .collect();
    let all = targets.join("\n");
    // One environment string is capped (128 KiB on Linux): past that the
    // agent couldn't even start. The whole list goes in a file named by
    // AUTO_TARGETS_FILE (in the private scratch folder, never a guessable
    // path in a shared temp folder), and AUTO_TARGETS keeps the targets
    // that fit. The file is also there when the prompt lists only some of
    // the targets (it names the variable for the rest).
    let mut file_env = None;
    if all.len() > TARGETS_ENV_MAX || targets.len() > compose::PROMPT_TARGETS_MAX {
        if let Some(file) = scratch.and_then(|s| s.write("targets.txt", &all).ok()) {
            file_env = Some(("AUTO_TARGETS_FILE".to_string(), file.display().to_string()));
        }
    }
    let listed = if all.len() > TARGETS_ENV_MAX {
        let mut cut = 0;
        for t in &targets {
            if cut + t.len() + 1 > TARGETS_ENV_MAX {
                break;
            }
            cut += t.len() + 1;
        }
        all[..cut.saturating_sub(1)].to_string()
    } else {
        all
    };
    let mut env = vec![
        ("AUTO_FLOW".to_string(), plan.flow.clone()),
        ("AUTO_TARGETS".to_string(), listed),
        ("AUTO_HOME".to_string(), plan.home.display().to_string()),
        child_depth(),
    ];
    env.extend(file_env);
    let shim = scratch.and_then(auto_shim);
    if let Some(path) = path_for_agents(shim.as_deref()) {
        env.push(("PATH".to_string(), path));
    }
    for (name, value) in &plan.user_vars {
        let key: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect();
        env.push((format!("AUTO_VAR_{key}"), value.clone()));
    }
    env
}
