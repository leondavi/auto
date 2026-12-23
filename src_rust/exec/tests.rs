//! Engine tests with real processes: stand-in agents are shell scripts.
use super::*;
use crate::config::{Config, CustomBrand};
use crate::dirspec::DirSpec;
use std::fs;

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

#[test]
fn each_parallel_units_all_succeed() {
    let (ws, root) = fixture("each", "cat > /dev/null; echo done");
    let x = ExecOptions {
        each: true,
        jobs: 3,
        capture: true,
        quiet: true,
        ..Default::default()
    };
    let r = run_flow(&ws, &root, x);
    assert!(r.ok, "{r:?}");
    assert_eq!(r.totals.units, 3);
    assert!(r.units.iter().all(|u| u.output() == Some("done\n")));
}

#[test]
fn retries_then_falls_back() {
    let (ws, root) = fixture("fallback", "cat > /dev/null; echo boom >&2; exit 2");
    let x = ExecOptions {
        retries: Some(1),
        fallback: vec!["good".into()],
        capture: true,
        quiet: true,
        retry_delay: Some(Duration::ZERO),
        ..Default::default()
    };
    let r = run_flow(&ws, &root, x);
    assert!(r.ok);
    let unit = &r.units[0];
    assert_eq!(unit.brand.as_deref(), Some("good"));
    let tries: Vec<(&str, bool)> = unit
        .attempts
        .iter()
        .map(|a| (a.brand.as_str(), a.ok))
        .collect();
    assert_eq!(tries, [("fake", false), ("fake", false), ("good", true)]);
    assert!(unit.attempts[0].steps[0]
        .error
        .as_deref()
        .unwrap()
        .contains("boom"));
}

/// Records every observer event, for asserting the sequence.
#[derive(Default)]
struct Events(Mutex<Vec<String>>);
impl Observer for Events {
    fn planned(&self, units: &[Vec<String>]) {
        self.0
            .lock()
            .unwrap()
            .push(format!("planned {}", units.len()));
    }
    fn attempt_started(&self, index: usize, brand: &str, attempt: u32) {
        self.0
            .lock()
            .unwrap()
            .push(format!("attempt {index} {brand} {attempt}"));
    }
    fn unit_finished(&self, index: usize, _label: &str, unit: &UnitReport) {
        self.0
            .lock()
            .unwrap()
            .push(format!("finished {index} {}", unit.ok));
    }
}

#[test]
fn observer_sees_retries_and_fallback() {
    let (ws, root) = fixture("observer", "cat > /dev/null; exit 2");
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let x = ExecOptions {
        retries: Some(1),
        fallback: vec!["good".into()],
        capture: true,
        quiet: true,
        retry_delay: Some(Duration::ZERO),
        ..Default::default()
    };
    let events = Events::default();
    let r = run_observed(&ws, &cat, &flow, &base, &x, &events).unwrap();
    assert!(r.ok);
    let log = events.0.into_inner().unwrap();
    assert_eq!(
        log,
        [
            "planned 1",
            "attempt 0 fake 1",
            "attempt 0 fake 2",
            "attempt 0 good 1",
            "finished 0 true"
        ]
    );
}

#[test]
fn agent_can_fail_a_step_itself() {
    let (ws, root) = fixture(
        "declared",
        "cat > /dev/null; echo 'Looked everywhere.'; echo 'AUTO_FAILED: the notes file is empty'",
    );
    let x = ExecOptions {
        capture: true,
        quiet: true,
        ..Default::default()
    };
    let r = run_flow(&ws, &root, x);
    assert!(!r.ok);
    let err = r.units[0].failure();
    assert!(err.contains("the notes file is empty"), "{err}");
    assert_eq!(declared_failure("all good\nno marker"), None);
    assert_eq!(declared_failure("**AUTO_FAILED: x**").as_deref(), Some("x"));
    // An agent saying it did not fail is not a failure.
    for no in [
        "AUTO_FAILED: none — the fix was made and tested",
        "AUTO_FAILED: none",
        "AUTO_FAILED: N/A.",
        "AUTO_FAILED: no failure",
        "AUTO_FAILED: nothing",
    ] {
        assert_eq!(declared_failure(no), None, "{no}");
    }
    // A real reason that starts the same way still is.
    for yes in [
        "AUTO_FAILED: no input file",
        "AUTO_FAILED: nonexistent path",
    ] {
        assert!(declared_failure(yes).is_some(), "{yes}");
    }
}

#[test]
fn declared_outputs_must_be_produced() {
    // The agent writes its output only when told "write" via the prompt.
    let (ws, root) = fixture(
        "outputs",
        "if grep -q write; then echo made > \"$AUTO_TARGETS.out\"; fi",
    );
    fs::write(
        root.join("flows/g.json"),
        r#"{"prompts":["w"],"outputs":["{{path}}.out"]}"#,
    )
    .unwrap();
    fs::write(
        root.join("flows/h.json"),
        r#"{"prompts":["p"],"outputs":["{{path}}.out"]}"#,
    )
    .unwrap();
    fs::write(root.join("prompts/w.md"), "Please write {{path}}").unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let x = ExecOptions {
        capture: true,
        quiet: true,
        ..Default::default()
    };

    let ok = run(&ws, &cat, cat.flow("g").unwrap(), &base, &x).unwrap();
    assert!(ok.ok, "{:?}", ok.units[0].failure());

    let _ = fs::remove_file(root.join("work/a.md.out"));
    let missing = run(&ws, &cat, cat.flow("h").unwrap(), &base, &x).unwrap();
    assert!(!missing.ok);
    assert!(missing.units[0]
        .failure()
        .contains("expected output was not produced"));
}

#[test]
fn must_edit_fails_when_no_target_changed() {
    // The agent "succeeds" without touching anything: with must_edit, a failure.
    let (ws, root) = fixture(
        "mustedit",
        "cat > /dev/null; echo 'I could not open the file, sorry.'",
    );
    fs::write(
        root.join("flows/m.json"),
        r#"{"prompts":["p"],"must_edit":true}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let x = ExecOptions {
        capture: true,
        quiet: true,
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("m").unwrap(), &base, &x).unwrap();
    assert!(!r.ok);
    assert!(
        r.units[0]
            .failure()
            .contains("no target file was changed (checked: ")
            && r.units[0].failure().contains("a.md"),
        "{}",
        r.units[0].failure()
    );

    // An agent that edits the target passes.
    let (ws, root) = fixture(
        "mustedit-ok",
        "cat > /dev/null; echo edited >> \"$AUTO_TARGETS\"",
    );
    fs::write(
        root.join("flows/m.json"),
        r#"{"prompts":["p"],"must_edit":true}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("m").unwrap(), &base, &x).unwrap();
    assert!(r.ok, "{}", r.units[0].failure());
}

#[test]
fn retry_is_told_why_the_check_failed() {
    // The agent appends each prompt it receives to a log; the check fails
    // once with a specific message, then passes.
    let (ws, root) = fixture(
        "retryfeedback",
        "cat >> \"$AUTO_TARGETS.prompts\"; echo done",
    );
    let log = root.join("work/a.md.prompts");
    let flag = root.join("checked-once");
    let check = format!(
        "test -f {f} || {{ touch {f}; echo 'lint error: line 3'; exit 1; }}",
        f = flag.display()
    );
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let x = ExecOptions {
        retries: Some(1),
        check: Some(check),
        capture: true,
        quiet: true,
        retry_delay: Some(Duration::ZERO),
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("f").unwrap(), &base, &x).unwrap();
    assert!(r.ok, "{}", r.units[0].failure());
    let prompts = fs::read_to_string(&log).unwrap();
    let second = prompts.split("Do it to").nth(2).expect("two prompts");
    assert!(
        second.contains("The previous attempt failed") && second.contains("lint error: line 3"),
        "{second}"
    );
    assert!(!prompts
        .split("Do it to")
        .nth(1)
        .unwrap()
        .contains("previous attempt"));
}

#[test]
fn path_vars_are_absolute_and_reachable() {
    let (ws, root) = fixture("pathvar", "cat > /dev/null");
    let elsewhere = std::env::temp_dir().join(format!("auto-varpath-{}", std::process::id()));
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(
        root.join("prompts/v.md"),
        "Write {{path}} to {{out}}, theme {{theme}}",
    )
    .unwrap();
    fs::write(
        root.join("flows/v.json"),
        r#"{"prompts":["v"],"workdir":"work"}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let out = elsewhere.join("deck.html").display().to_string();
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        vars: vec![("out".into(), out.clone()), ("theme".into(), "dark".into())],
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("v").unwrap(), &base).unwrap();
    assert!(
        plan.steps[0].request.add_dirs.contains(&elsewhere),
        "{:?}",
        plan.steps[0].request.add_dirs
    );
    assert!(plan.steps[0]
        .request
        .prompt
        .contains(&format!("to {out}, theme dark")));
    // A relative path value is resolved against where auto was run.
    let base = RunOptions {
        vars: vec![("out".into(), "sub/deck.html".into())],
        ..base
    };
    let plan = compose::plan(&ws, &cat, cat.flow("v").unwrap(), &base).unwrap();
    let cwd = std::env::current_dir().unwrap();
    assert!(plan.steps[0]
        .request
        .prompt
        .contains(&cwd.join("sub/deck.html").display().to_string()));
}

#[test]
fn outputs_outside_the_workdir_get_write_access() {
    let (ws, root) = fixture("access", "cat > /dev/null");
    let elsewhere = std::env::temp_dir().join(format!("auto-elsewhere-{}", std::process::id()));
    fs::create_dir_all(&elsewhere).unwrap();
    let flow_json = format!(
        r#"{{"prompts":["p"],"workdir":"work","outputs":["{}/deck.html"]}}"#,
        elsewhere.display()
    );
    fs::write(root.join("flows/o.json"), flow_json).unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("o").unwrap(), &base).unwrap();
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.contains("outside the work folder")),
        "{:?}",
        plan.warnings
    );
    assert!(plan.steps[0].request.add_dirs.contains(&elsewhere));
    assert!(plan.steps[0].request.prompt.contains("# Expected output"));
}

