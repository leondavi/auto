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

/// Resume `id` the way `auto resume <id> [--note …]` does (quiet).
fn resume_run(ws: &Workspace, id: &str, note: Option<&str>) -> Result<()> {
    crate::resume::resume(
        ws,
        crate::resume::ResumeOptions {
            id: Some(id.to_string()),
            overrides: FlowArgs {
                note: note.map(String::from),
                json: true,
                ..FlowArgs::default()
            },
            ..Default::default()
        },
    )
}

#[test]
fn a_chain_killed_during_its_first_link_resumes_on_its_path() {
    let (mut ws, root) = fixture("killed");
    ws.save().unwrap(); // a resume loads the run's home again
    let notes = root.join("work/notes.md").display().to_string();
    let out = root.join("work/r.md").display().to_string();
    // What a chain killed while link 1 ran leaves: still "running", its
    // process gone, link 1 running with nothing recorded but `--path`.
    let now = history::now_ms();
    let id = history::new_id(now);
    let link = |flow: &str, status: &str| ChainLink {
        flow: flow.into(),
        status: status.into(),
        ..ChainLink::default()
    };
    let killed = RunRecord {
        id: id.clone(),
        kind: "chain".into(),
        flow: "draft → polish".into(),
        status: Some(history::Status::Running),
        pid: Some(u32::MAX - 1),
        started_at: now,
        updated_at: now,
        home: root.display().to_string(),
        meta: RunMeta {
            paths: vec![notes.clone()],
            vars: vec![("out".into(), out.clone())],
            ..RunMeta::default()
        },
        units_total: 2,
        chain: vec![link("draft", "running"), link("polish", "pending")],
        ..RunRecord::default()
    };
    let dir = history::runs_dir(&ws.home);
    fs::create_dir_all(&dir).unwrap();
    assert!(history::write_atomic(
        &dir.join(format!("{id}.json")),
        &killed
    ));
    resume_run(&ws, &id, None).unwrap();
    assert_eq!(fs::read_to_string(&out).unwrap(), "drafted\nedited\n");
    let new_id = history::get(&ws.home, &id).unwrap().resumed_by.unwrap();
    let new = history::get(&ws.home, &new_id).unwrap();
    assert_eq!(new.status, Some(history::Status::Done));
    assert_eq!(new.chain[0].inputs, [notes]);
}

#[test]
fn a_link_records_what_it_received_before_its_agent_starts() {
    let (mut ws, root) = fixture("early");
    // `make` copies the history while it works (after the record writer's
    // next write), as if the chain were killed right then.
    let runs = history::runs_dir(&ws.home);
    let snap = root.join("snap");
    fs::create_dir_all(&snap).unwrap();
    ws.config.custom_brands[0].args[1] = format!(
        "cat > /dev/null; sleep 2; cp '{}'/*.json '{}'; echo drafted > \"$AUTO_VAR_OUT\"",
        runs.display(),
        snap.display()
    );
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
    let during: RunRecord = serde_json::from_str(
        &fs::read_to_string(snap.join(format!("{}.json", out.id.unwrap()))).unwrap(),
    )
    .unwrap();
    assert_eq!(during.chain[0].status, "running");
    assert_eq!(
        during.chain[0].inputs,
        [root.join("work/notes.md").display().to_string()]
    );
    assert!(during.chain[0].run_id.is_some());
}

