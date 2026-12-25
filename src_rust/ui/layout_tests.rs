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

/// Below 70 columns the list sits above the details; up to 100 it takes
/// at least 42% of the row, so names aren't cut to a few letters.
#[test]
fn narrow_screens_stack_or_widen_the_list() {
    let (_root, ws) = fixture("layout-narrow");
    let mut app = App::new(ws);
    super::flow_tests::select(&mut app, "c_edit");
    let text = screen(&mut app, 64, 24);
    dump(&text);
    let rows = rows(&text);
    let list_top = rows.iter().position(|r| r.contains("╭ Flows")).unwrap();
    let detail_top = rows.iter().position(|r| r.contains("╭ c_edit")).unwrap();
    assert!(detail_top > list_top, "the details below the list:\n{text}");
    assert!(!rows[list_top].contains("╭ c_edit"), "{text}");
    assert!(rows[1].contains("7 Settings"), "every tab named:\n{text}");

    // Narrower still: only the active tab is named, the others numbered.
    let text = screen(&mut app, 48, 16);
    dump(&text);
    let tabs = rows_of(&text, 1);
    assert!(tabs.contains("1 Flows") && tabs.contains('7'), "{text}");
    assert!(!tabs.contains("Settings"), "{text}");

    let text = screen(&mut app, 80, 24);
    dump(&text);
    let list_w = rows_of(&text, 3).chars().position(|c| c == '╮').unwrap();
    assert!(list_w >= 33, "the list takes at least 42% of 80:\n{text}");
}

/// A screen too small to be useful asks for more room, with the size.
#[test]
fn a_tiny_window_asks_for_more_room() {
    let (_root, ws) = fixture("layout-tiny");
    let mut app = App::new(ws);
    let text = screen(&mut app, 40, 10);
    dump(&text);
    assert!(text.contains("Make the window a little bigger"), "{text}");
    assert!(text.contains("40×10 now, 44×12 needed"), "{text}");
    let text = screen(&mut app, 44, 12);
    assert!(!text.contains("bigger"), "44×12 is enough:\n{text}");
}

/// The header says what the default autonomy allows in plain words, and
/// the Run wizard's keys use the hint bar's key caps.
#[test]
fn plain_header_and_dialog_keys_like_the_bar() {
    let (_root, ws) = fixture("layout-words");
    let mut app = App::new(ws);
    let text = screen(&mut app, 80, 24);
    assert!(rows_of(&text, 0).contains("claude · may edit"), "{text}");
    super::flow_tests::select(&mut app, "c_edit");
    press(&mut app, KeyCode::Enter);
    let text = screen(&mut app, 80, 24);
    dump(&text);
    assert!(text.contains(" enter  choose "), "{text}");
    assert!(text.contains(" →  next "), "{text}");
}

/// A question dialog keeps every button on screen however narrow it is
/// (they wrap onto more rows), above all the focused default that enter
/// presses; the question shows whole, and on a wide screen it wraps at a
/// readable width instead of running across it.
#[test]
fn question_dialogs_keep_every_button_and_the_whole_question() {
    let (_root, ws) = fixture("layout-confirm");
    let mut app = App::new(ws);
    for (w, h) in [(44, 12), (50, 16), (64, 20), (80, 24), (120, 30), (220, 50)] {
        // The dashboard question: three buttons, the first the default.
        app.set_tab(Tab::Flows);
        press(&mut app, KeyCode::Char('w'));
        assert!(matches!(app.mode, Mode::DashboardStart));
        let text = screen(&mut app, w, h);
        dump(&text);
        for want in ["While open", "In background", "Cancel", "is open?"] {
            assert!(text.contains(want), "{want:?} at {w}x{h}:\n{text}");
        }
        let widest = text
            .lines()
            .filter_map(|r| {
                let start = r.chars().position(|c| c == '╔')?;
                let end = r.chars().position(|c| c == '╗')?;
                Some(end - start + 1)
            })
            .max()
            .unwrap_or(0);
        assert!(widest <= 76, "{widest} columns wide at {w}x{h}:\n{text}");
        press(&mut app, KeyCode::Esc);

        // Export: "This project" is the default.
        super::flow_tests::select(&mut app, "c_edit");
        press(&mut app, KeyCode::Char('x'));
        let text = screen(&mut app, w, h);
        dump(&text);
        for want in ["This project", "All my projects", "Cancel", "Codex?"] {
            assert!(text.contains(want), "{want:?} at {w}x{h}:\n{text}");
        }
        press(&mut app, KeyCode::Esc);
        assert!(matches!(app.mode, Mode::Normal));
    }
}

