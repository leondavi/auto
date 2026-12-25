//! The Run wizard's less common options, as a run from the terminal has
//! them: the model, files per agent (`--batch`), and under "More options"
//! retries, fallback agents, a timeout, an extra check and folders. Each
//! reaches the launched run's `FlowArgs`, shows on the Review step and in
//! its command line, and is checked before the run as the run checks it.

use std::fs;
use std::path::PathBuf;

use ratatui::crossterm::event::KeyCode;

use super::app::App;
use super::flow_tests::{ctrl, fixture, press, screen};
use super::run_tests::{dump, focus, open, set_field, wizard};
use super::wizard::{Field, Row, Step, Target};
use crate::config::Workspace;

/// The flow_tests home, plus `g_batch` (its prompt names every file, so an
/// agent can take several) and `h_each` (one file at a time), both on two
/// files of their own.
fn home(name: &str) -> (PathBuf, Workspace) {
    let (root, ws) = fixture(name);
    fs::write(root.join("work/b.md"), "b").unwrap();
    fs::write(root.join("prompts/all.md"), "Tidy each of {{files}}").unwrap();
    let files = [
        root.join("work").join("notes.md").display().to_string(),
        root.join("work").join("b.md").display().to_string(),
    ];
    let batch = serde_json::json!({"description": "Batchable", "prompts": ["all"], "files": files});
    fs::write(root.join("flows/g_batch.json"), batch.to_string()).unwrap();
    let each = serde_json::json!({"description": "One by one", "prompts": ["p"], "files": files,
                                  "vars": {"out": {"default": "o.md"}}});
    fs::write(root.join("flows/h_each.json"), each.to_string()).unwrap();
    (root, ws)
}

/// a_draft on this folder, its required variable set, at Settings.
fn draft_settings(app: &mut App) {
    open(app, "a_draft");
    press(app, KeyCode::Char('.'));
    press(app, KeyCode::Right);
    assert_eq!(wizard(app).step, Step::Settings);
    set_field(app, Field::Var("out".into()), "report.md");
}

/// The model, then every option under "More options", reach the run, the
/// review and its command line.
#[test]
fn more_options_reach_the_launch() {
    let (_root, ws) = home("opt-more");
    let mut app = App::new(ws);
    draft_settings(&mut app);
    let text = screen(&mut app, 100, 30);
    assert!(text.contains("▸ More options"), "{text}");
    assert!(!text.contains("Retries"), "hidden until asked for: {text}");

    set_field(&mut app, Field::Model, "o3");
    focus(&mut app, &Row::More);
    press(&mut app, KeyCode::Enter);
    assert!(app.run_choices.more);
    focus(&mut app, &Row::Field(Field::Retries));
    press(&mut app, KeyCode::Enter); // 1
    press(&mut app, KeyCode::Enter); // 2
    assert_eq!(app.run_choices.retries, Some(2));
    set_field(&mut app, Field::Fallback, "codex");
    set_field(&mut app, Field::Timeout, "10m");
    set_field(&mut app, Field::Check, "true");
    set_field(&mut app, Field::Dirs, "logs");
    set_field(&mut app, Field::ReadDirs, "data, ref");
    let text = screen(&mut app, 120, 40);
    dump(&text);
    for want in [
        "More options",
        "10 min",
        "codex",
        "data, ref",
        "▾ Fewer options",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }

    press(&mut app, KeyCode::Right); // Review
    let text = screen(&mut app, 140, 44);
    dump(&text);
    for want in [
        "model: o3",
        "Retries   2",
        "Fallback  codex",
        "Timeout   10 min",
        "logs, data (read-only), ref (read-only)",
        "--model o3",
        "--retries 2 --fallback codex",
        "--timeout 600 --check true --dir logs --read-dir data --read-dir ref",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
    ctrl(&mut app, 'd');
    let launch = app.launch.take().expect("a launch");
    let a = &launch.args;
    assert_eq!(a.model.as_deref(), Some("o3"));
    assert_eq!(a.retries, Some(2));
    assert_eq!(a.fallback, ["codex"]);
    assert_eq!(a.timeout, Some(600));
    assert_eq!(a.check.as_deref(), Some("true"));
    assert_eq!(a.dirs, ["logs"]);
    assert_eq!(a.read_dirs, ["data", "ref"]);
}

/// A timeout that isn't one says what it takes; an unknown fallback agent
/// keeps the run in the wizard, at Settings, as the run would refuse it.
#[test]
fn bad_options_are_refused_where_they_are_set() {
    let (_root, ws) = home("opt-bad");
    let mut app = App::new(ws);
    draft_settings(&mut app);
    focus(&mut app, &Row::More);
    press(&mut app, KeyCode::Enter);
    set_field(&mut app, Field::Timeout, "soon");
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("expected seconds, e.g. 600"), "{text}");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.run_choices.timeout, None);

    set_field(&mut app, Field::Fallback, "nosuch");
    ctrl(&mut app, 'r');
    assert!(app.launch.is_none(), "the UI stays");
    assert_eq!(wizard(&app).step, Step::Settings);
    let text = screen(&mut app, 140, 40);
    dump(&text);
    assert!(text.contains("unknown brand 'nosuch'"), "{text}");
}

