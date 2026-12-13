//! The Create tab's **Save to** choice: where an approved flow is written.
//!
//! Quick places come first (this auto home, the default), then a folder
//! picked with Browse…, which stays a choice for the rest of the session,
//! as does whichever place was chosen last. The proposal on the right
//! always lists the files for the chosen place, so nothing is written
//! unseen.

use std::path::{Path, PathBuf};

use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use crate::authoring::place::{self, Place, Reach};
use crate::authoring::{self, Proposal};
use crate::catalog::Catalog;
use crate::config::Workspace;
use crate::ui::browser::pretty_path;
use crate::ui::mouse::{key, Hits};
use crate::ui::render::shorten;
use crate::ui::theme;

/// The places to choose from and the chosen one.
#[derive(Debug, Clone)]
pub struct SaveTo {
    /// This home first, then the other quick places and a browsed folder.
    pub choices: Vec<Place>,
    /// Index into `choices`.
    pub chosen: usize,
    /// A folder picked with Browse…, kept as a choice for the session.
    browsed: Option<Place>,
    /// The folder the UI was started in ("this project").
    cwd: PathBuf,
}

impl SaveTo {
    pub fn new(cwd: PathBuf) -> SaveTo {
        SaveTo {
            choices: Vec::new(),
            chosen: 0,
            browsed: None,
            cwd,
        }
    }

    /// List the choices again (the config may have changed), keeping the
    /// chosen place chosen.
    pub fn refresh(&mut self, ws: &Workspace) {
        let keep = self.choices.get(self.chosen).cloned();
        self.choices = place::places(ws, &self.cwd);
        if let Some(b) = &self.browsed {
            if !self.choices.iter().any(|c| c.same_folders(b)) {
                self.choices.push(b.clone());
            }
        }
        self.chosen = keep
            .and_then(|k| self.choices.iter().position(|c| c.same_folders(&k)))
            .unwrap_or(0);
    }

    /// The chosen place (this home until the choices are listed).
    pub fn place(&self, ws: &Workspace) -> Place {
        self.choices
            .get(self.chosen)
            .cloned()
            .unwrap_or_else(|| Place::home(ws))
    }

    /// Move to the previous (-1) or next (+1) choice, wrapping around.
    pub fn step(&mut self, delta: isize) {
        let n = self.choices.len().max(1) as isize;
        self.chosen = (self.chosen as isize + delta).rem_euclid(n) as usize;
    }

    pub fn choose(&mut self, idx: usize) {
        if idx < self.choices.len() {
            self.chosen = idx;
        }
    }

    /// Use a folder picked with Browse…: the quick place with the same
    /// folders if there is one, else the folder itself.
    pub fn use_folder(&mut self, ws: &Workspace, dir: &Path) {
        let picked = Place::folder(dir);
        if !self.choices.iter().any(|c| c.same_folders(&picked)) {
            self.browsed = Some(picked.clone());
        }
        self.refresh(ws);
        if let Some(i) = self.choices.iter().position(|c| c.same_folders(&picked)) {
            self.chosen = i;
        }
    }

    /// Where Browse… opens: the chosen place's folder when it exists.
    pub fn browse_start(&self, ws: &Workspace) -> PathBuf {
        let base = self.place(ws).base;
        if base.is_dir() {
            base
        } else {
            self.cwd.clone()
        }
    }

    /// Rows the block takes: a border, one row per choice, Browse…, two
    /// for the chosen place's explanation and a border.
    pub fn height(&self) -> u16 {
        self.choices.len().max(1) as u16 + 5
    }
}

