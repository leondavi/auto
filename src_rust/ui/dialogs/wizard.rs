//! Drawing the Run wizard: the step bar, the step's heading, its body
//! (choices, the file browser, the settings form, or the review), why it
//! can't go on (if so) or its keys, and the buttons. Everything that can
//! be clicked is recorded in [`Hits`].

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use super::{browser_list, frame_dialog};
use crate::ui::app::RunChoices;
use crate::ui::mouse::{ctrl, key, Hits};
use crate::ui::preflight::{FixAt, Refusal};
use crate::ui::wizard::{
    about_of, buttons, choice_text, command_line, label_of, review_facts, step_rows, summary,
    value_of, Button, Ctx, Field, Row, RunWizard, Step, Target, Tone, MORE,
};
use crate::ui::wrap::fit_head;
use crate::ui::{note, theme, wrap};

/// What the wizard shows besides its own state.
pub struct WizardView<'a> {
    pub ctx: &'a Ctx,
    pub choices: &'a RunChoices,
    /// The check before a run, on the wizard's targets: its warnings, or
    /// why the run can't start.
    pub check: Option<Result<Vec<String>, Refusal>>,
}

impl WizardView<'_> {
    fn refusal(&self) -> Option<&Refusal> {
        self.check.as_ref().and_then(|c| c.as_ref().err())
    }

    fn warnings(&self) -> &[String] {
        match &self.check {
            Some(Ok(w)) => w,
            _ => &[],
        }
    }
}

/// The whole wizard, and the note editor on top of it when it is open.
pub fn wizard(frame: &mut Frame, hits: &mut Hits, view: &WizardView, w: &mut RunWizard) {
    let area = frame.area();
    let width = area.width.saturating_sub(4).clamp(20, 100);
    // Chrome: borders, step bar, heading, two gaps, up to three message
    // rows and the buttons.
    let height = (body_need(view, w) + 10).min(area.height.saturating_sub(2));
    let inner = frame_dialog(frame, hits, &title(view.ctx), width, height.max(8));
    let message = message_lines(view, w, inner.width);
    let gap = u16::from(inner.height >= 16);
    let [bar, _, head, _, body, msg, row] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(gap),
        Constraint::Length(1),
        Constraint::Length(gap),
        Constraint::Min(1),
        Constraint::Length(message.len() as u16),
        Constraint::Length(1),
    ])
    .areas(inner);
    step_bar(frame, hits, bar, view.ctx, w);
    frame.render_widget(Paragraph::new(heading(view, w)), head);
    match w.step {
        Step::What if w.browsing => browser_list(frame, hits, body, &mut w.browser, true),
        Step::What => what_body(frame, hits, body, view, w),
        Step::Settings => settings_body(frame, hits, body, view, w),
        Step::Review => review_body(frame, hits, body, view, w),
    }
    frame.render_widget(Paragraph::new(message), msg);
    button_row(frame, hits, row, view, w);
    if w.note.is_some() {
        note_overlay(frame, hits, view.ctx, w);
    }
}

/// Rows the steps' bodies want: the same on every step, so the wizard
/// keeps its size while moving between them.
fn body_need(view: &WizardView, w: &RunWizard) -> u16 {
    let (ctx, choices) = (view.ctx, view.choices);
    let count = |step| step_rows(step, false, ctx, choices).len();
    let what = count(Step::What) * 2 + 1;
    let settings = count(Step::Settings) + 3;
    let review = review_facts(ctx, choices, &w.browser).len() + view.warnings().len() * 2 + 4;
    what.max(settings).max(review).max(12) as u16
}

/// "Run · erlang_wx_game", or the links of a chain made on the spot.
fn title(ctx: &Ctx) -> String {
    let then_given = ctx.flow.chain.is_empty() && ctx.is_chain();
    if then_given {
        let links = crate::chain::arrow(ctx.links.iter().map(String::as_str));
        return format!("Run · {links}");
    }
    format!("Run · {}", ctx.flow.name)
}

// ----- step bar and heading --------------------------------------------------------

