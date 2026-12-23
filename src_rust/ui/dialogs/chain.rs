//! Drawing the chain builder (`ui/chain_builder.rs`): the links with what
//! each one gets from the link before, the selected link's options, the
//! flow picker, the save steps and the file shown for approval.

use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

use super::{buttons, confirm, frame_dialog, input_with, Button};
use crate::catalog::flow::LinkSession;
use crate::catalog::{Catalog, LinkSpec};
use crate::chain::preview::{Gets, LinkPreview, PICKED};
use crate::kat::KatSpec;
use crate::ui::chain_builder::{vars_text, ChainBuilder, LinkField, Picker, Review, Step};
use crate::ui::mouse::{ctrl, key, Hits};
use crate::ui::render::record_rows;
use crate::ui::status::key_hints;
use crate::ui::theme;
use crate::ui::wrap::{fit_head, fit_tail, width};

/// Below this width the selected link's options panel is left out (each
/// link's row still lists them).
const DETAILS_MIN_WIDTH: u16 = 90;

/// The chain builder and whatever step of it is open.
pub fn chain(
    frame: &mut Frame,
    hits: &mut Hits,
    cat: &Catalog,
    default_brand: &str,
    b: &mut ChainBuilder,
) {
    builder(frame, hits, cat, default_brand, b);
    if matches!(b.step, Step::Links) {
        return;
    }
    // Only the dialog on top takes clicks.
    hits.buttons.clear();
    hits.browser_items.clear();
    hits.browser = None;
    let note = b.note.as_ref().map(|(n, _)| n.clone());
    let link = b
        .links
        .get(b.selected)
        .map(|l| (b.selected, l.flow.clone()));
    let choices: Vec<(String, String)> = b
        .choices(cat)
        .iter()
        .map(|f| (f.name.clone(), f.description.clone()))
        .collect();
    match &mut b.step {
        Step::Links => {}
        Step::Pick(p) => picker(frame, hits, p, &choices),
        Step::Field(field, input) => {
            let (i, flow) = link.unwrap_or_default();
            let (what, help) = field_text(*field);
            let title = format!("{what} · link {} · {flow}", i + 1);
            input_with(frame, hits, &title, help, input, ("Set", "Back"));
        }
        Step::Name(input) => {
            let help = note.map(|n| format!("✗ {n}")).unwrap_or_else(|| {
                "A name for the chain: lowercase letters, digits, _ or -. It's saved in your flows folder as <name>.json, and runs as auto <name>.".into()
            });
            input_with(
                frame,
                hits,
                "Save chain · name",
                &help,
                input,
                ("Next", "Back"),
            );
        }
        Step::Describe(input) => {
            let help = note.map(|n| format!("✗ {n}")).unwrap_or_else(|| {
                "One line that says what the chain does; the flow list shows it.".into()
            });
            input_with(
                frame,
                hits,
                "Save chain · description",
                &help,
                input,
                ("Review", "Back"),
            );
        }
        Step::Review(r) => review(frame, hits, r),
        Step::Discard => confirm(
            frame,
            hits,
            "Unsaved chain",
            "Close the chain builder and drop your changes?",
            &[
                ("Drop them  y", key(KeyCode::Char('y')), false),
                ("Keep editing  esc", key(KeyCode::Esc), true),
            ],
        ),
    }
}

/// The main builder dialog: links, options, problems, keys and buttons.
fn builder(
    frame: &mut Frame,
    hits: &mut Hits,
    cat: &Catalog,
    default_brand: &str,
    b: &ChainBuilder,
) {
    let area = frame.area();
    let title = match &b.editing {
        Some(s) => format!("Edit chain · {}", s.name),
        None => "New chain".to_string(),
    };
    let inner = frame_dialog(
        frame,
        hits,
        &title,
        area.width.saturating_sub(4).clamp(20, 124),
        area.height.saturating_sub(2).clamp(8, 38),
    );
    let notes = notes(b);
    let [intro, body, notes_area, hint, row] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(notes.len() as u16),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(
        Paragraph::new(
            " Flows run one after another; each works on what the one before hands over.",
        )
        .style(theme::muted()),
        intro,
    );
    let (list_area, details) = if body.width >= DETAILS_MIN_WIDTH {
        let [l, d] = Layout::horizontal([Constraint::Percentage(58), Constraint::Min(30)])
            .spacing(1)
            .areas(body);
        (l, Some(d))
    } else {
        (body, None)
    };
    links(frame, hits, b, list_area);
    if let Some(d) = details {
        link_details(frame, cat, default_brand, b, d);
    }
    frame.render_widget(Paragraph::new(notes), notes_area);
    frame.render_widget(
        Paragraph::new(key_hints(keys_hint(details.is_some()), hint.width)),
        hint,
    );
    let actions: Vec<Button> = if row.width >= 56 {
        vec![
            ("Save  ctrl+s", ctrl('s'), true),
            ("▶ Run now  ctrl+r", ctrl('r'), false),
            ("Close  esc", key(KeyCode::Esc), false),
        ]
    } else {
        vec![
            ("Save", ctrl('s'), true),
            ("▶ Run", ctrl('r'), false),
            ("Esc", key(KeyCode::Esc), false),
        ]
    };
    buttons(frame, hits, row, &actions);
}