/// Text boxes count columns, not characters: typing wide characters
/// (CJK, emoji) keeps the text inside the box and the cursor right after
/// it, in the setting editor and the Create tab's description. The
/// editor's help shows whole on a narrow screen.
#[test]
fn text_boxes_fit_wide_characters() {
    use ratatui::{backend::TestBackend, Terminal};
    let (_root, ws) = fixture("layout-wide");
    let mut app = App::new(ws);
    app.set_tab(Tab::Settings);
    let i = app
        .settings
        .iter()
        .position(|s| s.key == "brands.claude.model")
        .unwrap();
    app.lists[Tab::Settings.index()].select(Some(i));
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::EditSetting(_)));
    super::flow_tests::type_text(&mut app, &"翻訳".repeat(30));
    let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
    term.draw(|f| super::render::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer().clone();
    let field = (0..24)
        .find(|&y| (0..80).any(|x| buf[(x, y)].symbol() == "翻"))
        .expect("the value is shown");
    let row: String = (0..80).map(|x| buf[(x, field)].symbol()).collect();
    let right = (0..80u16)
        .filter(|&x| buf[(x, field)].symbol() == "│")
        .max()
        .unwrap();
    let last_wide = (0..80u16)
        .filter(|&x| ["翻", "訳"].contains(&buf[(x, field)].symbol()))
        .max()
        .unwrap();
    // The text stops inside the box, and the cursor follows it.
    assert!(last_wide + 2 <= right, "{row}");
    term.backend_mut()
        .assert_cursor_position((last_wide + 2, field));
    press(&mut app, KeyCode::Esc);

    // The help under a narrow screen's editor is wrapped, not cut.
    press(&mut app, KeyCode::Enter);
    let help = app.current_setting().unwrap().help.clone();
    let text = super::flow_tests::screen(&mut app, 44, 16);
    dump(&text);
    let last_word = help.split_whitespace().last().unwrap();
    assert!(
        text.contains(last_word),
        "{last_word:?} of {help:?}:\n{text}"
    );
    press(&mut app, KeyCode::Esc);

    // The Create tab's description box.
    app.set_tab(Tab::Create);
    press(&mut app, KeyCode::Enter);
    super::flow_tests::type_text(&mut app, &"翻訳".repeat(40));
    let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
    term.draw(|f| super::render::draw(f, &mut app)).unwrap();
    let buf = term.backend().buffer().clone();
    let (cx, cy) = {
        let p = term.get_cursor_position().unwrap();
        (p.x, p.y)
    };
    let row: String = (0..80).map(|x| buf[(x, cy)].symbol()).collect();
    assert!(
        buf[(cx.saturating_sub(2), cy)].symbol() == "訳"
            && (cx..80).all(|x| !["翻", "訳"].contains(&buf[(x, cy)].symbol())),
        "cursor at {cx} right after the text: {row}"
    );
    for y in 0..24 {
        let r: String = (0..80).map(|x| buf[(x, y)].symbol()).collect();
        if r.contains('翻') {
            // Each row ends inside the box: its border is where it belongs.
            assert_eq!(buf[(78, y)].symbol(), "│", "inside the box: {r}");
        }
    }
}

/// On a narrow screen the key reference wraps what each key does under
/// its text instead of cutting it off.
#[test]
fn the_key_reference_wraps_on_a_narrow_screen() {
    let (_root, ws) = fixture("layout-help-narrow");
    let mut app = App::new(ws);
    press(&mut app, KeyCode::Char('?'));
    let text = screen(&mut app, 50, 40);
    dump(&text);
    for want in ["review", "agents", "last run"] {
        assert!(text.contains(want), "{want:?}:\n{text}");
    }
}

/// The details show a flow file's whole path, wrapped: its start says
/// where it is, which a cut at a fixed width took away.
#[test]
fn details_show_whole_paths() {
    let (root, ws) = fixture("layout-paths");
    let mut app = App::new(ws);
    super::flow_tests::select(&mut app, "c_edit");
    let text = screen(&mut app, 100, 40);
    dump(&text);
    let start: String = super::browser::pretty_path(&root)
        .chars()
        .take(14)
        .collect();
    assert!(text.contains(&start), "{start:?}:\n{text}");
}

/// Whether the default agent is installed reads without colour too
/// (`NO_COLOR`): a dot when it is, a ✗ when it isn't.
#[test]
fn the_header_says_a_missing_agent_without_colour() {
    let (_root, ws) = fixture("layout-agent");
    let mut app = App::new(ws);
    let found = |id: &str, path: Option<&str>| crate::scan::Detection {
        id: id.into(),
        name: id.into(),
        binary: id.into(),
        path: path.map(std::path::PathBuf::from),
        version: None,
        custom: false,
    };
    app.scan = Some(vec![found("claude", None)]);
    let text = screen(&mut app, 100, 24);
    assert!(rows_of(&text, 0).contains("✗ claude"), "{text}");
    app.scan = Some(vec![found("claude", Some("/bin/claude"))]);
    let text = screen(&mut app, 100, 24);
    assert!(rows_of(&text, 0).contains("● claude"), "{text}");
}
