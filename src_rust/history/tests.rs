//! Recording, summaries and the index, against temporary homes.
use super::*;
use crate::exec::report::UnitReport;

fn temp_home(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("auto-history-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    root
}

fn unit(ok: bool, brand: &str, attempts: &[(&str, u32)]) -> UnitReport {
    UnitReport {
        targets: vec!["/x/a.md".into()],
        ok,
        brand: Some(brand.into()),
        duration_ms: 1200,
        usage: Usage {
            input_tokens: Some(10),
            output_tokens: Some(2),
            cost_usd: Some(0.01),
            ..Usage::default()
        },
        reason: None,
        reused: false,
        attempts: attempts
            .iter()
            .map(|(b, n)| crate::exec::report::Attempt {
                brand: (*b).into(),
                attempt: *n,
                ok: false,
                duration_ms: 1,
                error: None,
                steps: vec![],
                check: None,
                rechecked: false,
                read_only_changed: Vec::new(),
            })
            .collect(),
    }
}

#[test]
fn dates_and_ids() {
    assert_eq!(civil_from_days(0), (1970, 1, 1));
    assert_eq!(civil_from_days(20_423), (2025, 12, 1));
    let id = new_id(1_764_600_000_000);
    assert!(id.starts_with("20251201-") && valid_id(&id), "{id}");
    assert!(!valid_id("../etc/passwd") && !valid_id("-x") && !valid_id("") && !valid_id("a.json"));
}

#[test]
fn source_labels() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).to_string())
        }
    };
    assert_eq!(source_label(Origin::Ui, env(&[("CI", "true")])), "ui");
    assert_eq!(
        source_label(Origin::Cli, env(&[("GITHUB_ACTIONS", "true")])),
        "ci"
    );
    assert_eq!(source_label(Origin::Cli, env(&[])), "cli");
}

#[test]
fn each_agent_is_credited_with_its_own_attempts() {
    // Claude fails twice (300/30 tokens, $0.03 each); codex rescues the
    // unit (500/50 tokens, no cost reported).
    use crate::exec::report::{Attempt, StepReport};
    let attempt = |brand: &str, n: u32, ok: bool, usage: Usage| Attempt {
        brand: brand.into(),
        attempt: n,
        ok,
        duration_ms: 10_000,
        error: None,
        steps: vec![StepReport {
            label: "s".into(),
            ok,
            exit_code: Some(0),
            timed_out: false,
            stopped_for_note: false,
            stopped_for_cost: false,
            duration_ms: 10_000,
            model: None,
            usage,
            output: None,
            error: None,
            session: None,
            session_cost_usd: None,
            resume: None,
            denied: vec![],
        }],
        check: None,
        rechecked: false,
        read_only_changed: Vec::new(),
    };
    let claude = Usage {
        input_tokens: Some(300),
        output_tokens: Some(30),
        cost_usd: Some(0.03),
        ..Usage::default()
    };
    let codex = Usage {
        input_tokens: Some(500),
        output_tokens: Some(50),
        cost_usd: None,
        ..Usage::default()
    };
    let unit = UnitReport {
        targets: vec!["/x/a.md".into()],
        ok: true,
        brand: Some("codex".into()),
        duration_ms: 31_000,
        usage: claude.add(claude).add(codex),
        reason: None,
        reused: false,
        attempts: vec![
            attempt("claude", 1, false, claude),
            attempt("claude", 2, false, claude),
            attempt("codex", 1, true, codex),
        ],
    };
    let record = RunRecord {
        units: vec![serde_json::to_value(&unit).unwrap()],
        ..Default::default()
    };
    let s = summarize(record);
    let (cl, cx) = (&s.by_brand["claude"], &s.by_brand["codex"]);
    assert_eq!((cl.units, cl.attempts, cl.attempts_ok), (0, 2, 0));
    assert_eq!((cx.units, cx.ok, cx.attempts, cx.attempts_ok), (1, 1, 1, 1));
    assert_eq!(
        (cl.usage.input_tokens, cl.usage.output_tokens),
        (Some(600), Some(60))
    );
    assert!((cl.usage.cost_usd.unwrap() - 0.06).abs() < 1e-9);
    assert_eq!(
        (cx.usage.input_tokens, cx.usage.cost_usd),
        (Some(500), None)
    );
    assert_eq!((cl.duration_ms, cx.duration_ms), (20_000, 10_000));
}

