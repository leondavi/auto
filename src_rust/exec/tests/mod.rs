//! Engine tests with real processes: stand-in agents are shell scripts.
use super::*;
use crate::config::{Config, CustomBrand};
use crate::dirspec::DirSpec;
use std::fs;

mod access;
mod checks;
mod plan;
mod read_only;
mod resumed;
mod runs;
mod sessions;

/// A workspace with a custom "agent" that is really a shell script, so
/// retries, fallback, checks and parallel units can be tested for real.
fn fixture(name: &str, script: &str) -> (Workspace, PathBuf) {
    let root = std::env::temp_dir().join(format!("auto-exec-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for d in ["flows", "prompts", "skills", "work"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join("prompts/p.md"), "Do it to {{path}}").unwrap();
    fs::write(root.join("flows/f.json"), r#"{"prompts":["p"]}"#).unwrap();
    for f in ["a.md", "b.md", "c.md"] {
        fs::write(root.join("work").join(f), "x").unwrap();
    }
    let agent = root.join("agent.sh");
    fs::write(&agent, format!("#!/bin/sh\n{script}\n")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
    let mut config = Config {
        default_brand: "fake".into(),
        ..Config::default()
    };
    for (id, bin) in [
        ("fake", agent.display().to_string()),
        ("good", "/bin/cat".to_string()),
    ] {
        config.custom_brands.push(CustomBrand {
            id: id.into(),
            binary: bin,
            args: vec![],
            version_args: vec![],
        });
    }
    (
        Workspace {
            home: root.clone(),
            config,
        },
        root,
    )
}

fn run_flow(ws: &Workspace, root: &std::path::Path, x: ExecOptions) -> Report {
    let cat = Catalog::load(ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![root.join("work/*.md").display().to_string()],
        ..Default::default()
    };
    run(ws, &cat, &flow, &base, &x).unwrap()
}
