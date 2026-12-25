//! Modal dialogs: text input, confirmation, help, the Run wizard with its
//! file browser (`dialogs/wizard.rs`), the folder manager for the
//! Directories settings, continuing a failed run (`dialogs/resume.rs`), and
//! the chain builder (`dialogs/chain.rs`).
//! Each records its area and buttons in [`Hits`] so the mouse works too.

mod chain;
mod resume;
mod wizard;
pub use chain::chain;
pub use resume::resume;
pub use wizard::{wizard, WizardView};

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

use super::app::{Input, Tab};
use super::browser::{pretty_path, FileBrowser};
use super::dirs::DirEditor;
use super::mouse::{ctrl, key, Hits};
use super::render::{centered, record_rows};
use super::theme;
use super::wrap::fit_tail;
use crate::config::Workspace;

/// A clickable button: (label, key it replays, is primary).
pub type Button<'a> = (&'a str, KeyEvent, bool);

/// Open a dialog frame of the given size; returns its inner area.
pub(super) fn frame_dialog(
    frame: &mut Frame,
    hits: &mut Hits,
    title: &str,
    width: u16,
    height: u16,
) -> Rect {
    let area = centered(frame.area(), width, height);
    frame.render_widget(Clear, area);
    let block = theme::dialog(title);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    hits.dialog = Some(area);
    inner
}

/// Total width of a button row (labels are padded by one space each side,
/// buttons separated by one space).
pub(super) fn buttons_width(list: &[Button]) -> u16 {
    let labels: usize = list.iter().map(|(l, _, _)| l.chars().count() + 2).sum();
    (labels + list.len().saturating_sub(1)) as u16
}

/// Right-aligned row of buttons; returns the width used.
pub(super) fn buttons(frame: &mut Frame, hits: &mut Hits, area: Rect, list: &[Button]) -> u16 {
    let mut x = area.right();
    for (label, k, primary) in list.iter().rev() {
        let text = format!(" {label} ");
        let w = text.chars().count() as u16;
        if x < area.x + w {
            break;
        }
        x -= w;
        let rect = Rect::new(x, area.y, w, 1);
        let style = if *primary {
            theme::key()
        } else {
            theme::button()
        };
        frame.render_widget(Paragraph::new(text).style(style), rect);
        hits.buttons.push((rect, *k));
        x = x.saturating_sub(1);
    }
    area.right().saturating_sub(x)
}

/// Single-line text input dialog.
pub fn input(frame: &mut Frame, hits: &mut Hits, title: &str, help: &str, input: &Input) {
    input_with(frame, hits, title, help, input, ("Save", "Cancel"));
}