#[test]
fn a_resumed_run_is_listed_with_its_links_and_only_its_own_work() {
    // The dashboard lists a resume with where it came from and how, and
    // credits its agents only with what they did in it: a unit kept from
    // the earlier run, or one only rechecked, is no agent's work here.
    let mut kept = unit(true, "claude", &[("claude", 1), ("claude", 2)]);
    kept.reused = true;
    let mut rechecked = unit(true, "claude", &[("claude", 1)]);
    rechecked.attempts[0].rechecked = true;
    let redone = unit(false, "codex", &[("codex", 1), ("codex", 2)]);
    let record = RunRecord {
        resumed_from: Some("old".into()),
        root: Some("first".into()),
        planned: vec![vec!["a.md".into()]; 3],
        meta: RunMeta {
            resume: Some(ResumeMeta {
                recheck: false,
                continue_conversation: true,
                note: Some("use the new API".into()),
                kept: 1,
                redone: 2,
            }),
            ..Default::default()
        },
        units: [kept, rechecked, redone]
            .iter()
            .map(|u| serde_json::to_value(u).unwrap())
            .collect(),
        ..Default::default()
    };
    let s = summarize(record);
    assert_eq!(s.by_brand.keys().collect::<Vec<_>>(), vec!["codex"]);
    assert_eq!((s.by_brand["codex"].attempts, s.retries), (2, 1));
    let v = serde_json::to_value(&s).unwrap();
    assert_eq!(
        (v["resumed_from"].as_str(), v["root"].as_str()),
        (Some("old"), Some("first"))
    );
    assert_eq!(v["meta"]["resume"]["continue"], true);
    assert_eq!(v["meta"]["resume"]["note"], "use the new API");
    assert_eq!(
        (
            v["meta"]["resume"]["kept"].as_u64(),
            v["meta"]["resume"]["redone"].as_u64()
        ),
        (Some(1), Some(2))
    );
    assert!(v["meta"]["resume"].get("recheck").is_none());
    assert!(
        v.get("planned").is_none(),
        "listings leave out every unit's targets"
    );
}

#[test]
fn interrupted_runs_end_at_their_last_heartbeat() {
    let mut r = RunRecord {
        started_at: 1_000,
        updated_at: 61_000,
        ..Default::default()
    };
    r.settle(61_000 + STALE_AFTER_MS + 1);
    assert_eq!(r.status, Some(Status::Interrupted));
    assert_eq!(r.finished_at, Some(61_000));
    // It can't say why itself, so the record says what is known.
    assert_eq!(r.error.as_deref(), Some(STOPPED_REPORTING));
}