#[test]
fn an_outputs_missing_folder_inside_the_workdir_is_created_before_the_step() {
    // An agent whose file tool can't make folders (Copilot CLI's), or with
    // no shell for `mkdir`, must still be able to write a declared output.
    let (ws, root) = fixture(
        "outdir",
        "cat > /dev/null; test -d reports/new && echo ok > reports/new/r.md",
    );
    fs::write(
        root.join("flows/f.json"),
        r#"{"prompts":["p"],"workdir":"work","outputs":["reports/new/r.md"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("f").unwrap(), &base).unwrap();
    let want = root.join("work/reports/new");
    assert!(plan.create_dirs.contains(&want), "{:?}", plan.create_dirs);
    assert!(!want.exists(), "planning must not touch the disk");
    let x = ExecOptions {
        capture: true,
        quiet: true,
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("f").unwrap(), &base, &x).unwrap();
    assert!(r.ok, "{:?}", r.failure_summary());
    assert!(want.join("r.md").is_file());
}

#[test]
fn failing_check_fails_the_run() {
    let (ws, root) = fixture("check", "cat > /dev/null");
    let x = ExecOptions {
        check: Some("test -n \"$AUTO_TARGETS\" && exit 1".into()),
        capture: true,
        quiet: true,
        ..Default::default()
    };
    let r = run_flow(&ws, &root, x);
    assert!(!r.ok);
    assert!(r.units[0].failure().contains("check"));
}

#[test]
fn every_way_a_unit_fails_records_a_reason() {
    // (agent script, check, what the reason must say)
    let cases = [
        ("cat > /dev/null; exit 3", None, "exit code 3"),
        ("cat > /dev/null; kill -TERM $$", None, "signal 15 (SIGTERM"),
        (
            "cat > /dev/null; echo 'AUTO_FAILED: no input'",
            None,
            "no input",
        ),
        ("cat > /dev/null; sleep 5", None, "timed out"),
        (
            "cat > /dev/null",
            Some("echo partial; sleep 5"),
            "timed out after 1s",
        ),
        ("cat > /dev/null", Some("exit 1"), "check `exit 1` failed"),
    ];
    for (i, (script, check, want)) in cases.into_iter().enumerate() {
        let (ws, root) = fixture(&format!("why{i}"), script);
        let x = ExecOptions {
            check: check.map(String::from),
            timeout: Some(Duration::from_secs(1)),
            capture: true,
            quiet: true,
            ..Default::default()
        };
        let r = run_flow(&ws, &root, x);
        assert!(!r.ok, "{script}");
        let reason = r.units[0].reason.clone().unwrap_or_default();
        assert!(reason.contains(want), "{script}: {reason}");
        let summary = r.failure_summary().unwrap();
        assert!(summary.contains(want), "{script}: {summary}");
    }
}

#[test]
fn a_mistyped_path_never_grants_a_broad_folder() {
    let (ws, root) = fixture("broad", "cat > /dev/null");
    fs::write(root.join("prompts/v.md"), "Write {{path}} to {{out}}").unwrap();
    fs::write(
        root.join("flows/v.json"),
        r#"{"prompts":["v"],"workdir":"work","outputs":["{{out}}"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let plan_for = |out: String| {
        let base = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            vars: vec![("out".into(), out)],
            ..Default::default()
        };
        compose::plan(&ws, &cat, cat.flow("v").unwrap(), &base).unwrap()
    };
    let home = crate::config::user_dir().unwrap();

    // The report: a typo'd folder used to grant "/"; a new folder in the
    // home folder used to grant the whole home folder.
    for out in [
        "/nonexistent/x/deck.html".to_string(),
        home.join("newproj-auto-test/deck.html")
            .display()
            .to_string(),
    ] {
        let plan = plan_for(out.clone());
        let dirs = &plan.steps[0].request.add_dirs;
        assert!(
            !dirs.iter().any(|d| d.parent().is_none() || *d == home),
            "{out}: {dirs:?}"
        );
        // Only the output's own folder, created at run time — not now.
        let own = PathBuf::from(&out).parent().unwrap().to_path_buf();
        assert_eq!(plan.create_dirs, vec![own.clone()]);
        assert!(!own.exists(), "planning must not create {}", own.display());
    }

    // A file directly in the home folder: the home folder is never shared.
    let plan = plan_for(home.join("deck.html").display().to_string());
    assert!(!plan.steps[0].request.add_dirs.contains(&home));
    assert!(
        plan.warnings.iter().any(|w| w.contains("too broad")),
        "{:?}",
        plan.warnings
    );

    // Running creates the new output folder (only that one) before the agent starts.
    let out_dir = std::env::temp_dir().join(format!("auto-newout-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out_dir);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        vars: vec![(
            "out".into(),
            out_dir.join("deck.html").display().to_string(),
        )],
        ..Default::default()
    };
    let x = ExecOptions {
        capture: true,
        quiet: true,
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("v").unwrap(), &base, &x).unwrap();
    assert!(out_dir.is_dir());
    assert!(!r.ok); // the stand-in agent writes nothing: the output is missing
    assert!(r.units[0]
        .failure()
        .contains("expected output was not produced"));
}

#[test]
fn check_placeholders_cannot_inject_shell_commands() {
    let (ws, root) = fixture("inject", "cat > /dev/null");
    let evil = root.join("work/a;touch PWNED;.md");
    fs::write(&evil, "x").unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![evil.display().to_string()],
        literal: true,
        ..Default::default()
    };
    for check in [
        "test -s {{path}}",
        "test -s \"{{path}}\"",
        "ls {{files}}",
        // A command substitution inside double quotes starts unquoted again.
        "test -n \"$(cat {{path}})\"",
        "test -n \"`cat {{path}}`\"",
        "test -n \"$(cat \"{{path}}\")\"",
        "test -n \"$( (cat {{path}}) )\"",
    ] {
        let x = ExecOptions {
            check: Some(check.into()),
            capture: true,
            quiet: true,
            ..Default::default()
        };
        let r = run(&ws, &cat, cat.flow("f").unwrap(), &base, &x).unwrap();
        assert!(r.ok, "{check}: {}", r.units[0].failure());
    }
    assert!(
        !root.join("work/PWNED").exists()
            && !std::env::current_dir().unwrap().join("PWNED").exists()
    );
}

#[test]
fn check_placeholders_work_inside_longer_quoted_strings() {
    let (ws, root) = fixture("quoted", "cat > /dev/null");
    // A folder name with a space, quotes, `$( )` and a backtick.
    let dir = root.join("work/my 'odd' \"dir\" $(touch PWNED) `x`");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("index.json"), "{}").unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        vars: vec![("out".into(), dir.display().to_string())],
        ..Default::default()
    };
    for check in [
        "test -s \"{{out}}/index.json\"",
        "test -s '{{out}}/index.json'",
        "test -s {{out}}/index.json",
        "cd \"{{out}}\" && test -s index.json",
        "test -s \"$(printf %s {{out}})/index.json\"",
        "test -s \"$(printf %s \"{{out}}/index.json\")\"",
        "test $((1 + 1)) -eq 2 && test -s '{{out}}/index.json'",
    ] {
        let x = ExecOptions {
            check: Some(check.into()),
            capture: true,
            quiet: true,
            ..Default::default()
        };
        let r = run(&ws, &cat, cat.flow("f").unwrap(), &base, &x).unwrap();
        assert!(r.ok, "{check}: {}", r.units[0].failure());
    }
    assert!(
        !root.join("work/PWNED").exists()
            && !dir.join("PWNED").exists()
            && !std::env::current_dir().unwrap().join("PWNED").exists()
    );
}