/// The builder's keys; with the options panel showing, its option keys are
/// listed there.
fn keys_hint(panel: bool) -> &'static [(&'static str, &'static str)] {
    if panel {
        &[
            ("a", "add"),
            ("enter", "change flow"),
            ("d", "remove"),
            ("K J", "move"),
            ("ctrl+s", "save"),
            ("ctrl+r", "run"),
        ]
    } else {
        &[
            ("a", "add"),
            ("d", "remove"),
            ("K J", "move"),
            ("b m c v s f", "link options"),
        ]
    }
}

/// Up to three lines under the links: what stops the chain, warnings,
/// and the last message.
fn notes(b: &ChainBuilder) -> Vec<Line<'static>> {
    let mut out: Vec<Line> = Vec::new();
    // While saving, the name and description boxes show the message.
    let saving = matches!(b.step, Step::Name(_) | Step::Describe(_));
    if let Some((text, error)) = b.note.as_ref().filter(|_| !saving) {
        let style = if *error { theme::bad() } else { theme::info() };
        out.push(Line::styled(format!(" {text}"), style));
    }
    for p in &b.preview.blocking {
        out.push(Line::styled(format!(" ✗ {p}"), theme::bad()));
    }
    for w in &b.preview.warnings {
        out.push(Line::styled(format!(" ! {w}"), theme::warn()));
    }
    out.truncate(3);
    out
}

/// The links, each with what it gets and needs, then "add a flow". The
/// list scrolls so the selected row stays in view.
fn links(frame: &mut Frame, hits: &mut Hits, b: &ChainBuilder, area: Rect) {
    let panel = theme::panel(&format!("Links · {}", b.links.len()), true);
    let inner = panel.inner(area);
    frame.render_widget(panel, area);
    let width = inner.width as usize;
    let mut items: Vec<Vec<Line<'static>>> = b
        .links
        .iter()
        .enumerate()
        .map(|(i, l)| link_lines(i, l, b.preview.links.get(i), i == b.selected, width))
        .collect();
    items.push(add_row(b.selected == b.links.len(), b.links.len()));
    let heights: Vec<u16> = items.iter().map(|l| l.len() as u16).collect();
    let first = first_visible(&heights, b.selected, inner.height);
    let lines: Vec<Line> = items.into_iter().skip(first).flatten().collect();
    frame.render_widget(Paragraph::new(lines), inner);
    let rows: Vec<(u16, Option<usize>)> = heights
        .iter()
        .enumerate()
        .map(|(i, h)| (*h, Some(i)))
        .collect();
    hits.browser = Some(area);
    record_rows(&mut hits.browser_items, area, first, &rows);
}

/// The first item to draw so that item `selected` fits in `height` rows.
fn first_visible(heights: &[u16], selected: usize, height: u16) -> usize {
    let selected = selected.min(heights.len().saturating_sub(1));
    let mut first = 0;
    while first < selected && heights[first..=selected].iter().sum::<u16>() > height {
        first += 1;
    }
    first
}

/// One link: number, flow and its own options; what it gets; what it
/// still needs; why it can't start.
fn link_lines(
    i: usize,
    link: &LinkSpec,
    view: Option<&LinkPreview>,
    selected: bool,
    width: usize,
) -> Vec<Line<'static>> {
    let found = view.is_some_and(|v| v.found);
    let name_style = match (found, selected) {
        (false, _) => theme::bad(),
        (true, true) => theme::accent(),
        (true, false) => theme::silver().add_modifier(Modifier::BOLD),
    };
    let marker = if selected { "▌" } else { " " };
    let mut head = vec![
        Span::styled(marker, theme::accent()),
        Span::styled(format!(" {} ", i + 1), theme::key()),
        Span::styled(format!(" {}", link.flow), name_style),
    ];
    let options = options_summary(link);
    if !options.is_empty() {
        head.push(Span::styled(format!("  · {options}"), theme::muted()));
    }
    let mut lines = vec![Line::from(head)];
    let indent = "     ";
    let room = width.saturating_sub(indent.len());
    let Some(view) = view else {
        lines.push(Line::from(""));
        return lines;
    };
    if found {
        lines.push(Line::styled(
            format!("{indent}{}", fit_head(&gets_text(&view.gets), room)),
            theme::text(),
        ));
    }
    if !view.needs.is_empty() {
        lines.push(Line::styled(
            format!("{indent}{}", fit_head(&needs_text(&view.needs), room)),
            theme::warn(),
        ));
    }
    for p in &view.problems {
        lines.push(Line::styled(
            format!("{indent}{}", fit_head(&format!("✗ {p}"), room)),
            theme::bad(),
        ));
    }
    lines.push(Line::from(""));
    lines
}