#[test]
fn a_failed_run_records_why_it_failed() {
    let home = temp_home("why");
    let rec = Recorder::start(
        &home,
        RunRecord {
            flow: "f".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let mut bad = unit(false, "claude", &[("claude", 1)]);
    bad.attempts[0].error = Some("agent reported failure: the input is empty".into());
    bad.reason = Some(bad.failure());
    rec.unit_started(0, "a.md");
    rec.unit_finished(0, "a.md", &bad);
    rec.finish(&Report::new("f", vec![bad], Duration::from_secs(1)));

    let full = get(&home, &rec.id()).unwrap();
    assert_eq!(
        full.error.as_deref(),
        Some("1 of 1 runs failed: agent reported failure: the input is empty")
    );
    // The unit carries it too, for anyone reading units rather than the summary…
    assert_eq!(
        full.units[0]["reason"],
        "agent reported failure: the input is empty"
    );
    // …and the dashboard's run list, which only has summaries, shows it.
    let list = Index::default().refresh(&home);
    assert!(list[0]
        .record
        .error
        .as_deref()
        .unwrap()
        .contains("the input is empty"));
}

#[test]
fn lifecycle_index_and_summary() {
    let home = temp_home("life");
    let rec = Recorder::start(
        &home,
        RunRecord {
            flow: "f".into(),
            ..Default::default()
        },
    )
    .unwrap();
    rec.planned(&[vec!["a.md".into()], vec!["b.md".into()]]);
    rec.unit_started(0, "a.md");
    rec.attempt_started(0, "claude", 1);
    let mut index = Index::default();
    // The start record is on disk immediately (writes are coalesced after).
    assert_eq!(index.refresh(&home)[0].record.status, Some(Status::Running));

    rec.unit_finished(
        0,
        "a.md",
        &unit(true, "codex", &[("claude", 1), ("claude", 2), ("codex", 1)]),
    );
    rec.unit_started(1, "b.md");
    rec.unit_finished(1, "b.md", &unit(false, "claude", &[("claude", 1)]));
    let report = Report::new(
        "f",
        vec![unit(true, "codex", &[]), unit(false, "claude", &[])],
        Duration::from_secs(2),
    );
    rec.finish(&report);

    let full = get(&home, &rec.id()).unwrap();
    assert_eq!(full.status, Some(Status::Error));
    assert_eq!(full.units.len(), 2);
    assert_eq!(full.units[0]["index"], 0);
    assert!(full.units[0]["started_at"].as_u64() <= full.units[0]["finished_at"].as_u64());
    assert!(full.current.is_empty() && full.finished_at.is_some());

    let list = index.refresh(&home);
    assert_eq!(list.len(), 1);
    let s = &list[0];
    assert!(s.record.units.is_empty(), "summaries carry no unit details");
    assert_eq!((s.retries, s.fallbacks), (1, 1));
    assert_eq!(s.by_brand["codex"].ok, 1);
    assert_eq!(s.by_brand["claude"].units, 1);
}

#[test]
fn dropping_an_unfinished_recorder_marks_it_interrupted() {
    let home = temp_home("drop");
    let id = {
        let rec = Recorder::start(
            &home,
            RunRecord {
                flow: "f".into(),
                ..Default::default()
            },
        )
        .unwrap();
        rec.id()
    };
    assert_eq!(get(&home, &id).unwrap().status, Some(Status::Interrupted));
}

#[test]
fn silent_running_records_are_interrupted() {
    let r = RunRecord {
        status: Some(Status::Running),
        updated_at: 1_000,
        ..Default::default()
    };
    assert_eq!(
        r.effective_status(1_000 + STALE_AFTER_MS + 1),
        Status::Interrupted
    );
    assert_eq!(r.effective_status(2_000), Status::Running);
}

#[allow(dead_code)]
fn recorder_is_shareable() {
    fn assert_sync<T: Sync>() {}
    assert_sync::<Recorder>();
}

#[cfg(unix)]
#[test]
fn records_are_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let home = temp_home("private");
    let rec = Recorder::start(
        &home,
        RunRecord {
            flow: "f".into(),
            ..Default::default()
        },
    )
    .unwrap();
    rec.finish(&Report::new("f", vec![], Duration::from_secs(1)));
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let dir = runs_dir(&home);
    let file = dir.join(format!("{}.json", rec.id()));
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&file), 0o600);
    // Rewriting a record keeps it private.
    assert!(annotate(&home, &rec.id(), |r| r.tags.push("x".into())));
    assert_eq!(mode(&file), 0o600);
    let _ = fs::remove_dir_all(&home);
}

/// A failed run as auto before 0.2.0 recorded it: a bare count as the
/// error, and no `reason` on the unit.
fn legacy_record(id: &str, attempts: serde_json::Value) -> String {
    serde_json::json!({
        "id": id, "kind": "flow", "flow": "f", "status": "error",
        "started_at": 1, "updated_at": 2, "finished_at": 2,
        "units_total": 1, "units_done": 1, "units_ok": 0,
        "error": "1 of 1 runs failed",
        "units": [{ "targets": ["/x/a.md"], "ok": false, "brand": "claude",
                    "duration_ms": 5, "index": 0, "attempts": attempts }],
    })
    .to_string()
}

