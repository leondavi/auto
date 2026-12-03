//! The Run wizard step by step: moving forward and back keeps everything,
//! Next is refused with the reason and its fix, the "what to work on"
//! choices each flow gets, variables as fields of their own, the review
//! (with the command line and a refusal), ctrl+r from any step, and the
//! mouse. Uses the home of `flow_tests.rs`, plus a flow that needs no
//! target and one with its own files.

use std::fs;
use std::path::PathBuf;

use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::Terminal;

use super::app::{App, Mode};
use super::flow_tests::{ctrl, fixture, press, screen, type_text};
use super::mouse;
use super::render;
use super::run_tests::{dump, fg_of, focus, focused, open, set_field, wizard};
use super::theme;
use super::wizard::{Button, Field, Row, Step, Target};
use crate::config::Workspace;

/// The flow_tests home, plus `n_plain` (its prompt needs no target) and
/// `f_files` (works on its own `files`).
fn home(name: &str) -> (PathBuf, Workspace) {
    let (root, ws) = fixture(name);
    fs::write(root.join("prompts/q.md"), "Summarise the week").unwrap();
    fs::write(
        root.join("flows/n_plain.json"),
        r#"{"description": "Weekly summary", "prompts": ["q"]}"#,
    )
    .unwrap();
    // Through serde, so a Windows path's backslashes are escaped.
    let notes = root.join("work").join("notes.md").display().to_string();
    let flow = serde_json::json!({"description": "Own files", "prompts": ["p"], "files": [notes]});
    fs::write(root.join("flows/f_files.json"), flow.to_string()).unwrap();
    (root, ws)
}

/// a_draft on this folder, at Settings.
fn draft_settings(app: &mut App) {
    open(app, "a_draft");
    press(app, KeyCode::Char('.'));
    press(app, KeyCode::Right);
    assert_eq!(wizard(app).step, Step::Settings);
}

fn click(app: &mut App, x: u16, y: u16) {
    let ev = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    };
    mouse::on_mouse(app, ev);
}

/// Draw at 120x36 so the click map is current.
fn draw(app: &mut App) {
    let mut term = Terminal::new(TestBackend::new(120, 36)).unwrap();
    term.draw(|f| render::draw(f, app)).unwrap();
}

/// Click the button (or step) that replays `key`.
fn click_key(app: &mut App, key: KeyEvent) {
    draw(app);
    let (rect, _) = app
        .hits
        .buttons
        .iter()
        .find(|(_, k)| *k == key)
        .copied()
        .unwrap_or_else(|| panic!("nothing on screen replays {key:?}"));
    click(app, rect.x + 1, rect.y);
}

/// Click row `idx` of the current step (a choice, a setting, a file).
fn click_row(app: &mut App, idx: usize) {
    draw(app);
    let (rect, _) = app
        .hits
        .browser_items
        .iter()
        .find(|(_, i)| *i == idx)
        .copied()
        .unwrap_or_else(|| panic!("row {idx} isn't on screen"));
    click(app, rect.x + 2, rect.y);
}

fn alt(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::ALT)
}

