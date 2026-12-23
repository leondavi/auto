//! Running a flow from the UI, as a newcomer would: a flow whose prompts
//! use `{{path}}` and has no `files` (it used to leave the UI and fail at
//! once), "this folder" as the target, the whole wizard walked with the
//! arrows and enter, the note (`--note`) in its multi-line editor,
//! pasting, and every one of these screens at any size.

use std::fs;

use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;
use ratatui::Terminal;

use super::app::{App, Mode};
use super::flow_tests::{ctrl, fixture, press, screen, select, type_text};
use super::preflight::{FixAt, CHAIN_EACH, NEEDS_TARGET};
use super::render;
use super::theme;
use super::wizard::{Field, Row, RunWizard, Step, Target};

fn alt_enter(app: &mut App) {
    app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
}

/// Print a screen when AUTO_UI_DUMP is set (for eyeballing layouts).
pub(super) fn dump(text: &str) {
    if std::env::var_os("AUTO_UI_DUMP").is_some() {
        println!("{text}\n");
    }
}

/// The open wizard (panics when it isn't open).
pub(super) fn wizard(app: &App) -> &RunWizard {
    match &app.mode {
        Mode::RunWizard(w) => w,
        other => panic!(
            "the Run wizard isn't open: {other:?} (last toast: {:?})",
            app.toast.as_ref().map(|t| &t.0)
        ),
    }
}

/// Select `name` on the Flows tab and open its wizard.
pub(super) fn open(app: &mut App, name: &str) {
    select(app, name);
    press(app, KeyCode::Enter);
    assert_eq!(wizard(app).step, Step::What);
}

/// The focused row of the wizard.
pub(super) fn focused(app: &App) -> Row {
    let ctx = app.wizard_ctx().expect("a flow");
    let w = wizard(app);
    w.rows(&ctx, &app.run_choices)[w.cursor()].clone()
}

/// Move the focus (↓, wrapping with tab) to `row` on the current step.
pub(super) fn focus(app: &mut App, row: &Row) {
    for _ in 0..30 {
        if focused(app) == *row {
            return;
        }
        press(app, KeyCode::Tab);
    }
    panic!("no row {row:?} on this step");
}

/// Edit a text setting: focus it, enter, clear, type, enter.
pub(super) fn set_field(app: &mut App, field: Field, text: &str) {
    focus(app, &Row::Field(field));
    press(app, KeyCode::Enter);
    ctrl(app, 'u');
    type_text(app, text);
    press(app, KeyCode::Enter);
}

