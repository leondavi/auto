//! Drawing the Runs tab (`app/runs.rs`): recent runs on the left, the
//! selected one's story on the right — what it worked on, what failed and
//! why (with a failed check's saved output), what it cost and whether that
//! is the whole cost, refused tool calls, live notes, and what can be done
//! with it now. Also the live-note box (`n` on a run in progress).

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::ListItem;
use ratatui::Frame;

use super::app::{ago, App, LiveNote, RunFacts, RunSummary, MAX_RUNS};
use super::browser::pretty_path;
use super::panes::{key_line, kv, render_detail, render_list, section, split};
use super::theme;
use super::wizard::duration;
use super::wrap::{fit_head, width as width_of};
use crate::history::{now_ms, Status};
use crate::notes::Level;

/// The Runs tab.
pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 40);
    let now = now_ms();
    let width = left.width;
    let items: Vec<ListItem<'static>> =
        app.listed_runs().map(|r| run_item(r, now, width)).collect();
    let all = app.history.runs.len();
    let title = if app.runs_here {
        let n = items.len();
        match n {
            MAX_RUNS => format!("Runs here · newest {n}"),
            _ => format!("Runs here · {n} of {all}"),
        }
    } else {
        match (app.history.loading(), all) {
            (true, 0) => "Runs · reading…".to_string(),
            (_, 0) => "Runs".to_string(),
            (_, n) if n > MAX_RUNS => format!("Runs · newest {MAX_RUNS} of {n}"),
            (_, n) => format!("Runs · {n}"),
        }
    };
    let empty = if app.history.loading() || app.history_age().is_none() {
        vec![
            Line::from(""),
            Line::styled(
                format!("  {} Reading run history…", spinner(now)),
                theme::accent_light(),
            ),
        ]
    } else if app.runs_here && all > 0 {
        super::panes::empty_state(
            "No runs started here",
            &["None of the recorded runs was started in this folder. Press h to see every folder's."],
        )
    } else {
        super::panes::empty_state(
            "No runs yet",
            &["Runs from this UI, a terminal or CI all show up here, live."],
        )
    };
    render_list(frame, app, left, &title, items, empty);

    let Some(run) = app.selected_run().cloned() else {
        let empty = items_empty(app) && !app.history.loading();
        render_detail(frame, app, right, "Details", runs_help(empty));
        return;
    };
    let lines = details(&run, now);
    render_detail(frame, app, right, &run.flow, lines);
}

/// Nothing listed (with the filter as it is).
fn items_empty(app: &App) -> bool {
    app.listed_runs().next().is_none()
}

/// A turning mark for what is in progress.
fn spinner(now: u64) -> &'static str {
    const FRAMES: [&str; 4] = ["◐", "◓", "◑", "◒"];
    FRAMES[(now / 150 % 4) as usize]
}

/// The mark and colour of a run's status; a run in progress turns.
pub(super) fn status_mark(status: Status, now: u64) -> (&'static str, Style) {
    match status {
        Status::Done => ("✓", theme::ok()),
        Status::Error => ("✗", theme::bad()),
        Status::Interrupted => ("■", theme::warn()),
        Status::Running => (spinner(now), theme::info()),
    }
}

/// Two lines: the mark and flow (with its cost on the right), then when,
/// how many units went well and the agent.
fn run_item(r: &RunSummary, now: u64, width: u16) -> ListItem<'static> {
    let room = width.saturating_sub(6) as usize;
    let (mark, style) = status_mark(r.status, now);
    let cost = r
        .facts
        .cost
        .map(|c| {
            let star = if r.facts.uncosted.is_empty() { "" } else { "+" };
            // Under 10 cents in four places: a cheap run isn't "$0.00".
            format!("${}{star}", crate::timer::spent_usd(c))
        })
        .unwrap_or_default();
    let name_room = room.saturating_sub(width_of(&cost) + 3);
    let name = fit_head(&r.flow, name_room);
    let pad = room.saturating_sub(width_of(&name) + 2 + width_of(&cost));
    let line1 = Line::from(vec![
        Span::styled(format!("{mark} "), style),
        Span::styled(name, theme::silver().add_modifier(Modifier::BOLD)),
        Span::raw(" ".repeat(pad)),
        Span::styled(cost, theme::muted()),
    ]);
    let mut about = vec![ago(r.started_at, now)];
    match r.status {
        Status::Running => about.push(format!("{} of {} done", r.ok, r.total.max(1))),
        _ if r.total > 1 || r.chain => about.push(format!("{}/{} ok", r.ok, r.total)),
        _ => about.push(r.status_word().to_string()),
    }
    if let Some(b) = r
        .brand
        .as_deref()
        .or(r.facts.units.iter().find_map(|u| u.brand.as_deref()))
    {
        about.push(b.to_string());
    }
    if r.chain {
        about.push("chain".into());
    }
    let line2 = Line::styled(
        fit_head(&format!("  {}", about.join(" · ")), room),
        theme::muted(),
    );
    ListItem::new(Text::from(vec![line1, line2, Line::from("")]))
}