/// Back and forth (keys, Back and Next) never loses a choice: the target,
/// a variable, the note, the agent; each step keeps its focused row.
#[test]
fn forward_and_back_keep_every_choice() {
    let (_root, ws) = home("wiz-keep");
    let mut app = App::new(ws);
    draft_settings(&mut app);
    set_field(&mut app, Field::Var("out".into()), "report.md");
    focus(&mut app, &Row::Field(Field::Note));
    press(&mut app, KeyCode::Enter);
    type_text(&mut app, "be brief");
    press(&mut app, KeyCode::Enter);
    focus(&mut app, &Row::Field(Field::Autonomy));
    press(&mut app, KeyCode::Enter); // plan
    press(&mut app, KeyCode::Right);
    assert_eq!(wizard(&app).step, Step::Review);

    press(&mut app, KeyCode::Esc);
    assert_eq!(wizard(&app).step, Step::Settings);
    assert_eq!(focused(&app), Row::Field(Field::Autonomy), "focus kept");
    press(&mut app, KeyCode::Left);
    assert_eq!(wizard(&app).step, Step::What);
    assert_eq!(app.run_choices.target, Target::Here);
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("Working on: this folder ("), "{text}");

    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    assert_eq!(wizard(&app).step, Step::Review);
    let c = &app.run_choices;
    assert_eq!(c.vars, [("out".to_string(), "report.md".to_string())]);
    assert_eq!(c.note.as_deref(), Some("be brief"));
    assert_eq!(c.autonomy, Some(crate::config::Autonomy::Plan));
    let text = screen(&mut app, 120, 36);
    for want in ["Note      be brief", "Autonomy  plan", "out=report.md"] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
}

/// Next from a step that's missing something stays, and says what and
/// how to fix it: nothing to work on, no files marked, a required
/// variable. Next looks unavailable meanwhile.
#[test]
fn next_is_refused_with_the_reason() {
    let (_root, ws) = home("wiz-refused");
    let mut app = App::new(ws);
    open(&mut app, "c_edit");
    let text = screen(&mut app, 120, 36);
    assert!(text.contains(super::preflight::NEEDS_TARGET), "{text}");
    assert!(!text.contains("Can't go on yet"), "a hint before trying");
    press(&mut app, KeyCode::Right);
    assert_eq!(wizard(&app).step, Step::What);
    let text = screen(&mut app, 120, 36);
    dump(&text);
    assert!(
        text.contains(
            "Can't go on yet: this flow needs something to work on: pick This folder or choose"
        ),
        "{text}"
    );

    // Choose files, mark nothing, come back: still nothing to work on.
    app.run_choices.target = Target::Files;
    press(&mut app, KeyCode::Right);
    assert_eq!(wizard(&app).step, Step::What);
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("no files marked yet"), "{text}");
    press(&mut app, KeyCode::Esc);

    draft_settings(&mut app);
    assert_eq!(
        fg_of(&mut app, 120, 36, "Next ▶"),
        Some(theme::FAINT),
        "Next looks unavailable"
    );
    press(&mut app, KeyCode::Right);
    assert_eq!(wizard(&app).step, Step::Settings);
    let text = screen(&mut app, 120, 36);
    assert!(
        text.contains("Can't go on yet: out is required: press enter on it and type a value"),
        "{text}"
    );
    set_field(&mut app, Field::Var("out".into()), "o.md");
    press(&mut app, KeyCode::Right);
    assert_eq!(wizard(&app).step, Step::Review);
}

/// What to work on, per flow: This folder (`--path .`), No files for a
/// flow that needs none, and the flow's own files when it has some.
#[test]
fn this_folder_no_files_and_the_flows_files() {
    let (root, ws) = home("wiz-targets");
    let mut app = App::new(ws);

    // No target needed: "No files" is offered, and chosen to begin with.
    open(&mut app, "n_plain");
    assert_eq!(app.run_choices.target, Target::NoFiles);
    assert_eq!(focused(&app), Row::Button(Button::Next));
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("No files"), "{text}");
    assert!(text.contains("Working on: no files"), "{text}");
    ctrl(&mut app, 'r');
    let launch = app.launch.take().expect("a launch");
    assert!(launch.args.paths.is_empty());
    app.quit = false;

    // Its own files: offered and chosen; This folder still wins if picked.
    open(&mut app, "f_files");
    assert_eq!(app.run_choices.target, Target::FlowFiles);
    let text = screen(&mut app, 140, 36);
    assert!(text.contains("The flow's own files"), "{text}");
    assert!(text.contains("notes.md"), "{text}");
    assert!(!text.contains("No files"), "{text}");
    ctrl(&mut app, 'd');
    let launch = app.launch.take().expect("a launch");
    assert!(launch.args.paths.is_empty(), "the flow's files");
    app.quit = false;
    open(&mut app, "f_files");
    focus(&mut app, &Row::Choice(Target::Here));
    press(&mut app, KeyCode::Enter);
    ctrl(&mut app, 'd');
    let launch = app.launch.take().expect("a launch");
    assert_eq!(launch.args.paths, [app.start_dir.display().to_string()]);
    let _ = root;
}

