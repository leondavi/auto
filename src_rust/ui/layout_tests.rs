//! The frame on a small (80x24) and a large screen: one header row, every
//! tab's name in the tab bar, the status bar's keys whole (never cut off
//! by the message beside them), the key reference scrolling instead of
//! running off the screen, and an empty state on every list that says how
//! to get something into it. `AUTO_UI_DUMP=1` prints the screens.

use ratatui::crossterm::event::KeyCode;

use super::app::{App, Mode, Tab, ToastKind};
use super::flow_tests::{fixture, press, screen};
use super::run_tests::dump;

/// The rows of a screen.
fn rows(text: &str) -> Vec<&str> {
    text.lines().collect()
}

#[test]
fn every_tab_reads_at_80_by_24() {
    let (_root, ws) = fixture("layout-small");
    let mut app = App::new(ws);
    app.wait_for_history();
    for tab in Tab::ALL {
        app.set_tab(tab);
        let text = screen(&mut app, 80, 24);
        dump(&text);
        let rows = rows(&text);
        assert!(rows[0].contains("◆ auto"), "header on row 1:\n{text}");
        for t in Tab::ALL {
            assert!(
                rows[1].contains(t.title()),
                "{} in the tab bar:\n{text}",
                t.title()
            );
        }
        let status = rows[23];
        assert!(
            status.contains(" ?  keys"),
            "keys in the status bar:\n{text}"
        );
    }
}

/// A toast floats in a box above the hint bar, wrapped (at most four
/// rows, then cut with an ellipsis); the keys stay whole. Over a dialog
/// it takes the hint bar's row instead, never the dialog's buttons.
#[test]
fn a_long_message_never_covers_the_keys() {
    let (_root, ws) = fixture("layout-toast");
    let mut app = App::new(ws);
    app.toast(
        format!("could not save: {}", "the folder is read-only ".repeat(12)),
        ToastKind::Error,
    );
    let text = screen(&mut app, 80, 24);
    dump(&text);
    let rows = rows(&text);
    let status = rows[23];
    assert!(status.contains(" enter  run"), "{status}");
    assert!(!status.contains("could not save"), "{status}");
    let boxed: Vec<&&str> = rows[..23]
        .iter()
        .filter(|r| r.contains("read-only"))
        .collect();
    assert_eq!(boxed.len(), 4, "wrapped in four rows:\n{text}");
    assert!(text.contains("✗ could not save"), "{text}");
    assert!(text.contains('…'), "the rest is cut:\n{text}");

    press(&mut app, KeyCode::Char('?'));
    let text = screen(&mut app, 80, 24);
    let status = rows_of(&text, 23);
    assert!(status.contains(" esc  close"), "{status}");
    assert!(status.contains("✗ could not save"), "{status}");
}

fn rows_of(text: &str, i: usize) -> String {
    text.lines().nth(i).unwrap_or_default().to_string()
}

#[test]
fn the_key_reference_scrolls_on_a_small_screen() {
    let (_root, ws) = fixture("layout-help");
    let mut app = App::new(ws);
    press(&mut app, KeyCode::Char('?'));
    let text = screen(&mut app, 80, 24);
    dump(&text);
    assert!(text.contains("Everywhere"), "{text}");
    assert!(text.contains("↑↓ more"), "{text}");
    assert!(!text.contains("Mouse"), "the end is below: {text}");
    for _ in 0..80 {
        press(&mut app, KeyCode::Down);
    }
    assert!(
        matches!(app.mode, Mode::Help),
        "↓ scrolls, it doesn't close"
    );
    let text = screen(&mut app, 80, 24);
    assert!(text.contains("Mouse"), "{text}");
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal));
}

#[test]
fn empty_lists_say_how_to_fill_them() {
    let (root, ws) = fixture("layout-empty");
    std::fs::remove_dir_all(root.join("flows")).unwrap();
    std::fs::create_dir_all(root.join("flows")).unwrap();
    let mut app = App::new(ws);
    app.wait_for_history();
    for (tab, want) in [
        (Tab::Flows, "No flows yet"),
        (Tab::Runs, "No runs yet"),
        (Tab::Skills, "No skills yet"),
    ] {
        app.set_tab(tab);
        let text = screen(&mut app, 100, 30);
        dump(&text);
        assert!(text.contains(want), "{want} on {}:\n{text}", tab.title());
    }
}

/// Every step of the Run wizard, and the chain builder, keep their
/// buttons on screen at 80x24 (the steps scroll instead).
#[test]
fn the_run_wizard_and_chain_builder_fit_80_by_24() {
    let (_root, ws) = fixture("layout-wizard");
    let mut app = App::new(ws);
    super::flow_tests::select(&mut app, "a_draft");
    press(&mut app, KeyCode::Enter);
    let text = screen(&mut app, 80, 24);
    dump(&text);
    assert!(text.contains("Next ▶"), "{text}");
    press(&mut app, KeyCode::Char('.'));
    press(&mut app, KeyCode::Right);
    app.run_choices.more = true;
    let text = screen(&mut app, 80, 24);
    dump(&text);
    assert!(text.contains("◀ Back"), "{text}");
    app.run_choices.vars = vec![("out".into(), "o.md".into())];
    press(&mut app, KeyCode::Right);
    let text = screen(&mut app, 80, 24);
    dump(&text);
    assert!(text.contains("▶ Run"), "{text}");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal));

    super::flow_tests::select(&mut app, "b_chain");
    press(&mut app, KeyCode::Char('c'));
    let text = screen(&mut app, 80, 24);
    dump(&text);
    assert!(text.contains("Save"), "{text}");
}
