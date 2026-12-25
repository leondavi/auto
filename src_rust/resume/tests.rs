//! Tests for `auto resume`: which run, which units, and what they're told.
//! (End-to-end runs with the real binary are in `tests/resume.rs`.)

use super::units::{self, Before};
use super::*;
use crate::catalog::Flow;
use crate::history::{Live, RunMeta};
use serde_json::json;

fn flow() -> Flow {
    serde_json::from_str::<Flow>(r#"{"prompts":["p"]}"#).unwrap()
}

/// A failed `--each` run over a, b, c, d: a ok, b failed its check, c was
/// running when it was interrupted, d never started.
fn interrupted_run() -> RunRecord {
    serde_json::from_value(json!({
        "id": "20261203-120000-0000001-abcd",
        "kind": "flow",
        "flow": "f",
        "status": "interrupted",
        "meta": { "each": true, "jobs": 2 },
        "planned": [["/w/a.md"], ["/w/b.md"], ["/w/c.md"], ["/w/d.md"]],
        "current": [{ "index": 2, "label": "c.md", "started_at": 5, "attempt": 1 }],
        "units": [
            { "index": 0, "targets": ["/w/a.md"], "ok": true, "brand": "claude",
              "attempts": [{ "brand": "claude", "attempt": 1, "ok": true, "steps": [] }] },
            { "index": 1, "targets": ["/w/b.md"], "ok": false, "brand": "claude",
              "started_at": 10, "finished_at": 20,
              "attempts": [{ "brand": "claude", "attempt": 1, "ok": false,
                  "steps": [{ "label": "p", "ok": true, "session": "s-b" }],
                  "check": { "command": "npm test", "ok": false, "exit_code": 1,
                             "output": "1 failing: totals" } }] }
        ]
    }))
    .unwrap()
}

#[test]
fn units_are_kept_redone_or_resumed_where_they_stopped() {
    let work = units::work_out(&interrupted_run(), &flow()).unwrap();
    assert_eq!(work.planned.len(), 4);
    let kept: Vec<usize> = work.kept.iter().map(|(i, _)| *i).collect();
    assert_eq!(kept, [0]);
    assert_eq!(work.kept[0].1["reused"], true);
    let redo: Vec<(usize, &str)> = work
        .redo
        .iter()
        .map(|r| {
            let what = match r.before {
                Before::Failed(_) => "failed",
                Before::Interrupted => "interrupted",
                Before::NotStarted => "not started",
            };
            (r.spec.index, what)
        })
        .collect();
    assert_eq!(
        redo,
        [(1, "failed"), (2, "interrupted"), (3, "not started")]
    );
}

#[test]
fn each_redone_unit_is_told_what_happened_to_it() {
    let record = interrupted_run();
    let work = units::work_out(&record, &flow()).unwrap();
    let told: Vec<Option<String>> = work
        .redo
        .iter()
        .map(|r| units::context(&record.id, &r.before))
        .collect();
    let failed = told[0].as_deref().unwrap();
    assert!(failed.contains("This continues auto run 20261203-120000-0000001-abcd"));
    assert!(failed.contains("`npm test` failed (exit 1)") && failed.contains("1 failing: totals"));
    assert!(told[1].as_deref().unwrap().contains("interrupted"));
    // A unit the run never reached is run as it would have been.
    assert_eq!(told[2], None);
}

#[test]
fn a_unit_stopped_by_the_cost_cap_is_not_told_it_failed() {
    let record: RunRecord = serde_json::from_value(json!({
        "id": "r", "kind": "flow", "status": "error", "meta": {},
        "units": [{ "index": 0, "targets": ["/w/a.md"], "ok": false,
            "attempts": [{ "brand": "claude", "attempt": 1, "ok": false,
                "error": "cost limit reached ($1.00)", "steps": [{ "label": "p", "ok": true }] }] }]
    }))
    .unwrap();
    let work = units::work_out(&record, &flow()).unwrap();
    let told = units::context("r", &work.redo[0].before).unwrap();
    assert!(told.contains("cost limit was reached"), "{told}");
    assert!(!told.contains("failed"), "{told}");
}

#[test]
fn a_unit_the_cost_cap_stopped_before_it_started_is_not_told_of_partial_changes() {
    let record: RunRecord = serde_json::from_value(json!({
        "id": "r", "kind": "flow", "status": "error", "meta": {},
        "units": [{ "index": 0, "targets": ["/w/a.md"], "ok": false,
            "attempts": [{ "brand": "claude", "attempt": 1, "ok": false,
                "error": "cost limit reached: $1.02 spent of the $1.00 cap (--max-cost)",
                "steps": [] }] }]
    }))
    .unwrap();
    let work = units::work_out(&record, &flow()).unwrap();
    assert_eq!(units::context("r", &work.redo[0].before), None);
}

#[test]
fn older_runs_are_worked_out_from_their_options() {
    // Before 0.2.3 no `planned`: a run without --each is one unit.
    let record = RunRecord {
        id: "old".into(),
        kind: "flow".into(),
        status: Some(Status::Error),
        meta: RunMeta {
            paths: vec!["docs/*.md".into()],
            ..RunMeta::default()
        },
        ..RunRecord::default()
    };
    let work = units::work_out(&record, &flow()).unwrap();
    assert_eq!(work.planned, [vec!["docs/*.md".to_string()]]);
    assert!(matches!(work.redo[0].before, Before::NotStarted));
}

#[test]
fn without_an_id_the_newest_unfinished_run_here_is_picked() {
    let here = std::env::current_dir().unwrap().display().to_string();
    let run = |id: &str, kind: &str, status: Status, cwd: &str, tags: &[&str]| RunHead {
        id: id.into(),
        kind: kind.into(),
        status: Some(status),
        cwd: cwd.into(),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        worked: true,
        ..RunHead::default()
    };
    // Newest first, as the history returns them.
    let records = vec![
        run("5", "flow", Status::Error, &here, &["handover:amber-otter"]),
        run("4", "flow", Status::Done, &here, &[]),
        run("3", "flow", Status::Error, "/elsewhere", &[]),
        run("2", "flow", Status::Error, &here, &[]),
        run("1", "chain", Status::Error, "/elsewhere", &[]),
    ];
    // A handover's run and a finished run are skipped; another folder's
    // flow run is never picked without its id.
    assert_eq!(find(&records, None).unwrap().id, "2");
    let elsewhere = &records[2..3];
    assert!(find(elsewhere, None).is_err());
    // Nor is a chain from another folder: resuming it would run an agent
    // in that other project. The error names it, with its id.
    let err = find(&records[4..], None).unwrap_err().to_string();
    assert!(
        err.contains("resumed only by their id") && err.contains("auto resume 1"),
        "{err}"
    );
    assert!(err.contains("/elsewhere"), "{err}");
    // A run started in a folder inside this one is.
    let below = std::env::current_dir().unwrap().join("sub");
    let inner = [run(
        "6",
        "chain",
        Status::Error,
        &below.display().to_string(),
        &[],
    )];
    assert_eq!(find(&inner, None).unwrap().id, "6");
    // Nothing unfinished anywhere.
    let err = find(&records[1..2], None).unwrap_err().to_string();
    assert!(err.contains("no failed or interrupted run"), "{err}");
    // By id: in full, or a unique start or end.
    assert_eq!(find(&records, Some("3")).unwrap().id, "3");
    assert!(find(&records, Some("9")).is_err());
}

#[test]
fn a_run_that_failed_before_any_agent_started_is_not_picked() {
    let here = std::env::current_dir().unwrap().display().to_string();
    let run = |id: &str, worked: bool| RunHead {
        id: id.into(),
        kind: "flow".into(),
        status: Some(Status::Error),
        cwd: here.clone(),
        worked,
        ..RunHead::default()
    };
    // Newest first: a typo that failed at once hides no earlier work.
    let records = vec![run("2", false), run("1", true)];
    assert_eq!(find(&records, None).unwrap().id, "1");
    let err = find(&records[..1], None).unwrap_err().to_string();
    assert!(err.contains("no failed or interrupted run"), "{err}");
    // Named by its id, it is refused with what to do instead.
    let record = RunRecord {
        id: "2".into(),
        kind: "flow".into(),
        status: Some(Status::Error),
        error: Some("--each needs targets".into()),
        ..RunRecord::default()
    };
    let err = flow::refuse(&record, &ResumeOptions::default())
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("failed before any agent started (--each needs targets)")
            && err.contains("run the flow again"),
        "{err}"
    );
}

