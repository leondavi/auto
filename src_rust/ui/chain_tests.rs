//! The chain builder: building a chain by keys, reordering and removing
//! links, the live handover feedback, saving (and keeping what it doesn't
//! show when editing), name checks, and running a chain without saving.
//! Uses the home of `flow_tests.rs`: `a_draft` writes `{{out}}` (a
//! required variable), `c_edit` edits its files in place, and `b_chain`
//! chains the two.

use std::fs;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::app::{App, Mode};
use super::chain_builder::{check_name, ChainBuilder, Step};
use super::flow_tests::{ctrl, fixture, press, screen, select, type_text};
use super::run_tests::{set_field, wizard};
use super::wizard::{Field, Step as WizardStep};
use crate::catalog::{Catalog, LinkRef};
use crate::chain::preview::Gets;

/// The open builder (panics when it isn't open).
fn builder(app: &App) -> &ChainBuilder {
    match &app.mode {
        Mode::ChainBuilder(b) => b,
        other => panic!("the chain builder isn't open: {other:?}"),
    }
}

fn flows(app: &App) -> Vec<String> {
    builder(app).links.iter().map(|l| l.flow.clone()).collect()
}

/// `c` on `first`, then pick each of `then` by typing its name.
fn build(app: &mut App, first: &str, then: &[&str]) {
    select(app, first);
    press(app, KeyCode::Char('c'));
    for (i, name) in then.iter().enumerate() {
        if i > 0 {
            press(app, KeyCode::Char('a'));
        }
        assert!(matches!(builder(app).step, Step::Pick(_)));
        type_text(app, name);
        press(app, KeyCode::Enter);
    }
}

#[test]
fn building_a_chain_by_keys() {
    let (_root, ws) = fixture("chain-build");
    let mut app = App::new(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Char('c'));
    // A new chain starts with the flow, and the picker opens for link 2.
    assert_eq!(flows(&app), ["c_edit"]);
    assert!(matches!(builder(&app).step, Step::Pick(_)));
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("Add link 2"), "{text}");
    assert!(text.contains("a_draft"), "{text}");
    assert!(!text.contains("b_chain"), "chains can't be links: {text}");

    // Type to filter: only matching flows are offered.
    type_text(&mut app, "draft");
    let text = screen(&mut app, 140, 40);
    assert!(!text.contains("c_edit  Edit"), "{text}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(flows(&app), ["c_edit", "a_draft"]);
    assert!(builder(&app).changed);

    // `a` adds after the selected link; enter on a link changes its flow.
    press(&mut app, KeyCode::Char('a'));
    type_text(&mut app, "edit");
    press(&mut app, KeyCode::Enter);
    assert_eq!(flows(&app), ["c_edit", "a_draft", "c_edit"]);
    press(&mut app, KeyCode::Enter);
    type_text(&mut app, "draft");
    press(&mut app, KeyCode::Enter);
    assert_eq!(flows(&app), ["c_edit", "a_draft", "a_draft"]);

    // Options of the selected link: agent, model, check, variables.
    press(&mut app, KeyCode::Char('b'));
    press(&mut app, KeyCode::Char('m'));
    type_text(&mut app, "o3");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('c'));
    type_text(&mut app, "test -s {{path}}");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('v'));
    type_text(&mut app, "out=final.md");
    press(&mut app, KeyCode::Enter);
    let link = &builder(&app).links[2];
    assert!(link.brand.is_some());
    assert_eq!(link.model.as_deref(), Some("o3"));
    assert_eq!(link.check.as_deref(), Some("test -s {{path}}"));
    assert_eq!(link.vars.get("out").map(String::as_str), Some("final.md"));

    let text = screen(&mut app, 140, 40);
    assert!(text.contains("New chain"), "{text}");
    assert!(text.contains("model o3"), "{text}");
    assert!(
        text.contains("must pass for the chain to succeed"),
        "{text}"
    );
}

