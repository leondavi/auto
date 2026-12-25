//! The **Create** tab: describe a flow in plain words, an agent drafts it
//! (read-only), you review exactly what would be written, choose where it
//! goes (`create/save_to.rs`), then approve, ask for a revision, or
//! discard. Drafting runs on a background thread so the UI stays
//! responsive.

mod save_to;
pub use save_to::SaveTo;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Instant;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use super::app::{App, Input};
use super::mouse::{ctrl, key};
use super::theme;
use crate::authoring::{self, Place, Proposal};
use crate::brands;
use crate::config::Workspace;

/// Where the Create tab is in its journey.
pub enum Phase {
    /// Typing the description.
    Describe,
    /// An agent is drafting; the result arrives on `rx`.
    Drafting {
        started: Instant,
        rx: Receiver<Result<Proposal, String>>,
        /// The proposal being revised, restored if the revision fails.
        restore: Option<Box<Proposal>>,
    },
    /// Reviewing a proposal.
    Review {
        proposal: Box<Proposal>,
        problems: Vec<String>,
    },
    /// Typing feedback for a revision.
    Revise {
        proposal: Box<Proposal>,
        problems: Vec<String>,
        feedback: Input,
    },
    /// Saved; shows what was written, where, and how to run it.
    Saved {
        name: String,
        paths: Vec<PathBuf>,
        place: Box<Place>,
    },
}

pub struct CreateState {
    pub input: Input,
    pub phase: Phase,
    /// Agent that drafts (defaults to the default brand; ctrl+b cycles).
    pub brand: String,
    pub error: Option<String>,
    /// The description box has the keyboard. Off by default: the user
    /// starts typing deliberately (enter or a click), so arriving on the
    /// tab never swallows navigation keys.
    pub editing: bool,
    /// Where an approved flow is saved (kept for the session).
    pub save: SaveTo,
}

/// Replayed by a click on the description box: start editing.
pub const FOCUS_KEY: KeyCode = KeyCode::Insert;

/// What the app should do after the Create tab handled a key.
pub enum Outcome {
    /// The key was not for the Create tab (let the app handle it).
    Ignored,
    Handled,
    /// A flow was saved: reload the catalog.
    Saved(String),
    /// Show this flow in the Flows tab.
    OpenFlow(String),
    /// Open the folder picker to choose where to save.
    Browse,
    /// `n` on a draft: ask before throwing it away.
    ConfirmDiscard,
}

impl CreateState {
    /// Throw the draft away (after the person said yes); the description
    /// stays, to edit and draft again.
    pub fn discard(&mut self) {
        if matches!(self.phase, Phase::Review { .. } | Phase::Revise { .. }) {
            self.phase = Phase::Describe;
            self.editing = false;
        }
    }

    /// `cwd`: the folder the UI started in (offered as "this project").
    pub fn new(brand: String, cwd: PathBuf) -> CreateState {
        CreateState {
            input: Input::default(),
            phase: Phase::Describe,
            brand,
            error: None,
            editing: false,
            save: SaveTo::new(cwd),
        }
    }

    /// What stops `p` from being saved in the chosen place.
    fn problems(&self, ws: &Workspace, p: &Proposal) -> Vec<String> {
        authoring::problems_at(ws, p, &self.save.place(ws))
    }

    /// List the places again and recheck the proposal against the chosen
    /// one (after a config change or a new choice).
    pub fn recheck(&mut self, ws: &Workspace) {
        self.save.refresh(ws);
        self.recheck_problems(ws);
    }

    fn recheck_problems(&mut self, ws: &Workspace) {
        let fresh = match &self.phase {
            Phase::Review { proposal, .. } | Phase::Revise { proposal, .. } => {
                self.problems(ws, proposal)
            }
            _ => return,
        };
        if let Phase::Review { problems, .. } | Phase::Revise { problems, .. } = &mut self.phase {
            *problems = fresh;
        }
    }

    /// Choose the place at `idx` (a click on it).
    pub fn choose(&mut self, ws: &Workspace, idx: usize) {
        self.save.choose(idx);
        self.recheck_problems(ws);
    }