#[test]
fn named_dirs_are_shared_relative_and_with_placeholders() {
    let (ws, root) = fixture("dirs", "cat > /dev/null");
    let logs = root.join("logs");
    let elsewhere = std::env::temp_dir().join(format!("auto-dirs-else-{}", std::process::id()));
    let cli = std::env::temp_dir().join(format!("auto-dirs-cli-{}", std::process::id()));
    for d in [&logs, &elsewhere, &cli] {
        fs::create_dir_all(d).unwrap();
    }
    // Relative to the work folder; a placeholder; the two aliases.
    fs::write(
        root.join("flows/d.json"),
        r#"{"prompts":["p"],"workdir":"work","dirs":["../logs","{{extra}}"]}"#,
    )
    .unwrap();
    fs::write(
        root.join("flows/e.json"),
        r#"{"prompts":["p"],"add_dirs":["a"]}"#,
    )
    .unwrap();
    fs::write(
        root.join("flows/g.json"),
        r#"{"prompts":["p"],"include_directories":["b"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        vars: vec![("extra".into(), elsewhere.display().to_string())],
        dirs: vec![DirSpec::read_write(cli.display().to_string())],
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("d").unwrap(), &base).unwrap();
    let dirs = &plan.steps[0].request.add_dirs;
    for want in [&logs, &elsewhere, &cli] {
        assert!(dirs.contains(want), "{} not in {dirs:?}", want.display());
    }
    // Shared once, even when also reachable another way.
    assert_eq!(dirs.iter().filter(|d| *d == &elsewhere).count(), 1);
    assert_eq!(cat.flow("e").unwrap().dirs, vec![DirSpec::read_write("a")]);
    assert_eq!(cat.flow("g").unwrap().dirs, vec![DirSpec::read_write("b")]);

    // A folder that doesn't exist (yet) is left out, with a warning.
    let missing = RunOptions {
        dirs: vec![DirSpec::read_write(
            root.join("no-such-folder").display().to_string(),
        )],
        ..base.clone()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("d").unwrap(), &missing).unwrap();
    assert!(plan.warnings.iter().any(|w| w.contains("doesn't exist")));
    assert!(!plan.steps[0]
        .request
        .add_dirs
        .iter()
        .any(|d| d.ends_with("no-such-folder")));
}

#[test]
fn named_dirs_never_open_broad_or_credential_folders() {
    let (ws, root) = fixture("dirs-unsafe", "cat > /dev/null");
    let cat = Catalog::load(&ws);
    let home = crate::config::user_dir().unwrap();
    let link = root.join("home-link");
    let _ = std::os::unix::fs::symlink(&home, &link);
    let refused = [
        PathBuf::from("/"),
        PathBuf::from("/etc"),
        home.clone(),
        home.join(".."),
        home.join(".ssh"),
        home.join(".aws/sso"),
        home.join(".config"), // holds ~/.config/gcloud
        link,                 // a symlink to the home folder
    ];
    for dir in refused {
        let base = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            dirs: vec![DirSpec::read_write(dir.display().to_string())],
            ..Default::default()
        };
        let err = compose::plan(&ws, &cat, cat.flow("f").unwrap(), &base)
            .err()
            .unwrap_or_else(|| panic!("{} was shared", dir.display()));
        assert!(
            err.to_string().contains("won't give the agent access"),
            "{}: {err}",
            dir.display()
        );
    }
}

#[test]
fn outputs_inside_credential_folders_are_not_shared() {
    let (ws, root) = fixture("dirs-secret-out", "cat > /dev/null");
    fs::write(
        root.join("flows/o.json"),
        r#"{"prompts":["p"],"workdir":"work","outputs":["{{out}}"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let ssh = crate::config::user_dir().unwrap().join(".ssh");
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        vars: vec![(
            "out".into(),
            ssh.join("auto-test.txt").display().to_string(),
        )],
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("o").unwrap(), &base).unwrap();
    assert!(!plan.steps[0].request.add_dirs.contains(&ssh));
    assert!(!plan.create_dirs.contains(&ssh));
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.contains("holds credentials")),
        "{:?}",
        plan.warnings
    );
}

#[test]
fn gemini_is_never_given_a_folder_with_a_comma() {
    let (ws, root) = fixture("dirs-comma", "cat > /dev/null");
    let comma = std::env::temp_dir().join(format!("auto-dirs-a,b-{}", std::process::id()));
    let plain = std::env::temp_dir().join(format!("auto-dirs-plain-{}", std::process::id()));
    fs::create_dir_all(&comma).unwrap();
    fs::create_dir_all(&plain).unwrap();
    let cat = Catalog::load(&ws);
    let base = |brand: &str| RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        dirs: crate::dirspec::from_flags(
            &[comma.display().to_string(), plain.display().to_string()],
            &[],
        ),
        brand: Some(brand.into()),
        ..Default::default()
    };
    let gemini = compose::plan(&ws, &cat, cat.flow("f").unwrap(), &base("gemini")).unwrap();
    let dirs = &gemini.steps[0].request.add_dirs;
    assert!(!dirs.contains(&comma) && dirs.contains(&plain), "{dirs:?}");
    assert!(gemini.warnings.iter().any(|w| w.contains("comma")));
    // Other agents take each folder as its own argument: no problem there.
    let claude = compose::plan(&ws, &cat, cat.flow("f").unwrap(), &base("claude")).unwrap();
    assert!(claude.steps[0].request.add_dirs.contains(&comma));
}

#[test]
fn scratch_folders_are_new_and_private() {
    use std::os::unix::fs::PermissionsExt;
    let (a, b) = (Scratch::new().unwrap(), Scratch::new().unwrap());
    assert_ne!(a.0, b.0);
    for s in [&a, &b] {
        let meta = fs::symlink_metadata(&s.0).unwrap();
        assert!(meta.is_dir() && !meta.file_type().is_symlink());
        assert_eq!(meta.permissions().mode() & 0o777, 0o700);
    }
    let file = a.write("skills-1.md", "text").unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "text");
    let dir = a.0.clone();
    drop(a);
    assert!(!dir.exists());
}

#[test]
fn plan_runs_get_no_allowed_commands() {
    let (ws, root) = fixture("plan-allow", "cat > /dev/null");
    fs::write(
        root.join("flows/a.json"),
        r#"{"prompts":["p"],"allow_commands":["python3 -I *"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let opts = |autonomy| RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        brand: Some("claude".into()),
        autonomy: Some(autonomy),
        ..Default::default()
    };
    let flow = cat.flow("a").unwrap();
    let plan = compose::plan(&ws, &cat, flow, &opts(crate::config::Autonomy::Plan)).unwrap();
    let req = &plan.steps[0].request;
    assert!(req.allow_commands.is_empty());
    let args = brands::claude::Claude.build(req).args;
    assert!(!args.iter().any(|a| a.starts_with("Bash(")), "{args:?}");
    assert!(plan.warnings.iter().any(|w| w.contains("read-only")));

    let plan = compose::plan(&ws, &cat, flow, &opts(crate::config::Autonomy::Edits)).unwrap();
    assert_eq!(plan.steps[0].request.allow_commands, vec!["python3 -I *"]);
}

