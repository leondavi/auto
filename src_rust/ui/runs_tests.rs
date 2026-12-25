//! The Runs tab: every recorded run, newest first, with what it did and
//! cost — refused tool calls, a cost that leaves an agent out (partial), a
//! failed check's first failure and its saved output (`e` opens it) — and
//! what can be done with it: continue it (`enter`), or add a note for the
//! agent of a run in progress (`n`, soft / now / hard, as `auto note`).
//! Records are written into each test's own home (`<home>/runs`).

use std::fs;
use std::path::Path;

use ratatui::crossterm::event::KeyCode;

use super::app::{App, Mode, Tab};
use super::flow_tests::{fixture, press, screen, type_text};
use super::run_tests::dump;
use crate::exec::report::{Attempt, CheckReport, OutputSize, StepReport, UnitReport};
use crate::history::{RunRecord, Status};
use crate::notes::store::Store;
use crate::notes::{Level, NotesFile, UnitState};
use crate::usage::Usage;

/// A unit on `file`, run by `brand` at `cost` (none: it reported none).
fn unit(file: &str, ok: bool, brand: &str, cost: Option<f64>) -> UnitReport {
    UnitReport {
        targets: vec![format!("work/{file}")],
        ok,
        brand: Some(brand.into()),
        duration_ms: 65_000,
        usage: Usage {
            cost_usd: cost,
            ..Usage::default()
        },
        attempts: vec![Attempt {
            brand: brand.into(),
            attempt: 1,
            ok,
            steps: vec![StepReport {
                ok: true,
                exit_code: Some(0),
                usage: Usage {
                    cost_usd: cost,
                    ..Usage::default()
                },
                ..StepReport::default()
            }],
            ..Attempt::default()
        }],
        ..UnitReport::default()
    }
}

fn value(u: &UnitReport, index: usize) -> serde_json::Value {
    let mut v = serde_json::to_value(u).unwrap();
    v["index"] = index.into();
    v
}

fn write(home: &Path, r: &RunRecord) {
    let dir = home.join("runs");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(format!("{}.json", r.id)),
        serde_json::to_string(r).unwrap(),
    )
    .unwrap();
}

/// A run of `flow` started a few minutes ago.
fn run(id: &str, flow: &str, status: Status, units: &[UnitReport]) -> RunRecord {
    let now = crate::history::now_ms();
    RunRecord {
        id: id.into(),
        kind: "flow".into(),
        flow: flow.into(),
        status: Some(status),
        source: "ui".into(),
        started_at: now - 240_000,
        updated_at: now,
        finished_at: (status != Status::Running).then_some(now - 60_000),
        cwd: std::env::temp_dir().display().to_string(),
        units_total: units.len(),
        units_done: units.len(),
        units_ok: units.iter().filter(|u| u.ok).count(),
        planned: units.iter().map(|u| u.targets.clone()).collect(),
        units: units.iter().enumerate().map(|(i, u)| value(u, i)).collect(),
        usage: units
            .iter()
            .fold(Usage::default(), |acc, u| acc.add(u.usage)),
        ..RunRecord::default()
    }
}

/// The app on `ws`, history read, on the Runs tab.
fn runs_tab(ws: crate::config::Workspace) -> App {
    let mut app = App::new(ws);
    app.wait_for_history();
    app.set_tab(Tab::Runs);
    app.wait_for_history();
    app
}

