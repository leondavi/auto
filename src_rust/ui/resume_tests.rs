//! Continuing a failed run from the UI: the Flows tab's "Last run" line,
//! `R`, the dialog's actions (only those that apply), the note box, the
//! offer after a run, and the dialog at any size. Records are written into
//! each test's own home (`<home>/runs`, where tests read history).

use std::fs;
use std::path::Path;

use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;

use super::app::{App, Mode};
use super::flow_tests::{ctrl, fixture, press, screen, select, type_text};
use super::{mouse, render, ContinueRun};
use crate::exec::report::{Attempt, StepReport, UnitReport};
use crate::history::{ChainLink, RunMeta, RunRecord, Status};

/// A unit of a recorded run; a failed one ran `brand` in conversation
/// `session` when given.
fn unit(index: usize, ok: bool, brand: &str, session: Option<&str>) -> serde_json::Value {
    let u = UnitReport {
        targets: vec![format!("file{index}.md")],
        ok,
        brand: Some(brand.into()),
        reason: (!ok).then(|| "check `test -s out.md` failed: empty".to_string()),
        attempts: vec![Attempt {
            brand: brand.into(),
            attempt: 1,
            ok,
            steps: vec![StepReport {
                ok,
                session: session.map(String::from),
                ..StepReport::default()
            }],
            ..Attempt::default()
        }],
        ..UnitReport::default()
    };
    let mut v = serde_json::to_value(u).unwrap();
    v["index"] = index.into();
    v
}

/// A flow run of `flow` with these units, started a minute ago.
fn flow_run(id: &str, flow: &str, status: Status, units: Vec<serde_json::Value>) -> RunRecord {
    let now = crate::history::now_ms();
    RunRecord {
        id: id.into(),
        kind: "flow".into(),
        flow: flow.into(),
        status: Some(status),
        started_at: now - 60_000,
        updated_at: now,
        cwd: std::env::temp_dir().display().to_string(),
        units_total: units.len(),
        planned: (0..units.len())
            .map(|i| vec![format!("file{i}.md")])
            .collect(),
        units,
        error: Some("1 of 2 runs failed".into()),
        ..RunRecord::default()
    }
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

/// An app on `home` with its history read.
fn app_on(ws: crate::config::Workspace) -> App {
    let mut app = App::new(ws);
    app.wait_for_history();
    app
}

/// Print a screen when AUTO_UI_DUMP is set (for eyeballing layouts).
fn dump(text: &str) {
    if std::env::var_os("AUTO_UI_DUMP").is_some() {
        println!("{text}\n");
    }
}

fn launched(app: &mut App) -> ContinueRun {
    let launch = app.launch.take().expect("a launch");
    assert!(app.quit, "the UI steps aside for the run");
    launch.continue_run.expect("a resume, not a new run")
}

/// The Flows tab says how the last run went; `R` offers every action that
/// applies (a_draft has a check, and its failed unit's Claude conversation
/// was recorded); `k` launches `auto resume <id> --recheck`.
#[test]
fn last_run_line_and_r_offer_every_action() {
    let (root, ws) = fixture("resume-all");
    let mut run = flow_run(
        "20261203-100000-0000001-aa01",
        "a_draft",
        Status::Error,
        vec![
            unit(0, true, "claude", None),
            unit(1, false, "claude", Some("s-1")),
        ],
    );
    run.meta = RunMeta {
        brand: Some("claude".into()),
        ..RunMeta::default()
    };
    write(&root, &run);
    let mut app = app_on(ws);
    select(&mut app, "a_draft");
    let text = screen(&mut app, 140, 40);
    dump(&text);
    for want in [
        "Last run  failed · 1 of 2 ok · 1 min ago · R to continue",
        " R  continue last run",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }

    press(&mut app, KeyCode::Char('R'));
    assert!(matches!(app.mode, Mode::ResumeRun(_)), "R opens the dialog");
    dump(&screen(&mut app, 60, 24));
    let text = screen(&mut app, 140, 40);
    dump(&text);
    for want in [
        "Continue a run",
        "a_draft failed: 1 of 2 files ok — check `test -s out.md` failed: empty",
        "1 file kept · 1 to run again",
        "Resume  r",
        "With a note  n",
        "Recheck  k",
        "Continue conversations  c",
        "Dismiss  esc",
        "Run the 1 file that didn't finish again",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }

    press(&mut app, KeyCode::Char('k'));
    assert_eq!(
        launched(&mut app),
        ContinueRun {
            id: run.id.clone(),
            note: None,
            recheck: true,
            continue_conversation: false,
        }
    );
}

/// Enter resumes; `c` reopens the conversations; `n` asks for a note
/// first (an empty one is refused, esc goes back to the dialog).
#[test]
fn keys_launch_the_chosen_resume() {
    let (root, ws) = fixture("resume-keys");
    let run = flow_run(
        "20261203-100000-0000002-aa02",
        "a_draft",
        Status::Interrupted,
        vec![unit(0, false, "claude", Some("s-2"))],
    );
    write(&root, &run);
    let plain = ContinueRun {
        id: run.id.clone(),
        note: None,
        recheck: false,
        continue_conversation: false,
    };

    let mut app = app_on(ws.clone());
    select(&mut app, "a_draft");
    press(&mut app, KeyCode::Char('R'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(launched(&mut app), plain);

    let mut app = app_on(ws.clone());
    select(&mut app, "a_draft");
    press(&mut app, KeyCode::Char('R'));
    press(&mut app, KeyCode::Char('c'));
    let c = launched(&mut app);
    assert!(c.continue_conversation && !c.recheck);

    let mut app = app_on(ws);
    select(&mut app, "a_draft");
    press(&mut app, KeyCode::Char('R'));
    press(&mut app, KeyCode::Char('n'));
    assert!(matches!(app.mode, Mode::ResumeNote(..)));
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::ResumeNote(..)), "an empty note");
    assert!(app.launch.is_none());
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::ResumeRun(_)), "back to the dialog");
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "the tests live in tests/");
    // Esc and back: what was written is kept.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('n'));
    let text = screen(&mut app, 100, 30);
    assert!(text.contains("Note · a_draft"), "{text}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        launched(&mut app),
        ContinueRun {
            note: Some("the tests live in tests/".into()),
            ..plain
        }
    );
}