/// "1 What to work on › 2 Settings › 3 Review": the current step in the accent colour,
/// steps already reached clickable; a chain's links on the right.
fn step_bar(frame: &mut Frame, hits: &mut Hits, area: Rect, ctx: &Ctx, w: &RunWizard) {
    let long: u16 = Step::ALL
        .iter()
        .map(|s| s.title().chars().count() as u16 + 6)
        .sum();
    let short = long > area.width;
    let mut x = area.x;
    for (i, step) in Step::ALL.into_iter().enumerate() {
        if i > 0 {
            x = put(frame, area, x, " › ", theme::faint());
        }
        let name = if short { step.short() } else { step.title() };
        let label = format!(" {} {name} ", i + 1);
        let style = if step == w.step {
            theme::key()
        } else if step <= w.reached {
            theme::accent_light()
        } else {
            theme::faint()
        };
        let start = x;
        x = put(frame, area, x, &label, style);
        if step <= w.reached && x > start {
            let digit = char::from(b'1' + i as u8);
            let click = KeyEvent::new(KeyCode::Char(digit), KeyModifiers::ALT);
            hits.buttons.push((
                Rect::new(start, area.y, x - start, 1).intersection(area),
                click,
            ));
        }
    }
    if ctx.is_chain() {
        let links = format!(
            "chain: {} ",
            crate::chain::arrow(ctx.links.iter().map(String::as_str))
        );
        let wide = links.chars().count() as u16;
        if x + 2 + wide <= area.right() {
            put(frame, area, area.right() - wide, &links, theme::accent());
        }
    }
}

/// Draw `text` at column `x` of `area` (clipped); returns where it ends.
fn put(frame: &mut Frame, area: Rect, x: u16, text: &str, style: Style) -> u16 {
    let w = text.chars().count() as u16;
    let rect = Rect::new(x, area.y, w, 1).intersection(area);
    frame.render_widget(Paragraph::new(text.to_string()).style(style), rect);
    x.saturating_add(w).min(area.right())
}

/// The line under the step bar: what the run works on, how the settings
/// work, or whether the run is ready.
fn heading(view: &WizardView, w: &RunWizard) -> Line<'static> {
    match w.step {
        Step::What if w.browsing => Line::from(vec![
            Span::styled(" Marked: ", theme::muted()),
            Span::styled(format!("{}", w.browser.marked.len()), theme::accent()),
            Span::styled(
                "  · space marks a file or folder, esc goes back to the choices",
                theme::muted(),
            ),
        ]),
        Step::What => {
            let text = summary(view.ctx, view.choices, &w.browser);
            let rest = text
                .strip_prefix("Working on: ")
                .unwrap_or(&text)
                .to_string();
            let style = if view.choices.target == Target::Unset {
                theme::warn()
            } else {
                theme::accent_light()
            };
            Line::from(vec![
                Span::styled(" Working on: ", theme::accent()),
                Span::styled(rest, style),
            ])
        }
        Step::Settings => Line::from(Span::styled(
            " Defaults are shown as they are: change only what you need.",
            theme::muted(),
        )),
        Step::Review if view.refusal().is_some() => {
            Line::from(Span::styled(" Can't run yet: see below.", theme::warn()))
        }
        Step::Review => Line::from(Span::styled(
            " Ready. This is what will happen:",
            theme::ok(),
        )),
    }
}

// ----- rows ------------------------------------------------------------------------------

/// Lines drawn together; `row` is the wizard row they stand for (`None`:
/// a heading or a gap).
struct Item {
    lines: Vec<Line<'static>>,
    row: Option<usize>,
}

impl Item {
    fn gap() -> Item {
        Item {
            lines: vec![Line::from("")],
            row: None,
        }
    }
}