/// A failed run says why, what it cost (partial: copilot reports none),
/// what was refused, and where the failed check's whole output is; `e`
/// opens it and `enter` offers to continue the run.
#[test]
fn a_run_says_what_it_did_and_cost() {
    let (root, ws) = fixture("runs-facts");
    let log = root.join("work/.auto-logs/a_draft-2.log");
    fs::create_dir_all(log.parent().unwrap()).unwrap();
    fs::write(&log, "line 1\nline 12: FAIL expected 3\n").unwrap();

    let ok = unit("a.md", true, "copilot", None);
    let mut bad = unit("b.md", false, "claude", Some(0.42));
    bad.reason = Some("check `npm test` failed (exit 1)".into());
    bad.attempts[0].steps[0].denied = vec!["Bash(rm -rf build)".into(), "Bash(curl x)".into()];
    bad.attempts[0].check = Some(CheckReport {
        command: "npm test".into(),
        ok: false,
        exit_code: Some(1),
        output: "…the end".into(),
        size: Some(OutputSize {
            bytes: 86_000,
            lines: 2100,
        }),
        first_failure: Some("line 12: FAIL expected 3".into()),
        failure_context: None,
        log: Some(log.display().to_string()),
        full: None,
    });
    let mut r = run(
        "20261210-090000-0000001-aa01",
        "a_draft",
        Status::Error,
        &[ok, bad],
    );
    r.tags = vec!["weekly".into()];
    write(&root, &r);
    let done = run(
        "20261211-090000-0000001-aa02",
        "c_edit",
        Status::Done,
        &[unit("c.md", true, "claude", Some(0.05))],
    );
    write(&root, &done);

    let mut app = runs_tab(ws);
    let text = screen(&mut app, 140, 44);
    dump(&text);
    assert!(text.contains("2 Runs 2"), "the tab counts the runs: {text}");
    let first = text.find("c_edit").expect("c_edit listed");
    let second = text.find("a_draft").expect("a_draft listed");
    assert!(first < second, "newest first: {text}");

    press(&mut app, KeyCode::Down);
    let text = screen(&mut app, 140, 44);
    dump(&text);
    for want in [
        "✗ failed · 1 of 2 files ok",
        "$0.4200 (partial: copilot reports no cost)",
        "2 tool calls (in 1 of 2 files)",
        "first failure  line 12: FAIL expected 3",
        "a_draft-2.log",
        "84 KB in 2,100",
        "e\u{a0}opens\u{a0}it",
        "weekly",
        "from auto ui",
        " enter  continue",
        " e  check output",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
    assert!(
        text.contains("$0.42+"),
        "the list marks a partial cost: {text}"
    );
    // A long log path (a Windows temp folder, a narrow screen) wraps, but
    // the hint after it stays whole on one row, at every width.
    for width in 70..=140 {
        let text = screen(&mut app, width, 90);
        assert!(
            text.lines().any(|row| row.contains("e\u{a0}opens\u{a0}it")),
            "the hint is split across rows at {width} columns:\n{text}"
        );
    }

    press(&mut app, KeyCode::Char('e'));
    assert_eq!(app.pending_edit.as_deref(), Some(log.as_path()));
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(app.mode, Mode::ResumeRun(_)),
        "enter offers to continue it"
    );
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('n'));
    assert!(matches!(app.mode, Mode::Normal));
    let toast = app.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(toast.contains("notes are for runs in progress"), "{toast}");
}

/// `n` on a run in progress opens the note box; tab picks the level; the
/// note goes into the run's notes file as `auto note` adds it.
#[test]
fn a_live_note_goes_to_a_run_in_progress() {
    let (root, ws) = fixture("runs-note");
    let id = "20261212-090000-0000001-aa03";
    let mut r = run(id, "c_edit", Status::Running, &[]);
    r.pid = None; // no process to check: taken as still going
    r.units_total = 1;
    write(&root, &r);
    let store = Store::new(&root.join("runs"), id).unwrap();
    store
        .create(&NotesFile {
            run: id.into(),
            units: vec![UnitState {
                unit: 0,
                label: "notes.md".into(),
                brand: Some("claude".into()),
                hooks: true,
                running: true,
                ..UnitState::default()
            }],
            ..NotesFile::default()
        })
        .unwrap();

    let mut app = runs_tab(ws);
    let text = screen(&mut app, 120, 36);
    dump(&text);
    assert!(text.contains(" n  note"), "{text}");
    press(&mut app, KeyCode::Char('n'));
    assert!(matches!(app.mode, Mode::LiveNote(_)));
    type_text(&mut app, "use the v2 API");
    press(&mut app, KeyCode::Tab); // now
    let text = screen(&mut app, 120, 36);
    dump(&text);
    assert!(text.contains("Level: now"), "{text}");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal), "{:?}", app.toast);
    let toast = app.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(toast.contains("note #1 added to c_edit"), "{toast}");
    let notes = store.read().unwrap().notes;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].level, Level::Now);
    assert_eq!(notes[0].text, "use the v2 API");

    // Hard asks first, with what it costs; esc goes back to the note.
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "stop the full test run");
    press(&mut app, KeyCode::BackTab); // hard
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::ConfirmHardNote(..)));
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("Stop the agent?"), "{text}");
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::LiveNote(_)));
    press(&mut app, KeyCode::Esc);
    assert_eq!(store.read().unwrap().notes.len(), 1, "nothing more added");

    // Backing out keeps what was written: the box opens with it again.
    press(&mut app, KeyCode::Char('n'));
    let Mode::LiveNote(note) = &app.mode else {
        panic!("the note box")
    };
    assert_eq!(note.editor.text(), "stop the full test run");
}