/// c_edit has no check, outputs or must_edit, and no conversation was
/// recorded: Recheck and Continue aren't offered, and their keys do
/// nothing. An agent that can't reopen a conversation hides Continue too.
#[test]
fn unavailable_actions_are_hidden_and_refused() {
    let (root, ws) = fixture("resume-hidden");
    write(
        &root,
        &flow_run(
            "20261203-100000-0000003-aa03",
            "c_edit",
            Status::Error,
            vec![unit(0, false, "claude", None)],
        ),
    );
    let mut other = flow_run(
        "20261203-100000-0000004-aa04",
        "a_draft",
        Status::Error,
        vec![unit(0, false, "aider", Some("s-4"))],
    );
    other.meta.brand = Some("aider".into());
    write(&root, &other);

    let mut app = app_on(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Char('R'));
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("Resume  r"), "{text}");
    assert!(!text.contains("Recheck"), "{text}");
    assert!(!text.contains("Continue conversations"), "{text}");
    for c in ['k', 'c'] {
        press(&mut app, KeyCode::Char(c));
        assert!(matches!(app.mode, Mode::ResumeRun(_)), "{c} is refused");
        assert!(app.launch.is_none());
    }
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal));

    select(&mut app, "a_draft");
    press(&mut app, KeyCode::Char('R'));
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("Recheck  k"), "{text}");
    assert!(!text.contains("Continue conversations"), "{text}");
}