/// Draw `items` in `area`, scrolled so the focused row shows; each row is
/// clickable. Returns where the focused row landed.
fn draw_items(
    frame: &mut Frame,
    hits: &mut Hits,
    area: Rect,
    items: &[Item],
    cursor: usize,
) -> Option<Rect> {
    let heights: Vec<u16> = items.iter().map(|i| i.lines.len() as u16).collect();
    let focus = items.iter().position(|i| i.row == Some(cursor));
    let mut first = 0;
    if let Some(f) = focus {
        while first < f && heights[first..=f].iter().sum::<u16>() > area.height {
            first += 1;
        }
    }
    hits.browser = Some(area);
    let mut landed = None;
    let mut y = area.y;
    for (item, h) in items.iter().zip(&heights).skip(first) {
        if y >= area.bottom() {
            break;
        }
        let rect = Rect::new(area.x, y, area.width, (*h).min(area.bottom() - y));
        let focused = item.row.is_some() && item.row == Some(cursor);
        let base = if focused {
            theme::selected()
        } else {
            Style::new()
        };
        frame.render_widget(Paragraph::new(item.lines.clone()).style(base), rect);
        if focused {
            let bar = Rect::new(rect.x, rect.y, 1, rect.height);
            let marks: Vec<Line> = (0..rect.height).map(|_| Line::from("▌")).collect();
            frame.render_widget(Paragraph::new(marks).style(theme::accent()), bar);
            landed = Some(rect);
        }
        if let Some(row) = item.row {
            hits.browser_items.push((rect, row));
        }
        y += h;
    }
    // Rows above or below the screen: say so, at the edge they are past.
    let below = heights[first..].iter().sum::<u16>() > area.height;
    let mark = match (first > 0, below) {
        (_, true) => " ↓ more ",
        (true, false) => " ↑ more ",
        _ => return landed,
    };
    let w = mark.chars().count() as u16;
    if area.width > w && area.height > 0 {
        let row = if below { area.bottom() - 1 } else { area.y };
        let at = Rect::new(area.right() - w, row, w, 1);
        frame.render_widget(Paragraph::new(mark).style(theme::keycap()), at);
    }
    landed
}

/// Step 1: the choices, big and plain, then one run per file or for all.
fn what_body(frame: &mut Frame, hits: &mut Hits, area: Rect, view: &WizardView, w: &RunWizard) {
    let rows = w.rows(view.ctx, view.choices);
    let mut items = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        match row {
            Row::Choice(target) => items.push(Item {
                lines: choice_lines(*target, view, w),
                row: Some(i),
            }),
            Row::Each => {
                items.push(Item::gap());
                items.push(Item {
                    lines: vec![each_line(view.choices, view.ctx)],
                    row: Some(i),
                });
            }
            _ => {}
        }
    }
    draw_items(frame, hits, area, &items, w.cursor());
}

/// "◉ This folder  (proj/)" over what it means.
fn choice_lines(target: Target, view: &WizardView, w: &RunWizard) -> Vec<Line<'static>> {
    let chosen = view.choices.target == target;
    let (name, about) = choice_text(target, view.ctx, w.browser.marked.len());
    let (mark, style) = if chosen {
        ("◉ ", theme::accent())
    } else {
        ("○ ", theme::accent_light().add_modifier(Modifier::BOLD))
    };
    vec![
        Line::from(vec![
            Span::styled("  ", Style::new()),
            Span::styled(
                mark,
                if chosen {
                    theme::accent()
                } else {
                    theme::faint()
                },
            ),
            Span::styled(name, style),
        ]),
        Line::from(Span::styled(format!("      {about}"), theme::muted())),
    ]
}

/// "⇄ One run for all the files · enter: one run per file", and so on
/// round to a few files per agent (when the flow can take them).
fn each_line(choices: &RunChoices, ctx: &Ctx) -> Line<'static> {
    let batches = ctx.can_batch && !ctx.is_chain();
    let (now, other) = match (choices.each, choices.batch) {
        (false, _) => ("One run for all the files".to_string(), "one run per file"),
        (true, None) if batches => (
            "One run per file".to_string(),
            "a few files per agent (cheaper)",
        ),
        (true, None) => ("One run per file".to_string(), "one run for all"),
        (true, Some(n)) => (format!("Up to {n} files per agent"), "one run for all"),
    };
    Line::from(vec![
        Span::styled("  ⇄ ", theme::accent()),
        Span::styled(now, theme::accent_light()),
        Span::styled(format!("   enter: {other}"), theme::faint()),
    ])
}

