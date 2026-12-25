//! The Create tab's Save to choice: quick places, Browse…, the files shown
//! before writing, and the offer to add a new place to auto's folders.

use std::fs;
use std::path::{Path, PathBuf};

use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::app::{App, Mode, Tab};
use super::create::{CreateState, Phase};
use super::flow_tests::{ctrl, fixture, press, screen, type_text};
use crate::authoring;
use crate::config::CONFIG_FILE;

const PROPOSAL: &str = r#"{"flow":{"name":"notes_flow","description":"Notes to tasks","prompts":["p1"]},
    "prompts":[{"name":"p1","description":"x","body":"Do {{path}}"}]}"#;

/// A home with a drafted proposal under review on the Create tab, the UI
/// started in `proj` (a folder outside the home).
fn reviewing(name: &str) -> (App, PathBuf, PathBuf) {
    let (root, ws) = fixture(name);
    let proj = root.with_extension("proj");
    let _ = fs::remove_dir_all(&proj);
    fs::create_dir_all(&proj).unwrap();
    let mut app = App::new(ws);
    app.create = CreateState::new("claude".into(), proj.clone());
    let proposal = authoring::parse_proposal(PROPOSAL).unwrap();
    app.create.phase = Phase::Review {
        problems: Vec::new(),
        proposal: Box::new(proposal),
    };
    app.create.recheck(&app.ws.clone());
    app.set_tab(Tab::Create);
    (app, root, proj)
}

fn click(app: &mut App, x: u16, y: u16) {
    super::mouse::on_mouse(
        app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        },
    );
}

fn saved_config(root: &Path) -> String {
    fs::read_to_string(root.join(CONFIG_FILE)).unwrap_or_default()
}

#[test]
fn choosing_a_place_changes_the_files_shown() {
    let (mut app, root, proj) = reviewing("sp-choose");
    let text = wide(&mut app);
    assert!(text.contains("Save to"), "{text}");
    assert!(
        text.contains("This auto home") && text.contains("This project"),
        "{text}"
    );
    let home_file = root
        .join("flows")
        .join("notes_flow.json")
        .display()
        .to_string();
    assert!(text.contains(&home_file), "{text}");

    // → moves to "This project": its files, and the config that makes it
    // an auto home, are what will be written.
    press(&mut app, KeyCode::Right);
    assert_eq!(app.tab, Tab::Create, "arrows choose a place here");
    let text = wide(&mut app);
    assert!(text.contains(
        &proj
            .join("flows")
            .join("notes_flow.json")
            .display()
            .to_string()
    ));
    assert!(
        text.contains(&proj.join(CONFIG_FILE).display().to_string()),
        "{text}"
    );
    assert!(text.contains("doesn't look there"), "{text}");

    // A click on the first place goes back.
    let (row, _) = app.hits.places[0];
    click(&mut app, row.x + 2, row.y);
    assert_eq!(app.create.save.chosen, 0);
    assert!(wide(&mut app).contains(&home_file));
}

#[test]
fn saving_elsewhere_offers_to_add_the_folders_and_saves_only_that() {
    let (mut app, root, proj) = reviewing("sp-add");
    // An unrelated unsaved setting must stay unsaved.
    app.ws.config.default_brand = "gemini".into();
    assert!(app.dirty());
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('a'));
    assert!(proj.join("flows").join("notes_flow.json").is_file());
    assert_eq!(fs::read_to_string(proj.join(CONFIG_FILE)).unwrap(), "{}\n");
    assert!(matches!(app.mode, Mode::AddFolders(..)), "asks first");
    assert!(app.catalog.flow("notes_flow").is_none());
    let text = wide(&mut app);
    assert!(text.contains("Add to auto's folders"), "{text}");

    press(&mut app, KeyCode::Char('y'));
    assert!(matches!(app.mode, Mode::Normal));
    let config = saved_config(&root);
    // Outside the home, so stored as an absolute path (in JSON, `\` is
    // escaped on Windows).
    assert!(
        config.contains(".proj/flows") || config.contains(".proj\\\\flows"),
        "{config}"
    );
    assert!(
        !config.contains("gemini"),
        "only the folders were saved: {config}"
    );
    assert!(app.dirty(), "the other change is still unsaved");
    assert!(proj.join("skills").is_dir(), "no folder listed as missing");
    assert!(app.catalog.flow("notes_flow").is_some(), "listed now");
    let selected = app.lists[0].selected().unwrap();
    assert_eq!(app.catalog.flows[selected].name, "notes_flow");

    let text = wide(&mut app);
    assert!(text.contains("Saved flow notes_flow"), "{text}");
    assert!(text.contains("in This project"), "{text}");
    assert!(text.contains("auto notes_flow --path"), "{text}");
}

#[test]
fn saying_no_leaves_the_config_alone() {
    let (mut app, root, proj) = reviewing("sp-no");
    let before = saved_config(&root);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::AddFolders(..)));
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(saved_config(&root), before);
    assert!(app.catalog.flow("notes_flow").is_none());
    // The Saved screen says how to run it from where it is.
    let text = wide(&mut app);
    let cd = format!("cd {}", super::browser::pretty_path(&proj));
    assert!(text.contains(&cd), "{text}");
}

