//! `auto … | head`: a reader that goes away must not make auto panic.

#![cfg(unix)]

use std::process::{Command, Stdio};

#[test]
fn closed_stdout_is_not_a_panic() {
    let home = std::env::temp_dir().join(format!("auto-pipe-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    for args in [&["guide"][..], &["list", "--json"][..]] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_auto"))
            .arg("--home")
            .arg(&home)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Close the reading end at once, like `head` exiting early.
        drop(child.stdout.take());
        let out = child.wait_with_output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.contains("panicked"), "{args:?}: {stderr}");
        // Done before the pipe closed (0), or stopped quietly (141).
        assert!(
            matches!(out.status.code(), Some(0) | Some(141)),
            "{args:?}: {:?}",
            out.status
        );
    }
    let _ = std::fs::remove_dir_all(&home);
}