/// Runs `R` can't continue say why instead: one that succeeded, one
/// already continued, one of a handover, and a flow never run.
#[test]
fn runs_that_cant_be_continued_say_why() {
    let (root, ws) = fixture("resume-not");
    write(
        &root,
        &flow_run(
            "20261203-100000-0000005-aa05",
            "a_draft",
            Status::Done,
            vec![unit(0, true, "claude", None)],
        ),
    );
    let mut resumed = flow_run(
        "20261203-100000-0000006-aa06",
        "c_edit",
        Status::Error,
        vec![unit(0, false, "claude", None)],
    );
    resumed.resumed_by = Some("20261203-110000-0000007-aa07".into());
    write(&root, &resumed);
    let mut handover = flow_run(
        "20261203-100000-0000008-aa08",
        "b_chain",
        Status::Error,
        vec![],
    );
    handover.kind = "chain".into();
    handover.tags = vec!["handover:h1".into()];
    handover.chain = vec![ChainLink {
        flow: "a_draft".into(),
        status: "failed".into(),
        ..ChainLink::default()
    }];
    write(&root, &handover);

    let mut app = app_on(ws);
    for (flow, says) in [
        ("a_draft", "succeeded — nothing to continue"),
        (
            "c_edit",
            "already continued as 20261203-110000-0000007-aa07",
        ),
        ("b_chain", "part of a handover"),
    ] {
        select(&mut app, flow);
        let text = screen(&mut app, 140, 40);
        assert!(!text.contains("R to continue"), "{flow}: {text}");
        press(&mut app, KeyCode::Char('R'));
        assert!(matches!(app.mode, Mode::Normal), "{flow}");
        let toast = app.toast.take().map(|t| t.0).unwrap_or_default();
        assert!(toast.contains(says), "{flow}: {toast}");
    }
    assert!(app.launch.is_none());

    let (_root, ws) = fixture("resume-none");
    let mut app = app_on(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Char('R'));
    let toast = app.toast.take().map(|t| t.0).unwrap_or_default();
    assert!(toast.contains("no recorded runs yet"), "{toast}");
    // Elsewhere R still resets the settings (after asking).
    press(&mut app, KeyCode::Char('7'));
    press(&mut app, KeyCode::Char('R'));
    assert!(matches!(app.mode, Mode::ConfirmReset));
}

/// A chain resumes from its broken link; a refused handover can be
/// rechecked; conversations are a flow-run thing.
#[test]
fn a_broken_chain_resumes_from_its_link() {
    let (root, ws) = fixture("resume-chain");
    let mut run = flow_run(
        "20261203-100000-0000009-aa09",
        "b_chain",
        Status::Error,
        vec![],
    );
    run.kind = "chain".into();
    run.error = None;
    run.chain = vec![
        ChainLink {
            flow: "a_draft".into(),
            status: "ok".into(),
            ..ChainLink::default()
        },
        ChainLink {
            flow: "c_edit".into(),
            status: "broken".into(),
            problems: vec!["out.md is empty".into()],
            ..ChainLink::default()
        },
    ];
    write(&root, &run);
    let mut app = app_on(ws);
    select(&mut app, "b_chain");
    press(&mut app, KeyCode::Char('R'));
    let text = screen(&mut app, 140, 40);
    for want in [
        "b_chain failed: 1 of 2 links ok — out.md is empty",
        "1 link kept · resumes at link 2 of 2",
        "Recheck  k",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
    assert!(!text.contains("Continue conversations"), "{text}");
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(launched(&mut app).id, run.id);
}

/// Back from a run launched in the UI: if it failed, the dialog opens by
/// itself. A run that succeeded, or a dry run, asks nothing.
#[test]
fn a_failed_run_is_offered_after_it() {
    let (root, ws) = fixture("resume-after");
    let mut app = app_on(ws.clone());
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('.'));
    ctrl(&mut app, 'r');
    assert!(app.launch.take().is_some());
    let carry = app.carry();

    // What the run recorded, in the UI's folder, after the launch.
    let mut run = flow_run(
        "20261203-100000-0000010-aa10",
        "c_edit",
        Status::Error,
        vec![
            unit(0, true, "claude", None),
            unit(1, false, "claude", None),
        ],
    );
    run.cwd = app.start_dir.display().to_string();
    run.started_at = crate::history::now_ms() + 1_000;
    write(&root, &run);

    let mut back = App::new(ws.clone());
    back.restore(carry);
    back.wait_for_history();
    let Mode::ResumeRun(offer) = &back.mode else {
        panic!("the dialog opens after a failed run");
    };
    assert_eq!(offer.run.id, run.id);
    press(&mut back, KeyCode::Esc);
    assert!(matches!(back.mode, Mode::Normal));

    // A dry run: nothing is offered (even with a failed run in history).
    let mut app = app_on(ws.clone());
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('.'));
    ctrl(&mut app, 'd');
    let carry = app.carry();
    let mut back = App::new(ws);
    back.restore(carry);
    back.wait_for_history();
    assert!(matches!(back.mode, Mode::Normal));
}