/// A text input whose enter / esc buttons say what they do.
pub fn input_with(
    frame: &mut Frame,
    hits: &mut Hits,
    title: &str,
    help: &str,
    input: &Input,
    (enter, esc): (&str, &str),
) {
    // Grow with the help text, wrapped at the width the dialog really
    // gets (a narrow screen clips it).
    let width = frame.area().width.min(72);
    let help_lines = (super::wrap::count(help, width.saturating_sub(2)) as u16).clamp(2, 6);
    let inner = frame_dialog(frame, hits, title, width, 7 + help_lines);
    let [help_area, field, _, keys] = Layout::vertical([
        Constraint::Length(help_lines),
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(
        Paragraph::new(help)
            .style(theme::muted())
            .wrap(Wrap { trim: true }),
        help_area,
    );

    let field_block = theme::panel("", true);
    let field_inner = field_block.inner(field);
    frame.render_widget(field_block, field);
    // Scroll horizontally so the cursor is always visible.
    let (visible, col) =
        super::wrap::input_window(&input.value, input.cursor, field_inner.width as usize);
    frame.render_widget(
        Paragraph::new(visible).style(theme::accent_light()),
        field_inner,
    );
    frame.set_cursor_position((field_inner.x + col as u16, field_inner.y));

    frame.render_widget(
        Paragraph::new(super::status::key_hints(&[("ctrl+u", "clear")], keys.width)),
        keys,
    );
    buttons(
        frame,
        hits,
        keys,
        &[
            (enter, key(KeyCode::Enter), true),
            (esc, key(KeyCode::Esc), false),
        ],
    );
}

/// Widest a question dialog gets: a long question wraps at a readable
/// measure instead of running across a wide screen.
const CONFIRM_MAX_WIDTH: u16 = 76;

/// A question with buttons. The question is word-wrapped and shown
/// whole; the buttons wrap onto more rows on a narrow screen, so every
/// one of them (the focused one above all) stays visible. When the
/// screen is short the blank rows go first, then the question's end,
/// never the buttons.
pub fn confirm(frame: &mut Frame, hits: &mut Hits, title: &str, question: &str, list: &[Button]) {
    let screen = frame.area();
    let room = screen.width.saturating_sub(4).max(20);
    let width = (super::wrap::width(question) as u16 + 6)
        .max(62)
        .min(CONFIRM_MAX_WIDTH.max(buttons_width(list) + 6))
        .min(room);
    let text_width = width.saturating_sub(4).max(1);
    let lines = super::wrap::lines(question, text_width);
    let rows = button_rows(list, text_width);
    // Border, a blank row, the question, a blank row, the buttons, a blank row.
    let full = 2 + 1 + lines.len() + 1 + rows.len() + 1;
    let pad = usize::from(full <= usize::from(screen.height));
    let height = 2 + pad + lines.len() + 1 + rows.len() + pad;
    let inner = frame_dialog(frame, hits, title, width, height as u16);
    let text = Rect::new(
        inner.x + 1,
        inner.y,
        inner.width.saturating_sub(2),
        inner.height,
    );
    // The buttons sit at the bottom; the question fills what is above.
    let buttons_top = text
        .bottom()
        .saturating_sub((rows.len() + pad) as u16)
        .max(text.y);
    // One blank row between the question and the buttons.
    let question_end = buttons_top.saturating_sub(1);
    let mut y = text.y + pad as u16;
    for line in &lines {
        if y >= question_end {
            break;
        }
        frame.render_widget(
            Paragraph::new(line.as_str())
                .style(theme::accent_light())
                .alignment(Alignment::Center),
            Rect::new(text.x, y, text.width, 1),
        );
        y += 1;
    }
    for (i, row) in rows.iter().enumerate() {
        let y = buttons_top + i as u16;
        if y >= text.bottom() {
            break;
        }
        // Centered: a slot exactly as wide as the row's buttons.
        let w = buttons_width(row).min(text.width);
        let slot = Rect::new(text.x + (text.width - w) / 2, y, w, 1);
        buttons(frame, hits, slot, row);
    }
}

/// The buttons, in as many rows as `width` needs (in order, greedily).
pub(super) fn button_rows<'a>(list: &[Button<'a>], width: u16) -> Vec<Vec<Button<'a>>> {
    let mut rows: Vec<Vec<Button>> = Vec::new();
    for b in list {
        let fits = rows.last().is_some_and(|row| {
            let mut wider = row.clone();
            wider.push(*b);
            buttons_width(&wider) <= width
        });
        match rows.last_mut() {
            Some(row) if fits => row.push(*b),
            _ => rows.push(vec![*b]),
        }
    }
    rows
}

/// The key reference, in groups: (heading, [(keys, what they do)]).
type Group = (&'static str, &'static [(&'static str, &'static str)]);

const EVERYWHERE: Group = (
    "Everywhere",
    &[
        ("1-7 · tab · ← →", "switch tabs (or click them)"),
        ("↑ ↓ · j k", "move (or the mouse wheel)"),
        ("pgup pgdn", "scroll the details"),
        ("e", "open the selected file in your editor"),
        ("w", "web dashboard: every run, live"),
        ("esc", "step back out of a dialog or view"),
        ("s · q", "save settings · quit"),
    ],
);

const FLOWS: Group = (
    "Flows",
    &[
        ("enter", "run it: what to work on, settings, review"),
        ("R", "continue its last run"),
        ("c", "start a chain with it, or edit a chain"),
        ("p · x", "the exact prompt · export to your agents"),
        ("e", "edit it, or fix a flow file listed in red"),
        ("n", "describe a new flow (on the Create tab)"),
        ("i", "add three starter flows (when there are none)"),
    ],
);

const RUNS: Group = (
    "Runs",
    &[
        ("enter · R", "continue a run that failed or stopped"),
        ("n", "a note for a run in progress (tab: soft, now, hard)"),
        ("e", "open a failed check's saved output"),
        ("h", "only runs started in this folder, or all"),
        ("r", "read the history again"),
        ("t", "switch between runs and timers"),
    ],
);

const TIMERS: Group = (
    "Timers (Runs tab, t)",
    &[
        ("p", "pause the selected timer, or resume it"),
        ("x", "stop the selected timer (after its run, or now)"),
        ("F", "flush active timers (this folder's, or all)"),
        ("enter", "the tag its runs carry"),
        ("t · esc", "back to the runs"),
    ],
);

