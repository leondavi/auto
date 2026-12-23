//! Units, retries, fallback agents, declared outputs and in-place edits,
//! and why a failed unit failed.

use super::*;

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
