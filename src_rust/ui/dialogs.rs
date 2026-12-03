//! Modal dialogs: text input, confirmation, help, the Run dialog with its
//! file browser, the folder manager for the Directories settings,
//! continuing a failed run (`dialogs/resume.rs`), and the chain builder
//! (`dialogs/chain.rs`).
//! Each records its area and buttons in [`Hits`] so the mouse works too.

mod chain;
mod resume;
pub use chain::{chain, then_banner};
pub use resume::resume;

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

use super::app::{Input, RunChoices};
use super::browser::{pretty_path, FileBrowser};
use super::dirs::DirEditor;
use super::mouse::{ctrl, key, Hits};
use super::render::{centered, record_rows, shorten};
use super::theme;
use crate::catalog::Flow;
use crate::config::{Autonomy, Workspace};

/// A clickable button: (label, key it replays, is primary).
pub type Button<'a> = (&'a str, KeyEvent, bool);

/// Open a dialog frame of the given size; returns its inner area.
fn frame_dialog(frame: &mut Frame, hits: &mut Hits, title: &str, width: u16, height: u16) -> Rect {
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
fn buttons_width(list: &[Button]) -> u16 {
    let labels: usize = list.iter().map(|(l, _, _)| l.chars().count() + 2).sum();
    (labels + list.len().saturating_sub(1)) as u16
}

/// Right-aligned row of buttons; returns the width used.
fn buttons(frame: &mut Frame, hits: &mut Hits, area: Rect, list: &[Button]) -> u16 {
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
    // Grow with the help text (wrapped at the dialog's inner width).
    let help_lines = (help.chars().count().div_ceil(66) as u16).clamp(2, 5);
    let inner = frame_dialog(frame, hits, title, 72, 7 + help_lines);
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
    let width = field_inner.width.saturating_sub(1) as usize;
    let skip = input.cursor.saturating_sub(width);
    let visible: String = input.value.chars().skip(skip).take(width + 1).collect();
    frame.render_widget(
        Paragraph::new(visible).style(theme::champagne()),
        field_inner,
    );
    frame.set_cursor_position((field_inner.x + (input.cursor - skip) as u16, field_inner.y));

    frame.render_widget(Paragraph::new(" ctrl+u clear").style(theme::faint()), keys);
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

/// A question with buttons.
pub fn confirm(frame: &mut Frame, hits: &mut Hits, title: &str, question: &str, list: &[Button]) {
    // As wide as needed (within the screen); long questions wrap.
    let screen = frame.area().width.saturating_sub(4).max(20);
    let width = (question.chars().count() as u16 + 6)
        .max(buttons_width(list) + 6)
        .max(62)
        .min(screen);
    let text_width = width.saturating_sub(4).max(1) as usize;
    let lines = question.chars().count().div_ceil(text_width).max(1) as u16;
    let inner = frame_dialog(frame, hits, title, width, 6 + lines);
    let [_, q, _, row] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(lines),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(
        Paragraph::new(question)
            .style(theme::champagne())
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        q,
    );
    // Center the buttons: give them a slot exactly as wide as they are.
    let width = buttons_width(list).min(row.width);
    let slot = Rect::new(row.x + (row.width - width) / 2, row.y, width, 1);
    buttons(frame, hits, slot, list);
}

/// Key reference.
pub fn help(frame: &mut Frame, hits: &mut Hits) {
    let rows: &[(&str, &str)] = &[
        ("← → · tab · 1-6", "switch tabs (or click them)"),
        ("↑ ↓  or  j k", "move selection (or scroll the wheel)"),
        ("pgup / pgdn", "scroll the preview"),
        ("e", "open the selected file in $EDITOR"),
        ("s", "save settings"),
        ("R", "reset all settings to defaults"),
        ("", "  on the Flows tab: continue the flow's last run"),
        ("", ""),
        ("Flows: enter", "run — pick targets in the file browser"),
        ("Flows: p / x", "composed-prompt preview / export to agents"),
        (
            "Flows: c",
            "chain: start one with this flow, or edit a chain",
        ),
        (
            "Chain: a d K/J",
            "add · remove · move links · b m c v: options",
        ),
        (
            "Chain: ctrl+s / ctrl+r",
            "save (shows the file first) / run now",
        ),
        (
            "Continue: r n k c",
            "resume · with a note · recheck · conversations",
        ),
        (
            "Run dialog: ctrl+b/e/j",
            "agent · one run per file · how many at a time",
        ),
        (
            "Run dialog: ctrl+v/a/l/t",
            "variables · autonomy · max cost · tag",
        ),
        (
            "Create: type, then enter",
            "your agent drafts a flow; approve it",
        ),
        ("Brands: enter / r", "make default / rescan"),
        (
            "Settings: enter, space",
            "edit / cycle · folders open the manager",
        ),
        ("Settings: d", "restore one setting to default"),
        ("", ""),
        (
            "w",
            "web dashboard: every run, live (or click it, top right)",
        ),
        (
            "",
            "  start it in the background (4h) or while the UI is open",
        ),
        ("mouse", "click to select, click again to open"),
        ("q / esc", "quit"),
    ];
    let inner = frame_dialog(frame, hits, "Keys", 66, rows.len() as u16 + 4);
    let lines: Vec<Line> = std::iter::once(Line::from(""))
        .chain(rows.iter().map(|(k, v)| {
            Line::from(vec![
                Span::styled(format!("  {k:<24}"), theme::gold()),
                Span::styled(*v, theme::text()),
            ])
        }))
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

/// What the Run dialog shows besides the flow and the file browser.
pub struct RunInfo<'a> {
    pub choices: &'a RunChoices,
    pub default_brand: &'a str,
    pub default_autonomy: Autonomy,
    /// Required variables that still have no value.
    pub missing: Vec<String>,
}

/// The Run dialog: targets summary, file browser, options, actions.
pub fn run(
    frame: &mut Frame,
    hits: &mut Hits,
    flow: &Flow,
    browser: &mut FileBrowser,
    info: &RunInfo,
) {
    let area = frame.area();
    let inner = frame_dialog(
        frame,
        hits,
        &format!("Run · {}", flow.name),
        area.width.saturating_sub(8).clamp(40, 110),
        area.height.saturating_sub(4).clamp(12, 34),
    );
    // Options take as many rows (up to three) as their chips need.
    let chips = run_chips(flow, info);
    let (_, rows) = place_chips(&chips, inner.width, MAX_CHIP_ROWS);
    let [targets, list_area, options, hint, row] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(3),
        Constraint::Length(rows),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);

    draw_chips(frame, hits, options, &chips);

    // Targets line: what will be passed as --path.
    let mut spans = vec![Span::styled(" Targets  ", theme::muted())];
    if browser.marked.is_empty() {
        let fallback = if flow.files.is_empty() {
            "none yet — mark files with space or click".to_string()
        } else {
            format!("none marked — flow defaults: {}", flow.files.join(", "))
        };
        spans.push(Span::styled(fallback, theme::faint()));
    } else {
        let names: Vec<String> = browser.marked.iter().map(|p| browser.display(p)).collect();
        spans.push(Span::styled(format!("{} ", names.len()), theme::gold()));
        spans.push(Span::styled(names.join(", "), theme::champagne()));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).wrap(Wrap { trim: true }),
        targets,
    );

    browser_list(frame, hits, list_area, browser);

    let tip = if let Some(err) = &browser.error {
        Line::from(Span::styled(format!(" {err}"), theme::bad()))
    } else {
        Line::from(Span::styled(
            " type to filter or a path · space mark · enter open · ⌫ up · tab hidden · ctrl+u clear",
            theme::faint(),
        ))
    };
    frame.render_widget(Paragraph::new(tip), hint);
    // Short labels when the full ones wouldn't fit.
    let actions: Vec<Button> = if row.width >= 52 {
        vec![
            ("▶ Run  ctrl+r", ctrl('r'), true),
            ("Dry run  ctrl+d", ctrl('d'), false),
            ("Cancel  esc", key(KeyCode::Esc), false),
        ]
    } else {
        vec![
            ("▶ Run", ctrl('r'), true),
            ("Dry", ctrl('d'), false),
            ("Esc", key(KeyCode::Esc), false),
        ]
    };
    buttons(frame, hits, row, &actions);
}

