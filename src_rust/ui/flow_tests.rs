//! UI tests against a home with the flows auto has today: a chain, a flow
//! with required variables, outputs, folders (one read-only), a cost cap,
//! and a flow file that doesn't load.

use std::fs;
use std::path::PathBuf;

use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;

use super::app::{App, Mode, Tab};
use super::render;
use crate::config::{Autonomy, Config, Workspace};

pub(super) fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

pub(super) fn ctrl(app: &mut App, c: char) {
    app.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}

pub(super) fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

/// A private home per test (tests run in parallel).
pub(super) fn fixture(name: &str) -> (PathBuf, Workspace) {
    let root = std::env::temp_dir().join(format!("auto-ui-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for d in ["flows", "prompts", "skills", "work"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join("work/notes.md"), "notes").unwrap();
    fs::write(
        root.join("prompts/p.md"),
        "---\ndescription: a prompt\n---\nWork on {{path}}, write {{out}}",
    )
    .unwrap();
    let flows = [
        (
            "a_draft",
            r#"{"description": "Draft a thing", "prompts": ["p"],
                "outputs": ["{{out}}"],
                "vars": {"out": {"required": true, "description": "where to write"},
                         "theme": {"default": "dark"}},
                "dirs": ["../logs", {"path": "../data", "read_only": true}],
                "must_edit": true, "max_cost": 2.5,
                "allow_commands": ["python3 *check.py *"],
                "check": "test -s {{out}}", "autonomy": "plan"}"#,
        ),
        (
            "b_chain",
            r#"{"description": "Chain it",
                "chain": ["a_draft", {"flow": "c_edit", "check": "true", "brand": "codex",
                                      "model": "o3", "vars": {"x": "1"}}],
                "max_cost": 5}"#,
        ),
        ("c_edit", r#"{"description": "Edit", "prompts": ["p"]}"#),
        (
            "d_broken",
            r#"{"description": "oops", "prompts": ["p"], "autonomy": "wild"}"#,
        ),
    ];
    for (name, json) in flows {
        fs::write(root.join(format!("flows/{name}.json")), json).unwrap();
    }
    let ws = Workspace {
        home: root.clone(),
        config: Config {
            include_user_home: false,
            ..Config::default()
        },
    };
    (root, ws)
}

/// Select a row of the Flows list by flow (or broken file) name.
pub(super) fn select(app: &mut App, name: &str) {
    let i = app
        .catalog
        .flows
        .iter()
        .position(|f| f.name == name)
        .or_else(|| {
            let broken = app.broken_flows();
            let j = broken
                .iter()
                .position(|i| i.path.file_stem().is_some_and(|s| s == name))?;
            Some(app.catalog.flows.len() + j)
        })
        .unwrap_or_else(|| panic!("no row {name}"));
    app.lists[0].select(Some(i));
}

/// The screen as text, one line per row.
pub(super) fn screen(app: &mut App, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| render::draw(f, app)).unwrap();
    let buf = term.backend().buffer();
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A flow file with an error used to vanish from the list without a word.
/// Now it is listed, explains itself, and `e` opens it; it can't be run.
#[test]
fn broken_flow_is_listed_and_can_be_fixed() {
    let (root, ws) = fixture("broken");
    let mut app = App::new(ws);
    assert_eq!(app.catalog.flows.len(), 3);
    select(&mut app, "d_broken");
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("could not be loaded"), "{text}");
    assert!(text.contains("unknown variant `wild`"), "{text}");

    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal), "a broken flow can't run");
    press(&mut app, KeyCode::Char('x'));
    assert!(matches!(app.mode, Mode::Normal), "nor be exported");
    press(&mut app, KeyCode::Char('e'));
    assert_eq!(
        app.pending_edit.take(),
        Some(root.join("flows/d_broken.json"))
    );

    // Fixed in the editor: it becomes a flow and stays selected.
    fs::write(
        root.join("flows/d_broken.json"),
        r#"{"description": "fixed", "prompts": ["p"]}"#,
    )
    .unwrap();
    app.reload();
    app.select_flow_file(&root.join("flows/d_broken.json"));
    assert_eq!(app.catalog.flows[app.selected()].name, "d_broken");
    assert!(app.broken_flows().is_empty());
}

