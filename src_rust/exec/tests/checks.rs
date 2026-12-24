//! `--check` and the flow's own check: placeholders filled safely, the
//! order they run in, and long output saved for the retry.

use super::*;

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
    // The lines after it go with it (at most ten).
    assert_eq!(
        first.failure_context.as_deref(),
        Some("1\n2\n3\n4\n5\n6\n7\n8\n9\n10")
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
    assert!(
        retry.contains("The lines after it:\n\n```\n1\n2\n"),
        "{retry}"
    );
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