#[test]
fn old_failed_runs_get_their_reason_from_the_attempts() {
    let home = temp_home("legacy");
    let dir = runs_dir(&home);
    fs::create_dir_all(&dir).unwrap();
    let id = "20251201-000000-0000000-0001";
    let attempts = serde_json::json!([{ "brand": "claude", "attempt": 1, "ok": false,
        "duration_ms": 5, "steps": [{ "label": "p", "ok": false, "exit_code": 1,
        "duration_ms": 5, "error": "exit code 1: boom" }] }]);
    let text = legacy_record(id, attempts);
    let file = dir.join(format!("{id}.json"));
    fs::write(&file, &text).unwrap();

    let r = get(&home, id).unwrap();
    assert_eq!(
        r.error.as_deref(),
        Some("1 of 1 runs failed: exit code 1: boom")
    );
    assert_eq!(r.units[0]["reason"], "exit code 1: boom");
    // Listings (which drop unit details) say why too.
    let list = Index::default().refresh(&home);
    assert_eq!(list[0].record.error, r.error);
    // The file itself is left as it was.
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
}

#[test]
fn old_failed_runs_without_details_say_none_was_recorded() {
    // An attempt that kept nothing about why it failed.
    let attempts = serde_json::json!([{ "brand": "claude", "attempt": 1, "ok": false }]);
    let mut r: RunRecord = serde_json::from_str(&legacy_record("x", attempts)).unwrap();
    r.explain_failure();
    assert_eq!(
        r.error.as_deref(),
        Some("1 of 1 runs failed: no reason recorded (run predates auto 0.2.0)")
    );
    assert_eq!(r.units[0]["reason"], NO_REASON_RECORDED);

    // A failed chain with no error at all.
    let mut chain = RunRecord {
        kind: "chain".into(),
        status: Some(Status::Error),
        ..Default::default()
    };
    chain.explain_failure();
    assert_eq!(chain.error.as_deref(), Some(NO_REASON_RECORDED));

    // Records that already say why, or didn't fail, are left alone.
    let mut new = RunRecord {
        status: Some(Status::Error),
        error: Some("1 of 1 runs failed: timed out".into()),
        ..Default::default()
    };
    new.explain_failure();
    assert_eq!(new.error.as_deref(), Some("1 of 1 runs failed: timed out"));
    let mut done = RunRecord {
        status: Some(Status::Done),
        ..Default::default()
    };
    done.explain_failure();
    assert_eq!(done.error, None);
    assert!(is_bare_count("12 of 13 runs failed"));
    assert!(!is_bare_count("1 of 1 runs failed: x"));
}

#[test]
fn failed_attempts_are_grouped_by_why() {
    assert_eq!(
        failure_kind(Some("cost limit reached: $1.02 of $1.00"), false, false),
        "cost cap"
    );
    assert_eq!(
        failure_kind(Some("read-only folder changed: a.md"), false, false),
        "read-only folder"
    );
    assert_eq!(failure_kind(None, true, false), "timed out");
    assert_eq!(failure_kind(None, false, true), "check failed");
    assert_eq!(
        failure_kind(Some("no target file was changed"), false, false),
        "no change"
    );
    assert_eq!(
        failure_kind(Some("'codex' is not installed"), false, false),
        "agent missing"
    );
    assert_eq!(failure_kind(Some("exit 1"), false, false), "agent error");

    // Two failed tries (a failing check, then a timeout), then a success;
    // a recheck that failed isn't agent work and isn't counted.
    let unit = serde_json::json!({
        "ok": true, "brand": "claude",
        "attempts": [
            { "brand": "claude", "attempt": 1, "ok": false, "steps": [{ "ok": true }],
              "check": { "command": "cargo test", "ok": false } },
            { "brand": "claude", "attempt": 2, "ok": false,
              "steps": [{ "ok": false, "timed_out": true, "error": "timed out" }] },
            { "brand": "claude", "attempt": 3, "ok": true, "steps": [{ "ok": true }] },
        ],
    });
    let rechecked = serde_json::json!({
        "ok": false, "brand": "claude",
        "attempts": [{ "brand": "claude", "attempt": 1, "ok": false, "rechecked": true }],
    });
    let s = summarize(RunRecord {
        units: vec![unit, rechecked],
        ..Default::default()
    });
    assert_eq!(s.failures.len(), 2);
    assert_eq!(
        (s.failures["check failed"], s.failures["timed out"]),
        (1, 1)
    );
    assert_eq!(s.retries, 2);
    let listed = serde_json::to_value(&s).unwrap();
    assert_eq!(listed["failures"]["check failed"], 1);
    let none = serde_json::to_value(summarize(RunRecord::default())).unwrap();
    assert!(none.get("failures").is_none());
}