/// The selected run, top to bottom.
fn details(r: &RunSummary, now: u64) -> Vec<Line<'static>> {
    let f = &r.facts;
    let (mark, style) = status_mark(r.status, now);
    let mut lines = vec![Line::from("")];
    let mut head = format!("{mark} {}", r.status_word());
    if let Some(word) = r.unit_word(r.total) {
        head.push_str(&format!(" · {} of {} {word} ok", r.ok, r.total));
    }
    lines.push(Line::styled(
        format!(" {head}"),
        style.add_modifier(Modifier::BOLD),
    ));
    if let Some(why) = r.reason.as_deref().filter(|_| r.status != Status::Done) {
        lines.push(Line::styled(format!(" {}", first_line(why)), theme::text()));
    }
    lines.push(Line::from(""));

    // When, where, who.
    let took = f
        .finished_at
        .or((r.status == Status::Running).then_some(now))
        .map(|end| duration(end.saturating_sub(r.started_at) / 1000));
    let mut when = ago(r.started_at, now);
    if let Some(t) = took {
        let verb = if r.status == Status::Running {
            "for"
        } else {
            "took"
        };
        when.push_str(&format!(" · {verb} {t}"));
    }
    if let Some(from) = source_word(&f.source) {
        when.push_str(&format!(" · {from}"));
    }
    kv(&mut lines, "started", &when);
    kv(&mut lines, "run", &r.id);
    if !r.cwd.is_empty() {
        let folder = pretty_path(std::path::Path::new(&r.cwd));
        // Whole (it wraps): the start of a path says where it is.
        kv(&mut lines, "folder", &folder);
    }
    let agent = r
        .brand
        .clone()
        .or_else(|| f.units.iter().find_map(|u| u.brand.clone()))
        .unwrap_or_else(|| "—".into());
    let agent = match &f.model {
        Some(m) => format!("{agent} · model {m}"),
        None => agent,
    };
    kv(&mut lines, "agent", &agent);
    if !f.tags.is_empty() {
        kv(&mut lines, "tags", &f.tags.join(", "));
    }
    if let Some(from) = &f.resumed_from {
        kv(&mut lines, "continues", from);
    }
    if let Some(by) = &r.resumed_by {
        kv(&mut lines, "continued", &format!("by run {by}"));
    }

    spend_section(&mut lines, f);
    if r.chain {
        links_section(&mut lines, f);
    } else {
        units_section(&mut lines, r);
    }
    notes_section(&mut lines, f);
    actions(&mut lines, r);
    lines
}

/// "from the UI", "from a terminal", "from CI".
fn source_word(source: &str) -> Option<&'static str> {
    match source {
        "ui" => Some("from auto ui"),
        "cli" => Some("from a terminal"),
        "ci" => Some("from CI"),
        _ => None,
    }
}