    /// Save into a folder picked with Browse….
    pub fn use_folder(&mut self, ws: &Workspace, dir: &std::path::Path) {
        self.save.use_folder(ws, dir);
        self.recheck_problems(ws);
    }

    /// Where the flow just saved went (on the Saved screen).
    pub fn saved_place(&self) -> Option<&Place> {
        match &self.phase {
            Phase::Saved { place, .. } => Some(place),
            _ => None,
        }
    }

    /// True while a text field has the keyboard (so letters are typed, not
    /// treated as shortcuts).
    pub fn typing(&self) -> bool {
        self.editing && matches!(self.phase, Phase::Describe | Phase::Revise { .. })
    }

    /// Pasted text goes into the box being typed in (as one line).
    pub fn paste(&mut self, text: &str) {
        if !self.typing() {
            return;
        }
        match &mut self.phase {
            Phase::Revise { feedback, .. } => feedback.insert(text),
            _ => self.input.insert(text),
        }
        self.error = None;
    }

    /// Collect a finished draft (called every frame).
    pub fn poll(&mut self, ws: &Workspace) {
        let Phase::Drafting { rx, .. } = &self.phase else {
            return;
        };
        let Ok(result) = rx.try_recv() else { return };
        let Phase::Drafting { restore, .. } = std::mem::replace(&mut self.phase, Phase::Describe)
        else {
            return;
        };
        self.save.refresh(ws);
        self.phase = match result {
            Ok(p) => {
                let problems = self.problems(ws, &p);
                Phase::Review {
                    proposal: Box::new(p),
                    problems,
                }
            }
            Err(e) => {
                self.error = Some(e);
                self.restore(ws, restore)
            }
        };
    }

    /// Back to the proposal being revised (if any), else to describing.
    fn restore(&self, ws: &Workspace, previous: Option<Box<Proposal>>) -> Phase {
        match previous {
            Some(proposal) => {
                let problems = self.problems(ws, &proposal);
                Phase::Review { proposal, problems }
            }
            None => Phase::Describe,
        }
    }

    /// A proposal is on screen that hasn't been saved.
    pub fn has_unsaved_proposal(&self) -> bool {
        let typed = matches!(self.phase, Phase::Describe) && !self.input.value.trim().is_empty();
        typed
            || matches!(
                self.phase,
                Phase::Review { .. }
                    | Phase::Revise { .. }
                    | Phase::Drafting {
                        restore: Some(_),
                        ..
                    }
            )
    }

    fn start_draft(&mut self, ws: &Workspace, previous: Option<(Box<Proposal>, String)>) {
        let description = self.input.value.trim().to_string();
        if description.is_empty() {
            self.error = Some("describe what the flow should do first".into());
            return;
        }
        self.error = None;
        let (tx, rx) = mpsc::channel();
        let restore = previous.as_ref().map(|(p, _)| p.clone());
        let (ws, brand) = (ws.clone(), self.brand.clone());
        thread::spawn(move || {
            let prev = previous.as_ref().map(|(p, f)| (p.as_ref(), f.as_str()));
            let result = authoring::draft(&ws, &brand, &description, None, prev)
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
        });
        self.phase = Phase::Drafting {
            started: Instant::now(),
            rx,
            restore,
        };
    }

    fn cycle_brand(&mut self, ws: &Workspace) {
        let ids = brands::ids(&ws.config);
        let i = ids
            .iter()
            .position(|b| *b == self.brand)
            .map_or(0, |i| (i + 1) % ids.len());
        self.brand = ids[i].clone();
    }

