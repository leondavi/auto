//! The Prompts and Skills tabs: the list, and the selected file with the
//! flows that use it, lightly styled as markdown.

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::{empty_state, item, render_detail, render_list, split};
use crate::catalog::{Flow, PromptRef};
use crate::ui::app::App;
use crate::ui::render::shorten;
use crate::ui::theme;

pub fn prompts(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 36);
    let items = app
        .catalog
        .prompts
        .iter()
        .map(|p| item(&p.name, &p.description, left.width))
        .collect();
    let empty = empty_state(
        "No prompts yet",
        &[
            "A prompt is what a flow asks the agent to do.",
            "The Create tab drafts them with a flow; `auto new <name>` writes one to fill in.",
        ],
    );
    render_list(frame, app, left, "Prompts", items, empty);
    if let Some(p) = app.catalog.prompts.get(app.selected()).cloned() {
        let used_by = users(app, |f| {
            f.prompts
                .iter()
                .any(|r| matches!(r, PromptRef::Named(n) if *n == p.name))
        });
        let lines = document_lines(&p.path.display().to_string(), &used_by, &p.body);
        render_detail(frame, app, right, &p.name, lines);
    }
}

pub fn skills(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 36);
    let items = app
        .catalog
        .skills
        .iter()
        .map(|s| item(&s.name, &s.description, left.width))
        .collect();
    let empty = empty_state(
        "No skills yet",
        &[
            "A skill is know-how a flow gives the agent: a style guide, a checklist.",
            "The Create tab drafts them with a flow.",
        ],
    );
    render_list(frame, app, left, "Skills", items, empty);
    if let Some(s) = app.catalog.skills.get(app.selected()).cloned() {
        let used_by = users(app, |f| f.skills.contains(&s.name));
        let lines = document_lines(&s.path.display().to_string(), &used_by, &s.body);
        render_detail(frame, app, right, &s.name, lines);
    }
}

/// Names of flows matching `pred`.
fn users(app: &App, pred: impl Fn(&Flow) -> bool) -> Vec<String> {
    app.catalog
        .flows
        .iter()
        .filter(|f| pred(f))
        .map(|f| f.name.clone())
        .collect()
}

fn document_lines(path: &str, used_by: &[String], body: &str) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(" file     ", theme::muted()),
            Span::styled(shorten(path, 60), theme::text()),
        ]),
        Line::from(vec![
            Span::styled(" used by  ", theme::muted()),
            Span::styled(
                if used_by.is_empty() {
                    "—".to_string()
                } else {
                    used_by.join(", ")
                },
                theme::accent_light(),
            ),
        ]),
        Line::from(""),
    ];
    lines.extend(markdown_lines(body));
    lines
}

/// Light markdown styling: headings in the accent colour, bullets silver, code cyan.
fn markdown_lines(body: &str) -> Vec<Line<'static>> {
    let mut in_code = false;
    body.lines()
        .map(|raw| {
            let line = format!(" {raw}");
            if raw.trim_start().starts_with("```") {
                in_code = !in_code;
                return Line::from(Span::styled(line, theme::faint()));
            }
            let trimmed = raw.trim_start();
            let style = if in_code {
                theme::info()
            } else if raw.starts_with('#') {
                theme::accent()
            } else if trimmed.starts_with(['-', '*']) || trimmed.starts_with(char::is_numeric) {
                theme::silver()
            } else {
                theme::text()
            };
            Line::from(Span::styled(line, style))
        })
        .collect()
}