/// Step 2: the variables, then the run's options, one setting a row.
fn settings_body(frame: &mut Frame, hits: &mut Hits, area: Rect, view: &WizardView, w: &RunWizard) {
    let rows = w.rows(view.ctx, view.choices);
    let fields: Vec<(usize, &Field)> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| match r {
            Row::Field(f) => Some((i, f)),
            _ => None,
        })
        .collect();
    let label_w = fields
        .iter()
        .map(|(_, f)| label_of(f, view.ctx).chars().count())
        .max()
        .unwrap_or(8)
        .clamp(8, 20);
    let value_w = 30.min((area.width as usize).saturating_sub(label_w + 6) / 2 + 4);
    let mut items = Vec::new();
    let has_vars = fields.iter().any(|(_, f)| matches!(f, Field::Var(_)));
    if has_vars {
        items.push(section("Variables", "* required", area.width));
    }
    let mut heading = None;
    for (i, field) in fields {
        let group = match field {
            Field::Var(_) => None,
            f if MORE.contains(f) => Some("More options"),
            _ => Some("Run options"),
        };
        if group.is_some() && group != heading {
            if has_vars || heading.is_some() {
                items.push(Item::gap());
            }
            items.push(section(group.unwrap_or_default(), "", area.width));
            heading = group;
        }
        items.push(Item {
            lines: vec![field_line(field, view, w, label_w, value_w, area.width)],
            row: Some(i),
        });
    }
    if let Some(i) = rows.iter().position(|r| *r == Row::More) {
        items.push(Item {
            lines: vec![more_line(view.choices)],
            row: Some(i),
        });
    }
    let focused = draw_items(frame, hits, area, &items, w.cursor());
    if let (Some(rect), Some((_, input))) = (focused, &w.editing) {
        let col = input.cursor.min(value_w.saturating_sub(1));
        let x = rect.x + (label_w + 4 + col) as u16;
        if x < rect.right() {
            frame.set_cursor_position((x, rect.y));
        }
    }
}

/// A group's heading: its name, a short note, and a rule to the edge.
fn section(title: &str, note: &str, width: u16) -> Item {
    let note = if note.is_empty() {
        String::new()
    } else {
        format!("  {note}")
    };
    let used = title.chars().count() + note.chars().count() + 3;
    let rule = "─".repeat((width as usize).saturating_sub(used + 1));
    Item {
        lines: vec![Line::from(vec![
            Span::styled(format!(" {title}"), theme::violet()),
            Span::styled(note, theme::faint()),
            Span::styled(format!("  {rule}"), theme::rule()),
        ])],
        row: None,
    }
}

/// "▸ More options  retries · fallback · timeout · check · folders".
fn more_line(choices: &RunChoices) -> Line<'static> {
    let (mark, what) = if choices.more {
        ("▾", "Fewer options")
    } else {
        ("▸", "More options")
    };
    let mut spans = vec![
        Span::styled(format!("  {mark} "), theme::accent()),
        Span::styled(what, theme::accent_light()),
    ];
    if !choices.more {
        spans.push(Span::styled(
            "   retries · fallback · timeout · check · folders",
            theme::faint(),
        ));
    }
    Line::from(spans)
}

/// "  out *      report.md          where to write".
fn field_line(
    field: &Field,
    view: &WizardView,
    w: &RunWizard,
    label_w: usize,
    value_w: usize,
    area_width: u16,
) -> Line<'static> {
    let label = format!("  {:<label_w$}  ", label_of(field, view.ctx));
    let editing = w.editing.as_ref().filter(|(f, _)| f == field);
    let (value, style, about) = match editing {
        Some((_, input)) => (
            visible_input(&input.value, input.cursor, value_w),
            theme::accent_light().add_modifier(Modifier::UNDERLINED),
            "enter keeps it · esc cancels".to_string(),
        ),
        None => {
            let (text, tone) = value_of(field, view.ctx, view.choices);
            (text, tone_style(tone), about_of(field, view.ctx))
        }
    };
    let value = fit_head(&value, value_w);
    let pad = value_w.saturating_sub(value.chars().count());
    let room = (area_width as usize).saturating_sub(label_w + 4 + value_w + 2);
    let about = fit_head(&about, room);
    let label_style = if editing.is_some() {
        theme::accent()
    } else {
        theme::text()
    };
    Line::from(vec![
        Span::styled(label, label_style),
        Span::styled(value, style),
        Span::raw(" ".repeat(pad + 2)),
        Span::styled(about, theme::faint()),
    ])
}

/// The part of an input that shows in `width` columns, the cursor in view.
fn visible_input(value: &str, cursor: usize, width: usize) -> String {
    let skip = cursor.saturating_sub(width.saturating_sub(1));
    value.chars().skip(skip).take(width).collect()
}