#[test]
fn read_only_dirs_are_readable_and_enforced_where_the_agent_can() {
    let (ws, root) = fixture("dirs-ro", "cat > /dev/null");
    let reference = root.join("ref");
    let both = root.join("both");
    let cli = root.join("cli-ref");
    for d in [&reference, &both, &cli] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(reference.join("data.md"), "x").unwrap();
    // The object form, and a folder named both ways (read-only wins).
    fs::write(
        root.join("flows/r.json"),
        r#"{"prompts":["p"],"workdir":"work","dirs":[{"path":"../ref","read_only":true},"../both"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let base = |brand: &str| RunOptions {
        paths: vec![reference.join("data.md").display().to_string()],
        dirs: crate::dirspec::from_flags(
            &[],
            &[cli.display().to_string(), both.display().to_string()],
        ),
        brand: Some(brand.into()),
        ..Default::default()
    };
    let claude = compose::plan(&ws, &cat, cat.flow("r").unwrap(), &base("claude")).unwrap();
    let req = &claude.steps[0].request;
    for d in [&reference, &both, &cli] {
        assert!(
            req.read_only_dirs.contains(d),
            "{} not read-only",
            d.display()
        );
        assert!(!req.add_dirs.contains(d), "{} also writable", d.display());
    }
    // A target inside a read-only folder needs no other access.
    assert!(!req.add_dirs.iter().any(|d| d.starts_with(&reference)));
    assert!(req.prompt.contains("# Read-only folders"));
    assert!(claude.unenforced.is_empty(), "{:?}", claude.warnings);
    let line = folders_line(&claude).unwrap();
    assert!(
        line.contains("read-only:") && line.contains("(enforced)"),
        "{line}"
    );
    let commands = command_lines(&ws, &claude).unwrap();
    assert!(
        commands.iter().any(|c| c.contains("--disallowedTools")),
        "{commands:?}"
    );

    // Gemini can't enforce it: said in a warning, the dry run and the prompt.
    let gemini = compose::plan(&ws, &cat, cat.flow("r").unwrap(), &base("gemini")).unwrap();
    assert_eq!(gemini.unenforced.len(), 3);
    assert!(gemini
        .warnings
        .iter()
        .any(|w| w.contains("auto checks it after each step")));
    let line = folders_line(&gemini).unwrap();
    assert!(
        line.contains("not enforced by gemini; auto checks it after the step"),
        "{line}"
    );
    assert!(unenforced_warning(&gemini).is_some());
    assert!(gemini.steps[0]
        .request
        .prompt
        .contains("# Read-only folders"));
    // auto checks the folders Gemini can't keep read-only itself, and
    // never walks the ones Claude Code keeps read-only.
    assert_eq!(guarded_dirs(&gemini).len(), 3);
    assert!(guarded_dirs(&claude).is_empty());
    // Unless an allowed command could reach them.
    fs::write(
        root.join("flows/c.json"),
        r#"{"prompts":["p"],"workdir":"work","dirs":[{"path":"../ref","read_only":true}],"allow_commands":["git -C *"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let commands = compose::plan(&ws, &cat, cat.flow("c").unwrap(), &base("claude")).unwrap();
    assert!(commands.commands_unchecked);
    assert!(guarded_dirs(&commands).contains(&reference));
}

/// A flow `r` in `work` with `ref` read-only, run by the custom `fake`
/// agent, which runs `script` in `work`.
fn read_only_run(name: &str, script: &str, x: ExecOptions) -> (Report, PathBuf) {
    read_only_run_after(name, script, x, |_| {})
}

/// `read_only_run`, calling `setup` with the read-only folder first.
fn read_only_run_after(
    name: &str,
    script: &str,
    x: ExecOptions,
    setup: impl Fn(&std::path::Path),
) -> (Report, PathBuf) {
    let (ws, root) = fixture(name, script);
    fs::create_dir_all(root.join("ref")).unwrap();
    fs::write(root.join("ref/data.md"), "facts\n").unwrap();
    setup(&root.join("ref"));
    fs::write(
        root.join("flows/r.json"),
        r#"{"prompts":["p"],"workdir":"work","dirs":[{"path":"../ref","read_only":true}]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let flow = cat.flow("r").unwrap().clone();
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    (run(&ws, &cat, &flow, &base, &x).unwrap(), root)
}

#[test]
fn a_writable_folder_inside_a_read_only_one_may_be_written() {
    let (ws, root) = fixture(
        "ro-nested",
        "cat > /dev/null; echo r > ../ref/out/report.md; echo done",
    );
    fs::create_dir_all(root.join("ref/out")).unwrap();
    fs::write(root.join("ref/data.md"), "facts\n").unwrap();
    fs::write(
        root.join("flows/r.json"),
        r#"{"prompts":["p"],"workdir":"work","dirs":[{"path":"../ref","read_only":true},{"path":"../ref/out"}]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("r").unwrap(), &base, &retrying()).unwrap();
    assert!(r.ok, "{:?}", r.failure_summary());
}

#[test]
fn what_a_check_writes_in_a_read_only_folder_isnt_blamed_on_the_retry() {
    // The check writes a log into the read-only folder and fails once; the
    // retry's agent changes nothing there and must pass.
    let (ws, root) = fixture(
        "ro-check",
        "cat > /dev/null; if [ -e tried ]; then touch flag; fi; touch tried; echo ok",
    );
    fs::create_dir_all(root.join("ref")).unwrap();
    fs::write(root.join("ref/data.md"), "facts\n").unwrap();
    fs::write(
        root.join("flows/r.json"),
        r#"{"prompts":["p"],"workdir":"work","dirs":[{"path":"../ref","read_only":true}],"check":"date >> ../ref/check.log; test -e flag"}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("r").unwrap(), &base, &retrying()).unwrap();
    assert!(r.ok, "{:?}", r.failure_summary());
    assert_eq!(r.units[0].attempts.len(), 2);
}

#[test]
fn a_target_list_too_long_for_one_variable_goes_in_a_file() {
    let (ws, root) = fixture("manytargets", "cat > /dev/null");
    let cat = Catalog::load(&ws);
    let long: Vec<String> = (0..3000)
        .map(|i| {
            root.join(format!("work/{i:04}-{}.md", "x".repeat(30)))
                .display()
                .to_string()
        })
        .collect();
    let base = RunOptions {
        paths: long.clone(),
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("f").unwrap(), &base).unwrap();
    let scratch = Scratch::new().unwrap();
    let env = env_for(&plan, Some(&scratch));
    let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let listed = get("AUTO_TARGETS").unwrap();
    assert!(listed.len() <= 64 * 1024);
    let file = get("AUTO_TARGETS_FILE").expect("the whole list in a file");
    // In the attempt's private folder, gone with it (never a guessable
    // path in a shared temp folder).
    assert!(
        std::path::Path::new(&file).starts_with(&scratch.0),
        "{file}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap().lines().count(), 3000);
    drop(scratch);
    assert!(!std::path::Path::new(&file).exists());
}

#[test]
fn agents_get_this_auto_first_on_their_path_and_nothing_else_before_it() {
    let (ws, root) = fixture("authshim", "cat > /dev/null");
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("f").unwrap(), &base).unwrap();
    let scratch = Scratch::new().unwrap();
    let env = env_for(&plan, Some(&scratch));
    let path = &env.iter().find(|(n, _)| n == "PATH").expect("PATH set").1;
    let first = std::env::split_paths(path).next().unwrap();
    assert_eq!(first, scratch.0.join("bin"));
    // The folder holds only a link to this very binary.
    let names: Vec<_> = fs::read_dir(&first)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["auto"]);
    assert_eq!(
        fs::canonicalize(first.join("auto")).unwrap(),
        fs::canonicalize(std::env::current_exe().unwrap()).unwrap()
    );
}

fn retrying() -> ExecOptions {
    ExecOptions {
        retries: Some(2),
        fallback: vec!["good".into()],
        capture: true,
        quiet: true,
        retry_delay: Some(Duration::ZERO),
        ..Default::default()
    }
}

#[test]
fn a_changed_read_only_folder_fails_the_attempt_without_a_retry() {
    let (r, root) = read_only_run(
        "ro-write",
        "cat > /dev/null; echo more >> ../ref/data.md; echo new > ../ref/added.md; echo done",
        retrying(),
    );
    assert!(!r.ok, "{r:?}");
    let unit = &r.units[0];
    // No retry and no fallback agent: neither can undo the change.
    assert_eq!(unit.attempts.len(), 1, "{:?}", unit.attempts);
    let a = &unit.attempts[0];
    let error = a.error.as_deref().unwrap();
    let reference = root.join("ref");
    assert_eq!(
        error,
        format!(
            "read-only folder changed: {} (2 files: added.md, data.md) — fake can't keep it read-only, so auto checked it after the step",
            reference.display()
        )
    );
    assert_eq!(
        a.read_only_changed,
        vec![
            reference.join("added.md").display().to_string(),
            reference.join("data.md").display().to_string()
        ]
    );
    let json = serde_json::to_string(a).unwrap();
    assert!(json.contains("\"read_only_changed\""), "{json}");
}

#[test]
fn reading_a_read_only_folder_passes() {
    let (r, _) = read_only_run(
        "ro-read",
        "cat > /dev/null; cat ../ref/data.md; echo more >> a.md",
        retrying(),
    );
    assert!(r.ok, "{r:?}");
    let a = &r.units[0].attempts[0];
    assert!(a.read_only_changed.is_empty());
    let json = serde_json::to_string(a).unwrap();
    assert!(!json.contains("read_only_changed"), "{json}");
}

#[test]
fn a_change_to_a_file_git_ignores_in_a_read_only_folder_is_caught() {
    // The folder is a repository whose cache/ git ignores: `git status`
    // run there by the agent rewrites only .git, which isn't compared.
    let (r, _) = read_only_run_after(
        "ro-ignored",
        "cat > /dev/null; git -C ../ref status > /dev/null 2>&1; echo y > ../ref/cache/blob",
        retrying(),
        |reference| {
            fs::create_dir_all(reference.join("cache")).unwrap();
            fs::write(reference.join("cache/blob"), "x\n").unwrap();
            fs::write(reference.join(".gitignore"), "cache/\n").unwrap();
            let _ = std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(reference)
                .status();
        },
    );
    assert!(!r.ok);
    let a = &r.units[0].attempts[0];
    assert_eq!(r.units[0].attempts.len(), 1);
    assert!(
        a.error.as_deref().unwrap().contains("(1 file: cache/blob)"),
        "{:?}",
        a.error
    );
}

#[test]
fn a_read_only_folder_too_large_to_compare_whole_says_so() {
    let (ws, root) = fixture("ro-cap", "cat > /dev/null");
    let reference = root.join("ref");
    fs::create_dir_all(&reference).unwrap();
    for f in ["a.md", "b.md", "c.md"] {
        fs::write(reference.join(f), "x").unwrap();
    }
    fs::write(
        root.join("flows/r.json"),
        r#"{"prompts":["p"],"workdir":"work","dirs":[{"path":"../ref","read_only":true}]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let opts = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        brand: Some("gemini".into()),
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("r").unwrap(), &opts).unwrap();
    let seals = crate::tree::seal_up_to(&guarded_dirs(&plan), 2);
    let seals: Vec<&crate::tree::Seal> = seals.iter().collect();
    fs::write(reference.join("a.md"), "changed").unwrap();
    let (error, files) = read_only_changed(&seals, &plan, "Gemini CLI", &[]).unwrap();
    assert_eq!(files, vec![reference.join("a.md").display().to_string()]);
    assert!(
        error.ends_with(
            "Gemini CLI can't keep it read-only, so auto checked it after the step (it holds more files than auto compares: checked the first 2)"
        ),
        "{error}"
    );
}

#[test]
fn read_only_dirs_that_contradict_the_flow_stop_the_run() {
    let (ws, root) = fixture("dirs-ro-conflict", "cat > /dev/null");
    let reference = root.join("ref");
    fs::create_dir_all(&reference).unwrap();
    fs::write(reference.join("a.md"), "x").unwrap();
    fs::write(
        root.join("flows/o.json"),
        r#"{"prompts":["p"],"workdir":"work","outputs":["{{out}}"]}"#,
    )
    .unwrap();
    fs::write(
        root.join("flows/m.json"),
        r#"{"prompts":["p"],"workdir":"work","must_edit":true}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let read_only =
        |dir: &std::path::Path| crate::dirspec::from_flags(&[], &[dir.display().to_string()]);
    let err = |flow: &str, opts: RunOptions| {
        compose::plan(&ws, &cat, cat.flow(flow).unwrap(), &opts)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default()
    };
    // An output inside it.
    let out = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        vars: vec![("out".into(), reference.join("o.md").display().to_string())],
        dirs: read_only(&reference),
        ..Default::default()
    };
    assert!(err("o", out).contains("inside the read-only folder"));
    // A target the flow must edit.
    let edit = RunOptions {
        paths: vec![reference.join("a.md").display().to_string()],
        dirs: read_only(&reference),
        ..Default::default()
    };
    assert!(err("m", edit).contains("edits its targets in place"));
    // The work folder itself.
    let around = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        dirs: read_only(&root),
        ..Default::default()
    };
    assert!(err("m", around).contains("contains the work folder"));
}

#[test]
fn check_flag_adds_to_the_flows_own_check() {
    // Before 0.3.0 `--check` (and a chain's final gate) replaced the flow's
    // own check, so a failing flow check went unnoticed.
    let (ws, root) = fixture("own-check", "cat > /dev/null");
    fs::write(
        root.join("flows/f.json"),
        r#"{"prompts":["p"],"check":"exit 3"}"#,
    )
    .unwrap();
    let x = ExecOptions {
        check: Some("true".into()),
        capture: true,
        quiet: true,
        ..Default::default()
    };
    let r = run_flow(&ws, &root, x);
    assert!(
        !r.ok,
        "the flow's own failing check must still fail the run"
    );
    let check = r.units[0].attempts[0].check.as_ref().unwrap();
    assert_eq!(check.command, "exit 3");
}

#[test]
fn checks_run_once_each_in_order() {
    assert_eq!(checks_of(Some("a"), Some("b")), ["a", "b"]);
    assert_eq!(checks_of(Some("a"), Some("a")), ["a"]);
    assert_eq!(checks_of(None, Some("b")), ["b"]);
    assert!(checks_of(None, None).is_empty());
}

#[test]
fn a_retry_goes_back_into_the_failed_attempts_conversation() {
    use brands::session::Session;
    use report::{Attempt, CheckReport, StepReport};
    let attempt =
        |brand: &str, error: Option<&str>, session: Option<&str>, exit: Option<i32>| Attempt {
            brand: brand.into(),
            attempt: 1,
            error: error.map(String::from),
            steps: vec![StepReport {
                ok: exit == Some(0),
                exit_code: exit,
                session: session.map(String::from),
                ..StepReport::default()
            }],
            ..Attempt::default()
        };
    let brand = |id: &str| brands::find(&Config::default(), id).unwrap();
    let refused = format!("{FINDINGS_REFUSED} the final reply has no ```kat block");
    let failed_check = Attempt {
        check: Some(CheckReport {
            command: "sh test.sh".into(),
            ok: false,
            ..CheckReport::default()
        }),
        ..attempt("claude", None, Some("s1"), Some(0))
    };
    // Claude Code: back in, in a copy of the conversation.
    assert_eq!(
        retry_session(Some(&failed_check), brand("claude").as_ref(), false),
        Some(Session::Resume {
            id: "s1".into(),
            fork: true,
            into: None
        })
    );
    // Gemini CLI, Copilot CLI and Codex can't fork: they continue it.
    for id in ["gemini", "copilot", "codex"] {
        let a = Attempt {
            brand: id.into(),
            ..failed_check.clone()
        };
        assert_eq!(
            retry_session(Some(&a), brand(id).as_ref(), false),
            Some(Session::Resume {
                id: "s1".into(),
                fork: false,
                into: None
            }),
            "{id}"
        );
    }
    // The agent failed the step itself (its CLI exited cleanly): back in.
    let declared = attempt(
        "claude",
        Some("agent reported failure: x"),
        Some("s1"),
        Some(0),
    );
    assert!(retry_session(Some(&declared), brand("claude").as_ref(), false).is_some());
    // A CLI that crashed or timed out may have saved no conversation.
    let crashed = attempt("claude", Some("exit code 1"), Some("s1"), Some(1));
    assert!(retry_session(Some(&crashed), brand("claude").as_ref(), false).is_none());
    let mut timed_out = attempt("claude", Some("timed out"), Some("s1"), None);
    timed_out.steps[0].timed_out = true;
    assert!(retry_session(Some(&timed_out), brand("claude").as_ref(), false).is_none());
    // Another agent (a fallback), or no conversation id: start fresh.
    assert!(retry_session(Some(&failed_check), brand("codex").as_ref(), false).is_none());
    let no_id = attempt("claude", None, None, Some(0));
    assert!(retry_session(Some(&no_id), brand("claude").as_ref(), false).is_none());
    // "retry": "fresh" starts over, unless only the findings were wrong.
    assert!(retry_session(Some(&failed_check), brand("claude").as_ref(), true).is_none());
    let gate_only = attempt("claude", Some(&refused), Some("s1"), Some(0));
    assert!(retry_session(Some(&gate_only), brand("claude").as_ref(), true).is_some());
}

#[test]
fn a_retry_in_the_conversation_is_sent_only_what_went_wrong() {
    let p = retry_prompt("The check `sh t.sh` failed.");
    assert!(p.starts_with("# The previous attempt failed"));
    assert!(p.contains("The check `sh t.sh` failed."));
    assert!(p.len() < 400, "no second copy of the task: {p}");
}

#[test]
fn skill_text_can_name_its_own_folder() {
    let (ws, root) = fixture("skilldir", "cat > /dev/null");
    fs::create_dir_all(root.join("skills/tools")).unwrap();
    fs::write(
        root.join("skills/tools/SKILL.md"),
        "---\nname: tools\ndescription: d\n---\nRun `sh {{skill_dir:tools}}/gate.sh {{path}}`.\n",
    )
    .unwrap();
    fs::write(
        root.join("flows/s.json"),
        r#"{"prompts":["p"],"skills":["tools"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("s").unwrap(), &base).unwrap();
    let system = plan.steps[0].request.system.clone().unwrap();
    let dir = root.join("skills/tools").display().to_string();
    assert!(system.contains(&format!("sh {dir}/gate.sh")), "{system}");
    // Only the skill's folders: a skill is a convention, not a task.
    assert!(system.contains("{{path}}"), "{system}");
}

#[test]
fn a_retry_that_keeps_the_first_attempts_edit_is_not_unchanged() {
    // Attempt 1 edits the target, then its check fails (say, a flaky test).
    // Attempt 2 finds the edit already right and changes nothing: the unit
    // did edit its target, so it passes once the check does.
    let (ws, root) = fixture(
        "mustedit-retry",
        "cat > /dev/null; grep -q edited \"$AUTO_TARGETS\" || echo edited >> \"$AUTO_TARGETS\"",
    );
    fs::write(
        root.join("flows/m.json"),
        r#"{"prompts":["p"],"must_edit":true}"#,
    )
    .unwrap();
    let flag = root.join("checked-once");
    let x = ExecOptions {
        retries: Some(1),
        check: Some(format!(
            "test -f {f} || {{ touch {f}; exit 1; }}",
            f = flag.display()
        )),
        capture: true,
        quiet: true,
        retry_delay: Some(Duration::ZERO),
        ..Default::default()
    };
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("m").unwrap(), &base, &x).unwrap();
    assert!(r.ok, "{}", r.units[0].failure());
    assert_eq!(r.units[0].attempts.len(), 2);
}

#[test]
fn a_missing_fallback_agent_does_not_hide_why_the_unit_failed() {
    let (mut ws, root) = fixture("ghostfallback", "cat > /dev/null; echo done");
    ws.config.custom_brands.push(CustomBrand {
        id: "ghost".into(),
        binary: "/nonexistent/ghost-agent".into(),
        args: vec![],
        version_args: vec![],
    });
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let x = ExecOptions {
        fallback: vec!["ghost".into()],
        check: Some("echo 'lint error: line 3'; exit 1".into()),
        capture: true,
        quiet: true,
        retry_delay: Some(Duration::ZERO),
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("f").unwrap(), &base, &x).unwrap();
    let why = r.units[0].failure();
    assert!(why.contains("lint error: line 3"), "{why}");
    assert!(why.contains("not installed"), "{why}");
    assert_eq!(
        crate::exec::recheck::FailedOn::of(Some(&r.units[0])),
        crate::exec::recheck::FailedOn::Check
    );
}

#[test]
fn work_the_agent_could_not_test_is_not_reported_as_failed() {
    // A headless run often refuses the agent's own test command. Agents
    // that had done the work then ended with AUTO_FAILED and broke the
    // chain; testing the result is the flow's check, not a reason to fail.
    let (ws, root) = fixture("untested", "cat > /dev/null");
    fs::write(root.join("flows/u.json"), r#"{"prompts":["p"]}"#).unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("u").unwrap(), &base).unwrap();
    let prompt = &plan.steps[0].request.prompt;
    assert!(prompt.contains("AUTO_FAILED: <short reason>"), "{prompt}");
    assert!(
        prompt.contains("could not test it yourself") && prompt.contains("don't add that line"),
        "{prompt}"
    );
}

#[test]
fn an_agent_without_a_shell_gets_no_shell_rules() {
    let (ws, root) = fixture("noshell", "cat > /dev/null");
    let prompt_for = |brand: &str, tools: &str| {
        fs::write(
            root.join("flows/n.json"),
            format!(r#"{{"prompts":["p"],"brand":"{brand}","autonomy":"edits","tools":{tools}}}"#),
        )
        .unwrap();
        let cat = Catalog::load(&ws);
        let base = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            ..Default::default()
        };
        let plan = compose::plan(&ws, &cat, cat.flow("n").unwrap(), &base).unwrap();
        plan.steps[0].request.prompt.clone()
    };
    assert!(!prompt_for("claude", r#"["read","edit"]"#).contains("# Shell commands"));
    let with_shell = prompt_for("claude", r#"["read","edit","shell"]"#);
    assert!(with_shell.contains("# Shell commands"));
    assert!(with_shell.contains("don't read a large file"));
    // Gemini CLI loads its whole tool set whatever "tools" says: it keeps them.
    assert!(prompt_for("gemini", r#"["read","edit"]"#).contains("# Shell commands"));
}

#[test]
fn a_step_stopped_at_the_cost_cap_is_reported_as_such() {
    // As Claude Code 2.1.319 prints it when `--max-budget-usd` stops it.
    let claude = brands::find(&Config::default(), "claude").unwrap();
    let result = process::ProcessResult {
        exit_code: Some(1),
        success: false,
        timed_out: false,
        stopped: false,
        signal: None,
        stdout: r#"{"type":"result","subtype":"error_max_budget_usd","is_error":true,"total_cost_usd":0.6,"session_id":"s1"}"#.into(),
        stderr: String::new(),
        duration: Duration::from_secs(1),
    };
    let step = step_report(claude.as_ref(), "fix", result);
    assert!(step.stopped_for_cost && !step.ok);
    assert_eq!(
        step.session.as_deref(),
        Some("s1"),
        "its conversation can be continued"
    );
    assert_eq!(step.usage.cost_usd, Some(0.6), "what it spent still counts");
    assert!(step.error.unwrap().contains("cost cap"));
    // Its conversation is reopened in a copy while the run has money left.
    let step = StepReport {
        session: Some("s1".into()),
        ..StepReport::default()
    };
    assert!(live::reopen(claude.as_ref(), &step).is_some());
}

#[test]
fn claude_is_given_what_is_left_of_the_cap() {
    let claude = brands::find(&Config::default(), "claude").unwrap();
    let req = AgentRequest {
        max_budget_usd: Some(1.25),
        ..Default::default()
    };
    let args = claude.build(&req).args;
    assert!(
        args.windows(2).any(|w| w == ["--max-budget-usd", "1.2500"]),
        "{args:?}"
    );
    assert!(!claude
        .build(&AgentRequest::default())
        .args
        .contains(&"--max-budget-usd".to_string()));
    // Gemini CLI has no such flag: auto checks the cap between its steps.
    let gemini = brands::find(&Config::default(), "gemini").unwrap();
    assert!(!gemini.build(&req).args.iter().any(|a| a.contains("budget")));
}

#[test]
fn chain_links_that_differ_only_by_edit_load_the_same_tools() {
    use crate::catalog::Tool::{Agents, Edit, Read, Shell, Web};
    let chain = [Read, Edit, Shell];
    // An investigator without edit loads the chain's tools, edits refused.
    assert_eq!(
        compose::shared_tools(Some(&[Read, Shell]), Some(&chain)),
        Some(chain.to_vec())
    );
    // Anything else can only be refused by removing it: no sharing.
    assert_eq!(
        compose::shared_tools(Some(&[Read, Edit]), Some(&chain)),
        None
    );
    assert_eq!(compose::shared_tools(Some(&[Read]), Some(&chain)), None);
    assert_eq!(
        compose::shared_tools(Some(&[Read, Web]), Some(&chain)),
        None
    );
    assert_eq!(compose::shared_tools(Some(&chain), Some(&chain)), None);
    assert_eq!(compose::shared_tools(None, Some(&chain)), None);
    // A flow that loads everything leaves nothing to share.
    let mut all = Flow::default();
    let mut narrow = Flow {
        tools: Some(vec![Shell, Read]),
        ..Flow::default()
    };
    let claude2 = ["claude".to_string(), "claude".to_string()];
    assert_eq!(compose::chain_tools(&[&narrow, &all], &claude2), None);
    all.tools = Some(vec![Agents, Edit, Read]);
    narrow.tools = Some(vec![Shell, Read]);
    assert_eq!(
        compose::chain_tools(&[&narrow, &all], &claude2),
        Some(vec![Read, Edit, Shell, Agents])
    );
    // Links on other agents don't count: they share nothing with Claude Code.
    let mixed = ["claude".to_string(), "codex".to_string()];
    assert_eq!(
        compose::chain_tools(&[&narrow, &all], &mixed),
        Some(vec![Read, Shell])
    );
    let none = ["codex".to_string(), "gemini".to_string()];
    assert_eq!(compose::chain_tools(&[&narrow, &all], &none), None);
    // Claude Code: the chain's tools, and a rule that refuses every edit.
    let claude = brands::find(&Config::default(), "claude").unwrap();
    let req = AgentRequest {
        tools: Some(vec![Read, Shell]),
        shared_tools: Some(chain.to_vec()),
        ..Default::default()
    };
    let args = claude.build(&req).args;
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--tools" && w[1].contains("Edit")),
        "{args:?}"
    );
    assert!(
        args.windows(2)
            .any(|w| w == ["--disallowedTools", "Edit(//**)"]),
        "{args:?}"
    );
    // Without a chain, only its own tools.
    let alone = claude
        .build(&AgentRequest {
            tools: Some(vec![Read, Shell]),
            ..Default::default()
        })
        .args;
    assert!(
        alone
            .windows(2)
            .any(|w| w == ["--tools", "Read,Glob,Grep,Bash,PowerShell"])
            && !alone.contains(&"Edit(//**)".to_string()),
        "{alone:?}"
    );
}

#[test]
fn a_continued_conversation_is_charged_only_for_what_it_added() {
    use brands::session::Session;
    // Claude Code 2.1.319: a fork of a $0.0012 conversation that added
    // $0.00035 reports total_cost_usd 0.00155.
    let step = |session: &str, cost: f64| StepReport {
        session: Some(session.into()),
        usage: crate::usage::Usage {
            cost_usd: Some(cost),
            ..Default::default()
        },
        ..StepReport::default()
    };
    let mut counted = Vec::new();
    let mut first = step("a", 0.0012);
    charge_own_share(&mut first, &Session::New, &mut counted);
    assert_eq!(first.usage.cost_usd, Some(0.0012));
    assert_eq!(
        first.session_cost_usd, None,
        "a new conversation's cost is its own"
    );
    let resumed = |id: &str| Session::Resume {
        id: id.into(),
        fork: true,
        into: None,
    };
    let mut retry = step("b", 0.00155);
    charge_own_share(&mut retry, &resumed("a"), &mut counted);
    assert!((retry.usage.cost_usd.unwrap() - 0.00035).abs() < 1e-12);
    assert_eq!(retry.session_cost_usd, Some(0.00155));
    // A second retry forks the first retry's copy: again only what it added.
    let mut again = step("c", 0.0020);
    charge_own_share(&mut again, &resumed("b"), &mut counted);
    assert!((again.usage.cost_usd.unwrap() - 0.00045).abs() < 1e-12);
    // A conversation auto never counted (a stopped step printed no cost):
    // the whole reported cost is new to the run.
    let mut unknown = step("d", 0.003);
    charge_own_share(&mut unknown, &resumed("zzz"), &mut counted);
    assert_eq!(unknown.usage.cost_usd, Some(0.003));
    // A total below what was counted can't include it: it is the step's own.
    let mut own_only = step("e", 0.0005);
    charge_own_share(&mut own_only, &resumed("c"), &mut counted);
    assert_eq!(own_only.usage.cost_usd, Some(0.0005));
    // A fork a hard note killed prints no cost, but carries what was
    // counted forward: the fork after it is charged only what it added.
    let mut killed = StepReport {
        session: Some("f".into()),
        ..StepReport::default()
    };
    charge_own_share(&mut killed, &resumed("c"), &mut counted);
    assert_eq!(killed.usage.cost_usd, None);
    assert_eq!(killed.session_cost_usd, Some(0.0020));
    let mut after = step("g", 0.0026);
    charge_own_share(&mut after, &resumed("f"), &mut counted);
    assert!((after.usage.cost_usd.unwrap() - 0.0006).abs() < 1e-12);
}

#[test]
fn a_step_stopped_at_the_cost_cap_again_and_again_stops_the_run() {
    // A stand-in for Claude Code that stops at the cost cap every time.
    let (mut ws, root) = fixture(
        "cost-loop",
        r#"cat > /dev/null; echo x >> "$(dirname "$0")/calls"
printf '%s\n' '{"type":"result","subtype":"error_max_budget_usd","is_error":true,"total_cost_usd":0.01,"session_id":"s1"}'"#,
    );
    ws.config.brand_mut("claude").binary = Some(root.join("agent.sh").display().to_string());
    fs::write(
        root.join("flows/f.json"),
        r#"{"prompts":["p"],"brand":"claude"}"#,
    )
    .unwrap();
    let budget = budget::Budget::new(100.0, None, true);
    let x = ExecOptions {
        capture: true,
        quiet: true,
        retries: Some(1),
        budget: Some(budget.clone()),
        ..Default::default()
    };
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let r = run(&ws, &cat, &flow, &base, &x).unwrap();
    assert!(!r.ok);
    // The first run and three continuations; then the run is stopped, so
    // the retry never starts.
    let calls = fs::read_to_string(root.join("calls")).unwrap();
    assert_eq!(calls.lines().count(), 4, "{r:?}");
    assert!(budget.stopped());
    let error = format!("{r:?}");
    assert!(
        error.contains("stopped at the cost cap 4 times in one step"),
        "{error}"
    );
}

#[test]
fn a_cost_cap_an_agent_can_t_count_is_said_before_the_run() {
    let (ws, root) = fixture("cost-gap", "cat > /dev/null");
    fs::write(
        root.join("flows/c.json"),
        r#"{"prompts":["p"],"allow_commands":["python -m pytest *"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let flow = cat.flow("c").unwrap();
    let opts = |brand: &str, max_cost: Option<f64>| RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        brand: Some(brand.into()),
        max_cost,
        ..Default::default()
    };
    let uncounted =
        "--max-cost can't count copilot's steps (it reports no cost); they run uncapped";
    let copilot = compose::plan(&ws, &cat, flow, &opts("copilot", Some(2.0))).unwrap();
    assert!(
        copilot.gaps.iter().any(|w| w == uncounted),
        "{:?}",
        copilot.gaps
    );
    let json = dry_run_json(&ws, &copilot, &[]).unwrap();
    let warnings = json["warnings"].as_array().unwrap();
    assert!(warnings.iter().any(|w| w == uncounted), "{warnings:?}");
    // Its rule for the command is wider than the entry: said too.
    let wider =
        "allow_commands \"python -m pytest *\": GitHub Copilot CLI can match only \"python\"";
    assert!(warnings
        .iter()
        .any(|w| w.as_str().is_some_and(|w| w.starts_with(wider))));
    // No cap, no cost warning; Claude Code counts (and caps) its own steps.
    let uncapped = compose::plan(&ws, &cat, flow, &opts("copilot", None)).unwrap();
    assert!(!uncapped.warnings.iter().any(|w| w.contains("--max-cost")));
    let claude = compose::plan(&ws, &cat, flow, &opts("claude", Some(2.0))).unwrap();
    assert!(
        !claude.warnings.iter().any(|w| w.contains("--max-cost")),
        "{:?}",
        claude.warnings
    );
    assert!(claude.gaps.is_empty(), "{:?}", claude.gaps);
    // A flow's own cap counts too, and a dry run names a fallback's gaps.
    fs::write(
        root.join("flows/d.json"),
        r#"{"prompts":["p"],"max_cost":1,"fallback":["codex"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let flow = cat.flow("d").unwrap();
    let base = opts("claude", None);
    assert!(compose::plan(&ws, &cat, flow, &base)
        .unwrap()
        .gaps
        .is_empty());
    assert_eq!(
        fallback_gaps(&ws, &cat, flow, &base, &[]),
        ["if it falls back to codex: --max-cost can't count codex's steps (it reports no cost); they run uncapped"]
    );
}

/// Compose the flow `t` (written from `json`) with `opts`.
fn plan_of(
    ws: &Workspace,
    root: &std::path::Path,
    json: &str,
    opts: RunOptions,
) -> anyhow::Result<compose::Plan> {
    fs::write(root.join("flows/t.json"), json).unwrap();
    let cat = Catalog::load(ws);
    compose::plan(ws, &cat, cat.flow("t").unwrap(), &opts)
}

fn on_a(root: &std::path::Path) -> RunOptions {
    RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    }
}

#[test]
fn a_placeholder_left_in_a_path_stops_the_run() {
    let (ws, root) = fixture("leftover", "cat > /dev/null");
    let given = |v: &str| RunOptions {
        vars: vec![("out".into(), v.into())],
        ..on_a(&root)
    };
    // A path variable: a --var value is used as written.
    let err = plan_of(
        &ws,
        &root,
        r#"{"prompts":["p"],"outputs":["{{out}}"],"vars":{"out":{}}}"#,
        given("{{cwd}}/f.md"),
    )
    .unwrap_err();
    assert!(
        format!("{err:#}")
            .contains("--var out={{cwd}}/f.md is a path, but a --var value is used as written"),
        "{err:#}"
    );
    // Not a path variable, but an output: still refused.
    let err = plan_of(
        &ws,
        &root,
        r#"{"prompts":["p"],"outputs":["{{out}}"],"vars":{"out":{"path":false}}}"#,
        given("{{cwd}}/f.md"),
    )
    .unwrap_err();
    assert!(
        format!("{err:#}").contains("output '{{out}}' became '{{cwd}}/f.md'"),
        "{err:#}"
    );
    // Elsewhere a --var placeholder is only reported.
    let plan = plan_of(
        &ws,
        &root,
        r#"{"prompts":["p"],"vars":{"out":{"path":false}}}"#,
        given("say {{hi}}"),
    )
    .unwrap();
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.contains("--var out=say {{hi}} is used as written")),
        "{:?}",
        plan.warnings
    );
}

#[test]
fn a_check_placeholder_nothing_fills_is_a_warning() {
    let (ws, root) = fixture("checkph", "cat > /dev/null");
    let plan = plan_of(
        &ws,
        &root,
        r#"{"prompts":["p"],"check":"test -f {{nope}}"}"#,
        on_a(&root),
    )
    .unwrap();
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.starts_with("the flow's check has {{nope}}")),
        "{:?}",
        plan.warnings
    );
    // A command's own braces: reported, never refused.
    let plan = plan_of(
        &ws,
        &root,
        r#"{"prompts":["p"],"check":"docker inspect --format '{{.State}}' x"}"#,
        on_a(&root),
    )
    .unwrap();
    assert!(
        plan.warnings.iter().any(|w| w.contains("has {{.State}}")),
        "{:?}",
        plan.warnings
    );
    // Filled placeholders say nothing.
    let plan = plan_of(
        &ws,
        &root,
        r#"{"prompts":["p"],"check":"test -f {{path}}"}"#,
        on_a(&root),
    )
    .unwrap();
    assert!(
        plan.warnings
            .iter()
            .all(|w| !w.contains("the flow's check")),
        "{:?}",
        plan.warnings
    );
}

#[test]
fn target_placeholders_outside_prompts_need_a_target() {
    let (ws, root) = fixture("needtarget", "cat > /dev/null");
    for json in [
        r#"{"prompts":[{"inline":"hi"}],"outputs":["{{path}}.md"]}"#,
        r#"{"prompts":[{"inline":"hi"}],"outputs":["{{out}}"],"vars":{"out":{"default":"{{path}}.review.md"}}}"#,
    ] {
        let err = plan_of(&ws, &root, json, RunOptions::default()).unwrap_err();
        assert!(
            matches!(
                err.downcast_ref::<compose::Missing>(),
                Some(compose::Missing::Target { .. })
            ),
            "{json}: {err:#}"
        );
    }
    // A check alone needs none: `pytest {{files}}` with no files runs the
    // whole suite.
    plan_of(
        &ws,
        &root,
        r#"{"prompts":[{"inline":"hi"}],"check":"wc -l {{files}}"}"#,
        RunOptions::default(),
    )
    .unwrap();
    // A --var in place of the default needs none.
    let given = RunOptions {
        vars: vec![("out".into(), root.join("work/o.md").display().to_string())],
        ..Default::default()
    };
    plan_of(
        &ws,
        &root,
        r#"{"prompts":[{"inline":"hi"}],"outputs":["{{out}}"],"vars":{"out":{"default":"{{path}}.review.md"}}}"#,
        given,
    )
    .unwrap();
}

#[test]
fn the_work_folder_is_never_the_root_or_the_home_folder() {
    let (ws, root) = fixture("workroot", "cat > /dev/null");
    let err = plan_of(
        &ws,
        &root,
        r#"{"prompts":["p"],"workdir":"/"}"#,
        on_a(&root),
    )
    .unwrap_err();
    assert!(
        format!("{err:#}").contains("won't run the agent in /"),
        "{err:#}"
    );
    if crate::config::user_dir().is_some_and(|h| h.is_dir()) {
        let err = plan_of(
            &ws,
            &root,
            r#"{"prompts":["p"],"workdir":"~"}"#,
            on_a(&root),
        )
        .unwrap_err();
        assert!(
            format!("{err:#}").contains("cd into a project folder"),
            "{err:#}"
        );
    }
    // A folder of its own (here in the temp folder) is fine, and so is a
    // top-level one (`/app` in a container).
    plan_of(
        &ws,
        &root,
        r#"{"prompts":["p"],"workdir":"work"}"#,
        on_a(&root),
    )
    .unwrap();
    plan_of(
        &ws,
        &root,
        r#"{"prompts":["p"],"workdir":"/usr"}"#,
        on_a(&root),
    )
    .unwrap();
}

#[test]
fn skill_folders_are_read_only() {
    let (ws, root) = fixture("skillro", "cat > /dev/null");
    let skill = root.join("skills/tools");
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "---\nname: tools\n---\nUse it.\n").unwrap();
    for brand in ["claude", "codex", "fake"] {
        let plan = plan_of(
            &ws,
            &root,
            r#"{"prompts":["p"],"skills":["tools"]}"#,
            RunOptions {
                brand: Some(brand.into()),
                ..on_a(&root)
            },
        )
        .unwrap();
        let req = &plan.steps[0].request;
        assert!(req.read_only_dirs.contains(&skill), "{brand}: {req:?}");
        assert!(!req.add_dirs.contains(&skill), "{brand}: {req:?}");
        // auto's own folder: no warning about it.
        let shown = skill.display().to_string();
        assert!(
            plan.warnings.iter().all(|w| !w.contains(&shown)),
            "{brand}: {:?}",
            plan.warnings
        );
    }
}

#[test]
fn unknown_flow_keys_are_warned_about() {
    let (ws, root) = fixture("unknownkey", "cat > /dev/null");
    let plan = plan_of(
        &ws,
        &root,
        r#"{"prompts":["p"],"tool":["read"],"max_costs":0.5}"#,
        on_a(&root),
    )
    .unwrap();
    for hint in [
        "\"tool\" (did you mean \"tools\"?)",
        "\"max_costs\" (did you mean \"max_cost\"?)",
    ] {
        assert!(
            plan.warnings.iter().any(|w| w.contains(hint)),
            "{hint}: {:?}",
            plan.warnings
        );
    }
}

#[test]
fn batch_gives_each_agent_a_group_of_files() {
    // Each agent appends the count of files it got to a log.
    let (ws, root) = fixture(
        "batch",
        "cat > /dev/null; printf '%s\\n' \"$AUTO_TARGETS\" | wc -l | tr -d ' ' >> \"$AUTO_HOME/sizes.log\"",
    );
    fs::write(root.join("prompts/p.md"), "Do it to {{files}}").unwrap();
    fs::write(root.join("work/d.md"), "x").unwrap();
    let report = run_flow(
        &ws,
        &root,
        ExecOptions {
            each: true,
            batch: 3,
            ..ExecOptions::default()
        },
    );
    assert!(report.ok, "{report:?}");
    // Four files, three to an agent: two agents, with 3 and 1.
    assert_eq!(report.units.len(), 2);
    let mut sizes: Vec<String> = fs::read_to_string(root.join("sizes.log"))
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    sizes.sort();
    assert_eq!(sizes, ["1", "3"]);
}

#[test]
fn batch_refuses_a_prompt_that_names_one_file() {
    let (ws, root) = fixture("batch-path", "cat > /dev/null");
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![root.join("work/*.md").display().to_string()],
        ..Default::default()
    };
    let x = ExecOptions {
        each: true,
        batch: 2,
        ..ExecOptions::default()
    };
    let err = run(&ws, &cat, &flow, &base, &x).unwrap_err().to_string();
    assert!(
        err.contains("{{path}}") && err.contains("--each alone"),
        "{err}"
    );
}

#[test]
fn a_long_failing_check_is_saved_whole_for_the_retry() {
    let (ws, root) = fixture(
        "check-log",
        "cat >> \"$AUTO_HOME/prompts.log\"; echo ---- >> \"$AUTO_HOME/prompts.log\"; \
         if [ -f \"$AUTO_HOME/once\" ]; then touch \"$AUTO_HOME/second\"; else touch \"$AUTO_HOME/once\"; fi; echo done",
    );
    let work = root.join("work");
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![work.join("a.md").display().to_string()],
        workdir: Some(work.clone()),
        ..Default::default()
    };
    let x = ExecOptions {
        retries: Some(1),
        retry_delay: Some(Duration::from_millis(1)),
        check: Some(
            "test -f \"$AUTO_HOME/second\" || { echo 'error: the first problem'; seq 1 3000; exit 1; }"
                .into(),
        ),
        ..ExecOptions::default()
    };
    let report = run(&ws, &cat, &flow, &base, &x).unwrap();
    assert!(report.ok, "{report:?}");
    let first = report.units[0].attempts[0].check.clone().unwrap();
    let size = first.size.unwrap();
    assert_eq!(size.lines, 3001);
    assert_eq!(
        first.first_failure.as_deref(),
        Some("line 1: error: the first problem")
    );
    let log = first.log.unwrap();
    assert!(log.contains(LOG_DIR), "{log}");
    // The retry was told the size, where the whole output is, and the
    // first failure (which the end of the output doesn't show).
    let prompts = fs::read_to_string(root.join("prompts.log")).unwrap();
    let retry = prompts.split("----").nth(1).unwrap();
    assert!(
        retry.contains(&size.text()) && retry.contains(&log),
        "{retry}"
    );
    assert!(retry.contains("error: the first problem"));
    // The unit passed: its saved output is gone, and the folder with it.
    assert!(!work.join(LOG_DIR).exists());
}