    /// Handle a key on the Create tab.
    pub fn on_key(&mut self, ws: &Workspace, k: KeyEvent) -> Outcome {
        let is_ctrl =
            |c: char| k.code == KeyCode::Char(c) && k.modifiers.contains(KeyModifiers::CONTROL);
        let phase = std::mem::replace(&mut self.phase, Phase::Describe);
        let (next, outcome) = match phase {
            Phase::Describe if !self.editing => {
                // Not editing: only explicit actions; everything else
                // (arrows, numbers, q, ?) belongs to the app. `a` changes
                // the agent too (ctrl+b is tmux's prefix).
                let outcome = if is_ctrl('b') || k.code == KeyCode::Char('a') {
                    self.cycle_brand(ws);
                    Outcome::Handled
                } else if matches!(k.code, KeyCode::Enter | FOCUS_KEY) {
                    self.editing = true;
                    Outcome::Handled
                } else if k.code == KeyCode::Char('d') && !self.input.value.trim().is_empty() {
                    self.start_draft(ws, None);
                    return Outcome::Handled;
                } else {
                    Outcome::Ignored
                };
                (Phase::Describe, outcome)
            }
            Phase::Describe => {
                let outcome = if is_ctrl('b') {
                    self.cycle_brand(ws);
                    Outcome::Handled
                } else if k.code == KeyCode::Enter {
                    self.editing = false;
                    self.start_draft(ws, None);
                    return Outcome::Handled; // start_draft sets the phase
                } else if k.code == KeyCode::Esc
                    || k.code == KeyCode::Tab
                    || k.code == KeyCode::BackTab
                {
                    // Stop editing, keep the text. (Tab also moves on.)
                    self.editing = false;
                    if k.code == KeyCode::Esc {
                        Outcome::Handled
                    } else {
                        Outcome::Ignored
                    }
                } else if k.code == FOCUS_KEY {
                    Outcome::Handled
                } else if self.input.edit(k) {
                    self.error = None;
                    Outcome::Handled
                } else {
                    Outcome::Handled // while editing, other keys are not shortcuts
                };
                (Phase::Describe, outcome)
            }
            Phase::Drafting {
                started,
                rx,
                restore,
            } => {
                if k.code == KeyCode::Esc {
                    // The thread finishes on its own; its result is dropped.
                    self.error = Some("drafting cancelled".into());
                    (self.restore(ws, restore), Outcome::Handled)
                } else {
                    (
                        Phase::Drafting {
                            started,
                            rx,
                            restore,
                        },
                        Outcome::Ignored,
                    )
                }
            }
            Phase::Review { proposal, problems } => match k.code {
                KeyCode::Char('a') | KeyCode::Enter if problems.is_empty() => {
                    self.approve(ws, proposal, problems)
                }
                // Choose where to save; the preview follows.
                KeyCode::Left | KeyCode::Up | KeyCode::Right | KeyCode::Down => {
                    let back = matches!(k.code, KeyCode::Left | KeyCode::Up);
                    self.save.step(if back { -1 } else { 1 });
                    let problems = self.problems(ws, &proposal);
                    (Phase::Review { proposal, problems }, Outcome::Handled)
                }
                KeyCode::Char('b') => (Phase::Review { proposal, problems }, Outcome::Browse),
                KeyCode::Char('r') => {
                    self.editing = true;
                    (
                        Phase::Revise {
                            proposal,
                            problems,
                            feedback: Input::default(),
                        },
                        Outcome::Handled,
                    )
                }
                // Only `n` discards, and only after a yes: esc must never
                // throw away a draft the agent spent minutes on (it falls
                // through to "quit?").
                KeyCode::Char('n') => (
                    Phase::Review { proposal, problems },
                    Outcome::ConfirmDiscard,
                ),
                _ => (Phase::Review { proposal, problems }, Outcome::Ignored),
            },
            // Revise box without focus (e.g. after tab away and back): enter
            // refocuses, esc returns to the proposal, other keys navigate.
            Phase::Revise {
                proposal,
                problems,
                feedback,
            } if !self.editing => match k.code {
                KeyCode::Enter | FOCUS_KEY => {
                    self.editing = true;
                    (
                        Phase::Revise {
                            proposal,
                            problems,
                            feedback,
                        },
                        Outcome::Handled,
                    )
                }
                KeyCode::Esc => (Phase::Review { proposal, problems }, Outcome::Handled),
                _ => (
                    Phase::Revise {
                        proposal,
                        problems,
                        feedback,
                    },
                    Outcome::Ignored,
                ),
            },
            Phase::Revise {
                proposal,
                problems,
                mut feedback,
            } => match k.code {
                KeyCode::Esc => {
                    self.editing = false;
                    (Phase::Review { proposal, problems }, Outcome::Handled)
                }
                KeyCode::Enter if !feedback.value.trim().is_empty() => {
                    self.editing = false;
                    self.start_draft(ws, Some((proposal, feedback.value.clone())));
                    return Outcome::Handled;
                }
                _ => {
                    feedback.edit(k);
                    // While typing feedback, no key is a shortcut.
                    let outcome = Outcome::Handled;
                    (
                        Phase::Revise {
                            proposal,
                            problems,
                            feedback,
                        },
                        outcome,
                    )
                }
            },
            Phase::Saved { name, paths, place } => match k.code {
                KeyCode::Char('o') => (
                    Phase::Saved {
                        name: name.clone(),
                        paths,
                        place,
                    },
                    Outcome::OpenFlow(name),
                ),
                KeyCode::Enter => {
                    self.input = Input::default();
                    self.editing = true; // a deliberate "new flow": start typing
                    (Phase::Describe, Outcome::Handled)
                }
                _ => (Phase::Saved { name, paths, place }, Outcome::Ignored),
            },
        };
        self.phase = next;
        outcome
    }

