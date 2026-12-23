//! What the plan refuses or warns about before a run: placeholders left
//! in paths, the work folder, skill folders, unknown keys, and `--batch`.

use super::*;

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