#[test]
fn output_sizes_read_like_a_person_would_say_them() {
    use report::OutputSize;
    let s = |bytes, lines| OutputSize { bytes, lines }.text();
    assert_eq!(s(900, 12), "900 bytes in 12 lines");
    assert_eq!(s(84 * 1024, 2100), "84 KB in 2,100 lines");
    assert_eq!(s(3 * 1024 * 1024, 1_234_567), "3.0 MB in 1,234,567 lines");
}

#[test]
fn a_check_that_searches_the_folder_never_finds_its_own_saved_output() {
    let (ws, root) = fixture(
        "check-log-scan",
        "cat > /dev/null; if [ -f \"$AUTO_HOME/once\" ]; then touch \"$AUTO_HOME/second\"; else touch \"$AUTO_HOME/once\"; fi; echo done",
    );
    let work = root.join("work");
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![work.join("a.md").display().to_string()],
        workdir: Some(work.clone()),
        ..Default::default()
    };
    // A long failure the first time; the second time it passes unless it
    // finds its own words in the folder (where the first one was saved).
    let x = ExecOptions {
        retries: Some(1),
        retry_delay: Some(Duration::from_millis(1)),
        check: Some(
            "if grep -rq needle-in-log .; then echo found-own-log; exit 1; fi; \
             test -f \"$AUTO_HOME/second\" || { echo needle-in-log; seq 1 3000; exit 1; }"
                .into(),
        ),
        ..ExecOptions::default()
    };
    let report = run(&ws, &cat, &flow, &base, &x).unwrap();
    assert!(report.ok, "{report:?}");
    assert!(report.units[0].attempts[0]
        .check
        .as_ref()
        .unwrap()
        .log
        .is_some());
}