/// Cost (partial when an agent reports none), tokens, refused tool calls.
fn spend_section(lines: &mut Vec<Line<'static>>, f: &RunFacts) {
    if f.usage.is_empty() && f.cost.is_none() && f.refused == 0 {
        return;
    }
    lines.push(Line::from(""));
    section(lines, "Spend");
    match f.cost_text() {
        Some(cost) if !f.uncosted.is_empty() => {
            lines.push(Line::from(vec![
                Span::styled(format!("   {:<10}", "cost"), theme::muted()),
                Span::styled(cost, theme::warn()),
            ]));
        }
        Some(cost) => kv(lines, "cost", &cost),
        None => kv(lines, "cost", "not reported by the agent"),
    }
    if !f.usage.is_empty() {
        kv(lines, "usage", &f.usage);
    }
    if f.refused > 0 {
        let what = if f.units.len() > 1 {
            format!(
                "{} tool call{} (in {} of {} files) · allow them with the flow's allow_commands",
                f.refused,
                plural(f.refused),
                f.refused_units,
                f.units.len()
            )
        } else {
            format!(
                "{} tool call{} · allow them with the flow's allow_commands",
                f.refused,
                plural(f.refused)
            )
        };
        lines.push(Line::from(vec![
            Span::styled(format!("   {:<10}", "refused"), theme::muted()),
            Span::styled(what, theme::warn()),
        ]));
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// A flow run's units: each file, how it went, and why a failed one
/// failed (a failed check: its first failure and where all of it is).
fn units_section(lines: &mut Vec<Line<'static>>, r: &RunSummary) {
    let f = &r.facts;
    if f.units.is_empty() && f.current.is_empty() {
        return;
    }
    lines.push(Line::from(""));
    section(lines, if f.units.len() > 1 { "Files" } else { "Result" });
    for label in &f.current {
        lines.push(Line::from(vec![
            Span::styled("   ● ", theme::info()),
            Span::styled(label.clone(), theme::silver()),
            Span::styled("  working on it", theme::muted()),
        ]));
    }
    for u in &f.units {
        let (mark, style) = if u.ok {
            ("✓", theme::ok())
        } else {
            ("✗", theme::bad())
        };
        let mut about = Vec::new();
        if u.reused {
            about.push("kept from the run it continues".to_string());
        } else {
            if let Some(b) = &u.brand {
                about.push(b.clone());
            }
            if u.duration_ms > 0 {
                about.push(duration(u.duration_ms / 1000));
            }
        }
        if u.refused > 0 {
            about.push(format!("{} refused", u.refused));
        }
        lines.push(Line::from(vec![
            Span::styled(format!("   {mark} "), style),
            Span::styled(u.label.clone(), theme::silver()),
            Span::styled(format!("  {}", about.join(" · ")), theme::muted()),
        ]));
        if let Some(why) = &u.reason {
            lines.push(Line::styled(
                format!("     {}", first_line(why)),
                theme::text(),
            ));
        }
        if let Some(c) = &u.check {
            if let Some(first) = &c.first_failure {
                lines.push(Line::from(vec![
                    Span::styled("     first failure  ", theme::muted()),
                    Span::styled(first.clone(), theme::text()),
                ]));
            }
            if let Some(log) = &c.log {
                let gone = !std::path::Path::new(log).is_file();
                let size = c
                    .size
                    .clone()
                    .map(|s| format!(" · {s}"))
                    .unwrap_or_default();
                // No-break spaces: when a long path wraps, the hint stays whole.
                let tail = if gone {
                    " (gone)"
                } else {
                    "  e\u{a0}opens\u{a0}it"
                };
                lines.push(Line::from(vec![
                    Span::styled("     full output    ", theme::muted()),
                    Span::styled(pretty_path(std::path::Path::new(log)), theme::info()),
                    Span::styled(format!("{size}{tail}"), theme::faint()),
                ]));
            }
        }
    }
}

/// A chain's links, each with how it went.
fn links_section(lines: &mut Vec<Line<'static>>, f: &RunFacts) {
    if f.links.is_empty() {
        return;
    }
    lines.push(Line::from(""));
    section(lines, "Links");
    for (i, l) in f.links.iter().enumerate() {
        let (mark, style) = match l.status.as_str() {
            "ok" => ("✓", theme::ok()),
            "failed" | "broken" => ("✗", theme::bad()),
            "running" => ("●", theme::info()),
            _ => ("·", theme::faint()),
        };
        let mut about = l.status.clone();
        if l.continued {
            about.push_str(" · continued the conversation");
        }
        lines.push(Line::from(vec![
            Span::styled(format!("   {mark} "), style),
            Span::styled(format!("{}. {}", i + 1, l.flow), theme::silver()),
            Span::styled(format!("  {about}"), theme::muted()),
        ]));
        if let Some(p) = &l.problem {
            lines.push(Line::styled(
                format!("     {}", first_line(p)),
                theme::text(),
            ));
        }
    }
}

/// Notes added while it ran, with where each stands.
fn notes_section(lines: &mut Vec<Line<'static>>, f: &RunFacts) {
    if f.notes.is_empty() {
        return;
    }
    lines.push(Line::from(""));
    section(lines, "Notes");
    for n in &f.notes {
        let style = match n.status {
            "delivered" => theme::ok(),
            "waiting" => theme::info(),
            _ => theme::warn(),
        };
        lines.push(Line::from(vec![
            Span::styled(format!("   #{} {} ", n.id, n.level), theme::muted()),
            Span::styled(n.status.to_string(), style),
            Span::styled(format!("  {}", first_line(&n.text)), theme::info()),
        ]));
    }
}

/// What can be done with the run now, as keys.
fn actions(lines: &mut Vec<Line<'static>>, r: &RunSummary) {
    let mut keys: Vec<(&str, &str)> = Vec::new();
    if r.resumable() {
        keys.push(("enter", "continue it"));
    }
    if r.status == Status::Running {
        keys.push(("n", "add a note for its agent"));
    }
    if r.facts
        .check_log()
        .is_some_and(|l| std::path::Path::new(l).is_file())
    {
        keys.push(("e", "open the check output"));
    }
    if keys.is_empty() {
        return;
    }
    lines.push(Line::from(""));
    for (k, what) in keys {
        lines.push(Line::from(vec![
            Span::raw(" "),
            Span::styled(format!(" {k} "), theme::keycap()),
            Span::styled(format!(" {what}"), theme::muted()),
        ]));
    }
}

/// What the tab is for, when no run is selected.
fn runs_help(empty: bool) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(""),
        Line::styled(
            " Every run of your flows and chains, newest first.",
            theme::accent_light(),
        ),
        Line::from(""),
        Line::styled(
            " Select one to see what it did, what it cost and why anything failed. A run that failed can be continued; a run in progress takes notes for its agent.",
            theme::muted(),
        ),
    ];
    if empty {
        lines.push(Line::from(""));
        section(&mut lines, "Start one");
        key_line(&mut lines, "1", "go to Flows, pick one and press enter");
        key_line(&mut lines, "w", "or watch every run live in your browser");
    }
    lines
}