/// Draw the Save to block. Clicking a place chooses it; clicking Browse…
/// opens the folder picker.
pub fn draw(frame: &mut Frame, hits: &mut Hits, save: &SaveTo, area: Rect) {
    let block = theme::panel("Save to · ←→ choose · b browse", true);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let label_width = save
        .choices
        .iter()
        .map(|c| c.label.chars().count())
        .max()
        .unwrap_or(0);
    // Short of room: scroll so the chosen place stays in sight.
    let skip = (save.chosen + 1).saturating_sub(inner.height as usize);
    let mut y = inner.y;
    for (i, c) in save.choices.iter().enumerate().skip(skip) {
        if y >= inner.bottom() {
            return;
        }
        let row = Rect::new(inner.x, y, inner.width, 1);
        frame.render_widget(
            Paragraph::new(choice_line(c, i == save.chosen, label_width, row.width)),
            row,
        );
        hits.places.push((row, i));
        y += 1;
    }
    if y >= inner.bottom() {
        return;
    }
    let row = Rect::new(inner.x, y, inner.width, 1);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" ▸ ", theme::muted()),
            Span::styled("Browse…", theme::accent_light()),
            Span::styled("  b  any folder", theme::faint()),
        ])),
        row,
    );
    hits.status.push((row, key(KeyCode::Char('b'))));
    y += 1;
    if let (Some(c), true) = (save.choices.get(save.chosen), y < inner.bottom()) {
        let about = Rect::new(inner.x, y, inner.width, inner.bottom() - y);
        frame.render_widget(
            Paragraph::new(format!("   {}", c.about))
                .style(theme::faint())
                .wrap(Wrap { trim: false }),
            about,
        );
    }
}

/// One place: `● Label   ~/path`, the chosen one in the accent colour.
fn choice_line(c: &Place, chosen: bool, label_width: usize, width: u16) -> Line<'static> {
    let (mark, style) = if chosen {
        (" ● ", theme::accent())
    } else {
        (" ○ ", theme::faint())
    };
    let room = (width as usize).saturating_sub(label_width + 6);
    Line::from(vec![
        Span::styled(mark, style),
        Span::styled(
            format!("{:<label_width$}  ", c.label),
            if chosen {
                theme::accent()
            } else {
                theme::accent_light()
            },
        ),
        Span::styled(shorten(&pretty_path(&c.base), room), theme::muted()),
    ])
}

/// Above the proposal's files: where they go, and a word when auto won't
/// find them from this home.
pub fn proposal_note(ws: &Workspace, place: &Place, p: &Proposal) -> Vec<Line<'static>> {
    let mut l = vec![Line::from(vec![
        Span::styled(" Saves to ", theme::muted()),
        Span::styled(place.label.clone(), theme::accent()),
        Span::styled(format!("  {}", pretty_path(&place.base)), theme::muted()),
    ])];
    if !place.searched(ws) {
        l.push(Line::styled(
            " auto doesn't look there from this home yet: after saving, you can add it.",
            theme::warn(),
        ));
    }
    for note in authoring::reused_elsewhere(ws, p, place) {
        l.push(Line::styled(
            format!(" {note}: auto must find that folder too, wherever the flow runs."),
            theme::warn(),
        ));
    }
    l
}

/// The Saved screen: where the flow went and how to run it.
pub fn saved_lines(
    ws: &Workspace,
    catalog: &Catalog,
    name: &str,
    place: &Place,
    paths: &[PathBuf],
) -> Vec<Line<'static>> {
    let mut l = vec![
        Line::from(""),
        Line::styled(format!(" ✓ Saved flow {name}"), theme::ok()),
        Line::from(vec![
            Span::styled(" in ", theme::muted()),
            Span::styled(place.label.clone(), theme::accent()),
            Span::styled(format!("  {}", pretty_path(&place.base)), theme::muted()),
        ]),
        Line::from(""),
    ];
    for p in paths {
        l.push(Line::styled(format!("   {}", p.display()), theme::text()));
    }
    l.push(Line::from(""));
    let (command, after) = match place.reach(ws) {
        Reach::Here => (
            catalog.flow(name).map_or_else(
                || format!("auto {name} --path <file>"),
                |f| crate::ui::panes::run_command(catalog, f),
            ),
            " or open it in the Flows tab and press enter.".to_string(),
        ),
        Reach::From(dir) => (
            format!("cd {} && auto {name} --path <file>", pretty_path(&dir)),
            " auto finds it when it runs in that folder.".to_string(),
        ),
        Reach::Home(dir) => (
            format!("auto --home {} {name} --path <file>", pretty_path(&dir)),
            " or add the folder in Settings → Directories to use it from here.".to_string(),
        ),
    };
    l.push(Line::from(vec![
        Span::styled(" Run it: ", theme::muted()),
        Span::styled(command, theme::accent()),
    ]));
    l.push(Line::styled(after, theme::muted()));
    l
}
