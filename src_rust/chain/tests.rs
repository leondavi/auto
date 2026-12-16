//! Chains with real processes: the stand-in agents are shell scripts.

use std::fs;
use std::path::PathBuf;

use super::*;
use crate::config::{Config, CustomBrand};

/// A home with three stand-in agents: `make` writes `$AUTO_VAR_OUT`,
/// `edit` appends to every target, `blank` writes an empty `$AUTO_VAR_OUT`.
fn fixture(name: &str) -> (Workspace, PathBuf) {
    let root = std::env::temp_dir().join(format!("auto-chain-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for d in ["flows", "prompts", "skills", "work"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join("prompts/p.md"), "Work on {{path}}").unwrap();
    fs::write(root.join("work/notes.md"), "notes").unwrap();
    let mut config = Config {
        default_brand: "edit".into(),
        include_user_home: false,
        ..Config::default()
    };
    for (id, script) in [
        ("make", "cat > /dev/null; echo drafted > \"$AUTO_VAR_OUT\""),
        ("edit", "cat > /dev/null; printf '%s\\n' \"$AUTO_TARGETS\" | while read f; do echo edited >> \"$f\"; done"),
        ("blank", "cat > /dev/null; : > \"$AUTO_VAR_OUT\""),
    ] {
        config.custom_brands.push(CustomBrand {
            id: id.into(),
            binary: "sh".into(),
            args: vec!["-c".into(), script.into()],
            version_args: vec![],
        });
    }
    let flows = [
        (
            "draft",
            r#"{"prompts":["p"],"brand":"make","outputs":["{{out}}"],"vars":{"out":{"required":true}}}"#,
        ),
        (
            "draft_bad",
            r#"{"prompts":["p"],"brand":"blank","outputs":["{{out}}"],"vars":{"out":{"required":true}}}"#,
        ),
        ("polish", r#"{"prompts":["p"],"must_edit":true}"#),
    ];
    for (name, body) in flows {
        fs::write(root.join("flows").join(format!("{name}.json")), body).unwrap();
    }
    let ws = Workspace {
        home: root.clone(),
        config,
    };
    (ws, root)
}

fn args(root: &std::path::Path, out: &str) -> FlowArgs {
    FlowArgs {
        paths: vec![root.join("work/notes.md").display().to_string()],
        vars: vec![(
            "out".into(),
            root.join("work").join(out).display().to_string(),
        )],
        json: true, // quiet; the report goes to stdout
        ..FlowArgs::default()
    }
}

fn chain_of(cat: &Catalog, first: &str, then: &[&str]) -> Chain {
    let then: Vec<String> = then.iter().map(|s| s.to_string()).collect();
    Chain::from_run(cat.flow(first).unwrap(), &then).unwrap()
}

#[test]
fn an_intact_chain_hands_outputs_to_the_next_link() {
    let (ws, root) = fixture("intact");
    let cat = Catalog::load(&ws);
    let chain = chain_of(&cat, "draft", &["polish"]);
    let out = execute(
        &ws,
        &cat,
        &chain,
        &args(&root, "r.md"),
        Origin::Cli,
        Start::default(),
    )
    .unwrap();
    assert!(out.ok, "{:?}", out.error);
    // polish worked on draft's output, not on notes.md.
    assert_eq!(
        fs::read_to_string(root.join("work/r.md")).unwrap(),
        "drafted\nedited\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("work/notes.md")).unwrap(),
        "notes"
    );
}

#[test]
fn an_empty_handover_breaks_the_chain_before_the_next_link() {
    let (ws, root) = fixture("empty");
    let cat = Catalog::load(&ws);
    let chain = chain_of(&cat, "draft_bad", &["polish"]);
    let out = execute(
        &ws,
        &cat,
        &chain,
        &args(&root, "r.md"),
        Origin::Cli,
        Start::default(),
    )
    .unwrap();
    assert!(!out.ok);
    let why = out.error.unwrap();
    assert!(
        why.contains("broken at link 1 of 2") && why.contains("is empty"),
        "{why}"
    );
    // polish never ran.
    assert_eq!(fs::read_to_string(root.join("work/r.md")).unwrap(), "");
}

#[test]
fn a_failing_handover_check_breaks_the_chain() {
    let (ws, root) = fixture("check");
    fs::write(
        root.join("flows/report.json"),
        r#"{"chain":["draft",{"flow":"polish","check":"grep -q APPROVED {{files}}"}]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let chain = Chain::from_run(cat.flow("report").unwrap(), &[]).unwrap();
    let out = execute(
        &ws,
        &cat,
        &chain,
        &args(&root, "r.md"),
        Origin::Cli,
        Start::default(),
    )
    .unwrap();
    let why = out.error.unwrap();
    assert!(
        why.contains("link 2 of 2") && why.contains("handover check"),
        "{why}"
    );
}

#[test]
fn a_later_link_that_cannot_start_fails_before_anything_runs() {
    let (ws, root) = fixture("ahead");
    // link 2 needs a var nobody gives it.
    fs::write(
        root.join("flows/needy.json"),
        r#"{"prompts":["p"],"vars":{"lang":{"required":true}}}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let chain = chain_of(&cat, "draft", &["needy"]);
    let err = execute(
        &ws,
        &cat,
        &chain,
        &args(&root, "r.md"),
        Origin::Cli,
        Start::default(),
    )
    .unwrap_err();
    assert!(
        format!("{err:#}").contains("link 2 of 2 (needy) can't start"),
        "{err:#}"
    );
    assert!(!root.join("work/r.md").exists(), "link 1 must not have run");
}

#[test]
fn link_vars_win_and_typos_in_links_are_rejected() {
    let (ws, root) = fixture("vars");
    fs::write(
        root.join("flows/two.json"),
        r#"{"chain":["draft",{"flow":"draft","vars":{"out":"second.md"}}]}"#,
    )
    .unwrap();
    fs::write(
        root.join("flows/typo.json"),
        r#"{"chain":["draft",{"flow":"polish","chek":"true"}]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    assert!(
        cat.flow("typo").is_none(),
        "a misspelt link option must not load silently"
    );
    let spec = &cat.flow("two").unwrap().chain[1].spec();
    assert_eq!(spec.vars["out"], "second.md");
    let _ = root;
}

#[test]
fn chain_defaults_and_link_vars_are_filled_in_like_flow_defaults() {
    let (ws, root) = fixture("defaults");
    let flows = [
        (
            "draft_w",
            r#"{"prompts":["p"],"brand":"make","workdir":"work","outputs":["{{out}}"],"vars":{"out":{"required":true}}}"#,
        ),
        (
            "review_w",
            r#"{"prompts":["p"],"workdir":"work","outputs":["{{out}}"],"vars":{"out":{"required":true}}}"#,
        ),
        (
            "rep",
            r#"{"chain":["draft_w",{"flow":"review_w","vars":{"out":"{{path}}.review.md"}}],
                "vars":{"out":{"default":"{{cwd}}/r.md"},"dir":{"default":"reports","path":true}}}"#,
        ),
    ];
    for (name, body) in flows {
        fs::write(root.join("flows").join(format!("{name}.json")), body).unwrap();
    }
    let cat = Catalog::load(&ws);
    let chain = Chain::from_run(cat.flow("rep").unwrap(), &[]).unwrap();
    let mut a = FlowArgs {
        paths: vec![root.join("work/notes.md").display().to_string()],
        json: true,
        ..FlowArgs::default()
    };
    saved_defaults(&cat, &chain, &mut a).unwrap();
    assert!(
        a.vars.is_empty(),
        "defaults are not --var values: {:?}",
        a.vars
    );
    let links = check::flows(&cat, &chain).unwrap();
    let paths = a.paths.clone();
    let ahead = check::plan_ahead(&ws, &cat, &chain, &links, &a, 0, &paths, false).unwrap();
    let work = root.join("work");
    let first = ahead.plans[0].as_ref().unwrap();
    // `{{cwd}}` is the link's work folder.
    assert_eq!(first.vars["out"], work.join("r.md").display().to_string());
    assert_eq!(first.outputs, [work.join("r.md")]);
    // The chain's `"path": true` reaches the link: made absolute.
    let here = std::env::current_dir().unwrap();
    assert_eq!(
        first.vars["dir"],
        here.join("reports").display().to_string()
    );
    // The link's own var: `{{path}}` is what link 1 handed over.
    let second = ahead.plans[1].as_ref().unwrap();
    assert_eq!(second.outputs, [work.join("r.md.review.md")]);
    let said: Vec<&String> = ahead
        .warnings
        .iter()
        .chain(&first.warnings)
        .chain(&second.warnings)
        .collect();
    assert!(
        said.iter()
            .all(|w| !w.contains("{{") && !w.contains("--var")),
        "{said:?}"
    );

    // A real --var is used as written (a path keeps no placeholder).
    let mut given = FlowArgs {
        vars: vec![("out".into(), "{{cwd}}/x.md".into())],
        ..a.clone()
    };
    given.var_defaults.retain(|d| d.name != "out");
    let err = check::plan_ahead(&ws, &cat, &chain, &links, &given, 0, &paths, false)
        .err()
        .expect("a --var path with a placeholder is refused");
    assert!(
        format!("{err:#}").contains("a --var value is used as written"),
        "{err:#}"
    );

    // A resume fills the chain's defaults in again; a --var replaces one.
    let record = crate::history::RunRecord {
        meta: crate::history::RunMeta {
            var_defaults: a.var_defaults.clone(),
            ..Default::default()
        },
        ..Default::default()
    };
    let again = resume::options(&record, FlowArgs::default());
    assert_eq!(again.var_defaults, a.var_defaults);
    let replaced = resume::options(
        &record,
        FlowArgs {
            vars: vec![("out".into(), "o.md".into())],
            ..FlowArgs::default()
        },
    );
    assert!(replaced.var_defaults.iter().all(|d| d.name != "out"));

    // A link check's placeholder that nothing fills: said before the run.
    fs::write(
        root.join("flows/rc.json"),
        r#"{"chain":["polish",{"flow":"polish","check":"test -s {{nope}}"}]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let chain = Chain::from_run(cat.flow("rc").unwrap(), &[]).unwrap();
    let links = check::flows(&cat, &chain).unwrap();
    let ahead = check::plan_ahead(&ws, &cat, &chain, &links, &a, 0, &paths, false).unwrap();
    assert!(
        ahead
            .warnings
            .iter()
            .any(|w| w.starts_with("link 2 (polish)'s check has {{nope}}")),
        "{:?}",
        ahead.warnings
    );
}

#[test]
fn handed_over_paths_with_glob_characters_are_taken_literally() {
    let (ws, root) = fixture("glob");
    let cat = Catalog::load(&ws);
    let chain = chain_of(&cat, "draft", &["polish"]);
    let out = execute(
        &ws,
        &cat,
        &chain,
        &args(&root, "notes[v2].md"),
        Origin::Cli,
        Start::default(),
    )
    .unwrap();
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(
        fs::read_to_string(root.join("work/notes[v2].md")).unwrap(),
        "drafted\nedited\n"
    );
}