const CREATE: Group = (
    "Create",
    &[
        ("enter", "start describing; enter again drafts it"),
        ("esc · d", "stop typing · draft what you wrote"),
        ("a · ctrl+b", "the agent that drafts"),
        ("a · r · n", "approve · revise · discard the draft"),
        ("← → · b", "where to save it · browse for a folder"),
        ("o", "open the saved flow on the Flows tab"),
    ],
);

const BRANDS: Group = (
    "Brands",
    &[
        ("enter", "make the selected agent the default"),
        ("t", "teach your agents to write flows"),
        ("r", "look for agent CLIs again"),
    ],
);

const SETTINGS: Group = (
    "Settings",
    &[
        ("enter · space", "edit · change the value"),
        ("d", "restore the default"),
        ("R", "reset every setting"),
    ],
);

const DIALOGS: &[Group] = &[
    (
        "Run wizard",
        &[
            ("→ enter · ← esc", "next · back (esc on step 1 cancels)"),
            (".", "step 1: work on this folder"),
            ("space", "files: mark a file or folder"),
            ("ctrl+r · ctrl+d", "run · dry run, from any step"),
            ("alt+1 2 3", "jump to a step already reached"),
            ("↑ ↓ on Review", "scroll what will happen"),
        ],
    ),
    (
        "Chain builder",
        &[
            ("a · d · K J", "add · remove · move links"),
            ("b m c v", "the link's agent · model · check · variables"),
            ("s · f", "continue the conversation · findings"),
            ("ctrl+s · ctrl+r", "save (shows the file first) · run now"),
        ],
    ),
    (
        "Continue a run",
        &[("r n k c", "resume · with a note · recheck · conversations")],
    ),
    (
        "Folders (Settings, Directories)",
        &[
            ("a · d", "add a folder · remove the selected one"),
            ("K J · shift+↑↓", "move it up or down (the first wins)"),
            ("enter · esc", "save the list · cancel"),
        ],
    ),
    (
        "Note box",
        &[
            ("enter · esc", "done · back"),
            ("alt+enter · ctrl+j", "new line"),
        ],
    ),
    ("Mouse", &[("click", "select; click again to open")]),
];

/// The key reference for `tab`: its own keys first, then the keys that
/// work everywhere, then the other tabs and the dialogs.
fn help_groups(tab: Tab, timers: bool) -> Vec<Group> {
    let own: Vec<Group> = match tab {
        Tab::Flows => vec![FLOWS],
        Tab::Runs if timers => vec![TIMERS, RUNS],
        Tab::Runs => vec![RUNS, TIMERS],
        Tab::Create => vec![CREATE],
        Tab::Prompts | Tab::Skills => vec![],
        Tab::Brands => vec![BRANDS],
        Tab::Settings => vec![SETTINGS],
    };
    let mut out = own.clone();
    out.push(EVERYWHERE);
    for g in [FLOWS, RUNS, TIMERS, CREATE, BRANDS, SETTINGS] {
        if !own.iter().any(|o| o.0 == g.0) {
            out.push(g);
        }
    }
    out.extend_from_slice(DIALOGS);
    out
}

/// Key reference: grouped, the current tab's keys first, scrolled with ↑↓
/// (or the wheel) when the screen is short; esc (or any other key) closes.
pub fn help(frame: &mut Frame, hits: &mut Hits, scroll: &mut u16, tab: Tab, timers: bool) {
    let key_w = 20;
    let groups = help_groups(tab, timers);
    let widest = groups
        .iter()
        .flat_map(|(_, rows)| rows.iter())
        .map(|(_, v)| super::wrap::width(v))
        .max()
        .unwrap_or(0);
    let screen = frame.area();
    let width = ((widest + key_w + 7) as u16).min(screen.width.saturating_sub(2));
    let text_w = width.saturating_sub(2);
    // Keys in a column beside what they do, where that leaves room for
    // the text; on a narrow screen each key above what it does.
    let stacked = usize::from(text_w) < key_w + 3 + 30;
    let mut lines: Vec<Line> = Vec::new();
    for (i, (heading, rows)) in groups.iter().enumerate() {
        if i > 0 {
            lines.push(Line::from(""));
        }
        let heading = if i == 0 && *heading != "Everywhere" {
            Line::from(vec![
                Span::styled(format!(" {heading}"), theme::violet()),
                Span::styled("  this tab", theme::faint()),
            ])
        } else {
            Line::styled(format!(" {heading}"), theme::violet())
        };
        lines.push(heading);
        for (k, v) in *rows {
            if stacked {
                lines.push(Line::styled(format!("   {k}"), theme::accent_light()));
                lines.push(Line::from(vec![
                    Span::raw("     "),
                    Span::styled(*v, theme::text()),
                ]));
            } else {
                lines.push(Line::from(vec![
                    Span::styled(format!("   {k:<key_w$}"), theme::accent_light()),
                    Span::styled(*v, theme::text()),
                ]));
            }
        }
    }
    // What a key does wraps under its own text, never cut.
    let lines: Vec<Line> = lines
        .iter()
        .flat_map(|l| super::wrap::hanging(l, text_w))
        .collect();
    let height = (lines.len() as u16 + 4).min(screen.height.saturating_sub(2));
    let inner = frame_dialog(frame, hits, "Keys", width, height);
    let [body, foot] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    let max = (lines.len() as u16).saturating_sub(body.height);
    *scroll = (*scroll).min(max);
    frame.render_widget(Paragraph::new(lines).scroll((*scroll, 0)), body);
    hits.browser = Some(body);
    let more = if *scroll < max {
        " ↑↓ more · esc closes"
    } else {
        " esc closes"
    };
    frame.render_widget(Paragraph::new(more).style(theme::faint()), foot);
}

