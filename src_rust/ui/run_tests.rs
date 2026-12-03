//! Running a flow from the UI, as a newcomer would: a flow whose prompts
//! use `{{path}}` and has no `files` (it used to leave the UI and fail at
//! once), "this folder" as the target, the Run button reached with the
//! arrows and enter, the note (`--note`) in its multi-line editor, pasting,
//! and every one of these screens at any size.

use std::fs;

use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;
use ratatui::Terminal;

use super::app::{App, Mode};
use super::flow_tests::{ctrl, fixture, press, screen, select, type_text};
use super::render;
use super::run_dialog::Focus;
use super::theme;

fn alt_enter(app: &mut App) {
    app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
}

/// Print a screen when AUTO_UI_DUMP is set (for eyeballing layouts).
fn dump(text: &str) {
    if std::env::var_os("AUTO_UI_DUMP").is_some() {
        println!("{text}\n");
    }
}

/// The foreground colour of the first cell of `needle` on screen.
fn fg_of(app: &mut App, w: u16, h: u16, needle: &str) -> Option<Color> {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| render::draw(f, app)).unwrap();
    let buf = term.backend().buffer();
    for y in 0..h {
        let row: Vec<String> = (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect();
        let line = row.concat();
        if let Some(byte) = line.find(needle) {
            let col = line[..byte].chars().count() as u16;
            return Some(buf[(col, y)].fg);
        }
    }
    None
}

/// The user's case: c_edit's prompt works on {{path}} and the flow has no
/// `files`. With nothing marked, the dialog says why it can't run and the
/// Run button looks unavailable; ctrl+r stays in the UI. `.` marks this
/// folder, and the run starts on it.
#[test]
fn a_run_that_cant_start_stays_in_the_dialog() {
    let (_root, ws) = fixture("run-target");
    let mut app = App::new(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Enter);
    let text = screen(&mut app, 120, 36);
    dump(&text);
    for want in [
        "Targets  none yet: this flow needs one",
        "Can't run yet: it needs a target. Mark a file or folder with space, or press . to use this folder.",
        "this folder",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
    assert_eq!(
        fg_of(&mut app, 120, 36, "▶ Run"),
        Some(theme::FAINT),
        "Run looks unavailable"
    );

    ctrl(&mut app, 'r');
    assert!(app.launch.is_none() && !app.quit, "the UI stays");
    let Mode::LaunchFlow(dialog) = &app.mode else {
        panic!("still in the Run dialog");
    };
    assert!(dialog.tried);
    ctrl(&mut app, 'd');
    assert!(app.launch.is_none(), "a dry run can't start either");

    press(&mut app, KeyCode::Char('.'));
    let text = screen(&mut app, 120, 36);
    dump(&text);
    assert!(!text.contains("Can't run yet"), "{text}");
    assert!(text.contains("Targets  1 this folder ("), "{text}");
    ctrl(&mut app, 'r');
    let launch = app.launch.take().expect("a launch");
    assert_eq!(launch.args.paths, [app.start_dir.display().to_string()]);
    assert!(launch
        .headline()
        .starts_with("running c_edit on this folder"));
}

/// Each refusal names the key that fixes it: a missing variable (ctrl+v),
/// an agent auto doesn't know (ctrl+b), one run per file for a chain
/// (ctrl+e); a chain's first link needs a target like a flow does.
#[test]
fn refusals_name_the_key_that_fixes_them() {
    let (_root, ws) = fixture("run-refusals");
    let mut app = App::new(ws);
    let reason = |app: &mut App| {
        let marked = match &app.mode {
            Mode::LaunchFlow(d) => d.browser.marked.clone(),
            _ => panic!("Run dialog expected"),
        };
        app.run_refusal(&marked)
            .map(|r| r.reason)
            .unwrap_or_default()
    };

    select(&mut app, "a_draft");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('.'));
    assert_eq!(
        reason(&mut app),
        "it needs a value for out. Press ctrl+v to set it."
    );
    app.run_choices.vars = vec![("out".into(), "out.md".into())];
    assert_eq!(reason(&mut app), "");
    app.run_choices.brand = Some("nope".into());
    assert_eq!(
        reason(&mut app),
        "auto doesn't know the agent 'nope'. Press ctrl+b to choose another."
    );
    app.run_choices.brand = None;
    press(&mut app, KeyCode::Esc);

    select(&mut app, "b_chain");
    press(&mut app, KeyCode::Enter);
    app.run_choices.vars = vec![("out".into(), "out.md".into())];
    assert!(
        reason(&mut app).starts_with("it needs a target."),
        "{}",
        reason(&mut app)
    );
    press(&mut app, KeyCode::Char('.'));
    assert_eq!(reason(&mut app), "");
    ctrl(&mut app, 'e');
    assert!(
        reason(&mut app).contains("Press ctrl+e"),
        "{}",
        reason(&mut app)
    );
}

/// With the arrows and enter alone: enter on the "this folder" row at the
/// top marks it; ↓ past the last file reaches the Run button; ←/→ move
/// between the buttons; enter presses one. Tab jumps to Run too.
#[test]
fn run_with_arrows_and_enter_alone() {
    let (_root, ws) = fixture("run-keys");
    let mut app = App::new(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Enter);
    // The "this folder" row is at the top of the list.
    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Down);
    let Mode::LaunchFlow(dialog) = &app.mode else {
        panic!("Run dialog expected");
    };
    assert_eq!(dialog.focus, Focus::Run);
    assert_eq!(dialog.browser.marked, [app.start_dir.clone()]);
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("←→ choose · enter press"), "{text}");
    assert_eq!(
        fg_of(&mut app, 120, 36, "▶ Run"),
        Some(theme::BG),
        "Run has the focus"
    );

    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter); // Cancel
    assert!(matches!(app.mode, Mode::Normal) && app.launch.is_none());

    press(&mut app, KeyCode::Enter); // the dialog again, folder still marked
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    let launch = app.launch.take().expect("Run pressed with enter");
    assert!(!launch.args.dry_run);
    assert_eq!(launch.args.paths, [app.start_dir.display().to_string()]);
}