/// Rows of option chips the Run dialog uses at most.
const MAX_CHIP_ROWS: u16 = 3;

/// One option of the Run dialog: a clickable chip that replays its key.
struct Chip {
    label: String,
    key: KeyEvent,
    shortcut: &'static str,
    /// Drawn in amber: a missing variable, or full autonomy.
    attention: bool,
}

impl Chip {
    fn new(label: String, key: KeyEvent, shortcut: &'static str, attention: bool) -> Chip {
        Chip {
            label: format!(" {label} "),
            key,
            shortcut,
            attention,
        }
    }

    fn hint(&self) -> String {
        format!(" {} ", self.shortcut)
    }

    /// Chip plus its shortcut hint.
    fn width(&self) -> u16 {
        (self.label.chars().count() + self.hint().chars().count()) as u16
    }
}

/// The Run dialog's options: variables, agent, one-run-per-file,
/// parallelism, autonomy, cost cap and tags. A value the flow sets is
/// marked "(flow)"; one chosen here has no mark.
fn run_chips(flow: &Flow, info: &RunInfo) -> Vec<Chip> {
    let choices = info.choices;
    let agent = match (&choices.brand, &flow.brand) {
        (Some(b), _) => b.clone(),
        (None, Some(b)) => format!("{b} (flow)"),
        (None, None) => info.default_brand.to_string(),
    };
    let autonomy = match (choices.autonomy, flow.autonomy) {
        (Some(a), _) => a.label().to_string(),
        (None, Some(a)) => format!("{} (flow)", a.label()),
        (None, None) => info.default_autonomy.label().to_string(),
    };
    let full = choices
        .autonomy
        .or(flow.autonomy)
        .unwrap_or(info.default_autonomy)
        == Autonomy::Full;
    let cost = match (choices.max_cost, flow.max_cost) {
        (Some(c), _) => format!("${c:.2}"),
        (None, Some(c)) => format!("${c:.2} (flow)"),
        (None, None) => "none".to_string(),
    };
    let tags = if choices.tags.is_empty() {
        "none".to_string()
    } else {
        shorten_end(&choices.tags.join(","), 24)
    };
    let each = if choices.each {
        "one run per file"
    } else {
        "one run for all"
    };
    let jobs = if choices.each {
        format!("{} at a time", choices.jobs)
    } else {
        "—".into()
    };
    let mut chips = Vec::new();
    // Variables: which required ones are still missing, or what's set.
    if !info.missing.is_empty() {
        let label = format!("needs: {}", shorten_end(&info.missing.join(", "), 40));
        chips.push(Chip::new(label, ctrl('v'), "ctrl+v", true));
    } else if !choices.vars.is_empty() {
        let set: Vec<String> = choices
            .vars
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let label = format!("vars: {}", shorten_end(&set.join(" "), 40));
        chips.push(Chip::new(label, ctrl('v'), "ctrl+v", false));
    } else if !flow.vars.is_empty() || flow.is_chain() {
        chips.push(Chip::new("vars".into(), ctrl('v'), "ctrl+v", false));
    }
    chips.extend([
        Chip::new(format!("agent: {agent}"), ctrl('b'), "ctrl+b", false),
        Chip::new(each.to_string(), ctrl('e'), "ctrl+e", false),
        Chip::new(format!("parallel: {jobs}"), ctrl('j'), "ctrl+j", false),
        Chip::new(format!("autonomy: {autonomy}"), ctrl('a'), "ctrl+a", full),
        Chip::new(format!("max cost: {cost}"), ctrl('l'), "ctrl+l", false),
        Chip::new(format!("tag: {tags}"), ctrl('t'), "ctrl+t", false),
    ]);
    chips
}