    /// Write the approved proposal into the chosen place.
    fn approve(
        &mut self,
        ws: &Workspace,
        proposal: Box<Proposal>,
        problems: Vec<String>,
    ) -> (Phase, Outcome) {
        let place = self.save.place(ws);
        match authoring::save_to(ws, &proposal, &place) {
            Ok(paths) => {
                let name = proposal.flow.name.clone();
                let saved = Phase::Saved {
                    name: name.clone(),
                    paths,
                    place: Box::new(place),
                };
                (saved, Outcome::Saved(name))
            }
            Err(e) => {
                self.error = Some(format!("{e:#}"));
                (Phase::Review { proposal, problems }, Outcome::Handled)
            }
        }
    }
}

// ----- rendering -------------------------------------------------------------

const EXAMPLES: [&str; 4] = [
    "turn meeting notes into a checklist of action items with owners",
    "review a pull request's changed files and list risky changes",
    "translate a Markdown doc to Spanish, keeping code blocks intact",
    "write release notes from the commits since the last tag",
];

pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    // Side by side when there's room; stacked (description above the
    // preview) in narrow terminals so neither gets squeezed.
    let [left, right] = if area.width >= 90 {
        Layout::horizontal([Constraint::Percentage(42), Constraint::Min(30)])
            .spacing(1)
            .areas(area)
    } else {
        // Reviewing: room for the Save to choices above the proposal.
        let top = if matches!(app.create.phase, Phase::Review { .. }) {
            (app.create.save.height() + 6)
                .min(area.height * 2 / 3)
                .max(9)
        } else {
            (area.height / 2).clamp(9, 16)
        };
        let top = top.min(area.height);
        Layout::vertical([Constraint::Length(top), Constraint::Min(0)]).areas(area)
    };
    draw_left(frame, app, left);
    draw_right(frame, app, right);
}