#[test]
fn links_reorder_and_remove() {
    let (_root, ws) = fixture("chain-order");
    let mut app = App::new(ws);
    build(&mut app, "c_edit", &["a_draft"]);
    assert_eq!(builder(&app).selected, 1);

    // K / shift+↑ move the selected link up, J / shift+↓ down.
    press(&mut app, KeyCode::Char('K'));
    assert_eq!(flows(&app), ["a_draft", "c_edit"]);
    assert_eq!(builder(&app).selected, 0);
    press(&mut app, KeyCode::Char('K'));
    assert_eq!(flows(&app), ["a_draft", "c_edit"], "already first");
    app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT));
    assert_eq!(flows(&app), ["c_edit", "a_draft"]);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('J'));
    assert_eq!(flows(&app), ["a_draft", "c_edit"]);

    // d removes the selected link; the "add a flow" row can't be removed.
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(flows(&app), ["a_draft"]);
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(flows(&app), ["a_draft"]);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Delete);
    assert!(flows(&app).is_empty());
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("add the first flow"), "{text}");
    assert!(text.contains("a chain needs at least two links"), "{text}");

    // Esc with changes asks first; esc again keeps editing.
    press(&mut app, KeyCode::Esc);
    assert!(matches!(builder(&app).step, Step::Discard));
    press(&mut app, KeyCode::Esc);
    assert!(matches!(builder(&app).step, Step::Links));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('y'));
    assert!(matches!(app.mode, Mode::Normal));
}

#[test]
fn every_link_says_what_it_gets_and_needs() {
    let (_root, ws) = fixture("chain-handover");
    let mut app = App::new(ws);
    build(&mut app, "a_draft", &["c_edit"]);
    let p = &builder(&app).preview;
    assert!(p.blocking.is_empty(), "{:?}", p.blocking);
    assert_eq!(p.links[0].gets, Gets::Start { defaults: vec![] });
    assert_eq!(p.links[0].needs, ["out"]);
    assert!(p.links[0].hands_outputs);
    assert_eq!(p.links[0].hands, ["<out>"]);
    assert_eq!(
        p.links[1].gets,
        Gets::Outputs {
            from: 0,
            files: vec!["<out>".into()]
        }
    );
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("works on the files you pick"), "{text}");
    assert!(text.contains("needs a variable `out`"), "{text}");
    assert!(text.contains("gets link 1's outputs: <out>"), "{text}");

    // Give link 1 its own `out`: the handover is the real file now.
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('v'));
    type_text(&mut app, "out=report.md");
    press(&mut app, KeyCode::Enter);
    let p = &builder(&app).preview;
    assert!(p.links[0].needs.is_empty());
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("gets link 1's outputs: report.md"), "{text}");
    assert!(
        text.contains("hands its outputs to link 2: report.md"),
        "{text}"
    );
    assert!(!text.contains("needs a variable"), "{text}");

    // A second a_draft writing the same file is worth a warning.
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('a'));
    type_text(&mut app, "draft");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('v'));
    type_text(&mut app, "out=report.md");
    press(&mut app, KeyCode::Enter);
    let p = &builder(&app).preview;
    assert_eq!(
        p.links[2].gets,
        Gets::Same {
            from: 1,
            files: vec!["report.md".into()]
        }
    );
    assert!(
        p.warnings
            .iter()
            .any(|w| w.contains("links 1 and 3 both write report.md")),
        "{:?}",
        p.warnings
    );
}