/// The tab at any size, with nothing recorded and with runs.
#[test]
fn runs_tab_renders_at_any_size() {
    let (root, ws) = fixture("runs-sizes");
    for size in [(40, 12), (80, 24), (140, 40)] {
        let mut app = runs_tab(ws.clone());
        let text = screen(&mut app, size.0, size.1);
        if size.0 >= 80 {
            assert!(text.contains("No runs yet"), "{text}");
        }
    }
    write(
        &root,
        &run(
            "20261213-090000-0000001-aa04",
            "c_edit",
            Status::Interrupted,
            &[unit("c.md", false, "claude", Some(0.1))],
        ),
    );
    for size in [(40, 12), (80, 24), (140, 40)] {
        let mut app = runs_tab(ws.clone());
        let text = screen(&mut app, size.0, size.1);
        dump(&text);
        if size.0 >= 80 {
            assert!(text.contains("c_edit"), "{text}");
        }
    }
}

/// A cheap run shows what it cost in the list ("$0.0046"), not "$0.00".
#[test]
fn a_cheap_run_is_not_listed_as_free() {
    let (root, ws) = fixture("runs-cheap");
    write(
        &root,
        &run(
            "20261213-090000-0000001-aa05",
            "c_edit",
            Status::Done,
            &[unit("c.md", true, "claude", Some(0.0046))],
        ),
    );
    let mut app = runs_tab(ws);
    let text = screen(&mut app, 100, 30);
    dump(&text);
    assert!(text.contains("$0.0046"), "{text}");
    assert!(!text.contains("$0.00 "), "{text}");
}

/// `h` lists only the runs started in the folder the UI was opened in
/// (as `auto runs --here`), and back; the selection follows the run.
#[test]
fn h_lists_only_this_folders_runs() {
    let (root, ws) = fixture("runs-here");
    let mut here = run(
        "20261213-090000-0000001-aa06",
        "c_edit",
        Status::Done,
        &[unit("c.md", true, "claude", Some(0.2))],
    );
    let mut elsewhere = run(
        "20261213-090100-0000001-aa07",
        "a_draft",
        Status::Done,
        &[unit("a.md", true, "claude", Some(0.3))],
    );
    let start = root.join("work");
    here.cwd = start.join("sub").display().to_string();
    elsewhere.cwd = root.join("other").display().to_string();
    write(&root, &here);
    write(&root, &elsewhere);
    let mut app = runs_tab(ws);
    app.start_dir = start;
    assert_eq!(app.listed_runs().count(), 2);
    let text = screen(&mut app, 120, 30);
    assert!(text.contains(" h  this folder"), "{text}");

    press(&mut app, KeyCode::Char('h'));
    let ids: Vec<&str> = app.listed_runs().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["20261213-090000-0000001-aa06"]);
    assert_eq!(app.selected_run().map(|r| r.flow.as_str()), Some("c_edit"));
    let text = screen(&mut app, 120, 30);
    dump(&text);
    assert!(text.contains("Runs here · 1 of 2"), "{text}");
    assert!(!text.contains("a_draft"), "{text}");
    assert!(text.contains(" h  all folders"), "{text}");

    press(&mut app, KeyCode::Char('h'));
    assert_eq!(app.listed_runs().count(), 2);
    assert_eq!(
        app.selected_run().map(|r| r.flow.as_str()),
        Some("c_edit"),
        "still the same run"
    );
}