/// A bordered text box with a visible cursor.
fn text_box(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    input: &Input,
    placeholder: &str,
    focused: bool,
) {
    let block = theme::panel(title, focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let width = inner.width.max(1) as usize;
    if input.value.is_empty() {
        frame.render_widget(
            Paragraph::new(placeholder)
                .style(theme::faint())
                .wrap(Wrap { trim: true }),
            inner,
        );
    }
    // Scroll a long text so the cursor's line stays in the box. Rows
    // are counted in columns, so wide characters stay inside the box.
    let (rows, (row, col)) = super::wrap::char_rows(&input.value, input.cursor, width);
    let scroll = if focused {
        (row as u16).saturating_sub(inner.height.saturating_sub(1))
    } else {
        0
    };
    if !input.value.is_empty() {
        let lines: Vec<Line> = rows
            .into_iter()
            .map(|l| Line::styled(l, theme::accent_light()))
            .collect();
        frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
    }
    if focused && inner.height > 0 && inner.width > 0 {
        frame.set_cursor_position((inner.x + col as u16, inner.y + row as u16 - scroll));
    }
}

/// Clickable action chips, recorded as status-bar hits (replayed as keys).
fn actions(frame: &mut Frame, app: &mut App, area: Rect, list: &[(&str, KeyEvent, bool)]) {
    let mut x = area.x;
    for (label, k, primary) in list {
        let text = format!(" {label} ");
        let w = text.chars().count() as u16;
        if x + w > area.right() {
            break;
        }
        let rect = Rect::new(x, area.y, w, 1);
        frame.render_widget(
            Paragraph::new(text).style(if *primary {
                theme::key()
            } else {
                theme::button()
            }),
            rect,
        );
        app.hits.status.push((rect, *k));
        x += w + 1;
    }
}

fn draw_left(frame: &mut Frame, app: &mut App, area: Rect) {
    let editing = app.create.editing;
    let typing_description = editing && matches!(app.create.phase, Phase::Describe);
    let revising = matches!(app.create.phase, Phase::Revise { .. });
    let reviewing = matches!(app.create.phase, Phase::Review { .. });
    let save_rows = if reviewing {
        app.create.save.height()
    } else {
        0
    };
    // While reviewing, the Save to choices take the agent line's place
    // (there `a` approves rather than changing the agent).
    let [desc, feedback, agent, save_to_area, buttons, status] = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(if revising { 5 } else { 0 }),
        Constraint::Length(if reviewing { 0 } else { 2 }),
        Constraint::Length(save_rows),
        Constraint::Length(1),
        Constraint::Length(if reviewing { 2 } else { 3 }),
    ])
    .areas(area);
    if reviewing {
        save_to::draw(frame, &mut app.hits, &app.create.save, save_to_area);
    }

    let (title, placeholder) = if typing_description {
        (
            "Describe your flow · enter to draft · esc to stop",
            "What should the flow do? e.g. \"turn meeting notes into action items with owners\"",
        )
    } else {
        ("Describe your flow", "Press enter (or click here) to start describing the flow you want your agent to build.")
    };
    text_box(
        frame,
        desc,
        title,
        &app.create.input,
        placeholder,
        typing_description,
    );
    if matches!(app.create.phase, Phase::Describe) && !editing {
        // A click on the box starts editing.
        app.hits.status.push((desc, key(super::create::FOCUS_KEY)));
    }
    if let Phase::Revise { feedback: fb, .. } = &app.create.phase {
        let fb = fb.clone();
        text_box(
            frame,
            feedback,
            "What should change?",
            &fb,
            "e.g. \"also add due dates\" — enter to redraft",
            true,
        );
    }

    let brand = app.create.brand.clone();
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(""),
            Line::from(vec![
                Span::styled(" drafted by ", theme::muted()),
                Span::styled(brand.clone(), theme::accent()),
                Span::styled("  (a or ctrl+b to change)", theme::faint()),
            ]),
        ]),
        agent,
    );

    let draft_label = format!("✦ Draft with {brand}  ⏎");
    let draft_without_enter = format!("✦ Draft with {brand}  d");
    let list: Vec<(&str, KeyEvent, bool)> = match &app.create.phase {
        Phase::Describe if editing => vec![
            (draft_label.as_str(), key(KeyCode::Enter), true),
            ("Stop typing  esc", key(KeyCode::Esc), false),
            ("Agent  ctrl+b", ctrl('b'), false),
        ],
        Phase::Describe if app.create.input.value.trim().is_empty() => vec![
            ("✎ Start describing  ⏎", key(KeyCode::Enter), true),
            ("Agent  ctrl+b", ctrl('b'), false),
        ],
        Phase::Describe => vec![
            (draft_without_enter.as_str(), key(KeyCode::Char('d')), true),
            ("✎ Edit  ⏎", key(KeyCode::Enter), false),
            ("Agent  ctrl+b", ctrl('b'), false),
        ],
        Phase::Drafting { .. } => vec![("Cancel  esc", key(KeyCode::Esc), false)],
        Phase::Review { problems, .. } if problems.is_empty() => vec![
            ("✓ Approve  a", key(KeyCode::Char('a')), true),
            ("↻ Revise  r", key(KeyCode::Char('r')), false),
            ("✗ Discard  n", key(KeyCode::Char('n')), false),
        ],
        Phase::Review { .. } => {
            vec![
                ("↻ Revise  r", key(KeyCode::Char('r')), true),
                ("✗ Discard  n", key(KeyCode::Char('n')), false),
            ]
        }
        Phase::Revise { .. } => vec![
            ("↻ Redraft  ⏎", key(KeyCode::Enter), true),
            ("Back  esc", key(KeyCode::Esc), false),
        ],
        Phase::Saved { .. } => vec![
            ("Open in Flows  o", key(KeyCode::Char('o')), true),
            ("New flow  ⏎", key(KeyCode::Enter), false),
        ],
    };
    actions(
        frame,
        app,
        Rect::new(buttons.x + 1, buttons.y, buttons.width.saturating_sub(1), 1),
        &list,
    );

    if let Some(err) = &app.create.error {
        frame.render_widget(
            Paragraph::new(format!(" {err}"))
                .style(theme::bad())
                .wrap(Wrap { trim: true }),
            status,
        );
    }
}