/// The last row: add another flow.
fn add_row(selected: bool, count: usize) -> Vec<Line<'static>> {
    let marker = if selected { "▌" } else { " " };
    let what = if count == 0 {
        "add the first flow"
    } else {
        "add a flow"
    };
    let style = if selected {
        theme::accent()
    } else {
        theme::accent_light()
    };
    vec![Line::from(vec![
        Span::styled(marker, theme::accent()),
        Span::styled(" + ", theme::button()),
        Span::styled(format!(" {what}"), style),
        Span::styled("  a", theme::faint()),
    ])]
}

/// `agent codex · model o3 · check · x=1`.
fn options_summary(link: &LinkSpec) -> String {
    let mut parts = Vec::new();
    if let Some(b) = &link.brand {
        parts.push(format!("agent {b}"));
    }
    if let Some(m) = &link.model {
        parts.push(format!("model {m}"));
    }
    if link.check.is_some() {
        parts.push("check".to_string());
    }
    if !link.vars.is_empty() {
        parts.push(vars_text(&link.vars));
    }
    if !link.dirs.is_empty() {
        parts.push(format!("{} folders", link.dirs.len()));
    }
    if link.session == Some(LinkSession::Continue) {
        parts.push("continues".to_string());
    }
    match &link.kat {
        Some(k) if k.enabled() => parts.push("findings".to_string()),
        Some(_) => parts.push("no findings".to_string()),
        None => {}
    }
    parts.join(" · ")
}

/// "gets link 1's outputs: report.md", in plain words.
pub fn gets_text(gets: &Gets) -> String {
    match gets {
        Gets::Start { defaults } if defaults.is_empty() => {
            "works on the files you pick when you run it".to_string()
        }
        Gets::Start { defaults } => format!(
            "works on its default files: {} (or the files you pick)",
            defaults.join(", ")
        ),
        Gets::Outputs { from, files } => {
            format!("gets link {}'s outputs: {}", from + 1, files_text(files))
        }
        Gets::Same { from, files } if files.is_empty() => {
            format!("gets the same files as link {}", from + 1)
        }
        Gets::Same { from, files } => format!(
            "gets the same files as link {}: {}",
            from + 1,
            files_text(files)
        ),
    }
}

/// "needs a variable `out` (set it when you run, or here: v)".
fn needs_text(needs: &[String]) -> String {
    let names: Vec<String> = needs.iter().map(|n| format!("`{n}`")).collect();
    let what = if needs.len() == 1 {
        "a variable"
    } else {
        "variables"
    };
    format!(
        "needs {what} {} (set it when you run, or here: v)",
        names.join(", ")
    )
}