/// The details pane shows what a flow does today: variables, outputs,
/// must_edit, check, cost cap, folders (read-only marked), commands, and
/// a command line that includes the required variable.
#[test]
fn flow_details_show_checks_access_and_variables() {
    let (_root, ws) = fixture("details");
    let mut app = App::new(ws);
    select(&mut app, "a_draft");
    let text = screen(&mut app, 140, 60);
    for want in [
        "out       required · where to write",
        "theme     default dark",
        "outputs   {{out}}",
        "must edit yes",
        "check     test -s {{out}}",
        "max cost  $2.50 per run",
        "../data (read-only)",
        "python3 *check.py *",
        "auto a_draft --path <file> --var out=<out>",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }

    // A chain: each link's own options, the variables its links need,
    // and the cost cap of the whole chain.
    select(&mut app, "b_chain");
    let text = screen(&mut app, 140, 60);
    for want in [
        "agent codex · model o3 · x=1",
        "out       required",
        "$5.00 for the whole chain",
        "auto b_chain --path <file> --var out=<out>",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
}

/// `p` previews flows that need variables (it used to show only "needs a
/// value") and previews every link of a chain (it used to show an error).
#[test]
fn composed_preview_fills_variables_and_walks_chains() {
    let (_root, ws) = fixture("preview");
    let mut app = App::new(ws);
    select(&mut app, "a_draft");
    press(&mut app, KeyCode::Char('p'));
    let text = screen(&mut app, 140, 40);
    assert!(!text.contains("needs a value"), "{text}");
    assert!(text.contains("<out>"), "{text}");

    press(&mut app, KeyCode::Char('p'));
    select(&mut app, "b_chain");
    press(&mut app, KeyCode::Char('p'));
    let text = screen(&mut app, 140, 60);
    assert!(!text.contains("is a chain"), "{text}");
    assert!(text.contains("Link 1/2 · a_draft"), "{text}");
    assert!(text.contains("Link 2/2 · c_edit"), "{text}");
    assert!(text.contains("via codex"), "the link's own agent: {text}");
}

/// A chain's links can need variables the chain itself doesn't declare.
/// The Run dialog used to let it start without them (the run then failed
/// outside the UI); now it asks first, like for a plain flow.
#[test]
fn chain_run_dialog_asks_for_its_links_variables() {
    let (root, ws) = fixture("chainvars");
    let mut app = App::new(ws);
    select(&mut app, "b_chain");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::LaunchFlow(_)));
    let text = screen(&mut app, 120, 40);
    assert!(text.contains("needs: out"), "{text}");

    ctrl(&mut app, 'r');
    assert!(app.launch.is_none(), "must not start without `out`");
    assert!(matches!(app.mode, Mode::LaunchFlow(_)));

    ctrl(&mut app, 'v');
    let out = root.join("work/out.md").display().to_string();
    type_text(&mut app, &format!("out={out}"));
    press(&mut app, KeyCode::Enter);
    // Its first link works on {{path}}: it needs a target too.
    ctrl(&mut app, 'r');
    assert!(app.launch.is_none(), "must not start without a target");
    press(&mut app, KeyCode::Char('.'));
    ctrl(&mut app, 'r');
    let launch = app.launch.take().expect("a launch");
    assert_eq!(launch.flow, "b_chain");
    assert_eq!(launch.args.vars, [("out".to_string(), out)]);
}

/// A value with spaces used to lose everything after the first space when
/// the Variables box was opened a second time.
#[test]
fn variables_with_spaces_survive_reopening_the_box() {
    let (_root, ws) = fixture("quoted");
    let mut app = App::new(ws);
    select(&mut app, "a_draft");
    press(&mut app, KeyCode::Enter);
    ctrl(&mut app, 'v');
    type_text(&mut app, r#"out=x.md theme="dark blue""#);
    press(&mut app, KeyCode::Enter);
    ctrl(&mut app, 'v');
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.run_choices.vars,
        [
            ("out".to_string(), "x.md".to_string()),
            ("theme".to_string(), "dark blue".to_string())
        ]
    );
}