#[test]
fn saving_writes_the_file_shown_and_it_loads() {
    let (root, ws) = fixture("chain-save");
    let mut app = App::new(ws.clone());
    build(&mut app, "c_edit", &["a_draft"]);
    press(&mut app, KeyCode::Char('c'));
    type_text(&mut app, "test -s {{path}}");
    press(&mut app, KeyCode::Enter);

    ctrl(&mut app, 's');
    match &builder(&app).step {
        Step::Name(input) => assert_eq!(input.value, "c_edit_then_a_draft"),
        other => panic!("{other:?}"),
    }
    ctrl(&mut app, 'u');
    type_text(&mut app, "my_chain");
    press(&mut app, KeyCode::Enter);
    ctrl(&mut app, 'u');
    type_text(&mut app, "Edit, then draft");
    press(&mut app, KeyCode::Enter);

    // The file is shown before anything is written.
    let path = root.join("flows/my_chain.json");
    let text = screen(&mut app, 140, 40);
    assert!(matches!(builder(&app).step, Step::Review(_)));
    assert!(text.contains("Writes"), "{text}");
    assert!(text.contains("my_chain.json"), "{text}");
    assert!(text.contains("\"chain\": ["), "{text}");
    assert!(!path.exists(), "nothing written before approval");

    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal));
    let cat = Catalog::load(&ws);
    let saved = cat.flow("my_chain").expect("the chain loads");
    assert_eq!(saved.description, "Edit, then draft");
    assert_eq!(saved.chain[0], LinkRef::Named("c_edit".into()));
    assert_eq!(
        saved.chain[1].spec().check.as_deref(),
        Some("test -s {{path}}")
    );
    // Reloaded and selected.
    assert_eq!(app.catalog.flows[app.selected()].name, "my_chain");
    let toast = app.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(toast.contains("chain my_chain saved"), "{toast}");

    // A new chain never replaces a file that's there.
    build(&mut app, "c_edit", &["a_draft"]);
    ctrl(&mut app, 's');
    ctrl(&mut app, 'u');
    type_text(&mut app, "my_chain");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(builder(&app).step, Step::Name(_)), "name taken");
    let text = screen(&mut app, 140, 40);
    assert!(
        text.contains("a flow named 'my_chain' already exists"),
        "{text}"
    );
}

/// `s` makes a link continue the previous link's conversation (not the
/// first link: it has none before it) and `f` cycles its findings for the
/// next link; both show, are saved, and keep "run now" from dropping them.
#[test]
fn a_link_can_continue_the_conversation_and_hand_on_findings() {
    use crate::catalog::flow::LinkSession;
    use crate::kat::KatSpec;
    let (root, ws) = fixture("chain-session");
    let mut app = App::new(ws.clone());
    build(&mut app, "c_edit", &["a_draft"]);
    assert_eq!(builder(&app).selected, 1);
    press(&mut app, KeyCode::Char('s'));
    press(&mut app, KeyCode::Char('f'));
    let link = &builder(&app).links[1];
    assert_eq!(link.session, Some(LinkSession::Continue));
    assert_eq!(link.kat, Some(KatSpec::On(true)));
    let text = screen(&mut app, 140, 40);
    for want in [
        "continues link 1's conversation",
        "continues · findings",
        "on · the last link",
    ] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
    press(&mut app, KeyCode::Char('f')); // off
    assert_eq!(builder(&app).links[1].kat, Some(KatSpec::On(false)));
    press(&mut app, KeyCode::Char('f')); // the flow's own
    assert_eq!(builder(&app).links[1].kat, None);

    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(builder(&app).links[0].session, None);
    let text = screen(&mut app, 140, 40);
    assert!(
        text.contains("link 1 has no conversation before it"),
        "{text}"
    );

    // A one-off run can't keep it: save first.
    ctrl(&mut app, 'r');
    assert!(app.launch.is_none());
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("conversation (session)"), "{text}");

    ctrl(&mut app, 's');
    ctrl(&mut app, 'u');
    type_text(&mut app, "follow_up");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("\"session\": \"continue\""), "{text}");
    press(&mut app, KeyCode::Enter);
    let cat = Catalog::load(&ws);
    let saved = cat.flow("follow_up").expect("the chain loads");
    assert_eq!(saved.chain[1].spec().session, Some(LinkSession::Continue));
    let _ = root;
}