/// Handed-over files as the user knows them.
fn files_text(files: &[String]) -> String {
    files
        .iter()
        .map(|f| {
            if f == PICKED {
                "the files you pick".to_string()
            } else {
                f.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The selected link's options with their keys, and its handover.
fn link_details(
    frame: &mut Frame,
    cat: &Catalog,
    default_brand: &str,
    b: &ChainBuilder,
    area: Rect,
) {
    let Some(link) = b.link() else {
        let lines = vec![
            Line::from(""),
            Line::styled(" Press a or enter to pick a flow.", theme::accent_light()),
            Line::from(""),
            Line::styled(
                " A chain runs its links in order. Each link works on what the one before hands over: its outputs, or else the same files. auto checks every handover, and a broken chain can be resumed from the link that broke.",
                theme::muted(),
            ),
        ];
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(theme::panel("Add a flow", false)),
            area,
        );
        return;
    };
    let i = b.selected;
    let flow = cat.flow(&link.flow);
    let view = b.preview.links.get(i);
    let agent = match (&link.brand, flow.and_then(|f| f.brand.as_ref())) {
        (Some(a), _) => a.clone(),
        (None, Some(pinned)) => format!("the flow's own ({pinned})"),
        (None, None) => format!("default ({default_brand})"),
    };
    let last = i + 1 == b.links.len();
    let check_note = if last {
        "must pass for the chain to succeed"
    } else {
        "must pass before the next link"
    };
    let mut lines = vec![Line::styled(
        format!(" {}", flow.map_or("not found", |f| f.description.as_str())),
        theme::accent_light(),
    )];
    lines.push(Line::from(""));
    option(&mut lines, "agent", &agent, "b");
    option(
        &mut lines,
        "model",
        link.model.as_deref().unwrap_or("default"),
        "m",
    );
    option(
        &mut lines,
        "check",
        link.check.as_deref().unwrap_or("none"),
        "c",
    );
    lines.push(Line::styled(
        format!("           {check_note}"),
        theme::faint(),
    ));
    let vars = vars_text(&link.vars);
    option(
        &mut lines,
        "vars",
        if vars.is_empty() { "none" } else { &vars },
        "v",
    );
    option(&mut lines, "session", &session_text(i, link), "s");
    let flow_kat = flow.and_then(|f| f.kat.as_ref());
    option(
        &mut lines,
        "findings",
        &findings_text(link, flow_kat, last),
        "f",
    );
    if let Some(v) = view {
        lines.push(Line::from(""));
        lines.push(Line::styled(
            format!(" {}", gets_text(&v.gets)),
            theme::text(),
        ));
        lines.push(Line::styled(
            format!(" {}", hands_text(i, v, last)),
            theme::text(),
        ));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(theme::panel(
                &format!("Link {} · {}", i + 1, link.flow),
                false,
            )),
        area,
    );
}

/// One option row: name, value, key.
fn option(lines: &mut Vec<Line<'static>>, name: &str, value: &str, k: &str) {
    lines.push(Line::from(vec![
        Span::styled(format!(" {k} "), theme::keycap()),
        Span::styled(format!(" {name:<8} "), theme::muted()),
        Span::styled(value.to_string(), theme::accent_light()),
    ]));
}

/// Which conversation link `i`'s agent works in.
fn session_text(i: usize, link: &LinkSpec) -> String {
    match link.session {
        _ if i == 0 => "a new one (first link)".to_string(),
        Some(LinkSession::Continue) => format!("continues link {i}'s conversation"),
        _ => "a new conversation".to_string(),
    }
}

/// Whether the link hands the next one checked findings (KAT): its own
/// setting, else its flow's.
fn findings_text(link: &LinkSpec, flow: Option<&KatSpec>, last: bool) -> String {
    let (spec, whose) = match (&link.kat, flow) {
        (Some(k), _) => (Some(k), ""),
        (None, Some(k)) => (Some(k), " (the flow's)"),
        (None, None) => (None, ""),
    };
    match spec {
        Some(k) if k.enabled() && last => {
            format!("on{whose} · the last link: no link reads them")
        }
        Some(k) if k.enabled() => format!(
            "on{whose} · up to {} KB, every quote checked",
            k.max_bytes() / 1024
        ),
        Some(_) => format!("off{whose}"),
        None => "off".to_string(),
    }
}

/// What link `i` hands on, or leaves behind when it's the last.
fn hands_text(i: usize, v: &LinkPreview, last: bool) -> String {
    let files = files_text(&v.hands);
    match (last, v.hands_outputs) {
        (true, true) => format!("leaves its outputs: {files}"),
        (true, false) => "ends the chain".to_string(),
        (false, true) => format!("hands its outputs to link {}: {files}", i + 2),
        (false, false) => format!("hands the same files to link {}", i + 2),
    }
}

/// Title and help of a link option typed as text.
fn field_text(field: LinkField) -> (&'static str, &'static str) {
    match field {
        LinkField::Model => (
            "Model",
            "The model this link's agent uses, e.g. o3 or sonnet. Empty: the agent's default.",
        ),
        LinkField::Check => (
            "Check",
            "A shell command that must pass before the next link starts, e.g. npm test or test -s {{path}}. It sees the handed-over files as {{files}} and {{path}}. Empty: no check.",
        ),
        LinkField::Vars => (
            "Variables",
            "Variables for this link only, e.g. out=final.md (space-separated; quote values with spaces). They win over the ones you give when running.",
        ),
    }
}

/// The flow picker: type to filter, arrows to choose.
fn picker(frame: &mut Frame, hits: &mut Hits, p: &mut Picker, choices: &[(String, String)]) {
    let area = frame.area();
    let title = if p.replace {
        format!("Change link {}", p.at + 1)
    } else {
        format!("Add link {}", p.at + 1)
    };
    let inner = frame_dialog(
        frame,
        hits,
        &title,
        area.width.saturating_sub(10).clamp(30, 90),
        area.height.saturating_sub(6).clamp(8, 28),
    );
    let [find, list_area, hint, row] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(2),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    let filter = if p.filter.is_empty() {
        Span::styled("type to filter", theme::faint())
    } else {
        Span::styled(format!("{}▏", p.filter), theme::accent())
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" Find  ", theme::muted()),
            filter,
        ])),
        find,
    );
    let room = list_area.width.saturating_sub(4) as usize;
    let items: Vec<ListItem> = choices
        .iter()
        .map(|(name, desc)| {
            let desc = fit_head(desc, room.saturating_sub(width(name) + 2));
            ListItem::new(Line::from(vec![
                Span::styled(
                    format!(" {name}"),
                    theme::silver().add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("  {desc}"), theme::muted()),
            ]))
        })
        .collect();
    if p.state.selected().is_none_or(|s| s >= choices.len()) {
        p.state.select((!choices.is_empty()).then_some(0));
    }
    let empty = items.is_empty();
    let list = List::new(items)
        .block(theme::panel("Flows", true))
        .highlight_style(theme::selected())
        .highlight_symbol("▌");
    frame.render_stateful_widget(list, list_area, &mut p.state);
    if empty {
        let msg = Rect::new(
            list_area.x + 1,
            list_area.y + 1,
            list_area.width.saturating_sub(2),
            1,
        )
        .intersection(list_area);
        frame.render_widget(
            Paragraph::new(" no flow matches (chains can't be links)").style(theme::faint()),
            msg,
        );
    }
    hits.browser = Some(list_area);
    let rows: Vec<(u16, Option<usize>)> = (0..choices.len()).map(|i| (1, Some(i))).collect();
    record_rows(&mut hits.browser_items, list_area, p.state.offset(), &rows);
    frame.render_widget(
        Paragraph::new(key_hints(
            &[
                ("enter", "add"),
                ("type", "filter"),
                ("↑↓", "choose"),
                ("esc", "back"),
            ],
            hint.width,
        )),
        hint,
    );
    buttons(
        frame,
        hits,
        row,
        &[
            ("Add  enter", key(KeyCode::Enter), true),
            ("Back  esc", key(KeyCode::Esc), false),
        ],
    );
}