/// A flow whose prompt names every file (`{{files}}`) offers a few files
/// per agent after one run per file; the number cycles and reaches the
/// run as `--batch`. A flow that names one file (`{{path}}`) goes from one
/// run per file back to one run for all.
#[test]
fn files_per_agent_only_where_the_flow_takes_them() {
    let (_root, ws) = home("opt-batch");
    let mut app = App::new(ws);
    open(&mut app, "g_batch");
    assert_eq!(app.run_choices.target, Target::FlowFiles);
    focus(&mut app, &Row::Each);
    press(&mut app, KeyCode::Enter);
    assert!(app.run_choices.each && app.run_choices.batch.is_none());
    let text = screen(&mut app, 120, 36);
    assert!(text.contains("a few files per agent (cheaper)"), "{text}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.run_choices.batch, Some(5));
    let text = screen(&mut app, 120, 36);
    dump(&text);
    assert!(text.contains("Up to 5 files per agent"), "{text}");

    press(&mut app, KeyCode::Right); // Settings
    focus(&mut app, &Row::Field(Field::Batch));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.run_choices.batch, Some(10));
    press(&mut app, KeyCode::Right); // Review
    let text = screen(&mut app, 140, 40);
    dump(&text);
    for want in ["up to 10 files per agent, 1 at a time", "--batch 10"] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
    ctrl(&mut app, 'd');
    let launch = app.launch.take().expect("a launch");
    assert_eq!(launch.args.batch, Some(10));
    assert!(!launch.args.each && launch.args.per_unit());

    let (_root, ws) = home("opt-nobatch");
    let mut app = App::new(ws);
    open(&mut app, "h_each");
    focus(&mut app, &Row::Each);
    press(&mut app, KeyCode::Enter);
    assert!(app.run_choices.each);
    press(&mut app, KeyCode::Enter);
    assert!(!app.run_choices.each && app.run_choices.batch.is_none());
}

/// `e` on Settings opens auto.config.json in an editor; coming back
/// re-reads it. Settings changed in the UI and not saved yet are kept
/// (still unsaved), along with what was changed in the file; where both
/// changed the same setting, the file wins.
#[test]
fn editing_the_config_file_keeps_unsaved_settings() {
    let (_root, ws) = super::flow_tests::fixture("options-reload");
    let mut app = App::new(ws);
    // Unsaved here: another default agent, and the mouse off.
    app.ws.config.default_brand = "codex".into();
    app.ws.config.mouse = false;
    assert!(app.dirty());
    // Meanwhile, in the editor: full autonomy, and another default agent.
    std::fs::write(
        app.ws.config_path(),
        r#"{"include_user_home": false, "autonomy": "full", "default_brand": "gemini"}"#,
    )
    .unwrap();
    app.reload_config();
    assert!(!app.ws.config.mouse, "kept from the UI");
    assert_eq!(
        app.ws.config.autonomy,
        crate::config::Autonomy::Full,
        "the file's change"
    );
    assert_eq!(
        app.ws.config.default_brand, "gemini",
        "the file wins where both changed"
    );
    assert!(app.dirty(), "the UI's change is still unsaved");
    assert_eq!(app.saved.autonomy, crate::config::Autonomy::Full);
}
