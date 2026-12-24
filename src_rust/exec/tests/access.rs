//! Which folders an agent is given: targets and outputs outside the work
//! folder, named `dirs`, path variables, and the folders never shared.

use super::*;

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
fn more_targets_than_the_prompt_lists_are_all_in_the_file() {
    let (ws, root) = fixture("fiftyone", "cat > /dev/null");
    let cat = Catalog::load(&ws);
    let paths = |n: usize| -> Vec<String> {
        (0..n)
            .map(|i| root.join(format!("work/{i}.md")).display().to_string())
            .collect()
    };
    let env_of = |n: usize| {
        let base = RunOptions {
            paths: paths(n),
            ..Default::default()
        };
        let plan = compose::plan(&ws, &cat, cat.flow("f").unwrap(), &base).unwrap();
        let scratch = Scratch::new().unwrap();
        let env = env_for(&plan, Some(&scratch));
        env.iter()
            .find(|(k, _)| k == "AUTO_TARGETS_FILE")
            .map(|(_, f)| fs::read_to_string(f).unwrap().lines().count())
    };
    assert_eq!(env_of(compose::PROMPT_TARGETS_MAX), None);
    assert_eq!(env_of(compose::PROMPT_TARGETS_MAX + 1), Some(51));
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