/// The browser listing inside a panel titled with the current folder;
/// `focused`: it has the keyboard (accent border and selection).
fn browser_list(
    frame: &mut Frame,
    hits: &mut Hits,
    area: Rect,
    browser: &mut FileBrowser,
    focused: bool,
) {
    let mut title = fit_tail(
        &pretty_path(&browser.dir),
        area.width.saturating_sub(24) as usize,
    );
    if !browser.filter.is_empty() {
        title = format!("{title}  ·  filter: {}▏", browser.filter);
    }
    let items: Vec<ListItem> = browser
        .visible
        .iter()
        .map(|e| {
            let marked = browser.is_marked(&e.path);
            let check = if marked {
                Span::styled(" ● ", theme::accent())
            } else {
                Span::styled(" ○ ", theme::faint())
            };
            let check = if e.is_parent || browser.pick_dir {
                Span::raw("   ")
            } else {
                check
            };
            if e.is_here {
                let name = e
                    .path
                    .file_name()
                    .map(|n| format!("  ({}/)", n.to_string_lossy()))
                    .unwrap_or_default();
                let style = if marked {
                    theme::accent()
                } else {
                    theme::accent_light()
                };
                return ListItem::new(Line::from(vec![
                    check,
                    Span::styled("◇ ", theme::muted()),
                    Span::styled("this folder", style),
                    Span::styled(name, theme::faint()),
                ]));
            }
            let (icon, name, style) = if e.is_parent {
                ("↰ ", "..".to_string(), theme::muted())
            } else if e.is_dir {
                (
                    "▸ ",
                    format!("{}/", e.name),
                    theme::accent_light().add_modifier(Modifier::BOLD),
                )
            } else {
                (
                    "· ",
                    e.name.clone(),
                    if marked {
                        theme::accent()
                    } else {
                        theme::text()
                    },
                )
            };
            ListItem::new(Line::from(vec![
                check,
                Span::styled(icon, theme::muted()),
                Span::styled(name, style),
            ]))
        })
        .collect();
    let empty = items.is_empty();
    let highlight = if focused {
        theme::selected()
    } else {
        theme::muted()
    };
    let list = List::new(items)
        .block(theme::panel(&title, focused))
        .highlight_style(highlight)
        .highlight_symbol("▌");
    frame.render_stateful_widget(list, area, &mut browser.state);
    if empty {
        let msg = if browser.pick_dir {
            "  no sub-folders"
        } else {
            "  nothing matches"
        };
        let inner = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), 1);
        frame.render_widget(Paragraph::new(msg).style(theme::faint()), inner);
    }
    hits.browser = Some(area);
    let rows: Vec<(u16, Option<usize>)> =
        (0..browser.visible.len()).map(|i| (1, Some(i))).collect();
    record_rows(&mut hits.browser_items, area, browser.state.offset(), &rows);
}

/// A folder picker dialog: `head` says what the chosen folder is for;
/// ctrl+r (or its button) uses the folder shown.
fn folder_picker(
    frame: &mut Frame,
    hits: &mut Hits,
    title: &str,
    head: Line,
    picker: &mut FileBrowser,
) {
    let area = frame.area();
    let width = area.width.saturating_sub(8).clamp(40, 100);
    let height = area.height.saturating_sub(4).clamp(12, 30);
    let inner = frame_dialog(frame, hits, title, width, height);
    let [head_area, list_area, hint, row] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(4),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(head), head_area);
    browser_list(frame, hits, list_area, picker, true);
    frame.render_widget(
        Paragraph::new(" enter/→ open · ⌫/← up · type to filter or a path · tab hidden")
            .style(theme::faint()),
        hint,
    );
    buttons(
        frame,
        hits,
        row,
        &[
            ("✓ Use this folder  ctrl+r", ctrl('r'), true),
            ("Back  esc", key(KeyCode::Esc), false),
        ],
    );
}