fn tone_style(tone: Tone) -> Style {
    match tone {
        Tone::Set => theme::accent_light(),
        Tone::Default => theme::silver(),
        Tone::Missing => theme::warn(),
        Tone::Unset => theme::muted(),
        Tone::Warn => theme::warn(),
    }
}

// ----- review --------------------------------------------------------------------------

/// Step 3: what will happen, the warnings, and the command line.
fn review_body(
    frame: &mut Frame,
    hits: &mut Hits,
    area: Rect,
    view: &WizardView,
    w: &mut RunWizard,
) {
    let width = area.width;
    let mut lines: Vec<Line<'static>> = Vec::new();
    for (label, value, tone) in review_facts(view.ctx, view.choices, &w.browser) {
        let line = Line::from(vec![
            Span::styled(format!("  {label:<10}"), theme::muted()),
            Span::styled(value, tone_style(tone)),
        ]);
        lines.extend(wrap::hanging(&line, width));
    }
    let targets = w.targets(view.ctx, view.choices);
    let args = view.choices.args(&targets, false);
    let command = Line::from(vec![
        Span::styled(format!("  {:<10}", "Command"), theme::muted()),
        Span::styled(command_line(view.ctx, &args), theme::info()),
    ]);
    lines.push(Line::from(""));
    lines.extend(wrap::hanging(&command, width));
    let warnings = view.warnings();
    if !warnings.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled("  ! ", theme::warn()),
            Span::styled(
                format!("Worth a look ({})", warnings.len()),
                theme::warn().add_modifier(Modifier::BOLD),
            ),
        ]));
        for warning in warnings {
            let line = Line::from(vec![
                Span::styled("    · ", theme::warn()),
                Span::styled(warning.clone(), theme::text()),
            ]);
            lines.extend(wrap::hanging(&line, width));
        }
    }
    // Scrolled (↑↓, the wheel) when longer than the screen.
    let max = (lines.len() as u16).saturating_sub(area.height);
    w.review_scroll = w.review_scroll.min(max);
    frame.render_widget(Paragraph::new(lines).scroll((w.review_scroll, 0)), area);
    hits.browser = Some(area);
    if w.review_scroll < max && area.height > 1 {
        let more = format!(" ↓ {} more · ↑↓ scroll ", max - w.review_scroll);
        let wide = (more.chars().count() as u16).min(area.width);
        let at = Rect::new(area.right() - wide, area.bottom() - 1, wide, 1);
        frame.render_widget(Paragraph::new(more).style(theme::keycap()), at);
    }
}

// ----- message and buttons -------------------------------------------------------------

/// Rows the reason above the buttons may take.
const MAX_REASON_ROWS: usize = 2;

/// Above the buttons: why the step can't go on (or the run can't start),
/// wrapped so the fix always shows, then the keys.
fn message_lines(view: &WizardView, w: &RunWizard, width: u16) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    if let Some((prefix, text, style)) = reason(view, w) {
        let bold = style.add_modifier(Modifier::BOLD);
        let full = format!("{prefix}{text}");
        for (i, row) in wrap::lines(&full, width.saturating_sub(1))
            .into_iter()
            .take(MAX_REASON_ROWS)
            .enumerate()
        {
            let line = match row.strip_prefix(prefix) {
                Some(rest) if i == 0 && !prefix.is_empty() => Line::from(vec![
                    Span::styled(format!(" {prefix}"), bold),
                    Span::styled(rest.to_string(), style),
                ]),
                _ => Line::from(Span::styled(format!(" {row}"), style)),
            };
            out.push(line);
        }
    }
    out.push(crate::ui::status::key_hints(hint(w), width));
    out
}

/// The reason shown above the buttons, if any: (prefix, text, style).
fn reason(view: &WizardView, w: &RunWizard) -> Option<(&'static str, String, Style)> {
    // Before the user tries to go on it reads as a hint; after, an error.
    let (alarm, prefix) = if w.tried {
        (theme::bad(), "Can't go on yet: ")
    } else {
        (theme::warn(), "")
    };
    if let Some(err) = w.error.clone() {
        return Some(("", err, theme::bad()));
    }
    if w.browsing {
        return w.browser.error.clone().map(|e| ("", e, theme::bad()));
    }
    if let Some(text) = w.missing(w.step, view.ctx, view.choices) {
        return Some((prefix, text, alarm));
    }
    let refusal = view.refusal()?;
    let here = match refusal.fix {
        FixAt::Targets => w.step == Step::What,
        FixAt::Settings => w.step == Step::Settings,
        FixAt::Elsewhere => false,
    };
    (here || w.step == Step::Review).then(|| ("Can't run yet: ", refusal.reason.clone(), alarm))
}

