//! What a newcomer meets: empty tabs that say what to do next with one
//! key, a hint bar that offers only keys that work right now, esc that
//! steps back instead of quitting, a key reference that starts with the
//! current tab, and toasts that float without hiding the keys.
//! `AUTO_UI_DUMP=1` prints the screens.

use std::fs;

use ratatui::crossterm::event::{KeyCode, MouseButton, MouseEvent, MouseEventKind};

use super::app::{App, Mode, Tab, ToastKind};
use super::flow_tests::{fixture, press, screen, select};
use super::run_tests::dump;

/// A home with no flows, prompts or skills.
fn empty_home(name: &str) -> App {
    let (root, ws) = fixture(name);
    for d in ["flows", "prompts", "skills"] {
        fs::remove_dir_all(root.join(d)).unwrap();
        fs::create_dir_all(root.join(d)).unwrap();
    }
    let mut app = App::new(ws);
    app.wait_for_history();
    app
}

/// The last row of the screen.
fn hint_bar(text: &str) -> String {
    text.lines().last().unwrap_or_default().to_string()
}

#[test]
fn an_empty_flows_tab_welcomes_and_offers_one_key_paths() {
    let mut app = empty_home("first-flows");
    let text = screen(&mut app, 80, 24);
    dump(&text);
    for want in [
        "No flows yet",
        "Welcome to auto",
        "Start here",
        "add three starter flows",
    ] {
        assert!(text.contains(want), "missing {want:?}:\n{text}");
    }
    let bar = hint_bar(&text);
    assert!(bar.contains(" n  new flow"), "{bar}");
    assert!(bar.contains(" i  add starter flows"), "{bar}");
    for gone in ["enter", "chain", "export", "pgdn"] {
        assert!(!bar.contains(gone), "{gone} does nothing here: {bar}");
    }

    // `i` writes the starter flows and lists them.
    press(&mut app, KeyCode::Char('i'));
    assert_eq!(app.catalog.flows.len(), 3, "{:?}", app.toast);
    let toast = app.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(toast.contains("added 3 starter flows"), "{toast}");
    let bar = hint_bar(&screen(&mut app, 80, 24));
    assert!(bar.contains(" enter  run"), "{bar}");
    assert!(!bar.contains("add starter flows"), "{bar}");
}

#[test]
fn n_describes_a_new_flow_on_the_create_tab() {
    let mut app = empty_home("first-new");
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.tab, Tab::Create);
    assert!(app.create.typing(), "the description box has the keyboard");
    let bar = hint_bar(&screen(&mut app, 80, 24));
    assert!(bar.contains(" enter  draft it"), "{bar}");
    assert!(bar.contains(" esc  stop typing"), "{bar}");
    assert!(!bar.contains("quit"), "q is typed, not a key: {bar}");
}

#[test]
fn other_empty_tabs_point_somewhere() {
    let mut app = empty_home("first-others");
    for (tab, want, key) in [
        (Tab::Runs, "No runs yet", " 1  pick a flow to run"),
        (Tab::Prompts, "About prompts", " 3  create a flow"),
        (Tab::Skills, "About skills", " 3  create a flow"),
    ] {
        app.set_tab(tab);
        let text = screen(&mut app, 80, 24);
        dump(&text);
        assert!(text.contains(want), "{want} on {}:\n{text}", tab.title());
        assert!(hint_bar(&text).contains(key), "{key}:\n{text}");
        assert!(!hint_bar(&text).contains(" e  edit"), "{text}");
    }
}

/// Keys appear when they work: `s` with unsaved settings, `d` when the
/// setting isn't at its default, `pgdn` when the details scroll.
#[test]
fn the_hint_bar_follows_the_state() {
    let (_root, ws) = fixture("hints-state");
    let mut app = App::new(ws);
    app.set_tab(Tab::Settings);
    // The first "other" setting: the default brand, a choice.
    while app
        .current_setting()
        .is_some_and(|s| s.key != "default_brand")
    {
        press(&mut app, KeyCode::Down);
    }
    let bar = hint_bar(&screen(&mut app, 100, 30));
    assert!(bar.contains(" enter  change"), "{bar}");
    assert!(!bar.contains("save settings"), "{bar}");
    assert!(!bar.contains(" d  default"), "{bar}");
    press(&mut app, KeyCode::Char(' '));
    let bar = hint_bar(&screen(&mut app, 100, 30));
    assert!(bar.starts_with("  s  save settings"), "{bar}");
    assert!(bar.contains(" d  default"), "{bar}");

    app.set_tab(Tab::Flows);
    select(&mut app, "a_draft");
    let tall = hint_bar(&screen(&mut app, 160, 80));
    assert!(!tall.contains("pgdn"), "everything fits: {tall}");
    let short = hint_bar(&screen(&mut app, 160, 20));
    assert!(short.contains("pgdn"), "the details scroll: {short}");

    select(&mut app, "b_chain");
    let bar = hint_bar(&screen(&mut app, 160, 40));
    assert!(bar.contains(" c  edit chain"), "{bar}");
    assert!(!bar.contains("export"), "a chain can't be exported: {bar}");

    select(&mut app, "d_broken");
    let bar = hint_bar(&screen(&mut app, 160, 40));
    assert!(bar.contains(" e  fix it in your editor"), "{bar}");
    assert!(!bar.contains("run"), "{bar}");
}

