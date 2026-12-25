//! KAT through real chains: the stand-in agents are shell scripts. The
//! producer replies with a ```kat block; the consumer saves the prompt it
//! received, so the tests can read exactly what was delivered.

use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::config::{Config, CustomBrand};

/// The evidence the producer cites: a log in the work folder.
const LOG: &str = "boot ok\ncamera restarted\nalign_offset=37px after reinit\nframes dropped: 0\n";

/// A home whose work folder holds `app.log` and `target.md`, with:
/// - `investigate` (brand `producer`): replies with `packet.txt`'s text;
/// - `fix` (brand `consumer`): saves its prompt to `seen.txt`, edits its
///   target, and fails when `fail` exists (to break the chain on purpose).
fn fixture(name: &str, packet: &str) -> (Workspace, PathBuf) {
    let root = std::env::temp_dir().join(format!("auto-kat-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for d in ["flows", "prompts", "skills", "work"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    let work = root.join("work");
    fs::write(root.join("prompts/p.md"), "Work on {{path}}").unwrap();
    fs::write(work.join("target.md"), "todo\n").unwrap();
    fs::write(work.join("app.log"), LOG).unwrap();
    fs::write(root.join("packet.txt"), packet).unwrap();
    let r = root.display();
    let producer = format!("cat > /dev/null; cat '{r}/packet.txt'");
    let consumer =
        format!("cat > '{r}/seen.txt'; echo fixed >> '{r}/work/target.md'; test ! -e '{r}/fail'");
    let mut config = Config {
        default_brand: "consumer".into(),
        include_user_home: false,
        ..Config::default()
    };
    for (id, script) in [("producer", producer), ("consumer", consumer)] {
        config.custom_brands.push(CustomBrand {
            id: id.into(),
            binary: "sh".into(),
            args: vec!["-c".into(), script],
            version_args: vec![],
        });
    }
    // Both run in the work folder, so evidence paths are relative to it.
    let flows = [
        (
            "investigate",
            r#"{"prompts":["p"],"brand":"producer","workdir":"work","kat":true}"#,
        ),
        (
            "fix",
            r#"{"prompts":["p"],"brand":"consumer","workdir":"work","must_edit":true}"#,
        ),
    ];
    for (name, body) in flows {
        fs::write(root.join("flows").join(format!("{name}.json")), body).unwrap();
    }
    (
        Workspace {
            home: root.clone(),
            config,
        },
        root,
    )
}

/// A reply that ends with a packet holding `claims` (JSON array text).
fn reply(claims: &str) -> String {
    format!(
        "I looked into it.\n\n```kat\n{{\"summary\": \"Misalignment after restart.\", \"claims\": {claims}, \
         \"hypotheses\": [{{\"claim\": \"State is not reset\", \"test\": \"restart without reconnecting\"}}], \
         \"next_focus\": [{{\"path\": \"target.md\", \"why\": \"the fix goes here\"}}]}}\n```\n"
    )
}

const GOOD: &str = r#"[{"claim": "The offset is non-zero after reinit", "evidence": [{"path": "app.log", "exact": "align_offset=37px", "shows": "misaligned"}]}]"#;

fn run(ws: &Workspace, root: &Path, start: Start) -> Outcome {
    let cat = Catalog::load(ws);
    let chain = Chain::from_run(cat.flow("investigate").unwrap(), &["fix".to_string()]).unwrap();
    let args = FlowArgs {
        paths: vec![root.join("work/target.md").display().to_string()],
        json: true,
        ..FlowArgs::default()
    };
    execute(ws, &cat, &chain, &args, Origin::Cli, start).unwrap()
}

fn seen(root: &Path) -> String {
    fs::read_to_string(root.join("seen.txt")).unwrap_or_default()
}

fn links_of(ws: &Workspace, id: &str) -> Vec<ChainLink> {
    history::get(&ws.home, id).unwrap().chain
}

#[test]
fn a_link_that_edits_the_packet_folder_it_was_handed_fails() {
    // The packet's folder (in the run history) is handed over read-only; a
    // custom agent can't be stopped from writing there, so auto checks it.
    // Over the budget, so the packet is trimmed and its folder handed on.
    let long = |what: &str, i: usize| format!("{what} {i}: {}", "x".repeat(380));
    let packet = format!(
        "Done.\n\n```kat\n{}\n```\n",
        serde_json::json!({
            "summary": "Misalignment after restart.",
            "claims": serde_json::from_str::<serde_json::Value>(GOOD).unwrap(),
            "hypotheses": (1..=20).map(|i| long("hypothesis", i)).collect::<Vec<_>>(),
            "open_questions": (1..=20).map(|i| long("question", i)).collect::<Vec<_>>(),
        })
    );
    let (mut ws, root) = fixture("sealed-packet", &packet);
    let r = root.display();
    let vandal = format!(
        "cat > /dev/null; find '{r}' -name kat.json -path '*handover*' -exec sh -c 'echo x >> \"$1\"' _ {{}} \\; ; echo fixed >> '{r}/work/target.md'"
    );
    let consumer = ws
        .config
        .custom_brands
        .iter_mut()
        .find(|b| b.id == "consumer")
        .unwrap();
    consumer.args = vec!["-c".into(), vandal];
    let out = run(&ws, &root, Start::default());
    assert!(!out.ok);
    let err = out.error.unwrap_or_default();
    assert!(err.contains("read-only folder changed"), "{err}");
}

#[test]
fn checked_findings_reach_the_next_link() {
    let (ws, root) = fixture("deliver", &reply(GOOD));
    let out = run(&ws, &root, Start::default());
    assert!(out.ok, "{:?}", out.error);
    let prompt = seen(&root);
    assert!(
        prompt.contains("# Findings from the previous step (KAT)"),
        "{prompt}"
    );
    // auto, not the agent, worked out the line, and looked again: fresh.
    assert!(
        prompt.contains("app.log:3 [fresh]: \"align_offset=37px\""),
        "{prompt}"
    );
    assert!(prompt.contains("State is not reset (test: restart without reconnecting)"));
    assert!(prompt.contains("whether it proves the claim was not checked"));
    // The record says what the gate decided, and the packet is saved.
    let links = links_of(&ws, out.id.as_deref().unwrap());
    let rec = links[0].findings.as_ref().unwrap();
    assert_eq!((rec.verdict.as_str(), rec.claims), ("accepted", 1));
    assert!(Path::new(rec.file.as_ref().unwrap()).exists());
    // The producer link was told how to write findings; the consumer wasn't.
    assert!(!prompt.contains("# Findings for the next step (KAT)"));
}

#[test]
fn a_missing_packet_breaks_the_chain_at_the_producer() {
    let (ws, root) = fixture("missing", "I looked, but wrote no block.\n");
    let out = run(&ws, &root, Start::default());
    assert!(!out.ok);
    let error = out.error.unwrap_or_default();
    assert!(error.contains("findings refused (kat)"), "{error}");
    assert!(error.contains("no ```kat block"), "{error}");
    assert!(!root.join("seen.txt").exists(), "the consumer must not run");
    // The refusal is on the record, though the link failed.
    let links = links_of(&ws, out.id.as_deref().unwrap());
    assert_eq!(
        links[0].findings.as_ref().map(|f| f.verdict.as_str()),
        Some("refused")
    );
}

#[test]
fn unsupported_and_invented_claims_travel_as_hypotheses() {
    let claims = r#"[
        {"claim": "The offset is non-zero after reinit", "evidence": [{"path": "app.log", "exact": "align_offset=37px"}]},
        {"claim": "The driver crashed", "evidence": [{"path": "app.log", "exact": "kernel panic in uvc driver"}]},
        {"claim": "It is the firmware", "evidence": []}
    ]"#;
    let (ws, root) = fixture("demote", &reply(claims));
    let out = run(&ws, &root, Start::default());
    assert!(out.ok, "{:?}", out.error);
    let prompt = seen(&root);
    let hypotheses = &prompt[prompt.find("Hypotheses").unwrap()..];
    assert!(hypotheses.contains("- The driver crashed"), "{prompt}");
    assert!(hypotheses.contains("- It is the firmware"), "{prompt}");
    assert!(prompt.contains("demoted to a hypothesis: \"The driver crashed\""));
    let links = links_of(&ws, out.id.as_deref().unwrap());
    assert_eq!(links[0].findings.as_ref().unwrap().claims, 1);
}

#[test]
fn a_resume_delivers_the_held_findings_looked_at_again() {
    let (ws, root) = fixture("resume", &reply(GOOD));
    fs::write(root.join("fail"), "").unwrap();
    let first = run(&ws, &root, Start::default());
    assert!(!first.ok, "the consumer was made to fail");
    let id = first.id.unwrap();
    let links = links_of(&ws, &id);
    // Meanwhile the log grew (a running job keeps writing).
    fs::remove_file(root.join("fail")).unwrap();
    let log = root.join("work/app.log");
    fs::write(&log, format!("{LOG}frames dropped: 3\nframes dropped: 9\n")).unwrap();
    let start = Start {
        index: 1,
        input: Some(links[0].handover.iter().map(PathBuf::from).collect()),
        reused: links.clone(),
        resumed_from: Some(id.clone()),
        root: Some(id),
        recheck: false,
        rechecked_findings: None,
    };
    let again = run(&ws, &root, start);
    assert!(again.ok, "{:?}", again.error);
    // The resumed run keeps its own copy of the held packet.
    let new_id = again.id.clone().unwrap();
    let resumed_links = links_of(&ws, &new_id);
    let copy = resumed_links[0]
        .findings
        .as_ref()
        .unwrap()
        .file
        .clone()
        .unwrap();
    assert!(copy.contains(&new_id), "{copy}");
    let prompt = seen(&root);
    assert!(
        prompt.contains("app.log:3 [holds as of then; 2 newer lines since]"),
        "{prompt}"
    );
    // Then the quoted line itself changes: stale, said plainly.
    fs::write(&log, LOG.replace("37px", "0px")).unwrap();
    let file = links[0].findings.as_ref().unwrap().file.clone().unwrap();
    let text = crate::chain::findings::deliver(Path::new(&file)).unwrap();
    assert!(
        text.contains("[changed]") || text.contains("[stale, re-verify"),
        "{text}"
    );
}

#[test]
fn a_producer_cannot_cite_what_it_wrote_itself() {
    // The producer writes notes.md during its step and cites it.
    let (ws, root) = fixture("self", "");
    let r = root.display();
    let claims = r#"[{"claim": "The cause is found", "evidence": [{"path": "notes.md", "exact": "root cause: alignment"}]}]"#;
    fs::write(root.join("packet.txt"), reply(claims)).unwrap();
    let mut ws = ws;
    ws.config.custom_brands[0].args[1] = format!(
        "cat > /dev/null; echo 'root cause: alignment' > '{r}/work/notes.md'; cat '{r}/packet.txt'"
    );
    fs::write(
        root.join("flows/investigate.json"),
        r#"{"prompts":["p"],"brand":"producer","workdir":"work","kat":true,"outputs":["notes.md"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let chain = Chain::from_run(cat.flow("investigate").unwrap(), &["fix".to_string()]).unwrap();
    let args = FlowArgs {
        paths: vec![root.join("work/target.md").display().to_string()],
        json: true,
        ..FlowArgs::default()
    };
    let out = execute(&ws, &cat, &chain, &args, Origin::Cli, Start::default()).unwrap();
    // notes.md is handed over as a file; the claim citing it is demoted.
    let links = links_of(&ws, out.id.as_deref().unwrap());
    let rec = links[0].findings.as_ref().unwrap();
    assert_eq!(rec.claims, 0, "{rec:?}");
    assert!(
        rec.notes
            .iter()
            .any(|n| n.contains("written by this same step")),
        "{rec:?}"
    );
}

#[test]
fn a_dry_run_shows_where_findings_will_go() {
    let (ws, root) = fixture("predict", &reply(GOOD));
    let cat = Catalog::load(&ws);
    let chain = Chain::from_run(cat.flow("investigate").unwrap(), &["fix".to_string()]).unwrap();
    let flows = check::flows(&cat, &chain).unwrap();
    let args = FlowArgs {
        paths: vec![root.join("work/target.md").display().to_string()],
        ..FlowArgs::default()
    };
    let ahead = check::plan_ahead(&ws, &cat, &chain, &flows, &args, 0, &args.paths, false).unwrap();
    let producer = &ahead.plans[0].as_ref().unwrap().steps[0].request.prompt;
    let consumer = &ahead.plans[1].as_ref().unwrap().steps[0].request.prompt;
    assert!(producer.contains("# Findings for the next step (KAT)"));
    assert!(consumer.contains("Link 1's checked findings from investigate will be placed here"));
}

#[test]
fn the_last_link_is_never_asked_for_findings() {
    let (ws, _root) = fixture("last", &reply(GOOD));
    let cat = Catalog::load(&ws);
    // investigate (kat: true) as the LAST link: nobody would receive it.
    let chain = Chain::from_run(cat.flow("fix").unwrap(), &["investigate".to_string()]).unwrap();
    let flows = check::flows(&cat, &chain).unwrap();
    assert_eq!(findings::budget(&chain, &flows, 1), None);
    let chain = Chain::from_run(cat.flow("investigate").unwrap(), &["fix".to_string()]).unwrap();
    let flows = check::flows(&cat, &chain).unwrap();
    assert!(findings::budget(&chain, &flows, 0).is_some());
}

#[test]
fn a_forgotten_packet_is_retried_with_the_reason() {
    // The producer forgets its block on the first try, then writes it.
    let (mut ws, root) = fixture("retry", &reply(GOOD));
    let r = root.display();
    ws.config.custom_brands[0].args[1] = format!(
        "cat > '{r}/producer-prompt.txt'; if [ -e '{r}/tried' ]; then cat '{r}/packet.txt'; \
         else touch '{r}/tried'; echo 'done, no block'; fi"
    );
    fs::write(
        root.join("flows/investigate.json"),
        r#"{"prompts":["p"],"brand":"producer","workdir":"work","kat":true,"retries":1}"#,
    )
    .unwrap();
    let out = run(&ws, &root, Start::default());
    assert!(out.ok, "{:?}", out.error);
    let retry_prompt = fs::read_to_string(root.join("producer-prompt.txt")).unwrap();
    assert!(
        retry_prompt.contains("findings refused (kat): the final reply has no ```kat block"),
        "the retry is told what was wrong"
    );
    assert!(seen(&root).contains("app.log:3 [fresh]"));
}

/// Run `investigate` then `fix` on the whole work folder, the usual way a
/// project chain runs (`--path <project>`).
fn run_on_folder(ws: &Workspace, root: &Path) -> Outcome {
    let cat = Catalog::load(ws);
    let chain = Chain::from_run(cat.flow("investigate").unwrap(), &["fix".to_string()]).unwrap();
    let args = FlowArgs {
        paths: vec![root.join("work").display().to_string()],
        json: true,
        ..FlowArgs::default()
    };
    execute(ws, &cat, &chain, &args, Origin::Cli, Start::default()).unwrap()
}

#[test]
fn a_file_the_producer_wrote_inside_a_folder_target_cannot_back_its_claim() {
    let notes = r#"[{"claim": "The format is decided", "evidence": [{"path": "notes.md", "exact": "decided: use the v2 format"}]}]"#;
    let (mut ws, root) = fixture("foldertarget", &reply(notes));
    // This producer writes notes.md in the folder, then cites it.
    let r = root.display();
    ws.config.custom_brands[0].args[1] = format!(
        "cat > /dev/null; echo 'decided: use the v2 format' > '{r}/work/notes.md'; cat '{r}/packet.txt'"
    );
    let out = run_on_folder(&ws, &root);
    assert!(out.ok, "{:?}", out.error);
    let links = links_of(&ws, out.id.as_deref().unwrap());
    let rec = links[0].findings.as_ref().unwrap();
    assert_eq!(rec.claims, 0, "the self-cited claim is demoted");
    assert!(
        seen(&root).contains("written by this same step"),
        "{}",
        seen(&root)
    );
}

#[test]
fn evidence_in_a_read_only_folder_is_checked_not_refused() {
    let logs = std::env::temp_dir().join(format!("auto-kat-rologs-{}", std::process::id()));
    fs::create_dir_all(&logs).unwrap();
    fs::write(logs.join("run.txt"), "epoch 3: loss=nan at step 3000\n").unwrap();
    let claim = format!(
        r#"[{{"claim": "Loss went nan", "evidence": [{{"path": {}, "exact": "loss=nan at step 3000"}}]}}]"#,
        serde_json::to_string(&logs.join("run.txt").display().to_string()).unwrap()
    );
    let (ws, root) = fixture("readonly", &reply(&claim));
    fs::write(
        root.join("flows/investigate.json"),
        format!(
            r#"{{"prompts":["p"],"brand":"producer","workdir":"work","kat":true,"dirs":[{{"path":{},"read_only":true}}]}}"#,
            serde_json::to_string(&logs.display().to_string()).unwrap()
        ),
    )
    .unwrap();
    let out = run(&ws, &root, Start::default());
    assert!(out.ok, "{:?}", out.error);
    let links = links_of(&ws, out.id.as_deref().unwrap());
    let rec = links[0].findings.as_ref().unwrap();
    assert_eq!(rec.claims, 1, "{}", seen(&root));
    let _ = fs::remove_dir_all(&logs);
}

/// `auto resume <id> --recheck`, the way the command line does it (quiet).
fn recheck(ws: &Workspace, id: &str) -> anyhow::Result<()> {
    // Run where it is now (another test may move this process elsewhere).
    history::annotate(&ws.home, id, |r| r.cwd.clear());
    crate::resume::resume(
        ws,
        crate::resume::ResumeOptions {
            id: Some(id.to_string()),
            recheck: true,
            overrides: FlowArgs {
                json: true,
                ..FlowArgs::default()
            },
            ..Default::default()
        },
    )
}

/// The run that resumed `id`.
fn resumed_by(ws: &Workspace, id: &str) -> String {
    history::get(&ws.home, id).unwrap().resumed_by.unwrap()
}

#[test]
fn findings_wait_at_an_approval_gate_and_travel_after_recheck() {
    let (mut ws, root) = fixture("gate", &reply(GOOD));
    ws.save().unwrap(); // a resume loads the run's home again
    let approved = root.join("APPROVED");
    fs::write(
        root.join("flows/investigate.json"),
        format!(
            r#"{{"prompts":["p"],"brand":"producer","workdir":"work","kat":true,"check":"test -f '{}'"}}"#,
            approved.display()
        ),
    )
    .unwrap();
    // The gate (the flow's own check) holds: the link fails, its findings
    // kept.
    let first = run(&ws, &root, Start::default());
    assert!(!first.ok);
    let id = first.id.unwrap();
    let links = links_of(&ws, &id);
    assert_eq!(links[0].status, "failed");
    let kept = links[0].findings.clone().expect("the findings are kept");
    assert_eq!(kept.verdict, "accepted");
    assert!(seen(&root).is_empty(), "the next link didn't run");
    // Not approved yet: the recheck runs the check again, and fails.
    assert!(recheck(&ws, &id).is_err());
    assert!(seen(&root).is_empty());
    let again = resumed_by(&ws, &id);
    // A person approves; the recheck passes the gate without the agent,
    // and the next link gets the findings it made.
    fs::write(&approved, "").unwrap();
    recheck(&ws, &again).unwrap();
    let prompt = seen(&root);
    assert!(prompt.contains("app.log:3 [fresh]"), "{prompt}");
    let last = resumed_by(&ws, &again);
    let file = links_of(&ws, &last)[0]
        .findings
        .clone()
        .unwrap()
        .file
        .unwrap();
    assert!(file.contains(&last), "copied into the new run: {file}");
}

#[test]
fn a_recheck_never_carries_the_chain_past_refused_findings() {
    // The producer wrote no block at all: nothing was kept to check again.
    let (mut ws, root) = fixture("recheck-missing", "I looked, but wrote no block.\n");
    ws.save().unwrap();
    let first = run(&ws, &root, Start::default());
    assert!(!first.ok);
    let id = first.id.unwrap();
    assert_eq!(links_of(&ws, &id)[0].status, "failed");
    let error = format!("{:#}", recheck(&ws, &id).unwrap_err());
    assert!(error.contains("findings refused (kat)"), "{error}");
    assert!(error.contains("weren't kept"), "{error}");
    assert!(
        !root.join("seen.txt").exists(),
        "the next link must not run"
    );

    // The producer's block was refused (no summary); its raw block is kept.
    let refused = "Done.\n\n```kat\n{\"claims\": []}\n```\n";
    let (mut ws, root) = fixture("recheck-refused", refused);
    ws.save().unwrap();
    let first = run(&ws, &root, Start::default());
    assert!(!first.ok);
    let id = first.id.unwrap();
    let rec = links_of(&ws, &id)[0].findings.clone().unwrap();
    assert_eq!(rec.verdict, "refused");
    assert!(rec.raw.is_some(), "the refused block is kept");
    // Checked again as it is: still refused, and the chain stops there.
    assert!(recheck(&ws, &id).is_err());
    assert!(
        !root.join("seen.txt").exists(),
        "the next link must not run"
    );
    // A person fixes the block that run kept, by hand: the recheck gates it
    // again, and it travels.
    let again = resumed_by(&ws, &id);
    let rec = links_of(&ws, &again)[0].findings.clone().unwrap();
    assert_eq!(links_of(&ws, &again)[0].status, "broken");
    let raw = rec.raw.expect("the block is kept in the new run");
    assert!(raw.contains(&again), "{raw}");
    fs::write(&raw, crate::kat::extract(&reply(GOOD)).unwrap()).unwrap();
    recheck(&ws, &again).unwrap();
    assert!(seen(&root).contains("app.log:3 [fresh]"), "{}", seen(&root));
}

#[test]
fn a_recheck_refuses_a_link_whose_agent_failed() {
    // The agent itself failed (no reply at all): nothing to judge again.
    let (mut ws, root) = fixture("recheck-agent", "");
    ws.config.custom_brands[0].args[1] = "cat > /dev/null; exit 3".into();
    ws.save().unwrap();
    let first = run(&ws, &root, Start::default());
    assert!(!first.ok);
    let error = format!("{:#}", recheck(&ws, &first.id.unwrap()).unwrap_err());
    assert!(error.contains("resume without --recheck"), "{error}");
}

#[test]
fn what_the_budget_cut_stays_readable_by_the_next_link() {
    // 20 long hypotheses and 20 long open questions: over the 12 KB budget,
    // so hypotheses are cut from the end. The next link is told where the
    // whole packet is, and it holds what was cut.
    let long = |what: &str, i: usize| format!("{what} {i}: {}", "x".repeat(380));
    let hypotheses: Vec<String> = (1..=20).map(|i| long("hypothesis", i)).collect();
    let questions: Vec<String> = (1..=20).map(|i| long("question", i)).collect();
    let packet = format!(
        "Done.\n\n```kat\n{}\n```\n",
        serde_json::json!({
            "summary": "Misalignment after restart.",
            "claims": serde_json::from_str::<serde_json::Value>(GOOD).unwrap(),
            "hypotheses": hypotheses,
            "open_questions": questions,
        })
    );
    let (ws, root) = fixture("whole", &packet);
    let out = run(&ws, &root, Start::default());
    assert!(out.ok, "{:?}", out.error);
    let links = links_of(&ws, out.id.as_deref().unwrap());
    let rec = links[0].findings.as_ref().unwrap();
    assert_eq!(rec.verdict, "trimmed");
    let whole = Path::new(rec.file.as_ref().unwrap()).with_file_name("kat.whole.json");
    let kept = fs::read_to_string(&whole).unwrap();
    assert!(kept.contains("hypothesis 20:"), "{kept}");
    let prompt = seen(&root);
    // Cut from the list (the trim note names it, shortened).
    assert!(!prompt.contains("\n- hypothesis 20:"), "{prompt}");
    assert!(prompt.contains("\n- hypothesis 1:"), "{prompt}");
    assert!(
        prompt.contains("What was cut is still there: the whole packet is `"),
        "{prompt}"
    );
    assert!(prompt.contains("kat.whole.json"), "{prompt}");
    // ... in a folder the agent is given to read (and only read).
    let folder = whole.parent().unwrap().display().to_string();
    let listed = prompt.split("# Read-only folders").nth(1).unwrap_or("");
    assert!(listed.contains(&folder), "{prompt}");
    // The whole packet reads like any other (`auto kat show` takes it).
    let whole_packet: crate::kat::gate::Admitted = serde_json::from_str(&kept).unwrap();
    assert_eq!(whole_packet.hypotheses.len(), 20);
    // The budget still holds with the pointer in it (a little room is kept).
    let budget = rec.max_bytes;
    let block = prompt
        .split("# Findings from the previous step (KAT)")
        .nth(1)
        .unwrap();
    assert!(block.len() <= budget + 400, "{} > {budget}", block.len());
    // `auto kat show` prints exactly that section.
    let file = Path::new(rec.file.as_ref().unwrap());
    let saved: crate::kat::gate::Admitted =
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    let verdicts = crate::kat::fresh::look_all(&saved);
    let shown = crate::kat::command::next_link_text(file, &saved, &verdicts);
    assert!(prompt.contains(&shown), "{shown}\n---\n{prompt}");
}

#[test]
fn a_json_dry_run_gives_every_links_whole_prompt() {
    // For a launcher of its own (an agent's subagent, a script): the exact
    // prompts auto would send, as data, with no display framing to strip.
    let (ws, root) = fixture("dryjson", &reply(GOOD));
    let cat = Catalog::load(&ws);
    let chain = Chain::from_run(cat.flow("investigate").unwrap(), &["fix".to_string()]).unwrap();
    let flows = check::flows(&cat, &chain).unwrap();
    let args = FlowArgs {
        paths: vec![root.join("work/target.md").display().to_string()],
        check: Some("test -s {{path}}".into()),
        dry_run: true,
        json: true,
        ..FlowArgs::default()
    };
    let ahead = check::plan_ahead(&ws, &cat, &chain, &flows, &args, 0, &args.paths, false).unwrap();
    let v = output::dry_run_json(&ws, &chain, &flows, &ahead, &args).unwrap();
    assert_eq!(v["kind"], "dry_run_chain");
    let links = v["links"].as_array().unwrap();
    assert_eq!(links.len(), 2);
    let producer = links[0]["steps"][0]["prompt"].as_str().unwrap();
    assert!(producer.starts_with("Work on "), "{producer}");
    assert!(producer.contains("# Findings for the next step (KAT)"));
    assert_eq!(links[0]["kat"], 12 * 1024);
    let consumer = links[1]["steps"][0]["prompt"].as_str().unwrap();
    assert!(consumer.contains("will be placed here when the chain runs"));
    // The run's --check belongs to the last link, its placeholder filled in.
    assert!(links[0]["checks"].as_array().unwrap().is_empty());
    let check = links[1]["checks"][0].as_str().unwrap();
    assert!(
        check.starts_with("test -s ") && check.contains("target.md"),
        "{check}"
    );
    assert_eq!(links[1]["steps"][0]["command"]["program"], "sh");
}

/// Make the fixture's work folder a git repository with everything
/// committed, so auto can tell whether a link changed anything at all.
fn git_init(root: &Path) {
    let work = root.join("work");
    for args in [
        vec!["init", "-q"],
        vec!["add", "-A"],
        vec![
            "-c",
            "user.email=t@example.com",
            "-c",
            "user.name=t",
            "commit",
            "-q",
            "-m",
            "start",
        ],
    ] {
        let ok = std::process::Command::new("git")
            .args(&args)
            .current_dir(&work)
            .status()
            .unwrap();
        assert!(ok.success(), "git {args:?}");
    }
}

/// investigate (KAT) → <middle link> → fix, with `middle` the middle
/// agent's shell script; returns the fixer's prompt.
fn three_links(name: &str, middle: &str) -> (bool, String) {
    three_links_with(
        name,
        middle,
        r#"{"prompts":["p"],"brand":"middle","workdir":"work"}"#,
    )
}

/// `three_links` with the middle link's flow file given.
fn three_links_with(name: &str, middle: &str, flow: &str) -> (bool, String) {
    three_links_after(name, middle, flow, |_| {})
}

/// `three_links_with`, calling `setup` with the work folder once it is a
/// repository.
fn three_links_after(
    name: &str,
    middle: &str,
    flow: &str,
    setup: impl Fn(&Path),
) -> (bool, String) {
    let (mut ws, root) = fixture(name, &reply(GOOD));
    git_init(&root);
    setup(&root.join("work"));
    ws.config.custom_brands.push(CustomBrand {
        id: "middle".into(),
        binary: "sh".into(),
        args: vec!["-c".into(), middle.into()],
        version_args: vec![],
    });
    fs::write(root.join("flows/review.json"), flow).unwrap();
    let cat = Catalog::load(&ws);
    let chain = Chain::from_run(
        cat.flow("investigate").unwrap(),
        &["review".to_string(), "fix".to_string()],
    )
    .unwrap();
    let args = FlowArgs {
        paths: vec![root.join("work/target.md").display().to_string()],
        json: true,
        ..FlowArgs::default()
    };
    let out = execute(&ws, &cat, &chain, &args, Origin::Cli, Start::default()).unwrap();
    (out.ok, seen(&root))
}

#[test]
fn findings_pass_through_a_link_that_changed_nothing() {
    // investigate (KAT) → review (reads only, makes no packet) → fix: the
    // fixer still gets the investigator's findings, titled with their link.
    let (ok, prompt) = three_links("through", "cat > /dev/null; echo looked");
    assert!(ok);
    assert!(
        prompt.contains("# Findings from link 1, investigate (KAT)"),
        "{prompt}"
    );
    assert!(prompt.contains("the links since then changed none of their files"));
    assert!(prompt.contains("app.log:3 [fresh]"), "{prompt}");
}

#[test]
fn findings_stop_at_a_link_that_edited_files_outside_its_targets() {
    // The middle link's targets are target.md, but it rewrites app.log (the
    // evidence itself): the investigator's findings must not travel past it.
    let (_, prompt) = three_links(
        "edited",
        "cat > /dev/null; printf 'rewritten\\n' > app.log; echo done",
    );
    assert!(!prompt.contains("# Findings from link 1"), "{prompt}");
    assert!(!prompt.contains("changed none of their files"), "{prompt}");
}

#[test]
fn findings_stop_at_a_link_that_edited_an_uncommitted_file() {
    // notes.md was never committed: git lists it as `??` before and after
    // the middle link rewrites it, so only its content tells.
    let (_, prompt) = three_links_after(
        "untracked",
        "cat > /dev/null; printf 'rewritten\\n' > notes.md; echo done",
        r#"{"prompts":["p"],"brand":"middle","workdir":"work"}"#,
        |work| fs::write(work.join("notes.md"), "draft\n").unwrap(),
    );
    assert!(!prompt.contains("# Findings from link 1"), "{prompt}");
}

#[test]
fn findings_pass_a_link_that_wrote_only_its_declared_output() {
    // The reviewer writes review.md, its declared output, in the git tree:
    // that is its job, not a change to what the investigator looked at.
    let (_, prompt) = three_links_with(
        "output",
        "cat > /dev/null; printf 'looks right\\n' > review.md; echo reviewed",
        r#"{"prompts":["p"],"brand":"middle","workdir":"work","outputs":["review.md"]}"#,
    );
    assert!(
        prompt.contains("# Findings from link 1, investigate (KAT)"),
        "{prompt}"
    );
    assert!(prompt.contains("app.log:3 [fresh]"), "{prompt}");
}

#[test]
fn auto_leaves_out_only_paths_strictly_inside_the_repository() {
    let root = std::env::temp_dir().join(format!("auto-kat-inside-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("repo/sub")).unwrap();
    let repo = root.join("repo");
    assert_eq!(inside(&repo, &repo.join("sub")).as_deref(), Some("sub"));
    // Not written yet: placed by its nearest existing folder.
    assert_eq!(
        inside(&repo, &repo.join("sub/new/review.md")).as_deref(),
        Some("sub/new/review.md")
    );
    // The repository itself, or anything outside it, is never left out.
    assert_eq!(inside(&repo, &repo), None);
    assert_eq!(inside(&repo, &root), None);
    assert_eq!(inside(&repo, &root.join("elsewhere.md")), None);
}

#[test]
fn a_continuing_link_learns_every_demotion_even_from_a_trimmed_packet() {
    // Six claims whose quotes aren't in the log, and long open questions:
    // over the budget, so the gate folds its notes into one line in the
    // packet. The agent that goes on in the producer's conversation must
    // still learn which of its claims were demoted.
    let dir = std::env::temp_dir().join(format!("auto-kat-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("app.log"), LOG).unwrap();
    let mut claims = vec![serde_json::json!({"claim": "offset after reinit",
        "evidence": [{"path": "app.log", "exact": "align_offset=37px after reinit"}]})];
    for i in 1..=6 {
        claims.push(serde_json::json!({"claim": format!("invented claim {i}"),
            "evidence": [{"path": "app.log", "exact": format!("no such line number {i}")}]}));
    }
    let questions: Vec<String> = (1..=20)
        .map(|i| format!("question {i}: {}", "x".repeat(380)))
        .collect();
    let raw = serde_json::json!({"summary": "s", "claims": claims, "open_questions": questions})
        .to_string();
    let ctx = crate::kat::gate::GateCtx {
        roots: crate::kat::quote::Roots::new(&dir, &[]),
        max_bytes: 8000,
        ..Default::default()
    };
    let gated = crate::kat::gate::admit_whole(&raw, &ctx).unwrap();
    assert_eq!(gated.packet.verdict, "trimmed");
    assert!(
        gated
            .packet
            .notes
            .iter()
            .any(|n| n.contains("notes from the gate")),
        "{:?}",
        gated.packet.notes
    );
    let save = |name: &str, a: &crate::kat::gate::Admitted| {
        fs::write(dir.join(name), serde_json::to_string(a).unwrap()).unwrap();
    };
    save("kat.json", &gated.packet);
    save("kat.whole.json", gated.whole.as_ref().unwrap());
    let update = findings::deliver_update(&dir.join("kat.json")).unwrap();
    for i in 1..=6 {
        assert!(update.contains(&format!("invented claim {i}")), "{update}");
    }
    assert!(!update.contains("notes from the gate"), "{update}");
    assert!(!update.contains("before it was cut"), "{update}");
    let _ = fs::remove_dir_all(&dir);
}
