//! Mouse support. Every frame, the renderer records where clickable things
//! landed ([`Hits`]); mouse events are then resolved against that map.
//!
//! - click a tab, a list row, a status-bar key or a dialog button
//! - click an already-selected row to activate it (same as `enter`)
//! - scroll the wheel over a list to move, over a preview to scroll it
//! - click outside a dialog to dismiss it, or on a toast to clear it

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};

use super::app::{App, Mode, Tab};

/// Clickable regions recorded during the last draw.
#[derive(Debug, Default, Clone)]
pub struct Hits {
    pub tabs: Vec<(Rect, Tab)>,
    /// Status-bar key hints, each replaying its key.
    pub status: Vec<(Rect, KeyEvent)>,
    /// Main list rows → selection index.
    pub items: Vec<(Rect, usize)>,
    pub list: Option<Rect>,
    pub detail: Option<Rect>,
    /// The details pane has more than fits (the hint bar offers pgdn).
    pub detail_more: bool,
    /// The open dialog, its buttons, and its rows (the Run wizard's
    /// choices, settings or files).
    pub dialog: Option<Rect>,
    pub buttons: Vec<(Rect, KeyEvent)>,
    pub browser: Option<Rect>,
    pub browser_items: Vec<(Rect, usize)>,
    /// The header's dashboard chip (acts directly, never as a typed key).
    pub dashboard_chip: Option<Rect>,
    /// The toast box (a click dismisses it).
    pub toast: Option<Rect>,
    /// Create tab: the Save to places → index of the place.
    pub places: Vec<(Rect, usize)>,
}

impl Hits {
    pub fn clear(&mut self) {
        *self = Hits::default();
    }
}

/// A plain key press (no modifiers).
pub fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// A ctrl+<c> key press.
pub fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

fn find<T: Copy>(regions: &[(Rect, T)], pos: Position) -> Option<T> {
    regions
        .iter()
        .find(|(r, _)| r.contains(pos))
        .map(|(_, v)| *v)
}

fn inside(rect: Option<Rect>, pos: Position) -> bool {
    rect.is_some_and(|r| r.contains(pos))
}

/// Handle one mouse event.
pub fn on_mouse(app: &mut App, ev: MouseEvent) {
    let pos = Position::new(ev.column, ev.row);
    if matches!(app.mode, Mode::Normal) {
        on_mouse_normal(app, ev.kind, pos);
    } else {
        on_mouse_dialog(app, ev.kind, pos);
    }
}

fn on_mouse_normal(app: &mut App, kind: MouseEventKind, pos: Position) {
    let hits = app.hits.clone();
    match kind {
        MouseEventKind::Down(MouseButton::Left) => {
            if inside(hits.toast, pos) {
                app.toast = None;
            } else if inside(hits.dashboard_chip, pos) {
                app.open_dashboard();
            } else if let Some(tab) = find(&hits.tabs, pos) {
                app.set_tab(tab);
            } else if let Some(i) = find(&hits.places, pos) {
                app.choose_place(i);
            } else if let Some(k) = find(&hits.status, pos) {
                app.on_key(k);
            } else if let Some(idx) = find(&hits.items, pos) {
                if idx == app.selected() {
                    app.on_key(key(KeyCode::Enter));
                } else {
                    app.select(idx);
                }
            }
        }
        MouseEventKind::ScrollDown if inside(hits.detail, pos) => {
            app.preview_scroll = app.preview_scroll.saturating_add(3);
        }
        MouseEventKind::ScrollUp if inside(hits.detail, pos) => {
            app.preview_scroll = app.preview_scroll.saturating_sub(3);
        }
        MouseEventKind::ScrollDown if inside(hits.list, pos) => app.move_selection(1),
        MouseEventKind::ScrollUp if inside(hits.list, pos) => app.move_selection(-1),
        _ => {}
    }
}

fn on_mouse_dialog(app: &mut App, kind: MouseEventKind, pos: Position) {
    let hits = app.hits.clone();
    let in_list = inside(hits.browser, pos);
    match kind {
        MouseEventKind::Down(MouseButton::Left) => {
            if let Some(k) = find(&hits.buttons, pos) {
                app.on_key(k);
            } else if let Some(idx) = find(&hits.browser_items, pos) {
                click_row(app, idx);
            } else if matches!(app.mode, Mode::ChooseHome(_) | Mode::ConfirmCreateHome) {
                // A stray click must not answer "where do my flows live?".
            } else if !inside(hits.dialog, pos) || matches!(app.mode, Mode::Help) {
                app.on_key(key(KeyCode::Esc));
            }
        }
        // Right-click marks a file in the Run browser without opening it.
        MouseEventKind::Down(MouseButton::Right) => {
            if let (Some(idx), Mode::RunWizard(w)) = (find(&hits.browser_items, pos), &mut app.mode)
            {
                if !w.browsing {
                    return;
                }
                let b = &mut w.browser;
                b.select(idx);
                if let Some(e) = b
                    .selected()
                    .filter(|e| !e.is_parent && !b.pick_dir)
                    .cloned()
                {
                    b.toggle_mark(&e.path);
                }
            }
        }
        MouseEventKind::ScrollDown if in_list => scroll_rows(app, 3),
        MouseEventKind::ScrollUp if in_list => scroll_rows(app, -3),
        _ => {}
    }
}

/// Click on a dialog row: select it, or activate it when already selected.
fn click_row(app: &mut App, idx: usize) {
    match &mut app.mode {
        Mode::RunWizard(_) => app.on_wizard_click(idx),
        Mode::EditDirs(e) => match e.picker.as_mut() {
            Some(p) if p.state.selected() == Some(idx) => p.activate(),
            Some(p) => p.select(idx),
            None => e.select(idx),
        },
        Mode::ChainBuilder(_) => app.on_chain_click(idx),
        Mode::SaveFolder(p) if p.state.selected() == Some(idx) => p.activate(),
        Mode::SaveFolder(p) => p.select(idx),
        _ => {}
    }
}

/// Wheel over a dialog list.
fn scroll_rows(app: &mut App, delta: isize) {
    if matches!(app.mode, Mode::Help) {
        let next = i64::from(app.help_scroll) + delta as i64;
        app.help_scroll = next.clamp(0, i64::from(u16::MAX)) as u16;
        return;
    }
    match &mut app.mode {
        Mode::RunWizard(w) => w.scroll(delta),
        Mode::EditDirs(e) => match e.picker.as_mut() {
            Some(p) => p.move_by(delta),
            None => e.move_by(delta),
        },
        Mode::SaveFolder(p) => p.move_by(delta),
        _ => {}
    }
}