#[test]
fn batch_refuses_a_check_option_that_names_one_file() {
    let (ws, root) = fixture("batch-check", "cat > /dev/null");
    fs::write(root.join("prompts/p.md"), "Do it to {{files}}").unwrap();
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![root.join("work/*.md").display().to_string()],
        ..Default::default()
    };
    let x = ExecOptions {
        each: true,
        batch: 2,
        check: Some("test -s {{path}}".into()),
        ..ExecOptions::default()
    };
    let err = run(&ws, &cat, &flow, &base, &x).unwrap_err().to_string();
    assert!(err.contains("--check"), "{err}");
}

#[test]
fn a_percent_sign_a_check_would_get_is_found() {
    let (ws, root) = fixture("percent", "cat > /dev/null");
    fs::write(root.join("work/100%_done.md"), "x").unwrap();
    let cat = Catalog::load(&ws);
    let plan_for = |name: &str| {
        let base = RunOptions {
            paths: vec![root.join("work").join(name).display().to_string()],
            ..Default::default()
        };
        compose::plan(&ws, &cat, cat.flow("f").unwrap(), &base).unwrap()
    };
    let odd = plan_for("100%_done.md");
    assert!(verify::percent_value("grep -q ok {{path}}", &odd).is_some());
    assert!(verify::percent_value("lint {{files}}", &odd).is_some());
    // Not substituted, or nothing odd: nothing to say.
    assert!(verify::percent_value("lint --all", &odd).is_none());
    assert!(verify::percent_value("grep -q ok {{path}}", &plan_for("a.md")).is_none());
}
