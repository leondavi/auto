//! Read-only folders: enforced where the agent's CLI can, checked after
//! each step everywhere, and contradictions refused before the run.

use super::*;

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
fn with_jobs_a_changed_read_only_folder_may_be_another_units_doing() {
    let (ws, root) = fixture(
        "ro-jobs",
        "cat > /dev/null; echo more >> ../ref/data.md; echo done",
    );
    fs::create_dir_all(root.join("ref")).unwrap();
    fs::write(root.join("ref/data.md"), "facts\n").unwrap();
    fs::write(
        root.join("flows/r.json"),
        r#"{"prompts":["p"],"workdir":"work","dirs":[{"path":"../ref","read_only":true}]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/*.md").display().to_string()],
        ..Default::default()
    };
    let x = ExecOptions {
        each: true,
        jobs: 2,
        ..retrying()
    };
    let r = run(&ws, &cat, cat.flow("r").unwrap(), &base, &x).unwrap();
    assert!(!r.ok);
    let error = r.units[0].attempts[0].error.as_deref().unwrap();
    assert!(error.starts_with("read-only folder changed:"), "{error}");
    assert!(
        error.contains("another unit running at the same time"),
        "{error}"
    );
}