#[test]
fn a_run_whose_process_is_gone_is_resumable_at_once() {
    // Ctrl+C: still "running" on disk, but its process has exited.
    let mut gone = RunRecord {
        id: "r".into(),
        status: Some(Status::Running),
        pid: Some(u32::MAX - 1),
        ..RunRecord::default()
    };
    check_process(&mut gone).unwrap();
    assert_eq!(gone.status, Some(Status::Interrupted));
    // A run without a pid (older versions) is left to its heartbeat.
    let mut old = RunRecord {
        status: Some(Status::Running),
        ..RunRecord::default()
    };
    check_process(&mut old).unwrap();
    assert_eq!(old.status, Some(Status::Running));
}

#[cfg(unix)]
#[test]
fn a_process_id_reused_since_the_run_started_is_not_the_run() {
    // A live process (the one that started these tests), as if it had run
    // a run that started a day before it did: its id was reused.
    let other = std::os::unix::process::parent_id();
    let mut reused = RunRecord {
        id: "r".into(),
        status: Some(Status::Interrupted),
        pid: Some(other),
        started_at: history::now_ms() - 86_400_000,
        ..RunRecord::default()
    };
    check_process(&mut reused).unwrap();
    // The same process, for a run started after it: still running.
    let mut live = RunRecord {
        started_at: history::now_ms(),
        ..reused.clone()
    };
    let err = check_process(&mut live).unwrap_err().to_string();
    assert!(err.contains("is still running"), "{err}");
}