/// The first non-empty line of a (possibly long) text.
fn first_line(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_string()
}

/// The live-note box: the note editor, with the level and what it does.
pub fn live_note(frame: &mut Frame, hits: &mut super::mouse::Hits, note: &mut LiveNote) {
    let level = match note.level {
        Level::Soft => "soft",
        Level::Now => "now",
        Level::Hard => "hard",
    };
    let help = format!("Level: {level}  (tab: soft · now · hard)\n{}", note.about());
    let title = format!("Note for {} · run in progress", note.run.flow);
    super::note::draw(
        frame,
        hits,
        &title,
        &help,
        &mut note.editor,
        ("Add note", "Back"),
    );
}

/// The Runs tab showing timers (`t`): every timer on the left, the
/// selected one on the right.
pub fn draw_timers(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 40);
    let now = now_ms();
    let room = left.width.saturating_sub(6) as usize;
    let items: Vec<ListItem<'static>> = app
        .timers
        .list
        .iter()
        .map(|t| timer_item(t, now, room))
        .collect();
    let active = app.timers.list.iter().filter(|t| t.active()).count();
    let title = match (app.timers.list.len(), active) {
        (0, _) => "Timers".to_string(),
        (n, 0) => format!("Timers · {n}"),
        (n, a) => format!("Timers · {a} active of {n}"),
    };
    let empty = super::panes::empty_state(
        "No timers",
        &[
            "A timer runs a flow again and again, bounded by a count, a lifetime and a cap:",
            "auto <flow> --every 15m --times 4 --max-cost 2",
            "t: back to runs",
        ],
    );
    render_list(frame, app, left, &title, items, empty);
    let Some(t) = app.selected_timer().cloned() else {
        render_detail(frame, app, right, "Timers", timers_help());
        return;
    };
    let lines = timer_details(&t, now);
    render_detail(frame, app, right, &format!("timer · {}", t.flow), lines);
}