#[test]
fn a_chain_whose_first_links_first_step_failed_resumes() {
    let (mut ws, root) = fixture("seq");
    // `step` fails the first of two prompts until `ok1` exists.
    let r = root.display();
    ws.config.custom_brands.push(CustomBrand {
        id: "step".into(),
        binary: "sh".into(),
        args: vec![
            "-c".into(),
            format!("p=$(cat); case \"$p\" in *STEPONE*) test -e '{r}/ok1' || exit 1;; esac; printf '%s\\n' \"$AUTO_TARGETS\" | while read f; do echo edited >> \"$f\"; done"),
        ],
        version_args: vec![],
    });
    ws.save().unwrap();
    fs::write(root.join("prompts/one.md"), "STEPONE {{path}}").unwrap();
    fs::write(
        root.join("flows/seq.json"),
        r#"{"prompts":["one","p"],"brand":"step"}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let chain = chain_of(&cat, "seq", &["polish"]);
    let args = FlowArgs {
        paths: vec![root.join("work/notes.md").display().to_string()],
        json: true,
        ..FlowArgs::default()
    };
    let first = execute(&ws, &cat, &chain, &args, Origin::Cli, Start::default()).unwrap();
    let why = first.error.unwrap();
    assert!(why.contains("broken at link 1 of 2"), "{why}");
    let id = first.id.unwrap();
    history::annotate(&ws.home, &id, |r| r.cwd.clear());
    fs::write(root.join("ok1"), "").unwrap();
    resume_run(&ws, &id, None).unwrap();
    let new_id = history::get(&ws.home, &id).unwrap().resumed_by.unwrap();
    let new = history::get(&ws.home, &new_id).unwrap();
    assert_eq!(new.status, Some(history::Status::Done));
    assert_eq!(
        new.chain[0].inputs,
        [root.join("work/notes.md").display().to_string()]
    );
}

#[test]
fn a_resume_note_reaches_the_link_the_resume_starts_at() {
    let (mut ws, root) = fixture("note");
    // `keep` saves its prompt, edits its targets, and fails while `fail`
    // exists.
    let r = root.display();
    ws.config.custom_brands.push(CustomBrand {
        id: "keep".into(),
        binary: "sh".into(),
        args: vec![
            "-c".into(),
            format!("cat > '{r}/seen.txt'; printf '%s\\n' \"$AUTO_TARGETS\" | while read f; do echo edited >> \"$f\"; done; test ! -e '{r}/fail'"),
        ],
        version_args: vec![],
    });
    ws.save().unwrap();
    fs::write(
        root.join("flows/review.json"),
        r#"{"prompts":["p"],"brand":"keep","must_edit":true}"#,
    )
    .unwrap();
    fs::write(
        root.join("flows/report.json"),
        r#"{"chain":["draft","review"],"live_notes":false}"#,
    )
    .unwrap();
    fs::write(root.join("fail"), "").unwrap();
    let cat = Catalog::load(&ws);
    let chain = Chain::from_run(cat.flow("report").unwrap(), &[]).unwrap();
    let first = execute(
        &ws,
        &cat,
        &chain,
        &args(&root, "r.md"),
        Origin::Cli,
        Start::default(),
    )
    .unwrap();
    let why = first.error.unwrap();
    assert!(why.contains("broken at link 2 of 2"), "{why}");
    let id = first.id.unwrap();
    // Run where it is now (another test may move this process elsewhere).
    history::annotate(&ws.home, &id, |r| r.cwd.clear());
    fs::remove_file(root.join("fail")).unwrap();
    resume_run(&ws, &id, Some("use the fixture")).unwrap();
    let prompt = fs::read_to_string(root.join("seen.txt")).unwrap();
    assert!(
        prompt.contains("When resuming: use the fixture"),
        "{prompt}"
    );
    // The resumed run still knows its saved chain flow (and so keeps its
    // `live_notes: false`).
    let new_id = history::get(&ws.home, &id).unwrap().resumed_by.unwrap();
    let new = history::get(&ws.home, &new_id).unwrap();
    assert_eq!(new.meta.saved_chain.as_deref(), Some("report"));
    assert_eq!(new.status, Some(history::Status::Done));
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

/// A home whose "claude" is a stand-in script that logs each call's
/// arguments and prompt and answers like Claude Code's JSON output.
#[cfg(unix)]
fn claude_fixture(name: &str, chain: &str) -> (Workspace, PathBuf) {
    let (mut ws, root) = fixture(name);
    let script = root.join("claude.sh");
    fs::write(
        &script,
        format!(
            r#"#!/bin/sh
echo "$*" >> "{r}/calls.log"
n=$(wc -l < "{r}/calls.log" | tr -d ' ')
cat > "{r}/prompt-$n"
echo "${{CLAUDE_CODE_PROMPT_CACHE_TTL:-unset}}" > "{r}/ttl-$n"
[ "$n" = 2 ] && [ -f "{r}/fail2" ] && exit 1
id=""; prev=""
for a in "$@"; do [ "$prev" = "--session-id" ] && id="$a"; prev="$a"; done
res='"done"'; [ -f "{r}/result-$n" ] && res=$(cat "{r}/result-$n")
printf '{{"type":"result","subtype":"success","is_error":false,"result":%s,"session_id":"%s","total_cost_usd":0.01}}\n' "$res" "$id"
"#,
            r = root.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    ws.config.brands.insert(
        "claude".into(),
        crate::config::BrandSettings {
            binary: Some(script.display().to_string()),
            ..Default::default()
        },
    );
    ws.config.default_brand = "claude".into();
    fs::write(
        root.join("flows/look.json"),
        r#"{"prompts":["p"],"tools":["read"]}"#,
    )
    .unwrap();
    fs::write(
        root.join("flows/fix.json"),
        r#"{"prompts":["p"],"tools":["read","edit"]}"#,
    )
    .unwrap();
    fs::write(root.join("flows/pair.json"), chain).unwrap();
    (ws, root)
}

#[cfg(unix)]
fn run_pair(ws: &Workspace, root: &std::path::Path) -> Outcome {
    let cat = Catalog::load(ws);
    let chain = Chain::from_run(cat.flow("pair").unwrap(), &[]).unwrap();
    let args = FlowArgs {
        paths: vec![root.join("work/notes.md").display().to_string()],
        json: true,
        ..FlowArgs::default()
    };
    execute(ws, &cat, &chain, &args, Origin::Cli, Start::default()).unwrap()
}

#[cfg(unix)]
#[test]
fn a_continue_link_goes_on_in_the_previous_link_s_conversation() {
    let (ws, root) = claude_fixture(
        "continue",
        r#"{"chain":["look",{"flow":"fix","session":"continue"}]}"#,
    );
    let out = run_pair(&ws, &root);
    assert!(out.ok, "{:?}", out.error);
    let calls = fs::read_to_string(root.join("calls.log")).unwrap();
    let calls: Vec<&str> = calls.lines().collect();
    assert_eq!(calls.len(), 2, "{calls:?}");
    // Link 1 starts a conversation with an id auto chose...
    let words: Vec<&str> = calls[0].split(' ').collect();
    let at = words.iter().position(|w| *w == "--session-id").unwrap();
    let first = words[at + 1];
    // ...and link 2 forks it, with the same tools (only "edit" differs).
    assert!(
        calls[1].contains(&format!("--resume {first} --fork-session --session-id")),
        "{}",
        calls[1]
    );
    let tools = |c: &str| {
        c.split("--tools ")
            .nth(1)
            .map(|t| t.split(' ').next().unwrap().to_string())
    };
    assert_eq!(tools(calls[0]), tools(calls[1]));
    // Its prompt says a new task starts in the same conversation.
    let prompt = fs::read_to_string(root.join("prompt-2")).unwrap();
    assert!(prompt.starts_with(crate::compose::CONTINUED), "{prompt}");
    // Every Claude step asks for the 5-minute cache, unless the person chose.
    if std::env::var_os("CLAUDE_CODE_PROMPT_CACHE_TTL").is_none() {
        for n in 1..=2 {
            let ttl = fs::read_to_string(root.join(format!("ttl-{n}"))).unwrap();
            assert_eq!(ttl.trim(), "5m");
        }
    }
    // The chain's record says so.
    let record = history::get(&ws.home, out.id.as_deref().unwrap()).unwrap();
    assert!(!record.chain[0].continued && record.chain[1].continued);
    // What the conversation already holds isn't sent again: the failure
    // line shrinks to a reminder, and so do the sections link 1 had.
    let first = fs::read_to_string(root.join("prompt-1")).unwrap();
    assert!(first.contains("don't add that line"), "{first}");
    assert!(!prompt.contains("don't add that line"), "{prompt}");
    assert!(
        prompt.contains("As before: if you could not complete this task, end your reply with a final line `AUTO_FAILED: <short reason>`."),
        "{prompt}"
    );
    for section in ["# Large files", "# Shell commands", "# Live notes"] {
        if first.contains(section) {
            assert!(!prompt.contains(section), "{section} again: {prompt}");
        }
    }
    if first.contains("# Large files") {
        assert!(
            prompt.contains("large-file list from your previous task"),
            "{prompt}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_continue_link_gets_only_what_the_check_changed_in_its_findings() {
    let (ws, root) = claude_fixture(
        "continue-kat",
        r#"{"chain":["look_kat",{"flow":"fix_kat","session":"continue"}]}"#,
    );
    fs::write(
        root.join("flows/look_kat.json"),
        r#"{"prompts":["p"],"tools":["read"],"workdir":"work","kat":true}"#,
    )
    .unwrap();
    fs::write(
        root.join("flows/fix_kat.json"),
        r#"{"prompts":["p"],"tools":["read","edit"],"workdir":"work","retries":1}"#,
    )
    .unwrap();
    fs::write(
        root.join("work/app.log"),
        "boot ok\nalign_offset=37px after reinit\n",
    )
    .unwrap();
    let reply = "Looked.\n\n```kat\n{\"summary\": \"Misaligned.\", \"claims\": [\
        {\"claim\": \"The offset is wrong\", \"evidence\": [{\"path\": \"app.log\", \"exact\": \"align_offset=37px\"}]},\
        {\"claim\": \"An invented claim\", \"evidence\": [{\"path\": \"app.log\", \"exact\": \"align_offset=99px\"}]}]}\n```\n";
    fs::write(root.join("result-1"), serde_json::to_string(reply).unwrap()).unwrap();
    // Link 2's continued attempt crashes, so its retry starts over.
    fs::write(root.join("fail2"), "").unwrap();
    let out = run_pair(&ws, &root);
    assert!(out.ok, "{:?}", out.error);
    let continued = fs::read_to_string(root.join("prompt-2")).unwrap();
    assert!(
        continued.starts_with(crate::compose::CONTINUED),
        "{continued}"
    );
    // Into the conversation that ends with the block: only the change.
    assert!(
        continued.contains("# Your findings, checked (KAT)"),
        "{continued}"
    );
    assert!(
        continued.contains("demoted to a hypothesis: \"An invented claim\""),
        "{continued}"
    );
    assert!(
        !continued.contains("# Findings from the previous step (KAT)"),
        "{continued}"
    );
    // A new conversation (the retry) gets the whole packet.
    let fresh = fs::read_to_string(root.join("prompt-3")).unwrap();
    assert!(
        fresh.contains("# Findings from the previous step (KAT)"),
        "{fresh}"
    );
    assert!(fresh.contains("The offset is wrong"), "{fresh}");
    assert!(!fresh.contains("# Your findings, checked (KAT)"), "{fresh}");
}

#[cfg(unix)]
#[test]
fn a_continue_link_on_another_model_starts_a_new_conversation() {
    let (ws, root) = claude_fixture(
        "continue-model",
        r#"{"chain":["look",{"flow":"fix","session":"continue","model":"haiku"}]}"#,
    );
    let out = run_pair(&ws, &root);
    assert!(out.ok, "{:?}", out.error);
    let calls = fs::read_to_string(root.join("calls.log")).unwrap();
    let second = calls.lines().nth(1).unwrap();
    assert!(!second.contains("--resume"), "{second}");
    let prompt = fs::read_to_string(root.join("prompt-2")).unwrap();
    assert!(!prompt.starts_with(crate::compose::CONTINUED));
    let record = history::get(&ws.home, out.id.as_deref().unwrap()).unwrap();
    assert!(!record.chain[1].continued);
}

#[cfg(unix)]
#[test]
fn a_continue_link_s_fresh_retry_gets_its_own_prompt() {
    let (ws, root) = claude_fixture(
        "continue-retry",
        r#"{"chain":["look",{"flow":"fix_again","session":"continue"}]}"#,
    );
    fs::write(
        root.join("flows/fix_again.json"),
        r#"{"prompts":["p"],"tools":["read","edit"],"retries":1}"#,
    )
    .unwrap();
    // Link 2's first attempt (the continued one) crashes: its retry starts
    // a new conversation, so it must not be told it already has the work.
    fs::write(root.join("fail2"), "").unwrap();
    let out = run_pair(&ws, &root);
    assert!(out.ok, "{:?}", out.error);
    let calls = fs::read_to_string(root.join("calls.log")).unwrap();
    let calls: Vec<&str> = calls.lines().collect();
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert!(calls[1].contains("--resume") && !calls[2].contains("--resume"));
    assert!(fs::read_to_string(root.join("prompt-2"))
        .unwrap()
        .starts_with(crate::compose::CONTINUED));
    assert!(!fs::read_to_string(root.join("prompt-3"))
        .unwrap()
        .starts_with(crate::compose::CONTINUED));
}

#[test]
fn the_chains_check_judges_what_the_last_link_hands_over() {
    // polish edits notes.md, then draft writes r.md: the chain's --check
    // must see r.md (what the chain produced), not notes.md (its input).
    let (ws, root) = fixture("final-check");
    let cat = Catalog::load(&ws);
    let chain = chain_of(&cat, "polish", &["draft"]);
    let args = FlowArgs {
        check: Some("grep -q drafted {{path}} && test \"$AUTO_TARGETS\" = {{files}}".into()),
        ..args(&root, "r.md")
    };
    let out = execute(&ws, &cat, &chain, &args, Origin::Cli, Start::default()).unwrap();
    assert!(out.ok, "{:?}", out.error);
    let links = history::get(&ws.home, out.id.as_deref().unwrap())
        .unwrap()
        .chain;
    assert_eq!(links[1].check_ok, Some(true));
    // A failing chain check refuses the handover (it doesn't fail the
    // flow): broken, so `auto resume --recheck` can judge a fix by hand.
    let args = FlowArgs {
        check: Some("grep -q approved {{path}}".into()),
        ..args.clone()
    };
    let out = execute(&ws, &cat, &chain, &args, Origin::Cli, Start::default()).unwrap();
    assert!(!out.ok);
    let why = out.error.unwrap();
    assert!(why.contains("handover check `grep -q approved"), "{why}");
    assert!(why.contains("r.md"), "{why}");
    let links = history::get(&ws.home, out.id.as_deref().unwrap())
        .unwrap()
        .chain;
    assert_eq!(links[1].status, "broken");
}

/// A chain `draft → review` whose `review` link edits `r.md` in place and
/// fails while `<root>/fail` exists; run once, so it is broken at link 2.
/// Returns the home, its root and the broken run's id.
fn broken_review(name: &str) -> (Workspace, PathBuf, String) {
    let (mut ws, root) = fixture(name);
    let r = root.display();
    ws.config.custom_brands.push(CustomBrand {
        id: "keep".into(),
        binary: "sh".into(),
        args: vec![
            "-c".into(),
            format!("cat > /dev/null; printf '%s\\n' \"$AUTO_TARGETS\" | while read f; do echo edited >> \"$f\"; done; test ! -e '{r}/fail'"),
        ],
        version_args: vec![],
    });
    ws.save().unwrap();
    fs::write(
        root.join("flows/review.json"),
        r#"{"prompts":["p"],"brand":"keep","must_edit":true}"#,
    )
    .unwrap();
    fs::write(root.join("fail"), "").unwrap();
    let cat = Catalog::load(&ws);
    let chain = chain_of(&cat, "draft", &["review"]);
    let first = execute(
        &ws,
        &cat,
        &chain,
        &args(&root, "r.md"),
        Origin::Cli,
        Start::default(),
    )
    .unwrap();
    assert!(!first.ok);
    let id = first.id.unwrap();
    // Run where it is now (another test may move this process elsewhere).
    history::annotate(&ws.home, &id, |r| r.cwd.clear());
    (ws, root, id)
}

#[test]
fn a_resume_it_would_refuse_touches_no_file() {
    let (ws, root, id) = broken_review("refuse-early");
    let out = root.join("work/r.md");
    assert_eq!(fs::read_to_string(&out).unwrap(), "drafted\nedited\n");
    // --raise-cost without a cap anywhere: refused before the restore.
    let err = crate::resume::resume(
        &ws,
        crate::resume::ResumeOptions {
            id: Some(id.clone()),
            overrides: FlowArgs {
                raise_cost: Some(1.0),
                json: true,
                ..FlowArgs::default()
            },
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(format!("{err:#}").contains("--raise-cost"), "{err:#}");
    assert_eq!(
        fs::read_to_string(&out).unwrap(),
        "drafted\nedited\n",
        "the link's input was restored though the resume was refused"
    );
    assert!(history::get(&ws.home, &id).unwrap().resumed_by.is_none());
}

#[test]
fn a_second_resume_restores_from_its_own_copy() {
    let (ws, root, first) = broken_review("restore-twice");
    let out = root.join("work/r.md");
    // The first resume restores r.md, review edits it and fails again.
    assert!(resume_run(&ws, &first, None).is_err());
    let second = history::get(&ws.home, &first).unwrap().resumed_by.unwrap();
    history::annotate(&ws.home, &second, |r| r.cwd.clear());
    assert_eq!(fs::read_to_string(&out).unwrap(), "drafted\nedited\n");
    // The first run's history folder goes (pruned, say).
    let old = history::runs_dir(&ws.home).join(format!("{first}{}", history::SNAPSHOT_SUFFIX));
    fs::remove_dir_all(&old).unwrap();
    // The second resume still restores what link 1 handed over.
    fs::remove_file(root.join("fail")).unwrap();
    resume_run(&ws, &second, None).unwrap();
    assert_eq!(fs::read_to_string(&out).unwrap(), "drafted\nedited\n");
    let snapshot = history::get(&ws.home, &second).unwrap().chain[0]
        .snapshot
        .clone()
        .unwrap();
    assert!(snapshot.contains(&second), "{snapshot}");
}

/// The cost cap each Claude step was given (`--max-budget-usd`), in order.
#[cfg(unix)]
fn step_caps(root: &std::path::Path) -> Vec<Option<String>> {
    fs::read_to_string(root.join("calls.log"))
        .unwrap()
        .lines()
        .map(|l| {
            l.split("--max-budget-usd ")
                .nth(1)
                .map(|c| c.split(' ').next().unwrap_or_default().to_string())
        })
        .collect()
}

#[cfg(unix)]
#[test]
fn each_link_keeps_its_own_cost_cap() {
    let (ws, root) = claude_fixture("link-caps", r#"{"chain":["cheap","dear"]}"#);
    fs::write(
        root.join("flows/cheap.json"),
        r#"{"prompts":["p"],"tools":["read"],"max_cost":0.5}"#,
    )
    .unwrap();
    fs::write(
        root.join("flows/dear.json"),
        r#"{"prompts":["p"],"tools":["read"],"max_cost":5}"#,
    )
    .unwrap();
    // No chain cap: each link has its own, not the smallest one's.
    let out = run_pair(&ws, &root);
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(
        step_caps(&root),
        [Some("0.5000".to_string()), Some("5.0000".to_string())]
    );
    // A chain cap: a link's own cap, but never more than what is left of it.
    fs::remove_file(root.join("calls.log")).unwrap();
    let cat = Catalog::load(&ws);
    let chain = Chain::from_run(cat.flow("pair").unwrap(), &[]).unwrap();
    let args = FlowArgs {
        paths: vec![root.join("work/notes.md").display().to_string()],
        max_cost: Some(1.0),
        json: true,
        ..FlowArgs::default()
    };
    let out = execute(&ws, &cat, &chain, &args, Origin::Cli, Start::default()).unwrap();
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(
        step_caps(&root),
        [Some("0.5000".to_string()), Some("0.9900".to_string())]
    );
    // A link without a cap: the chain has none either, and that link runs
    // uncapped, as it would on its own.
    fs::write(
        root.join("flows/dear.json"),
        r#"{"prompts":["p"],"tools":["read"]}"#,
    )
    .unwrap();
    fs::remove_file(root.join("calls.log")).unwrap();
    let out = run_pair(&ws, &root);
    assert!(out.ok, "{:?}", out.error);
    assert_eq!(step_caps(&root), [Some("0.5000".to_string()), None]);
}