#[test]
fn paths_given_to_a_resume_are_relative_to_where_you_are() {
    // Built the platform's way (Windows paths start with a drive).
    let here = std::env::temp_dir().join("project");
    let elsewhere = std::env::temp_dir().join("abs").display().to_string();
    let mut o = FlowArgs {
        dirs: vec!["logs".into(), elsewhere.clone()],
        read_dirs: vec!["data".into()],
        report: Some("out.json".into()),
        ..FlowArgs::default()
    };
    anchor(&mut o, &here);
    assert_eq!(o.dirs, [here.join("logs").display().to_string(), elsewhere]);
    assert_eq!(o.read_dirs, [here.join("data").display().to_string()]);
    assert_eq!(o.report.unwrap(), here.join("out.json"));
}

#[test]
fn live_units_mark_what_was_running() {
    // `current` is what the heartbeat last wrote: the units still running.
    let mut record = interrupted_run();
    record.current = vec![Live {
        index: 3,
        ..Live::default()
    }];
    let work = units::work_out(&record, &flow()).unwrap();
    assert!(matches!(work.redo[1].before, Before::NotStarted));
    assert!(matches!(work.redo[2].before, Before::Interrupted));
}

#[test]
fn continue_skips_a_conversation_the_cli_may_not_have_saved() {
    // a.md's agent finished its turn (exit 0); b.md's timed out; the
    // cost cap stopped c.md's (its CLI exits 1 then, the conversation saved).
    let record: RunRecord = serde_json::from_value(json!({
        "id": "r", "kind": "flow", "status": "error",
        "meta": { "each": true },
        "planned": [["/w/a.md"], ["/w/b.md"], ["/w/c.md"]],
        "units": [
            { "index": 0, "targets": ["/w/a.md"], "ok": false,
              "attempts": [{ "brand": "claude", "attempt": 1, "ok": false,
                  "steps": [{ "label": "p", "ok": false, "session": "s-a", "exit_code": 0 }] }] },
            { "index": 1, "targets": ["/w/b.md"], "ok": false,
              "attempts": [{ "brand": "claude", "attempt": 1, "ok": false,
                  "steps": [{ "label": "p", "ok": false, "session": "s-b", "exit_code": 1,
                              "timed_out": true }] }] },
            { "index": 2, "targets": ["/w/c.md"], "ok": false,
              "attempts": [{ "brand": "claude", "attempt": 1, "ok": false,
                  "error": "cost limit reached",
                  "steps": [{ "label": "p", "ok": false, "session": "s-c", "exit_code": 1,
                              "stopped_for_cost": true, "usage": { "cost_usd": 0.5 } }] }] }
        ]
    }))
    .unwrap();
    let home = std::env::temp_dir().join(format!("auto-resume-continue-{}", std::process::id()));
    let ws = Workspace {
        home: home.clone(),
        config: crate::config::Config::default(),
    };
    let cat = crate::catalog::Catalog::load(&ws);
    let mut work = units::work_out(&record, &flow()).unwrap();
    let warnings = units::conversations(
        &ws,
        &cat,
        &flow(),
        &crate::compose::RunOptions::default(),
        "claude",
        &mut work.redo,
    );
    assert_eq!(
        work.redo[0].spec.conversation,
        Some(("claude".to_string(), "s-a".to_string()))
    );
    assert_eq!(work.redo[1].spec.conversation, None);
    assert_eq!(
        work.redo[2].spec.conversation,
        Some(("claude".to_string(), "s-c".to_string()))
    );
    assert_eq!(work.redo[2].spec.conversation_cost, Some(0.5));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("b.md") && warnings[0].contains("may not have been saved"),
        "{warnings:?}"
    );
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn notes_from_the_earlier_run_go_to_the_units_they_were_for() {
    let mut record = interrupted_run();
    record.live_notes = serde_json::from_value(json!([
        { "id": 1, "level": "soft", "text": "use tabs", "added_at": 1,
          "deliveries": [], "status": "delivered" },
        { "id": 2, "level": "soft", "text": "b needs a title", "file": "/w/b.md",
          "added_at": 2, "deliveries": [], "status": "not delivered" },
        { "id": 3, "level": "hard", "text": "stop renaming", "units": [{ "unit": 2 }],
          "added_at": 3, "deliveries": [], "status": "delivered" }
    ]))
    .unwrap();
    let home = std::env::temp_dir().join(format!("auto-resume-notes-{}", std::process::id()));
    let notes = |i: usize, path: &str| units::old_notes(&home, &record, i, &[path.to_string()]);
    assert_eq!(notes(1, "/w/b.md"), ["use tabs", "b needs a title"]);
    assert_eq!(notes(2, "/w/c.md"), ["use tabs", "stop renaming"]);
    assert_eq!(notes(3, "/w/d.md"), ["use tabs"]);
    // Under the notes heading, after what went wrong; a unit the run never
    // got to is told so.
    let failed = units::with_notes(
        "r1",
        Some("This continues auto run r1.".into()),
        &notes(1, "/w/b.md"),
    );
    let failed = failed.unwrap();
    assert!(
        failed.starts_with("This continues auto run r1."),
        "{failed}"
    );
    assert!(failed.contains(crate::notes::HEADING) && failed.contains("- b needs a title"));
    let unstarted = units::with_notes("r1", None, &notes(3, "/w/d.md")).unwrap();
    assert!(
        unstarted.contains("stopped before it got to this work"),
        "{unstarted}"
    );
    assert_eq!(units::with_notes("r1", None, &[]), None);
}

#[test]
fn auto_runs_offers_resume_as_auto_resume_takes_it() {
    let head = |status: Status, tags: &[&str]| RunHead {
        id: "r".into(),
        kind: "flow".into(),
        status: Some(status),
        pid: Some(u32::MAX - 1),
        worked: true,
        tags: tags.iter().map(|t| t.to_string()).collect(),
        ..RunHead::default()
    };
    // Still "running" on disk, its process gone: interrupted, resumable.
    let gone = head(Status::Running, &[]);
    assert_eq!(status_now(&gone), Some(Status::Interrupted));
    assert!(resumable(&gone) && !suspended(&gone));
    // Part of an agent handover: `auto resume` refuses it.
    assert!(!resumable(&head(Status::Error, &["handover:h1"])));
    // Done, or resumed already: nothing to resume.
    assert!(!resumable(&head(Status::Done, &[])));
    let resumed = RunHead {
        resumed_by: Some("r2".into()),
        ..head(Status::Error, &[])
    };
    assert!(!resumable(&resumed));
}
