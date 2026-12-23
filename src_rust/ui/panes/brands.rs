//! The Brands tab: the agent CLIs found on this machine, which one is the
//! default, and what each supports.

use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{ListItem, Paragraph};
use ratatui::Frame;

use super::{empty_state, kv, render_detail, render_list, section, split, truncate};
use crate::brands;
use crate::ui::app::App;
use crate::ui::theme;

pub fn brands(frame: &mut Frame, app: &mut App, area: Rect) {
    let [left, right] = split(area, 58);
    let default = app.ws.config.default_brand.clone();

    let Some(scan) = app.scan.clone() else {
        const FRAMES: [&str; 4] = ["◐", "◓", "◑", "◒"];
        let spin = FRAMES[(app.scan_started.elapsed().as_millis() / 150 % 4) as usize];
        let msg = Paragraph::new(vec![
            Line::from(""),
            Line::from(vec![
                Span::styled(format!("  {spin} "), theme::accent()),
                Span::styled("Looking for agent CLIs…", theme::accent_light()),
            ]),
            Line::from(""),
            Line::styled(
                "    Claude Code, Copilot, Gemini, Codex and your own.",
                theme::muted(),
            ),
        ])
        .block(theme::panel("Brands", true));
        frame.render_widget(msg, left);
        render_detail(frame, app, right, "Details", brand_help());
        return;
    };

    let name_w = scan.iter().map(|d| d.name.len()).max().unwrap_or(0);
    let items: Vec<ListItem> = scan
        .iter()
        .map(|d| {
            let (dot, style) = if d.found() {
                ("●", theme::ok())
            } else {
                ("○", theme::faint())
            };
            let star = if d.id == default {
                Span::styled("  ★ default", theme::accent())
            } else {
                Span::raw("")
            };
            let status = if d.found() {
                truncate(d.version.as_deref().unwrap_or("installed"), 28)
            } else {
                "not found".to_string()
            };
            let name_style = if d.found() {
                theme::silver()
            } else {
                theme::muted()
            };
            ListItem::new(Text::from(vec![
                Line::from(vec![
                    Span::styled(format!("{dot} "), style),
                    Span::styled(
                        format!("{:<name_w$}", d.name),
                        name_style.add_modifier(Modifier::BOLD),
                    ),
                    star,
                ]),
                Line::from(Span::styled(format!("  {status}"), theme::muted())),
                Line::from(""),
            ]))
        })
        .collect();
    let title = if app.scanning() {
        "Brands · rescanning…"
    } else {
        "Brands"
    };
    let empty = empty_state("No agent CLIs known", &["Press r to look again."]);
    render_list(frame, app, left, title, items, empty);

    let mut lines = Vec::new();
    if let Some(d) = scan.get(app.selected()) {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!(" {}", d.name),
            theme::accent(),
        )));
        lines.push(Line::from(""));
        kv(&mut lines, "id", &d.id);
        kv(&mut lines, "binary", &d.binary);
        kv(
            &mut lines,
            "path",
            &d.path
                .as_ref()
                .map_or("—".to_string(), |p| p.display().to_string()),
        );
        kv(&mut lines, "version", d.version.as_deref().unwrap_or("—"));
        kv(
            &mut lines,
            "kind",
            if d.custom {
                "custom (template)"
            } else {
                "built-in adapter"
            },
        );
        let model = app
            .ws
            .config
            .brand(&d.id)
            .model
            .unwrap_or_else(|| "CLI default".into());
        kv(&mut lines, "model", &model);
        if let Some(brand) = brands::find(&app.ws.config, &d.id) {
            let yes_no = |b: bool| if b { "yes" } else { "no" };
            lines.push(Line::from(""));
            section(&mut lines, "Supports");
            // Gemini and Codex report tokens but no price.
            let usage = match (brand.supports_structured(), brand.reports_cost()) {
                (_, true) => "yes (tokens and cost in reports)",
                (true, false) => "tokens only (no cost, so --max-cost can't count it)",
                (false, false) => "no (nothing in reports; --max-cost can't count it)",
            };
            kv(&mut lines, "usage", usage);
            kv(
                &mut lines,
                "export",
                &format!(
                    "{} (native commands)",
                    yes_no(brand.native_layout().is_some())
                ),
            );
        }
        if d.id != app.ws.config.default_brand {
            lines.push(Line::from(""));
            lines.push(Line::styled(
                " Press enter to make this your default agent.",
                theme::muted(),
            ));
        }
    }
    lines.extend(brand_help());
    render_detail(frame, app, right, "Details", lines);
}

fn brand_help() -> Vec<Line<'static>> {
    vec![
        Line::from(""),
        Line::from(Span::styled(
            " Any agent CLI works: add it under \"custom_brands\" in auto.config.json.",
            theme::muted(),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(" t ", theme::keycap()),
            Span::styled(
                " teach your agents to write auto flows (the auto-flows skill)",
                theme::muted(),
            ),
        ]),
    ]
}