/// The keys of what has the keyboard, most useful first.
fn hint(w: &RunWizard) -> &'static [(&'static str, &'static str)] {
    if w.editing.is_some() {
        return &[("enter", "keep"), ("esc", "cancel"), ("ctrl+u", "clear")];
    }
    match w.step {
        Step::What if w.browsing => &[
            ("space", "mark"),
            ("enter", "open"),
            (".", "this folder"),
            ("type", "filter"),
            ("esc", "done"),
        ],
        Step::What => &[
            ("enter", "choose"),
            ("→", "next"),
            ("esc", "cancel"),
            ("ctrl+r", "run now"),
            ("↑↓", "move"),
        ],
        Step::Settings => &[
            ("enter", "change"),
            ("→", "next"),
            ("←", "back"),
            ("ctrl+r", "run now"),
            ("↑↓", "move"),
        ],
        Step::Review => &[
            ("enter", "press"),
            ("←→", "choose a button"),
            ("↑↓", "scroll"),
            ("esc", "back"),
        ],
    }
}

/// The step's buttons, right-aligned: the focused one in the accent colour, Next (or
/// Run and Dry run) dimmed while something is missing.
fn button_row(frame: &mut Frame, hits: &mut Hits, area: Rect, view: &WizardView, w: &RunWizard) {
    let rows = w.rows(view.ctx, view.choices);
    let focused = match rows.get(w.cursor()) {
        Some(Row::Button(b)) if w.editing.is_none() => Some(*b),
        _ => None,
    };
    let blocked_next = w.missing(w.step, view.ctx, view.choices).is_some();
    let blocked_run = view.refusal().is_some();
    let mut x = area.right();
    for b in buttons(w.step, w.browsing).iter().rev() {
        let (label, k) = button_text(*b);
        let text = format!(" {label} ");
        let width = text.chars().count() as u16;
        if x < area.x + width {
            break;
        }
        x -= width;
        let rect = Rect::new(x, area.y, width, 1);
        let blocked = match b {
            Button::Next => blocked_next,
            Button::Run | Button::DryRun => blocked_run,
            _ => false,
        };
        frame.render_widget(
            Paragraph::new(text).style(button_style(focused == Some(*b), blocked)),
            rect,
        );
        hits.buttons.push((rect, k));
        x = x.saturating_sub(1);
    }
}

/// A button's label and the key a click on it replays.
fn button_text(b: Button) -> (&'static str, KeyEvent) {
    let alt = |code| KeyEvent::new(code, KeyModifiers::ALT);
    match b {
        Button::Cancel => ("Cancel", key(KeyCode::Esc)),
        Button::Back => ("◀ Back", alt(KeyCode::Left)),
        Button::Next => ("Next ▶", alt(KeyCode::Right)),
        Button::Done => ("✓ Done", alt(KeyCode::Left)),
        Button::DryRun => ("Dry run", ctrl('d')),
        Button::Run => ("▶ Run", ctrl('r')),
    }
}

fn button_style(focused: bool, blocked: bool) -> Style {
    match (focused, blocked) {
        (true, false) => theme::key(),
        (true, true) => theme::disabled_button().add_modifier(Modifier::REVERSED),
        (false, true) => theme::disabled_button(),
        (false, false) => theme::button(),
    }
}

/// The note editor on top of the wizard: only it takes clicks.
fn note_overlay(frame: &mut Frame, hits: &mut Hits, ctx: &Ctx, w: &mut RunWizard) {
    let Some(editor) = w.note.as_mut() else {
        return;
    };
    hits.buttons.clear();
    hits.browser_items.clear();
    hits.browser = None;
    let scope = if ctx.is_chain() {
        "every link of this chain"
    } else {
        "this run"
    };
    let help = format!(
        "An instruction for the agent, added to every prompt of {scope} (e.g. \"keep the public API as it is\"). Empty: no note."
    );
    note::draw(
        frame,
        hits,
        &format!("Note · {}", ctx.flow.name),
        &help,
        editor,
        ("Done", "Back"),
    );
}