/// Where each chip goes in rows `width` wide (`None`: it doesn't fit),
/// and how many rows that takes. Chips keep their order; one that doesn't
/// fit on the current row starts the next.
fn place_chips(chips: &[Chip], width: u16, max_rows: u16) -> (Vec<Option<(u16, u16)>>, u16) {
    let usable = width.saturating_sub(1);
    let (mut x, mut row) = (0u16, 0u16);
    let mut places = Vec::new();
    for chip in chips {
        let w = chip.width();
        if w > usable {
            places.push(None);
            continue;
        }
        if x + w > usable {
            if row + 1 >= max_rows {
                places.push(None);
                continue;
            }
            (x, row) = (0, row + 1);
        }
        places.push(Some((x, row)));
        x += w;
    }
    let rows = if places.iter().any(Option::is_some) {
        row + 1
    } else {
        1
    };
    (places, rows)
}

/// Draw the option chips into `area` and make them clickable.
fn draw_chips(frame: &mut Frame, hits: &mut Hits, area: Rect, chips: &[Chip]) {
    let (places, _) = place_chips(chips, area.width, area.height);
    for (chip, place) in chips.iter().zip(places) {
        let Some((dx, row)) = place else { continue };
        let (x, y) = (area.x + 1 + dx, area.y + row);
        let w = chip.label.chars().count() as u16;
        let rect = Rect::new(x, y, w, 1).intersection(area);
        let style = if chip.attention {
            theme::warn_button()
        } else {
            theme::button()
        };
        frame.render_widget(Paragraph::new(chip.label.as_str()).style(style), rect);
        hits.buttons.push((rect, chip.key));
        let hint = chip.hint();
        let hint_rect = Rect::new(x + w, y, hint.chars().count() as u16, 1).intersection(area);
        frame.render_widget(Paragraph::new(hint).style(theme::faint()), hint_rect);
    }
}