/// ctrl+n writes the run's note in the multi-line editor: alt+enter starts
/// a line, a paste keeps its lines (and never confirms), every line shows,
/// enter keeps it, the chip shows it, and it reaches FlowArgs.note.
#[test]
fn the_note_reaches_the_run() {
    let (_root, ws) = fixture("run-note");
    let mut app = App::new(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('.'));
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("note: none"), "{text}");

    ctrl(&mut app, 'n');
    assert!(matches!(app.mode, Mode::RunNote(..)));
    type_text(&mut app, "keep the public API");
    alt_enter(&mut app);
    type_text(&mut app, "and the tests");
    app.on_paste("\r\nthe tests live in tests/\nnot test/");
    assert!(
        matches!(app.mode, Mode::RunNote(..)),
        "a paste never confirms"
    );
    let text = screen(&mut app, 100, 30);
    dump(&text);
    for want in [
        "Note · c_edit",
        "keep the public API",
        "and the tests",
        "the tests live in tests/",
        "not test/",
        "alt+enter or ctrl+j: new line",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::LaunchFlow(_)));
    let text = screen(&mut app, 140, 36);
    assert!(text.contains("note: keep the public API and the"), "{text}");

    // esc in the editor leaves the note as it was.
    ctrl(&mut app, 'n');
    ctrl(&mut app, 'u');
    press(&mut app, KeyCode::Esc);
    ctrl(&mut app, 'r');
    let launch = app.launch.take().expect("a launch");
    assert_eq!(
        launch.args.note.as_deref(),
        Some("keep the public API\nand the tests\nthe tests live in tests/\nnot test/")
    );
}

/// Pasting goes into the box that has the keyboard, never as keys: one
/// line in a single-line box, the first line into the browser's filter.
#[test]
fn paste_goes_into_the_box() {
    let (_root, ws) = fixture("run-paste");
    let mut app = App::new(ws);
    select(&mut app, "a_draft");
    press(&mut app, KeyCode::Enter);
    app.on_paste("work\nignored");
    let Mode::LaunchFlow(dialog) = &app.mode else {
        panic!("Run dialog expected");
    };
    assert_eq!(dialog.browser.filter, "work");
    press(&mut app, KeyCode::Esc); // clears the filter

    ctrl(&mut app, 'v');
    app.on_paste("out=deck.html\n");
    assert!(
        matches!(app.mode, Mode::RunInput(..)),
        "a paste never confirms"
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.run_choices.vars, [("out".into(), "deck.html".into())]);
}

/// The details pane used to wrap a long description back to the border,
/// losing its indent; wrapped rows now start under the text.
#[test]
fn details_keep_their_indent_when_wrapped() {
    let (root, ws) = fixture("run-indent");
    fs::write(
        root.join("flows/e_long.json"),
        r#"{"description": "Design, build and audit a 2D Erlang/OTP game rendered with wx: supervised processes, links and monitors, frame pacing, double buffering and jitter", "prompts": ["p"]}"#,
    )
    .unwrap();
    let mut app = App::new(ws);
    select(&mut app, "e_long");
    let text = screen(&mut app, 100, 30);
    dump(&text);
    let flush = text.lines().find(|l| {
        l.char_indices().any(|(i, c)| {
            c == '│' && l[i + c.len_utf8()..].starts_with(|n: char| n.is_ascii_alphabetic())
        })
    });
    assert!(
        flush.is_none(),
        "a row starts at the border: {flush:?}\n{text}"
    );
    assert!(text.contains("│ wx: supervised processes"), "{text}");
    // The source row keeps its column (a long path is shortened with `…`
    // where the temporary folder's path is long, as on macOS).
    assert!(text.lines().any(|l| l.contains("source    ")), "{text}");
}

/// The Run dialog in every state, the note editors and the resume dialog
/// from 1x1 to 140x40: no panic.
#[test]
fn renders_at_any_size() {
    let (_root, ws) = fixture("run-sizes");
    for (w, h) in [
        (1, 1),
        (5, 3),
        (12, 6),
        (40, 12),
        (60, 20),
        (80, 24),
        (140, 40),
    ] {
        let mut app = App::new(ws.clone());
        for name in ["a_draft", "b_chain", "c_edit"] {
            select(&mut app, name);
            press(&mut app, KeyCode::Enter);
            screen(&mut app, w, h);
            ctrl(&mut app, 'r'); // refused: shown as an error
            screen(&mut app, w, h);
            press(&mut app, KeyCode::Tab);
            screen(&mut app, w, h);
            press(&mut app, KeyCode::Right);
            screen(&mut app, w, h);
            press(&mut app, KeyCode::Up);
            ctrl(&mut app, 'n');
            type_text(&mut app, &"a long note ".repeat(30));
            app.on_paste("\nline\nline\nline\nline\nline\nline\nline");
            screen(&mut app, w, h);
            for code in [KeyCode::Up, KeyCode::Home, KeyCode::Up, KeyCode::End] {
                press(&mut app, code);
                screen(&mut app, w, h);
            }
            press(&mut app, KeyCode::Enter);
            screen(&mut app, w, h);
            press(&mut app, KeyCode::Esc);
            assert!(matches!(app.mode, Mode::Normal), "{name} at {w}x{h}");
        }
    }
}