/// What the chain's check before a run warns about (here: a link that
/// asks to continue a conversation with another agent) shows on the
/// Review step, as `--dry-run` says it.
#[test]
fn a_chains_warnings_show_on_review() {
    let (root, ws) = fixture("chain-warn");
    fs::write(
        root.join("flows/e_follow.json"),
        r#"{"description": "Follow up",
            "chain": ["c_edit", {"flow": "c_edit", "brand": "codex", "session": "continue"}]}"#,
    )
    .unwrap();
    let mut app = App::new(ws);
    select(&mut app, "e_follow");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('.'));
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    assert_eq!(wizard(&app).step, WizardStep::Review);
    let text = screen(&mut app, 140, 40);
    for want in ["Worth a look", "will start a new conversation"] {
        assert!(text.contains(want), "missing {want:?} in\n{text}");
    }
}

#[test]
fn editing_a_chain_keeps_what_the_builder_does_not_show() {
    let (root, ws) = fixture("chain-edit");
    let path = root.join("flows/e_chain.json");
    fs::write(
        &path,
        r#"{
  "description": "Everything",
  "chain": ["a_draft", {"flow": "c_edit", "check": "true", "dirs": ["../x"]}],
  "files": ["work/notes.md"],
  "vars": {"out": {"default": "o.md", "description": "where"}},
  "dirs": ["../logs"],
  "max_cost": 3.5,
  "allow_commands": ["make *"]
}"#,
    )
    .unwrap();
    let mut app = App::new(ws.clone());
    select(&mut app, "e_chain");
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(flows(&app), ["a_draft", "c_edit"]);
    // The chain's own defaults feed the preview: `out` has a value.
    let p = &builder(&app).preview;
    assert!(p.links[0].needs.is_empty());
    assert_eq!(p.links[0].hands, ["o.md"]);
    assert_eq!(
        p.links[0].gets,
        Gets::Start {
            defaults: vec!["work/notes.md".into()]
        }
    );
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("Edit chain · e_chain"), "{text}");

    // Swap the links, keep the name.
    press(&mut app, KeyCode::Char('J'));
    assert_eq!(flows(&app), ["c_edit", "a_draft"]);
    ctrl(&mut app, 's');
    press(&mut app, KeyCode::Enter); // name: e_chain (its own, allowed)
    press(&mut app, KeyCode::Enter); // description kept
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("(replaces it)"), "{text}");
    assert!(
        text.contains("files, vars, dirs, max_cost, allow_commands"),
        "{text}"
    );
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal));

    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "description",
            "chain",
            "files",
            "vars",
            "dirs",
            "max_cost",
            "allow_commands"
        ]
    );
    assert_eq!(v["description"], "Everything");
    assert_eq!(v["max_cost"], 3.5);
    assert_eq!(v["vars"]["out"]["default"], "o.md");
    assert_eq!(v["allow_commands"][0], "make *");
    assert_eq!(v["chain"][0]["flow"], "c_edit");
    assert_eq!(
        v["chain"][0]["dirs"][0], "../x",
        "a link's folders are kept"
    );
    assert_eq!(v["chain"][1], "a_draft");
    let cat = Catalog::load(&ws);
    assert!(cat.flow("e_chain").is_some_and(|f| f.is_chain()));

    // A file changed on disk since the builder opened is never overwritten.
    select(&mut app, "e_chain");
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Char('J'));
    fs::write(
        &path,
        r#"{"description": "by hand", "chain": ["a_draft", "c_edit"]}"#,
    )
    .unwrap();
    ctrl(&mut app, 's');
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("changed since you opened it"), "{text}");
    assert!(fs::read_to_string(&path).unwrap().contains("by hand"));
}