fn timer_mark(t: &crate::timer::Timer) -> (&'static str, Style) {
    use crate::timer::EndReason as E;
    match (&t.end, t.status) {
        (Some(e), _) if e.reason.ok() => ("✓", theme::ok()),
        (Some(e), _) if matches!(e.reason, E::Stopped | E::Flushed) => ("■", theme::muted()),
        (Some(_), _) => ("✗", theme::bad()),
        (None, crate::timer::Status::Running) => ("●", theme::info()),
        (None, crate::timer::Status::Paused) => ("‖", theme::warn()),
        (None, _) => ("◷", theme::accent_light()),
    }
}

fn timer_item(t: &crate::timer::Timer, now: u64, room: usize) -> ListItem<'static> {
    let (mark, style) = timer_mark(t);
    let line1 = Line::from(vec![
        Span::styled(format!("{mark} "), style),
        Span::styled(
            fit_head(&t.flow, room.saturating_sub(2)),
            theme::silver().add_modifier(Modifier::BOLD),
        ),
    ]);
    let state = match &t.end {
        Some(e) => format!("{} · {}", e.reason.label(), ago(e.at, now)),
        None => match t.next_at {
            Some(n) if t.status != crate::timer::Status::Running => {
                format!("next in {}", duration(n.saturating_sub(now) / 1000))
            }
            _ => "running".to_string(),
        },
    };
    let line2 = Line::styled(
        fit_head(
            &format!("  {} of {} runs · {state}", t.runs.len(), t.times),
            room,
        ),
        theme::muted(),
    );
    ListItem::new(Text::from(vec![line1, line2, Line::from("")]))
}

fn timer_details(t: &crate::timer::Timer, now: u64) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from("")];
    kv(&mut lines, "timer", &t.id);
    kv(&mut lines, "state", &t.state_line());
    kv(
        &mut lines,
        "folder",
        &pretty_path(std::path::Path::new(&t.cwd)),
    );
    kv(&mut lines, "schedule", &t.schedule_line());
    if let Some(c) = &t.if_cmd {
        kv(&mut lines, "if", c);
    }
    if let Some(c) = &t.until {
        kv(&mut lines, "until", c);
    }
    if let Some(e) = &t.end {
        kv(
            &mut lines,
            "ended",
            &format!("{} ({})", e.reason.label(), ago(e.at, now)),
        );
        lines.push(Line::styled(format!("   {}", e.detail), theme::muted()));
    } else if let Some(n) = t.next_at {
        kv(
            &mut lines,
            "next run",
            &format!("in {}", duration(n.saturating_sub(now) / 1000)),
        );
    }
    if !t.runs.is_empty() {
        section(&mut lines, "Runs");
        for (i, r) in t.runs.iter().enumerate() {
            let (mark, style) = if r.ok {
                ("✓", theme::ok())
            } else {
                ("✗", theme::bad())
            };
            let cost = r
                .cost_usd
                .map(|c| format!(" · ${}", crate::timer::spent_usd(c)))
                .unwrap_or_default();
            lines.push(Line::from(vec![
                Span::styled(format!("  {mark} "), style),
                Span::raw(format!("run {} · {}{cost}", i + 1, ago(r.finished_at, now))),
            ]));
            if let Some(why) = &r.reason {
                lines.push(Line::styled(
                    // Whole (it wraps): a reason starts with what failed.
                    format!("      {why}"),
                    theme::muted(),
                ));
            }
        }
    }
    section(&mut lines, "What you can do");
    if t.active() {
        let pause = if t.status == crate::timer::Status::Paused {
            "  p  resume it"
        } else {
            "  p  pause it (its lifetime keeps counting)"
        };
        lines.push(Line::raw(pause));
        lines.push(Line::raw("  x  stop it (after its run, or now)"));
    }
    lines.push(Line::raw("  F  flush active timers"));
    lines.push(Line::styled(
        format!("  its runs carry the tag {}", t.tag()),
        theme::muted(),
    ));
    lines
}

fn timers_help() -> Vec<Line<'static>> {
    vec![
        Line::from(""),
        Line::styled(" Flows that run on a timer, active and ended.", theme::accent_light()),
        Line::from(""),
        Line::styled(
            " Select one to see its runs, what it spent and why it ended. x stops it; F flushes every active timer. t goes back to runs.",
            theme::muted(),
        ),
    ]
}