#[test]
fn browse_picks_any_folder_and_is_remembered() {
    let (mut app, root, _proj) = reviewing("sp-browse");
    let picked = root.with_extension("picked");
    let _ = fs::remove_dir_all(&picked);
    fs::create_dir_all(&picked).unwrap();

    press(&mut app, KeyCode::Char('b'));
    assert!(matches!(app.mode, Mode::SaveFolder(_)));
    let text = screen(&mut app, 120, 36);
    assert!(
        text.contains("Save the flow in") && text.contains("Will save into"),
        "{text}"
    );
    type_text(&mut app, &picked.display().to_string());
    press(&mut app, KeyCode::Enter);
    ctrl(&mut app, 'r');
    assert!(matches!(app.mode, Mode::Normal));
    let chosen = app.create.save.place(&app.ws);
    assert_eq!(chosen.base, picked);
    assert_eq!(chosen.flows, picked.join("flows"));
    let text = wide(&mut app);
    assert!(text.contains("Chosen folder"), "{text}");
    assert!(text.contains(
        &picked
            .join("flows")
            .join("notes_flow.json")
            .display()
            .to_string()
    ));

    // The choice outlives the draft: the next proposal starts there.
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Char('y'));
    let proposal = authoring::parse_proposal(PROPOSAL).unwrap();
    app.create.phase = Phase::Review {
        problems: Vec::new(),
        proposal: Box::new(proposal),
    };
    app.reload();
    assert_eq!(app.create.save.place(&app.ws).base, picked);

    // Browse… is clickable too, and esc leaves the choice as it was.
    wide(&mut app);
    let browse = app
        .hits
        .status
        .iter()
        .find(|(_, k)| k.code == KeyCode::Char('b'))
        .map(|(r, _)| *r)
        .expect("a Browse… row");
    click(&mut app, browse.x + 2, browse.y);
    assert!(matches!(app.mode, Mode::SaveFolder(_)));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.create.save.place(&app.ws).base, picked);
}

#[test]
fn a_clash_in_the_chosen_place_is_shown_before_writing() {
    let (mut app, _root, proj) = reviewing("sp-clash");
    fs::create_dir_all(proj.join("flows")).unwrap();
    fs::write(proj.join("flows").join("notes_flow.json"), "{}").unwrap();
    press(&mut app, KeyCode::Right);
    let Phase::Review { problems, .. } = &app.create.phase else {
        panic!("still reviewing");
    };
    assert!(problems[0].contains("already exists"), "{problems:?}");
    press(&mut app, KeyCode::Char('a'));
    assert!(
        matches!(app.create.phase, Phase::Review { .. }),
        "not saved"
    );
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Char('a'));
    assert!(matches!(app.create.phase, Phase::Saved { .. }));
    assert!(
        matches!(app.mode, Mode::Normal),
        "this home: nothing to add"
    );
}

/// Every new view at tiny to large sizes: no panic.
#[test]
fn renders_the_save_choices_at_any_size() {
    for (w, h) in [
        (1, 1),
        (2, 2),
        (12, 6),
        (40, 12),
        (60, 20),
        (80, 24),
        (140, 40),
    ] {
        let (mut app, _root, _proj) = reviewing("sp-sizes");
        screen(&mut app, w, h);
        press(&mut app, KeyCode::Right);
        screen(&mut app, w, h);
        press(&mut app, KeyCode::Char('b'));
        screen(&mut app, w, h);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('a'));
        screen(&mut app, w, h);
        press(&mut app, KeyCode::Char('n'));
        screen(&mut app, w, h);
    }
}

/// The screen, wide enough that temporary paths do not wrap.
fn wide(app: &mut App) -> String {
    screen(app, 260, 50)
}

/// `n` on a draft asks before throwing it away: the agent may have spent
/// minutes (and money) on it. Esc (or a click outside) keeps it; yes
/// discards it and keeps the description to draft again.
#[test]
fn discarding_a_draft_asks_first() {
    let (mut app, _root, _proj) = reviewing("sp-discard");
    app.create.input.value = "notes to tasks".into();
    press(&mut app, KeyCode::Char('n'));
    assert!(matches!(app.mode, Mode::ConfirmDiscardDraft));
    let text = screen(&mut app, 80, 24);
    assert!(text.contains("Discard the draft"), "{text}");
    assert!(text.contains("Keep it"), "{text}");
    // Enter presses the safe default.
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal));
    assert!(matches!(app.create.phase, Phase::Review { .. }), "kept");
    press(&mut app, KeyCode::Char('n'));
    press(&mut app, KeyCode::Char('y'));
    assert!(matches!(app.create.phase, Phase::Describe), "discarded");
    assert_eq!(app.create.input.value, "notes to tasks", "description kept");
}