/// Each variable is a field: its name (`*` when required), description,
/// and its default as a hint; empty text brings the default back.
#[test]
fn variables_are_fields() {
    let (_root, ws) = home("wiz-vars");
    let mut app = App::new(ws);
    draft_settings(&mut app);
    assert_eq!(focused(&app), Row::Field(Field::Var("out".into())));
    let text = screen(&mut app, 120, 36);
    dump(&text);
    for want in [
        "Variables  (* required)",
        "out *",
        "not set yet",
        "where to write",
        "theme",
        "dark (default)",
        "Run options",
        "Agent     claude (default)",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
    set_field(&mut app, Field::Var("theme".into()), "light");
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("light"), "{text}");
    set_field(&mut app, Field::Var("theme".into()), "");
    assert!(app.run_choices.vars.is_empty());
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("dark (default)"), "{text}");
}

/// Review says what will happen: the flow, what it works on, agent and
/// model, autonomy, variables, note, folders (read-only marked), outputs,
/// checks, cost cap, and the same run as a command. A run that can't start
/// says why, with Run dimmed, and pressing it goes where it's fixed.
#[test]
fn review_shows_the_run_and_its_command() {
    let (_root, ws) = home("wiz-review");
    let mut app = App::new(ws);
    draft_settings(&mut app);
    set_field(&mut app, Field::Var("out".into()), "report.md");
    press(&mut app, KeyCode::Right);
    let text = screen(&mut app, 120, 36);
    dump(&text);
    for want in [
        "Ready. This is what will happen:",
        "Runs      a_draft",
        "On        this folder (",
        "Agent     claude (default) · model: the agent's default",
        "Autonomy  plan (flow)",
        "Variables out=report.md, theme: dark (default)",
        "Note      none",
        "Max cost  $2.50 (flow)",
        "Folders   ../logs, ../data (read-only)",
        "Outputs   {{out}}",
        "Checks    must change a file · test -s {{out}}",
        "Command   auto a_draft --path . --var out=report.md",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
    assert_eq!(fg_of(&mut app, 120, 36, "▶ Run"), Some(theme::BG));

    app.run_choices.brand = Some("nope".into());
    let text = screen(&mut app, 120, 36);
    assert!(
        text.contains(
            "Can't run yet: auto doesn't know the agent 'nope': choose another in Settings"
        ),
        "{text}"
    );
    assert!(text.contains("--brand nope"), "{text}");
    let run = fg_of(&mut app, 120, 36, "▶ Run");
    assert_ne!(run, Some(theme::BG), "Run looks unavailable");
    press(&mut app, KeyCode::Enter); // ▶ Run
    assert!(app.launch.is_none());
    assert_eq!(wizard(&app).step, Step::Settings, "where it's fixed");
    assert!(wizard(&app).tried);
}

/// ctrl+r / ctrl+d run from any step when nothing is missing (also from
/// the file browser), and otherwise go to the step that needs attention.
#[test]
fn ctrl_r_runs_from_any_step() {
    let (root, ws) = home("wiz-ctrl-r");
    let mut app = App::new(ws.clone());
    open(&mut app, "a_draft");
    press(&mut app, KeyCode::Char('.'));
    ctrl(&mut app, 'r');
    assert!(app.launch.is_none());
    assert_eq!(wizard(&app).step, Step::Settings, "out is missing");
    set_field(&mut app, Field::Var("out".into()), "o.md");
    press(&mut app, KeyCode::Esc);
    assert_eq!(wizard(&app).step, Step::What);
    ctrl(&mut app, 'r');
    let launch = app.launch.take().expect("from step 1");
    assert!(!launch.args.dry_run);

    let mut app = App::new(ws.clone());
    draft_settings(&mut app);
    set_field(&mut app, Field::Var("out".into()), "o.md");
    ctrl(&mut app, 'd');
    assert!(app.launch.take().expect("from Settings").args.dry_run);

    let mut app = App::new(ws);
    open(&mut app, "c_edit");
    focus(&mut app, &Row::Choice(Target::Files));
    press(&mut app, KeyCode::Enter);
    type_text(
        &mut app,
        &root.join("work").join("notes.md").display().to_string(),
    );
    press(&mut app, KeyCode::Enter);
    ctrl(&mut app, 'd');
    let launch = app.launch.take().expect("from the browser");
    assert_eq!(launch.args.paths.len(), 1);
}

/// The mouse: a choice, a setting, Next and Back, the steps of the step
/// bar (only those reached), Dry run.
#[test]
fn clicks_follow_the_wizard() {
    let (_root, ws) = home("wiz-clicks");
    let mut app = App::new(ws);
    open(&mut app, "a_draft");
    click_row(&mut app, 0); // This folder
    assert_eq!(app.run_choices.target, Target::Here);
    click_key(&mut app, alt(KeyCode::Right)); // Next
    assert_eq!(wizard(&app).step, Step::Settings);

    // Step 3 isn't reached yet: its label does nothing.
    draw(&mut app);
    let step3 = alt(KeyCode::Char('3'));
    assert!(!app.hits.buttons.iter().any(|(_, k)| *k == step3));
    click_key(&mut app, alt(KeyCode::Char('1')));
    assert_eq!(wizard(&app).step, Step::What);
    click_key(&mut app, alt(KeyCode::Char('2')));
    assert_eq!(wizard(&app).step, Step::Settings);

    // A click on a setting edits it.
    click_row(&mut app, 0); // out
    assert!(wizard(&app).editing.is_some());
    type_text(&mut app, "o.md");
    press(&mut app, KeyCode::Enter);
    click_key(&mut app, alt(KeyCode::Right));
    assert_eq!(wizard(&app).step, Step::Review);
    click_key(&mut app, alt(KeyCode::Left)); // Back
    assert_eq!(wizard(&app).step, Step::Settings);
    click_key(&mut app, alt(KeyCode::Char('3')));
    assert_eq!(wizard(&app).step, Step::Review);
    click_key(&mut app, ctrl_key('d')); // Dry run
    let launch = app.launch.take().expect("a dry run");
    assert!(launch.args.dry_run);
    assert!(matches!(app.mode, Mode::Normal));
}

fn ctrl_key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

/// The file browser opens from "Choose files or folders…", marks with
/// space or a click on a selected row, and its marks are what the run
/// works on; "this folder" can be marked there too.
#[test]
fn the_browser_marks_files() {
    let (root, ws) = home("wiz-browser");
    let mut app = App::new(ws);
    app.start_dir = root.clone();
    open(&mut app, "c_edit");
    focus(&mut app, &Row::Choice(Target::Files));
    press(&mut app, KeyCode::Enter);
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("Marked: 0"), "{text}");
    type_text(&mut app, "work");
    press(&mut app, KeyCode::Enter); // open work/
    press(&mut app, KeyCode::Char(' ')); // mark notes.md
    click_key(&mut app, alt(KeyCode::Left)); // ✓ Done
    assert!(!wizard(&app).browsing);
    assert_eq!(app.run_choices.target, Target::Files);
    assert_eq!(focused(&app), Row::Button(Button::Next));
    let text = screen(&mut app, 120, 36);
    assert!(
        text.contains(&format!(
            "Working on: {}",
            std::path::Path::new("work").join("notes.md").display()
        )),
        "relative to this folder: {text}"
    );
}