#[test]
fn chain_names_are_checked_like_flow_names() {
    let (_root, ws) = fixture("chain-names");
    let cat = Catalog::load(&ws);
    for bad in ["", "Bad Name", "../x", "a/b", "UPPER", ".hidden", "c_edit"] {
        assert!(check_name(bad, &cat, None).is_err(), "{bad}");
    }
    for ok in ["fresh", "draft-2", "a_then_b"] {
        assert!(check_name(ok, &cat, None).is_ok(), "{ok}");
    }

    // By keys: a bad name stays in the name box and says why.
    let mut app = App::new(ws);
    build(&mut app, "c_edit", &["a_draft"]);
    ctrl(&mut app, 's');
    ctrl(&mut app, 'u');
    type_text(&mut app, "Bad Name");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(builder(&app).step, Step::Name(_)));
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("use only a-z, 0-9, _ or -"), "{text}");
    // Esc goes back to the links, nothing saved.
    press(&mut app, KeyCode::Esc);
    assert!(matches!(builder(&app).step, Step::Links));
}

#[test]
fn run_now_launches_the_first_flow_then_the_others() {
    let (_root, ws) = fixture("chain-run");
    let mut app = App::new(ws);
    build(&mut app, "c_edit", &["a_draft"]);
    ctrl(&mut app, 'r');
    // The normal Run wizard, for the first link, showing the chain.
    assert_eq!(wizard(&app).step, WizardStep::What);
    assert_eq!(app.catalog.flows[app.selected()].name, "c_edit");
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("Run · c_edit → a_draft"), "{text}");
    assert!(text.contains("chain: c_edit → a_draft"), "{text}");

    // Link 2 needs `out`: not launched yet; the wizard goes to Settings,
    // where it is a field of its own.
    press(&mut app, KeyCode::Char('.')); // this folder as the target
    ctrl(&mut app, 'r');
    assert!(app.launch.is_none());
    assert_eq!(wizard(&app).step, WizardStep::Settings);
    assert!(!app.quit);
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("out *"), "{text}");
    set_field(&mut app, Field::Var("out".into()), "report.md");
    press(&mut app, KeyCode::Right);
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("Chain     c_edit → a_draft"), "{text}");
    assert!(
        text.contains("auto c_edit --path . --var out=report.md --then a_draft"),
        "{text}"
    );
    ctrl(&mut app, 'r');
    let launch = app.launch.take().expect("a launch");
    assert_eq!(launch.flow, "c_edit");
    assert_eq!(launch.args.then, ["a_draft"]);
    assert!(launch
        .args
        .vars
        .contains(&("out".to_string(), "report.md".to_string())));
    assert!(app.run_choices.then.is_empty(), "used once");
}

#[test]
fn run_now_without_a_chain_is_an_ordinary_run() {
    let (_root, ws) = fixture("chain-run-plain");
    let mut app = App::new(ws);
    // Closing the Run wizard forgets the chain: the next run is plain.
    build(&mut app, "c_edit", &["a_draft"]);
    ctrl(&mut app, 'r');
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Normal));
    assert!(app.run_choices.then.is_empty());
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('.')); // this folder as the target
    ctrl(&mut app, 'r');
    let launch = app.launch.take().expect("a launch");
    assert!(launch.args.then.is_empty());

    // Link options can't ride on a one-off run: save first.
    app.quit = false;
    build(&mut app, "c_edit", &["a_draft"]);
    press(&mut app, KeyCode::Char('b'));
    ctrl(&mut app, 'r');
    let b = builder(&app);
    assert!(b
        .note
        .as_ref()
        .is_some_and(|(n, _)| n.contains("save the chain")));

    // A saved chain, unchanged, runs as itself.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('y'));
    assert!(matches!(app.mode, Mode::Normal));
    select(&mut app, "b_chain");
    press(&mut app, KeyCode::Char('c'));
    ctrl(&mut app, 'r');
    assert_eq!(wizard(&app).step, WizardStep::What);
    assert_eq!(app.catalog.flows[app.selected()].name, "b_chain");
    assert!(app.run_choices.then.is_empty());
}