/// Keep the head of a long string, ending with an ellipsis.
fn shorten_end(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

/// The browser listing inside a panel titled with the current folder.
fn browser_list(frame: &mut Frame, hits: &mut Hits, area: Rect, browser: &mut FileBrowser) {
    let mut title = shorten(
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
                Span::styled(" ● ", theme::gold())
            } else {
                Span::styled(" ○ ", theme::faint())
            };
            let check = if e.is_parent || browser.pick_dir {
                Span::raw("   ")
            } else {
                check
            };
            let (icon, name, style) = if e.is_parent {
                ("↰ ", "..".to_string(), theme::muted())
            } else if e.is_dir {
                (
                    "▸ ",
                    format!("{}/", e.name),
                    theme::champagne().add_modifier(Modifier::BOLD),
                )
            } else {
                (
                    "· ",
                    e.name.clone(),
                    if marked { theme::gold() } else { theme::text() },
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
    let list = List::new(items)
        .block(theme::panel(&title, true))
        .highlight_style(theme::selected())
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

/// The folder manager for one of the Directories settings.
pub fn dirs(frame: &mut Frame, hits: &mut Hits, ws: &Workspace, editor: &mut DirEditor) {
    let area = frame.area();
    let title = format!("{} folders", editor.kind.title());
    let width = area.width.saturating_sub(8).clamp(40, 100);

    if let Some(picker) = editor.picker.as_mut() {
        let inner = frame_dialog(
            frame,
            hits,
            &format!("Add a {} folder", editor.kind.title().to_lowercase()),
            width,
            area.height.saturating_sub(4).clamp(12, 30),
        );
        let [head, list_area, hint, row] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(4),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(inner);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" Will add  ", theme::muted()),
                Span::styled(ws.storable(&picker.dir), theme::gold()),
            ])),
            head,
        );
        browser_list(frame, hits, list_area, picker);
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
                Span::styled(d.clone(), theme::champagne()),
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
        format!("  {count} {noun}")
    } else {
        "  missing".to_string()
    };
    vec![
        Span::styled(mark, style),
        Span::styled(raw.to_string(), theme::champagne()),
        Span::styled(detail, theme::muted()),
    ]
}
