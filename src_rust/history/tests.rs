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
            session_tokens: None,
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
fn a_finished_unit_is_on_disk_at_once() {
    // A Ctrl+C right after a unit passed must not lose it (and make the
    // resume pay for it again): it is written when it finishes.
    let home = temp_home("unit-at-once");
    let rec = Recorder::start(
        &home,
        RunRecord {
            flow: "f".into(),
            ..Default::default()
        },
    )
    .unwrap();
    rec.unit_started(0, "a.md");
    rec.unit_finished(0, "a.md", &unit(true, "claude", &[("claude", 1)]));
    let on_disk = get(&home, &rec.id()).unwrap();
    assert_eq!(on_disk.units.len(), 1);
    assert_eq!(on_disk.units_ok, 1);
    assert!(on_disk.current.is_empty());
    drop(rec);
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

/// A record file as a run writes it, with `fields` merged in.
fn write_record(dir: &Path, id: &str, fields: serde_json::Value) -> PathBuf {
    let mut v = serde_json::json!({
        "id": id, "kind": "flow", "flow": "f", "status": "done",
        "started_at": now_ms(), "updated_at": now_ms(),
    });
    if let (Some(m), serde_json::Value::Object(extra)) = (v.as_object_mut(), fields) {
        m.extend(extra);
    }
    fs::create_dir_all(dir).unwrap();
    let path = dir.join(format!("{id}.json"));
    fs::write(&path, v.to_string()).unwrap();
    path
}

/// The `n`th of a series of ids, sorting by `n` (older first).
fn nth_id(n: usize) -> String {
    format!("20261201-000000-{n:07}-0001")
}

fn set_age(path: &Path, secs: u64) {
    let then = SystemTime::now() - Duration::from_secs(secs);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(then)
        .unwrap();
}

/// A unit an agent worked on (it ran a step), and failed.
fn worked_unit() -> serde_json::Value {
    serde_json::json!([{ "index": 0, "ok": false, "attempts": [{ "brand": "claude",
        "attempt": 1, "ok": false, "steps": [{ "label": "p", "ok": false }] }] }])
}

#[test]
fn json_that_is_not_a_run_record_is_not_listed() {
    let home = temp_home("phantom");
    // A project's own runs/ folder, read as the legacy history folder.
    let legacy = home.join(RUNS_DIR);
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("experiment-1.json"), r#"{"loss":0.12}"#).unwrap();
    let id = nth_id(1);
    write_record(&legacy, &id, serde_json::json!({}));
    // A record saved under another name than its id is not that record.
    fs::copy(
        legacy.join(format!("{id}.json")),
        legacy.join(format!("{}.json", nth_id(2))),
    )
    .unwrap();
    let ids: Vec<String> = all_runs(&home).into_iter().map(|r| r.id).collect();
    assert_eq!(ids, [id]);
    assert_eq!(Index::default().refresh(&home).len(), 1);
    assert!(get(&home, &nth_id(2)).is_none());
    assert_eq!(pick::heads(&home).len(), 1);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_status_from_a_newer_auto_still_lists_the_run() {
    let home = temp_home("newstatus");
    let id = nth_id(1);
    write_record(
        &runs_dir(&home),
        &id,
        serde_json::json!({ "status": "paused" }),
    );
    let r = get(&home, &id).expect("still readable");
    assert_eq!(r.id, id);
    assert_eq!(all_runs(&home).len(), 1);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn work_done_is_told_from_the_units() {
    let failed_early = RunRecord {
        kind: "flow".into(),
        status: Some(Status::Error),
        error: Some("--each needs targets".into()),
        ..RunRecord::default()
    };
    assert!(!failed_early.did_work());
    // An agent that was missing ran no step: nothing to keep either.
    let missing = RunRecord {
        units: serde_json::from_value(serde_json::json!([{ "ok": false,
            "attempts": [{ "brand": "x", "ok": false, "steps": [], "error": "x is not installed" }] }]))
        .unwrap(),
        ..failed_early.clone()
    };
    assert!(!missing.did_work());
    let worked = RunRecord {
        units: serde_json::from_value(worked_unit()).unwrap(),
        ..failed_early.clone()
    };
    assert!(worked.did_work());
    // Stopped from outside after planning: an agent may have been at work.
    let stopped = RunRecord {
        status: Some(Status::Interrupted),
        planned: vec![vec!["a.md".into()]],
        ..failed_early.clone()
    };
    assert!(stopped.did_work());
    // A chain counts once a link got going.
    let mut chain = RunRecord {
        kind: "chain".into(),
        status: Some(Status::Error),
        chain: vec![ChainLink {
            status: "pending".into(),
            ..ChainLink::default()
        }],
        ..RunRecord::default()
    };
    assert!(!chain.did_work());
    chain.chain[0].status = "failed".into();
    assert!(chain.did_work());
    // The light listing agrees.
    let home = temp_home("worked");
    write_record(
        &runs_dir(&home),
        &nth_id(1),
        serde_json::json!({ "status": "error" }),
    );
    write_record(
        &runs_dir(&home),
        &nth_id(2),
        serde_json::json!({ "status": "error", "units": worked_unit() }),
    );
    let heads = pick::heads(&home);
    assert_eq!(
        heads
            .iter()
            .map(|h| (h.id.clone(), h.worked))
            .collect::<Vec<_>>(),
        [(nth_id(2), true), (nth_id(1), false)]
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn pruning_keeps_the_newest_and_clears_leftovers() {
    let home = temp_home("prune");
    let dir = runs_dir(&home);
    let old = now_ms() - 30 * 86_400_000;
    for n in 0..KEEP + 20 {
        write_record(&dir, &nth_id(n), serde_json::json!({ "started_at": old }));
    }
    // A chain's handover copies: one whose chain is pruned, one kept.
    fs::create_dir_all(dir.join(format!("{}{SNAPSHOT_SUFFIX}/0", nth_id(0)))).unwrap();
    fs::create_dir_all(dir.join(format!("{}{SNAPSHOT_SUFFIX}/0", nth_id(KEEP)))).unwrap();
    // Temp files of crashed writers: an old one goes, a fresh one stays
    // (a writer may be using it).
    let stale_tmp = dir.join("x.json.1.tmp");
    let fresh_tmp = dir.join("y.json.2.tmp");
    fs::write(&stale_tmp, "{").unwrap();
    fs::write(&fresh_tmp, "{").unwrap();
    set_age(&stale_tmp, 2 * 3600);
    // Locks of resumes: one left by a dead process goes, a live one stays.
    let dead = dir.join("a.resume.lock");
    fs::write(&dead, (u32::MAX - 1).to_string()).unwrap();
    set_age(&dead, 120);
    let live = dir.join("b.resume.lock");
    fs::write(&live, std::process::id().to_string()).unwrap();
    set_age(&live, 120);
    let aside = dir.join("c.resume.lock.7.stale");
    fs::write(&aside, "7").unwrap();
    set_age(&aside, 2 * 3600);

    prune(&dir);
    let left = record_files(&dir);
    assert_eq!(left.len(), KEEP);
    assert!(!dir.join(format!("{}.json", nth_id(19))).exists());
    assert!(dir.join(format!("{}.json", nth_id(20))).exists());
    assert!(!dir.join(format!("{}{SNAPSHOT_SUFFIX}", nth_id(0))).exists());
    assert!(dir
        .join(format!("{}{SNAPSHOT_SUFFIX}", nth_id(KEEP)))
        .exists());
    assert!(!stale_tmp.exists() && fresh_tmp.exists());
    assert!(!dead.exists() && live.exists() && !aside.exists());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn pruning_spares_runs_in_progress_and_runs_to_resume() {
    let home = temp_home("prunekeep");
    let dir = runs_dir(&home);
    let long_ago = now_ms() - 30 * 86_400_000;
    // The oldest records: a run going right now (a long chain) with its
    // link, a failed run with work done and not resumed, the same resumed,
    // and a chain whose link must go with it.
    write_record(
        &dir,
        &nth_id(0),
        serde_json::json!({
            "kind": "chain", "status": "running", "started_at": long_ago,
            "chain": [{ "flow": "a", "status": "running", "run_id": nth_id(1) }],
        }),
    );
    write_record(
        &dir,
        &nth_id(1),
        serde_json::json!({
            "status": "running", "parent": nth_id(0), "link": 0, "started_at": long_ago,
        }),
    );
    write_record(
        &dir,
        &nth_id(2),
        serde_json::json!({
            "status": "error", "units": worked_unit(),
        }),
    );
    write_record(
        &dir,
        &nth_id(3),
        serde_json::json!({
            "status": "error", "units": worked_unit(), "resumed_by": nth_id(9),
        }),
    );
    write_record(
        &dir,
        &nth_id(4),
        serde_json::json!({
            "kind": "chain", "status": "done", "started_at": long_ago,
            "chain": [{ "flow": "a", "status": "ok", "run_id": nth_id(KEEP + 50) }],
        }),
    );
    write_record(
        &dir,
        &nth_id(KEEP + 50),
        serde_json::json!({ "parent": nth_id(4), "link": 0 }),
    );
    for n in 5..KEEP + 10 {
        write_record(
            &dir,
            &nth_id(n),
            serde_json::json!({ "started_at": long_ago }),
        );
    }
    prune(&dir);
    let exists = |n: usize| dir.join(format!("{}.json", nth_id(n))).exists();
    assert!(exists(0) && exists(1), "a run in progress is never pruned");
    assert!(exists(2), "a run auto resume can continue is kept");
    assert!(!exists(3), "a resumed run is not");
    assert!(
        !exists(4) && !exists(KEEP + 50),
        "a chain goes with its links"
    );
    assert_eq!(record_files(&dir).len(), KEEP);
    let _ = fs::remove_dir_all(&home);
}

#[cfg(unix)]
#[test]
fn a_quiet_run_whose_process_is_alive_is_not_pruned() {
    let home = temp_home("prunequiet");
    let dir = runs_dir(&home);
    let quiet = now_ms() - 3_600_000;
    // Suspended (Ctrl+Z) an hour ago: its heartbeat stopped, its process
    // (here: the one running these tests) is still there.
    let parent = std::os::unix::process::parent_id();
    write_record(
        &dir,
        &nth_id(0),
        serde_json::json!({
            "status": "running", "pid": parent, "started_at": quiet, "updated_at": quiet,
        }),
    );
    write_record(
        &dir,
        &nth_id(1),
        serde_json::json!({
            "status": "running", "pid": u32::MAX - 1, "started_at": quiet, "updated_at": quiet,
            "resumed_by": nth_id(2),
        }),
    );
    for n in 2..KEEP + 2 {
        write_record(&dir, &nth_id(n), serde_json::json!({}));
    }
    prune(&dir);
    assert!(dir.join(format!("{}.json", nth_id(0))).exists());
    assert!(!dir.join(format!("{}.json", nth_id(1))).exists());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn past_the_hard_cap_even_runs_to_resume_go() {
    let home = temp_home("prunecap");
    let dir = runs_dir(&home);
    for n in 0..HARD_CAP + 5 {
        write_record(
            &dir,
            &nth_id(n),
            serde_json::json!({
                "status": "error", "units": worked_unit(),
            }),
        );
    }
    prune(&dir);
    assert_eq!(record_files(&dir).len(), HARD_CAP);
    assert!(!dir.join(format!("{}.json", nth_id(4))).exists());
    assert!(dir.join(format!("{}.json", nth_id(5))).exists());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_stopped_run_is_not_read_again_on_every_refresh() {
    let home = temp_home("settled");
    let dir = runs_dir(&home);
    let quiet = now_ms() - 3_600_000;
    let path = write_record(
        &dir,
        &nth_id(0),
        serde_json::json!({
            "status": "running", "flow": "aaa", "started_at": quiet, "updated_at": quiet,
        }),
    );
    let mut index = Index::default();
    assert_eq!(
        index.refresh(&home)[0].record.status,
        Some(Status::Interrupted)
    );
    // Changed in place with the same size and time: a settled record is
    // taken as unchanged (a live one would be read again).
    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let text = fs::read_to_string(&path)
        .unwrap()
        .replace("\"aaa\"", "\"bbb\"");
    fs::write(&path, text).unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    assert_eq!(index.refresh(&home)[0].record.flow, "aaa");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn two_writers_changing_one_record_both_keep_their_change() {
    // `auto resume` marking a run resumed while another process keeps its
    // notes in the record: neither change may be lost.
    let dir = temp_home("edit-lock");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("r.json");
    write_atomic(&path, &RunRecord::default());
    std::thread::scope(|s| {
        for who in ["a", "b"] {
            let path = &path;
            s.spawn(move || {
                for i in 0..25 {
                    assert!(edit_record(path, |r| {
                        r.tags.push(format!("{who}{i}"));
                        true
                    }));
                }
            });
        }
    });
    let r: RunRecord = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(r.tags.len(), 50, "{:?}", r.tags);
    assert!(!dir.join("r.json.edit.tmp").exists(), "the lock is gone");
}