/// Every step of the builder, and the Run wizard with its chain, at
/// sizes from 1x1 up: nothing panics.
#[test]
fn builder_renders_at_every_size() {
    let (_root, ws) = fixture("chain-sizes");
    let sizes = [
        (1, 1),
        (2, 2),
        (10, 5),
        (20, 8),
        (40, 12),
        (72, 30),
        (100, 30),
        (140, 40),
    ];
    let mut app = App::new(ws);
    let shot = |app: &mut App| {
        for (w, h) in sizes {
            screen(app, w, h);
        }
    };
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Char('c'));
    shot(&mut app); // picker
    type_text(&mut app, "zzz");
    shot(&mut app); // picker, nothing matches
    press(&mut app, KeyCode::Esc);
    shot(&mut app); // one link
    press(&mut app, KeyCode::Char('a'));
    type_text(&mut app, "draft");
    press(&mut app, KeyCode::Enter);
    shot(&mut app); // two links
    for k in ['m', 'c', 'v'] {
        press(&mut app, KeyCode::Char(k));
        shot(&mut app);
        press(&mut app, KeyCode::Esc);
    }
    press(&mut app, KeyCode::Down);
    shot(&mut app); // "add a flow" selected
    ctrl(&mut app, 's');
    shot(&mut app); // name
    press(&mut app, KeyCode::Enter);
    shot(&mut app); // description
    press(&mut app, KeyCode::Enter);
    shot(&mut app); // review
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    shot(&mut app); // discard?
    press(&mut app, KeyCode::Esc);
    ctrl(&mut app, 'r');
    assert_eq!(wizard(&app).step, WizardStep::What);
    shot(&mut app); // the Run wizard with its chain
    press(&mut app, KeyCode::Char('.'));
    press(&mut app, KeyCode::Right);
    shot(&mut app); // its settings
    app.run_choices.vars = vec![("out".into(), "o.md".into())];
    press(&mut app, KeyCode::Right);
    shot(&mut app); // its review
    if std::env::var_os("AUTO_UI_DUMP").is_some() {
        println!("{}", screen(&mut app, 140, 40));
    }
}

/// Where people find it: the status bar, a saved chain's and a flow's
/// details, the help dialog and the Create tab.
#[test]
fn chaining_is_easy_to_find() {
    let (_root, ws) = fixture("chain-find");
    let mut app = App::new(ws);
    select(&mut app, "b_chain");
    let text = screen(&mut app, 140, 40);
    assert!(text.contains(" c  edit chain"), "{text}");
    assert!(text.contains("edit this chain"), "{text}");
    select(&mut app, "c_edit");
    let text = screen(&mut app, 140, 40);
    assert!(text.contains(" c  chain"), "{text}");
    assert!(text.contains("start a chain with this flow"), "{text}");
    press(&mut app, KeyCode::Char('?'));
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("start a chain with it"), "{text}");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('3'));
    let text = screen(&mut app, 140, 40);
    assert!(text.contains("Chain them instead"), "{text}");
}

/// Pasting works in the chain builder's text boxes (with bracketed paste
/// a paste never arrives as keys, so it was lost): a link's check, the
/// flow picker's filter, the chain's name.
#[test]
fn pasting_into_the_chain_builder() {
    let (_root, ws) = fixture("chain-paste");
    let mut app = App::new(ws);
    select(&mut app, "c_edit");
    press(&mut app, KeyCode::Char('c'));
    assert!(matches!(builder(&app).step, Step::Pick(_)));
    app.on_paste("draft\n");
    press(&mut app, KeyCode::Enter);
    assert_eq!(flows(&app), ["c_edit", "a_draft"], "the pasted filter");
    press(&mut app, KeyCode::Char('c'));
    app.on_paste("cargo test --all\n");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        builder(&app).links[1].check.as_deref(),
        Some("cargo test --all")
    );
}