/// Autonomy (ctrl+a), a cost cap (ctrl+l) and a tag (ctrl+t) reach the
/// run; a bad amount or tag keeps the box open and says why.
#[test]
fn run_dialog_autonomy_cost_and_tags_reach_the_launch() {
    let (_root, ws) = fixture("options");
    let mut app = App::new(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('.')); // its prompt needs a target

    ctrl(&mut app, 'a'); // plan
    ctrl(&mut app, 'l');
    type_text(&mut app, "lots");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::RunInput(..)), "stays open");
    assert!(app
        .toast
        .as_ref()
        .is_some_and(|t| t.0.contains("US dollars")));
    ctrl(&mut app, 'u');
    type_text(&mut app, "$1.5");
    press(&mut app, KeyCode::Enter);

    ctrl(&mut app, 't');
    type_text(&mut app, "bad tag!");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::RunInput(..)), "stays open");
    ctrl(&mut app, 'u');
    type_text(&mut app, "weekly, ci");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::LaunchFlow(_)));

    let text = screen(&mut app, 140, 40);
    for want in ["autonomy: plan", "max cost: $1.50", "tag: weekly,ci"] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }

    ctrl(&mut app, 'd');
    let launch = app.launch.take().expect("a launch");
    assert_eq!(launch.args.autonomy, Some(Autonomy::Plan));
    assert_eq!(launch.args.max_cost, Some(1.5));
    assert_eq!(launch.args.tags, ["weekly", "ci"]);

    // Autonomy and the cost cap belong to that flow; the tag stays.
    let mut app2 = App::new(app.ws.clone());
    app2.restore(app.carry());
    select(&mut app2, "a_draft");
    press(&mut app2, KeyCode::Enter);
    assert_eq!(app2.run_choices.autonomy, None);
    assert_eq!(app2.run_choices.max_cost, None);
    assert_eq!(app2.run_choices.tags, ["weekly", "ci"]);
}

/// After a dry run, coming back to the UI used to forget the marked files,
/// so the real run meant marking them all again.
#[test]
fn marked_files_survive_a_dry_run() {
    let (root, ws) = fixture("targets");
    let mut app = App::new(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Enter);
    let notes = root.join("work/notes.md");
    type_text(&mut app, &notes.display().to_string());
    press(&mut app, KeyCode::Enter); // a typed path marks the file
    ctrl(&mut app, 'd');
    let launch = app.launch.take().expect("a launch");
    assert!(launch.args.dry_run);
    assert_eq!(launch.args.paths, [notes.display().to_string()]);

    // Back from the run: the same flow's dialog has the file marked again.
    let mut back = App::new(app.ws.clone());
    back.restore(app.carry());
    assert_eq!(back.tab, Tab::Flows);
    press(&mut back, KeyCode::Enter);
    let Mode::LaunchFlow(dialog) = &back.mode else {
        panic!("run dialog expected");
    };
    assert_eq!(dialog.browser.marked, std::slice::from_ref(&notes));

    // Another flow starts with nothing marked.
    press(&mut back, KeyCode::Esc);
    select(&mut back, "a_draft");
    press(&mut back, KeyCode::Enter);
    let Mode::LaunchFlow(dialog) = &back.mode else {
        panic!("run dialog expected");
    };
    assert!(dialog.browser.marked.is_empty());
}

/// A long description in the Create tab used to run past the box, taking
/// the cursor out of sight; the box now scrolls with the cursor.
#[test]
fn create_box_scrolls_with_a_long_description() {
    let (_root, ws) = fixture("create");
    let mut app = App::new(ws);
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.tab, Tab::Create);
    press(&mut app, KeyCode::Enter);
    type_text(&mut app, &"word ".repeat(120));
    type_text(&mut app, "THE-END");
    let text = screen(&mut app, 72, 30);
    assert!(text.contains("THE-END"), "{text}");
}

/// Every Flows view and Run dialog of this home at tiny to large sizes:
/// no panic from zero-sized areas, long labels or wrapping chips.
#[test]
fn renders_flows_and_run_dialogs_at_any_size() {
    let (_root, ws) = fixture("sizes");
    for (w, h) in [(1, 1), (12, 6), (40, 12), (60, 20), (80, 24), (140, 40)] {
        let mut app = App::new(ws.clone());
        for name in ["a_draft", "b_chain", "c_edit", "d_broken"] {
            select(&mut app, name);
            screen(&mut app, w, h);
            press(&mut app, KeyCode::Char('p'));
            screen(&mut app, w, h);
            press(&mut app, KeyCode::Char('p'));
        }
        for name in ["a_draft", "b_chain"] {
            select(&mut app, name);
            press(&mut app, KeyCode::Enter);
            screen(&mut app, w, h);
            for c in ['v', 'l', 't'] {
                ctrl(&mut app, c);
                screen(&mut app, w, h);
                press(&mut app, KeyCode::Esc);
            }
            press(&mut app, KeyCode::Esc);
            assert!(matches!(app.mode, Mode::Normal));
        }
    }
}