/// The file a save would write, for approval.
fn review(frame: &mut Frame, hits: &mut Hits, r: &Review) {
    let area = frame.area();
    let kept = !r.kept.is_empty();
    let lines_needed = r.text.lines().count() as u16 + if kept { 8 } else { 7 };
    let inner = frame_dialog(
        frame,
        hits,
        "Save chain · review",
        area.width.saturating_sub(8).clamp(30, 100),
        lines_needed.clamp(10, area.height.saturating_sub(2).max(10)),
    );
    let [head, body, error, row] = Layout::vertical([
        Constraint::Length(if kept { 2 } else { 1 }),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    let what = if r.new_file {
        "  (a new file)"
    } else {
        "  (replaces it)"
    };
    // The end of the path matters most: keep it, shorten the start.
    let room = (head.width as usize).saturating_sub(9 + what.chars().count());
    let mut lines = vec![Line::from(vec![
        Span::styled(" Writes  ", theme::muted()),
        Span::styled(
            fit_tail(&r.path.display().to_string(), room),
            theme::accent(),
        ),
        Span::styled(what, theme::muted()),
    ])];
    if kept {
        lines.push(Line::from(vec![
            Span::styled(" Keeps   ", theme::muted()),
            Span::styled(r.kept.join(", "), theme::accent_light()),
            Span::styled("  as they are", theme::muted()),
        ]));
    }
    frame.render_widget(Paragraph::new(lines), head);
    let text: Vec<Line> = r
        .text
        .lines()
        .map(|l| Line::styled(format!(" {l}"), theme::accent_light()))
        .collect();
    frame.render_widget(
        Paragraph::new(text)
            .scroll((r.scroll, 0))
            .block(theme::panel("Nothing is written until you approve", false)),
        body,
    );
    if let Some(e) = &r.error {
        frame.render_widget(Paragraph::new(format!(" ✗ {e}")).style(theme::bad()), error);
    } else {
        frame.render_widget(Paragraph::new(" ↑↓ scroll").style(theme::faint()), error);
    }
    buttons(
        frame,
        hits,
        row,
        &[
            ("✓ Write it  enter", key(KeyCode::Enter), true),
            ("Back  esc", key(KeyCode::Esc), false),
        ],
    );
}
