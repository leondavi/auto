//! Engine tests with real processes: stand-in agents are shell scripts.
use super::*;
use crate::config::{Config, CustomBrand};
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
    fn planned(&self, units: usize) {
        self.0.lock().unwrap().push(format!("planned {units}"));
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
        r.units[0].failure().contains("no target file was changed"),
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
    for check in ["test -s {{path}}", "test -s \"{{path}}\"", "ls {{files}}"] {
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
