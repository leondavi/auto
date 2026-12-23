//! `auto handover --to …` starts agents, which may run auto again: it
//! keeps to the same nesting limit (`AUTO_DEPTH` / `AUTO_MAX_DEPTH`) as a
//! run, and refuses before anything starts.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn a_handover_too_deep_starts_no_agent() {
    let root = std::env::temp_dir().join(format!("auto-handover-depth-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for d in ["home", "work", "history"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    let ran = root.join("ran.log");
    let agent = root.join("agent.sh");
    fs::write(
        &agent,
        format!(
            "#!/bin/sh\ncat > /dev/null\necho ran >> '{}'\n",
            ran.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        root.join("home/auto.config.json"),
        format!(
            r#"{{"default_brand":"fake","custom_brands":[{{"id":"fake","binary":"{}","args":[]}}]}}"#,
            agent.display()
        ),
    )
    .unwrap();
    let work = root.join("work");
    let git = |args: &[&str]| {
        assert!(Command::new("git")
            .args(args)
            .current_dir(&work)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .status()
            .unwrap()
            .success());
    };
    git(&["init", "-q", "."]);
    fs::write(work.join("a.txt"), "x\n").unwrap();
    git(&["add", "a.txt"]);
    git(&["commit", "-qm", "init"]);
    let out = Command::new(env!("CARGO_BIN_EXE_auto"))
        .arg("--home")
        .arg(root.join("home"))
        .args(["handover", "--to", "fake", "--task", "go on"])
        .current_dir(&work)
        .env("AUTO_HISTORY_DIR", root.join("history"))
        .env("AUTO_DEPTH", "3")
        .env_remove("AUTO_MAX_DEPTH")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{err}");
    assert!(err.contains("levels deep"), "{err}");
    assert!(!ran.exists(), "no agent may start: {err}");
    assert!(
        !work.join(".auto/handovers").exists(),
        "nothing is created either"
    );
    let _ = fs::remove_dir_all(&root);
}