fn draw_right(frame: &mut Frame, app: &mut App, area: Rect) {
    app.hits.detail = Some(area);
    let (title, lines): (String, Vec<Line<'static>>) = match &app.create.phase {
        Phase::Describe => ("How it works".into(), intro()),
        Phase::Drafting { started, .. } => {
            let dots = ".".repeat(1 + (started.elapsed().as_millis() / 400 % 3) as usize);
            (
                "Drafting".into(),
                vec![
                    Line::from(""),
                    Line::styled(
                        format!(" {} is drafting your flow{dots}", app.create.brand),
                        theme::accent_light(),
                    ),
                    Line::styled(format!(" {}s", started.elapsed().as_secs()), theme::muted()),
                    Line::from(""),
                    Line::styled(
                        " Read-only: nothing is written until you approve.",
                        theme::faint(),
                    ),
                ],
            )
        }
        Phase::Review { proposal, problems }
        | Phase::Revise {
            proposal, problems, ..
        } => (
            format!("Proposal · {}", proposal.flow.name),
            proposal_lines(&app.ws, &app.create.save.place(&app.ws), proposal, problems),
        ),
        Phase::Saved { name, paths, place } => (
            "Saved".into(),
            save_to::saved_lines(&app.ws, &app.catalog, name, place, paths),
        ),
    };
    let para = Paragraph::new(lines)
        .block(theme::panel(&title, false))
        .wrap(Wrap { trim: false })
        .scroll((app.preview_scroll, 0));
    frame.render_widget(para, area);
}

fn intro() -> Vec<Line<'static>> {
    let step = |n: &str, t: &str| {
        Line::from(vec![
            Span::styled(format!(" {n} "), theme::key()),
            Span::styled(format!("  {t}"), theme::text()),
        ])
    };
    let mut l = vec![
        Line::from(""),
        step("1", "Describe the job in plain words."),
        step(
            "2",
            "Your agent drafts the flow, prompts and skills (read-only).",
        ),
        step("3", "Review every file it would write — right here."),
        step("4", "Approve, ask for changes, or discard."),
        Line::from(""),
        Line::styled(" Then run it with one short command:", theme::muted()),
        Line::styled("   auto <flow> --path <file>", theme::accent()),
        Line::from(""),
        Line::styled(
            " Already have the flows? Chain them instead: on the Flows tab, press c.",
            theme::muted(),
        ),
        Line::from(""),
        Line::styled(" Ideas", theme::accent().add_modifier(Modifier::BOLD)),
    ];
    l.extend(
        EXAMPLES
            .iter()
            .map(|e| Line::styled(format!("   · {e}"), theme::muted())),
    );
    l
}