/// The dialog and its note box at tiny to large sizes: no panic, and its
/// buttons are clickable (a click outside dismisses it).
#[test]
fn renders_at_any_size_and_follows_the_mouse() {
    let (root, ws) = fixture("resume-sizes");
    let mut run = flow_run(
        "20261203-100000-0000011-aa11",
        "a_draft",
        Status::Error,
        vec![unit(0, false, "claude", Some("s-11"))],
    );
    run.cwd = "/somewhere/else/entirely/with/a/long/path".into();
    write(&root, &run);
    for (w, h) in [(1, 1), (12, 6), (40, 12), (60, 20), (80, 24), (140, 40)] {
        let mut app = app_on(ws.clone());
        select(&mut app, "a_draft");
        screen(&mut app, w, h);
        press(&mut app, KeyCode::Char('R'));
        for _ in 0..5 {
            screen(&mut app, w, h);
            press(&mut app, KeyCode::Right);
        }
        press(&mut app, KeyCode::Char('n'));
        type_text(&mut app, &"long note ".repeat(20));
        screen(&mut app, w, h);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        assert!(matches!(app.mode, Mode::Normal));
    }

    let mut app = app_on(ws);
    select(&mut app, "a_draft");
    press(&mut app, KeyCode::Char('R'));
    let mut term = Terminal::new(TestBackend::new(60, 24)).unwrap();
    term.draw(|f| render::draw(f, &mut app)).unwrap();
    let click = |app: &mut App, x: u16, y: u16| {
        let ev = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
        };
        mouse::on_mouse(app, ev);
    };
    click(&mut app, 0, 0);
    assert!(
        matches!(app.mode, Mode::Normal),
        "a click outside dismisses"
    );

    press(&mut app, KeyCode::Char('R'));
    term.draw(|f| render::draw(f, &mut app)).unwrap();
    let (rect, _) = app
        .hits
        .buttons
        .iter()
        .find(|(_, k)| k.code == KeyCode::Char('c'))
        .copied()
        .expect("a Continue button");
    click(&mut app, rect.x + 1, rect.y);
    assert!(launched(&mut app).continue_conversation);
}

/// One run of a flow (not one per file) used to be described in "units"
/// ("0 units kept · 1 to run again"), centred and wrapped mid-phrase. It
/// now speaks of the run, left-aligned, every line whole; a run per file
/// speaks of files (see `last_run_line_and_r_offer_every_action`).
#[test]
fn the_dialog_speaks_of_the_run_left_aligned() {
    let (root, ws) = fixture("resume-words");
    let mut single = flow_run(
        "20261203-100000-0000012-aa12",
        "a_draft",
        Status::Error,
        vec![unit(0, false, "claude", None)],
    );
    single.meta.each = false;
    write(&root, &single);
    let mut app = app_on(ws);
    select(&mut app, "a_draft");
    press(&mut app, KeyCode::Char('R'));
    for (w, h) in [(140, 40), (60, 30)] {
        let text = screen(&mut app, w, h);
        dump(&text);
        let dialog: Vec<&str> = text.lines().filter(|l| l.contains('║')).collect();
        let dialog = dialog.join("\n");
        assert!(!dialog.contains("unit"), "no jargon:\n{text}");
        assert!(!dialog.contains(" of 1 "), "no counts for one run:\n{text}");
        for want in [
            "║ a_draft failed — check",
            "║ Resuming runs it again;",
            "║ Run it again;",
        ] {
            assert!(
                text.contains(want),
                "missing {want:?} (left-aligned):\n{text}"
            );
        }
    }

    press(&mut app, KeyCode::Char('n'));
    let text = screen(&mut app, 100, 30);
    assert!(
        text.contains("added to its prompt when the run starts"),
        "{text}"
    );
    assert!(text.contains("alt+enter or ctrl+j: new line"), "{text}");
}