/// The foreground colour of the first cell of `needle` on screen.
pub(super) fn fg_of(app: &mut App, w: u16, h: u16, needle: &str) -> Option<Color> {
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
/// `files`. The wizard opens on "What to work on" with nothing chosen,
/// says what is missing, and Next looks unavailable; ctrl+r stays in the
/// UI. This folder is the first choice, and the run starts on it.
#[test]
fn a_run_that_cant_start_stays_in_the_wizard() {
    let (_root, ws) = fixture("run-target");
    let mut app = App::new(ws);
    open(&mut app, "c_edit");
    let text = screen(&mut app, 120, 36);
    dump(&text);
    for want in [
        "1 What to work on  ›  2 Settings  ›  3 Review",
        "Working on: nothing yet",
        "This folder",
        "Choose files or folders…",
        NEEDS_TARGET,
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
    assert!(!text.contains("No files"), "it needs a target: {text}");
    assert_eq!(
        fg_of(&mut app, 120, 36, "Next ▶"),
        Some(theme::FAINT),
        "Next looks unavailable"
    );

    ctrl(&mut app, 'r');
    assert!(app.launch.is_none() && !app.quit, "the UI stays");
    assert!(wizard(&app).tried);
    assert_eq!(wizard(&app).step, Step::What);
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("Can't go on yet: this flow needs"), "{text}");
    ctrl(&mut app, 'd');
    assert!(app.launch.is_none(), "a dry run can't start either");

    press(&mut app, KeyCode::Home);
    press(&mut app, KeyCode::Enter); // This folder
    let text = screen(&mut app, 120, 36);
    dump(&text);
    assert!(!text.contains("Can't go on yet"), "{text}");
    assert!(text.contains("Working on: this folder ("), "{text}");
    ctrl(&mut app, 'r');
    let launch = app.launch.take().expect("a launch");
    assert_eq!(launch.args.paths, [app.start_dir.display().to_string()]);
    assert!(launch
        .headline()
        .starts_with("running c_edit on this folder"));
}

/// Each refusal says what is missing and where it is fixed: a missing
/// variable or an unknown agent in Settings, a target or one run for all
/// (a chain) in step 1; a chain's first link needs a target like a flow.
#[test]
fn refusals_say_where_to_fix_them() {
    let (_root, ws) = fixture("run-refusals");
    let mut app = App::new(ws);
    let here = [app.start_dir.clone()];
    let refusal = |app: &mut App, targets: &[std::path::PathBuf]| app.run_refusal(targets);

    open(&mut app, "a_draft");
    let r = refusal(&mut app, &here).expect("refused");
    assert_eq!(r.reason, "out is required: give it a value in Settings");
    assert_eq!(r.fix, FixAt::Settings);
    app.run_choices.vars = vec![("out".into(), "out.md".into())];
    assert!(refusal(&mut app, &here).is_none());
    app.run_choices.brand = Some("nope".into());
    let r = refusal(&mut app, &here).expect("refused");
    assert_eq!(
        r.reason,
        "auto doesn't know the agent 'nope': choose another in Settings"
    );
    assert_eq!(r.fix, FixAt::Settings);
    app.run_choices.brand = None;
    press(&mut app, KeyCode::Esc);

    open(&mut app, "b_chain");
    app.run_choices.vars = vec![("out".into(), "out.md".into())];
    let r = refusal(&mut app, &[]).expect("refused");
    assert_eq!((r.reason.as_str(), r.fix), (NEEDS_TARGET, FixAt::Targets));
    assert!(refusal(&mut app, &here).is_none());
    app.run_choices.each = true;
    let r = refusal(&mut app, &here).expect("refused");
    assert_eq!((r.reason.as_str(), r.fix), (CHAIN_EACH, FixAt::Targets));
}

/// With the arrows and enter alone: enter on This folder chooses it and
/// moves to Next; enter goes on; on the buttons ←/→ walk along them and
/// past the first one back a step; esc goes back, and on step 1 cancels.
/// Reopened, the choices are still there.
#[test]
fn run_with_arrows_and_enter_alone() {
    let (_root, ws) = fixture("run-keys");
    let mut app = App::new(ws);
    open(&mut app, "c_edit");
    assert_eq!(focused(&app), Row::Choice(Target::Here));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.run_choices.target, Target::Here);
    assert_eq!(focused(&app), Row::Button(super::wizard::Button::Next));
    press(&mut app, KeyCode::Enter);
    assert_eq!(wizard(&app).step, Step::Settings);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter); // Next
    assert_eq!(wizard(&app).step, Step::Review);
    let text = screen(&mut app, 120, 36);
    assert!(text.contains(" ←→  choose a button"), "{text}");
    assert!(text.contains(" enter  press"), "{text}");
    assert_eq!(
        fg_of(&mut app, 120, 36, "▶ Run"),
        Some(theme::BG),
        "Run has the focus"
    );

    press(&mut app, KeyCode::Left); // Dry run
    press(&mut app, KeyCode::Left); // ◀ Back
    press(&mut app, KeyCode::Left); // past the first button: back a step
    assert_eq!(wizard(&app).step, Step::Settings);
    press(&mut app, KeyCode::Right);
    assert_eq!(wizard(&app).step, Step::Review);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert_eq!(wizard(&app).step, Step::What);
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal) && app.launch.is_none());

    // Again: the folder is still chosen, and Next has the focus.
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.run_choices.target, Target::Here);
    assert_eq!(wizard(&app).reached, Step::Review);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter); // ▶ Run
    let launch = app.launch.take().expect("Run pressed with enter");
    assert!(!launch.args.dry_run);
    assert_eq!(launch.args.paths, [app.start_dir.display().to_string()]);
}