fn proposal_lines(
    ws: &Workspace,
    place: &Place,
    p: &Proposal,
    problems: &[String],
) -> Vec<Line<'static>> {
    let mut l = vec![
        Line::from(""),
        Line::styled(format!(" {}", p.flow.description), theme::accent_light()),
    ];
    if !p.notes.trim().is_empty() {
        l.push(Line::from(""));
        l.push(Line::styled(format!(" {}", p.notes.trim()), theme::text()));
    }
    if !problems.is_empty() {
        l.push(Line::from(""));
        for issue in problems {
            l.push(Line::styled(format!(" ✗ {issue}"), theme::bad()));
        }
        l.push(Line::styled(
            " Press r to ask the agent to fix these.",
            theme::muted(),
        ));
    }
    l.push(Line::from(""));
    l.extend(save_to::proposal_note(ws, place, p));
    for (path, content) in authoring::preview_to(place, p) {
        l.push(Line::from(""));
        l.push(Line::styled(
            format!(" ┌─ new file · {}", path.display()),
            theme::info(),
        ));
        for line in content.lines() {
            l.push(Line::from(vec![
                Span::styled(" │ ", theme::info()),
                Span::styled(line.to_string(), theme::text()),
            ]));
        }
        l.push(Line::styled(" └─", theme::info()));
    }
    let reused: Vec<String> = p
        .flow
        .prompts
        .iter()
        .chain(&p.flow.skills)
        .filter(|n| !p.prompts.iter().chain(&p.skills).any(|d| &&d.name == n))
        .cloned()
        .collect();
    if !reused.is_empty() {
        l.push(Line::from(""));
        l.push(Line::styled(
            format!(" Reuses existing: {}", reused.join(", ")),
            theme::muted(),
        ));
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn press(state: &mut CreateState, ws: &Workspace, code: KeyCode) -> Outcome {
        state.on_key(ws, KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn typing_then_reviewing_then_approving() {
        let root = std::env::temp_dir().join(format!("auto-create-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let ws = Workspace {
            home: root.clone(),
            config: Config::default(),
        };
        let mut state = CreateState::new("claude".into(), root.clone());

        // Arriving on the tab doesn't capture keys: navigation still works.
        assert!(matches!(
            press(&mut state, &ws, KeyCode::Char('q')),
            Outcome::Ignored
        ));
        assert!(matches!(
            press(&mut state, &ws, KeyCode::Right),
            Outcome::Ignored
        ));
        assert!(state.input.value.is_empty());

        // Enter starts editing; now letters (even q) are typed.
        assert!(matches!(
            press(&mut state, &ws, KeyCode::Enter),
            Outcome::Handled
        ));
        assert!(state.typing());
        for c in "quick notes".chars() {
            assert!(matches!(
                press(&mut state, &ws, KeyCode::Char(c)),
                Outcome::Handled
            ));
        }
        assert_eq!(state.input.value, "quick notes");

        // Esc stops editing and keeps the text.
        press(&mut state, &ws, KeyCode::Esc);
        assert!(!state.typing());
        assert_eq!(state.input.value, "quick notes");

        // Pretend the agent answered, then approve.
        let proposal = authoring::parse_proposal(
            r#"{"flow":{"name":"notes_flow","description":"d","prompts":["p1"]},
                "prompts":[{"name":"p1","description":"x","body":"Do {{path}}"}]}"#,
        )
        .unwrap();
        state.phase = Phase::Review {
            problems: authoring::problems(&ws, &proposal),
            proposal: Box::new(proposal),
        };
        assert!(
            matches!(press(&mut state, &ws, KeyCode::Char('a')), Outcome::Saved(n) if n == "notes_flow")
        );
        assert!(root.join("flows/notes_flow.json").exists());
        assert!(matches!(state.phase, Phase::Saved { .. }));
        assert!(matches!(
            press(&mut state, &ws, KeyCode::Char('o')),
            Outcome::OpenFlow(_)
        ));
    }
}