/// Create tab, Browse…: the folder a new flow is saved in.
pub fn save_folder(frame: &mut Frame, hits: &mut Hits, picker: &mut FileBrowser) {
    let place = crate::authoring::Place::folder(&picker.dir);
    let kinds = [&place.flows, &place.prompts, &place.skills]
        .map(|d| {
            d.file_name()
                .map_or_else(String::new, |n| format!("{}/", n.to_string_lossy()))
        })
        .join(" ");
    let head = Line::from(vec![
        Span::styled(" Will save into  ", theme::muted()),
        Span::styled(fit_tail(&pretty_path(&picker.dir), 50), theme::accent()),
        Span::styled(format!("  ({kinds})"), theme::faint()),
    ]);
    folder_picker(frame, hits, "Save the flow in", head, picker);
}

/// The folder manager for one of the Directories settings.
pub fn dirs(frame: &mut Frame, hits: &mut Hits, ws: &Workspace, editor: &mut DirEditor) {
    let area = frame.area();
    let title = format!("{} folders", editor.kind.title());
    let width = area.width.saturating_sub(8).clamp(40, 100);

    if let Some(picker) = editor.picker.as_mut() {
        let head = Line::from(vec![
            Span::styled(" Will add  ", theme::muted()),
            Span::styled(ws.storable(&picker.dir), theme::accent()),
        ]);
        let title = format!("Add a {} folder", editor.kind.title().to_lowercase());
        folder_picker(frame, hits, &title, head, picker);
        return;
    }

    let height = (editor.dirs.len() as u16 + 9).clamp(10, area.height.saturating_sub(2).max(10));
    let inner = frame_dialog(frame, hits, &title, width, height);
    let [help_area, list_area, hint, row] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(
        Paragraph::new(
            " Searched top to bottom — the first folder wins when two define the same name.",
        )
        .style(theme::muted())
        .wrap(Wrap { trim: true }),
        help_area,
    );

    let items: Vec<ListItem> = editor
        .dirs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let exists = ws.resolve(d).is_dir();
            let (mark, style) = if exists {
                ("✓", theme::ok())
            } else {
                ("✗", theme::bad())
            };
            let note = if exists { "" } else { "  (missing)" };
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {}. ", i + 1), theme::faint()),
                Span::styled(format!("{mark} "), style),
                Span::styled(d.clone(), theme::accent_light()),
                Span::styled(note, theme::faint()),
            ]))
        })
        .collect();
    let list = List::new(items)
        .block(theme::panel("Folders", true))
        .highlight_style(theme::selected())
        .highlight_symbol("▌");
    frame.render_stateful_widget(list, list_area, &mut editor.state);
    hits.browser = Some(list_area);
    let rows: Vec<(u16, Option<usize>)> = (0..editor.dirs.len()).map(|i| (1, Some(i))).collect();
    record_rows(
        &mut hits.browser_items,
        list_area,
        editor.state.offset(),
        &rows,
    );

    let tip = match &editor.error {
        Some(err) => Span::styled(format!(" {err}"), theme::bad()),
        None => Span::styled(
            " a add · d remove · shift+↑↓ or K/J reorder",
            theme::faint(),
        ),
    };
    frame.render_widget(Paragraph::new(Line::from(tip)), hint);
    buttons(
        frame,
        hits,
        row,
        &[
            ("+ Add", key(KeyCode::Char('a')), false),
            ("− Remove", key(KeyCode::Char('d')), false),
            ("↑", key(KeyCode::Char('K')), false),
            ("↓", key(KeyCode::Char('J')), false),
            ("✓ Save", key(KeyCode::Enter), true),
            ("Cancel", key(KeyCode::Esc), false),
        ],
    );
}

/// Text for the Directories panel: `✓ path  (n items)` per folder.
pub fn dir_status(ws: &Workspace, raw: &str, count: usize, noun: &str) -> Vec<Span<'static>> {
    let exists = ws.resolve(raw).is_dir();
    let (mark, style) = if exists {
        ("✓ ", theme::ok())
    } else {
        ("✗ ", theme::bad())
    };
    let detail = if exists {
        let noun = if count == 1 {
            noun.trim_end_matches('s')
        } else {
            noun
        };
        format!("  {count} {noun}")
    } else {
        "  missing".to_string()
    };
    vec![
        Span::styled(mark, style),
        Span::styled(raw.to_string(), theme::accent_light()),
        Span::styled(detail, theme::muted()),
    ]
}