/// The note is a setting: enter opens the multi-line editor; alt+enter
/// starts a line, a paste keeps its lines (and never confirms), every line
/// shows, enter keeps it, the form shows it, and it reaches FlowArgs.note.
#[test]
fn the_note_reaches_the_run() {
    let (_root, ws) = fixture("run-note");
    let mut app = App::new(ws);
    open(&mut app, "c_edit");
    press(&mut app, KeyCode::Char('.'));
    press(&mut app, KeyCode::Right);
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("Note      none"), "{text}");

    focus(&mut app, &Row::Field(Field::Note));
    press(&mut app, KeyCode::Enter);
    assert!(wizard(&app).note.is_some());
    type_text(&mut app, "keep the public API");
    alt_enter(&mut app);
    type_text(&mut app, "and the tests");
    app.on_paste("\r\nthe tests live in tests/\nnot test/");
    assert!(wizard(&app).note.is_some(), "a paste never confirms");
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
    assert!(wizard(&app).note.is_none());
    let text = screen(&mut app, 140, 36);
    assert!(
        text.contains("Note      keep the public API and the"),
        "{text}"
    );

    // esc in the editor leaves the note as it was.
    press(&mut app, KeyCode::Enter);
    ctrl(&mut app, 'u');
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Right);
    let text = screen(&mut app, 140, 36);
    assert!(text.contains("Note      keep the public API"), "{text}");
    ctrl(&mut app, 'r');
    let launch = app.launch.take().expect("a launch");
    assert_eq!(
        launch.args.note.as_deref(),
        Some("keep the public API\nand the tests\nthe tests live in tests/\nnot test/")
    );
}

/// Pasting goes into what has the keyboard, never as keys: the first line
/// into the browser's filter, one line into a setting being edited.
#[test]
fn paste_goes_into_the_box() {
    let (_root, ws) = fixture("run-paste");
    let mut app = App::new(ws);
    open(&mut app, "a_draft");
    focus(&mut app, &Row::Choice(Target::Files));
    press(&mut app, KeyCode::Enter);
    assert!(wizard(&app).browsing);
    app.on_paste("work\nignored");
    assert_eq!(wizard(&app).browser.filter, "work");
    press(&mut app, KeyCode::Esc); // clears the filter
    press(&mut app, KeyCode::Esc); // done
    assert!(!wizard(&app).browsing);

    press(&mut app, KeyCode::Char('.'));
    press(&mut app, KeyCode::Right);
    assert_eq!(focused(&app), Row::Field(Field::Var("out".into())));
    press(&mut app, KeyCode::Enter);
    app.on_paste("deck.html\n");
    assert!(wizard(&app).editing.is_some(), "a paste never confirms");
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
    assert!(text.contains("│ with wx: supervised processes"), "{text}");
    // The source row keeps its column (a long path is shortened with `…`
    // where the temporary folder's path is long, as on macOS).
    assert!(text.lines().any(|l| l.contains("source    ")), "{text}");
}

/// Every step of the wizard in every state, the browser, a setting being
/// edited and the note editor, from 1x1 to 140x40: no panic.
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
        (120, 36),
        (140, 40),
    ] {
        let mut app = App::new(ws.clone());
        for name in ["a_draft", "b_chain", "c_edit"] {
            open(&mut app, name);
            screen(&mut app, w, h);
            ctrl(&mut app, 'r'); // refused: shown as an error
            screen(&mut app, w, h);
            focus(&mut app, &Row::Choice(Target::Files));
            press(&mut app, KeyCode::Enter);
            screen(&mut app, w, h); // the browser
            press(&mut app, KeyCode::Esc);
            press(&mut app, KeyCode::Char('.'));
            press(&mut app, KeyCode::Right);
            screen(&mut app, w, h); // settings
            press(&mut app, KeyCode::Enter);
            type_text(&mut app, &"a long value ".repeat(10));
            screen(&mut app, w, h); // a setting being edited
            press(&mut app, KeyCode::Esc);
            focus(&mut app, &Row::Field(Field::Note));
            press(&mut app, KeyCode::Enter);
            type_text(&mut app, &"a long note ".repeat(30));
            app.on_paste("\nline\nline\nline\nline\nline\nline\nline");
            screen(&mut app, w, h);
            for code in [KeyCode::Up, KeyCode::Home, KeyCode::Up, KeyCode::End] {
                press(&mut app, code);
                screen(&mut app, w, h);
            }
            press(&mut app, KeyCode::Enter);
            app.run_choices.vars = vec![("out".into(), "o.md".into())];
            press(&mut app, KeyCode::Right);
            screen(&mut app, w, h); // review
            press(&mut app, KeyCode::Esc);
            press(&mut app, KeyCode::Esc);
            press(&mut app, KeyCode::Esc);
            assert!(matches!(app.mode, Mode::Normal), "{name} at {w}x{h}");
        }
    }
}