/// Esc steps back out of the composed prompt and the timers; with
/// nothing to step out of, it says how to quit instead of quitting.
#[test]
fn esc_steps_back_and_never_quits() {
    let (_root, ws) = fixture("esc-back");
    let mut app = App::new(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Char('p'));
    assert!(app.show_composed);
    press(&mut app, KeyCode::Esc);
    assert!(!app.show_composed);
    press(&mut app, KeyCode::Esc);
    assert!(!app.quit);
    let toast = app.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(toast.contains("q to quit"), "{toast}");

    app.set_tab(Tab::Runs);
    press(&mut app, KeyCode::Char('t'));
    assert!(app.timers.shown);
    press(&mut app, KeyCode::Esc);
    assert!(!app.timers.shown);
    assert!(!app.quit);
    press(&mut app, KeyCode::Char('q'));
    assert!(app.quit, "q still quits");
}

#[test]
fn the_key_reference_starts_with_this_tab() {
    let (_root, ws) = fixture("help-tab");
    let mut app = App::new(ws);
    app.set_tab(Tab::Brands);
    press(&mut app, KeyCode::Char('?'));
    let text = screen(&mut app, 100, 40);
    dump(&text);
    let brands = text.find("Brands  this tab").expect("Brands first");
    let everywhere = text.find("Everywhere").expect("then Everywhere");
    assert!(brands < everywhere, "{text}");
    assert!(hint_bar(&text).contains(" esc  close"), "{text}");
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal));
}

/// The composed prompt globs and reads every target: it is composed once
/// when shown, not again on every frame.
#[test]
fn the_composed_prompt_is_not_recomposed_every_frame() {
    let (_root, ws) = fixture("composed-cache");
    let mut app = App::new(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Char('p'));
    let before = super::panes::COMPOSED.with(std::cell::Cell::get);
    for _ in 0..5 {
        screen(&mut app, 120, 40);
    }
    let after = super::panes::COMPOSED.with(std::cell::Cell::get);
    assert_eq!(after - before, 1, "composed once for five frames");
    // A new choice composes again.
    app.run_choices.vars = vec![("x".into(), "1".into())];
    screen(&mut app, 120, 40);
    let again = super::panes::COMPOSED.with(std::cell::Cell::get);
    assert_eq!(again - after, 1);
}

/// A toast floats over the details; a click clears it.
#[test]
fn a_click_clears_a_toast() {
    let (_root, ws) = fixture("toast-click");
    let mut app = App::new(ws);
    app.toast("all done", ToastKind::Success);
    let text = screen(&mut app, 100, 30);
    assert!(text.contains("✓ all done"), "{text}");
    let at = app.hits.toast.expect("the toast is drawn");
    super::mouse::on_mouse(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: at.x + 2,
            row: at.y + 1,
            modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
        },
    );
    assert!(app.toast.is_none());
}

/// `R` continues a flow's last run on the Flows and Runs tabs; elsewhere
/// it must not open "reset every setting" by surprise. It does that only
/// on the Settings tab, where the bar offers it.
#[test]
fn reset_all_is_only_on_the_settings_tab() {
    let mut app = empty_home("first-reset");
    for tab in [Tab::Create, Tab::Prompts, Tab::Skills, Tab::Brands] {
        app.set_tab(tab);
        press(&mut app, KeyCode::Char('R'));
        assert!(
            matches!(app.mode, Mode::Normal),
            "R on {} opened {:?}",
            tab.title(),
            app.mode
        );
    }
    app.set_tab(Tab::Settings);
    press(&mut app, KeyCode::Char('R'));
    assert!(matches!(app.mode, Mode::ConfirmReset));
    press(&mut app, KeyCode::Esc);
}

/// Every key on every tab of an empty home (no flows, prompts, skills,
/// runs or timers), drawn at the smallest and a usual size: nothing
/// panics, and esc always gets back to the tab. (`i` is left out: it
/// fills the home with the starter flows.)
#[test]
fn every_key_on_empty_tabs_is_safe() {
    let mut app = empty_home("first-keys");
    app.scan = Some(Vec::new());
    let keys: Vec<KeyCode> = "abcdefghjklmnoprstuvwxyzRFKJ ."
        .chars()
        .map(KeyCode::Char)
        .chain([
            KeyCode::Enter,
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::PageDown,
            KeyCode::PageUp,
            KeyCode::Backspace,
            KeyCode::Delete,
            KeyCode::Home,
            KeyCode::End,
        ])
        .collect();
    for tab in Tab::ALL {
        for timers in [false, true] {
            if timers && tab != Tab::Runs {
                continue;
            }
            for k in &keys {
                app.set_tab(tab);
                if app.timers.shown != timers {
                    press(&mut app, KeyCode::Char('t'));
                }
                press(&mut app, *k);
                screen(&mut app, 44, 12);
                screen(&mut app, 80, 24);
                // Back out of whatever opened.
                for _ in 0..4 {
                    press(&mut app, KeyCode::Esc);
                }
                app.quit = false;
                app.launch = None;
                app.pending_edit = None;
                assert!(
                    matches!(app.mode, Mode::Normal),
                    "{k:?} on {} left {:?}",
                    tab.title(),
                    app.mode
                );
            }
        }
    }
}
