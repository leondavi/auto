//! Live notes: the store, targeting, the hook's answers and delivery at
//! natural pauses (the engine and the command end to end: `tests/notes.rs`).

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use super::deliver::{Channel, RunIds};
use super::hook::{self, Event, HookArgs};
use super::store::Store;
use super::*;
use crate::catalog::Flow;

/// A fresh history folder for one test.
fn runs_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("auto-notes-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn ids(dir: &std::path::Path, id: &str) -> RunIds {
    RunIds {
        id: id.into(),
        runs_dir: dir.to_path_buf(),
        kind: "flow".into(),
        ..RunIds::default()
    }
}

fn flow() -> Flow {
    Flow {
        name: "fix".into(),
        ..Flow::default()
    }
}

fn add(store: &Store, note: Note) -> u32 {
    store
        .update(Duration::from_secs(1), |f| {
            let id = f.next_id();
            f.notes.push(Note { id, ..note });
            id
        })
        .unwrap()
}

fn soft(text: &str) -> Note {
    Note {
        text: text.into(),
        ..Note::default()
    }
}

#[test]
fn store_is_private_and_needs_the_run_to_open_it() {
    let dir = runs_dir("private");
    let store = Store::new(&dir, "r1").unwrap();
    assert!(
        store.update(Duration::from_millis(50), |_| ()).is_err(),
        "a run that never opened its notes takes none"
    );
    assert!(Store::new(&dir, "../evil").is_none());
    assert!(deliver::open_run(&dir, "r1", None));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(store.path()), 0o600);
        assert_eq!(mode(store.path().parent().unwrap()), 0o700);
    }
    assert_eq!(store.read().unwrap().run, "r1");
}

#[test]
fn two_writers_never_lose_a_note() {
    let dir = runs_dir("writers");
    assert!(deliver::open_run(&dir, "r1", None));
    let store = Store::new(&dir, "r1").unwrap();
    std::thread::scope(|s| {
        for w in 0..2 {
            let store = store.clone();
            s.spawn(move || {
                for i in 0..20 {
                    add(&store, soft(&format!("{w}-{i}")));
                }
            });
        }
    });
    let file = store.read().unwrap();
    assert_eq!(file.notes.len(), 40);
    let mut ids: Vec<u32> = file.notes.iter().map(|n| n.id).collect();
    ids.dedup();
    assert_eq!(ids.len(), 40, "every note got its own id");
    assert!(!store.path().with_extension("json.lock").exists());
}

#[test]
fn a_stale_lock_is_taken_over() {
    let dir = runs_dir("stale");
    assert!(deliver::open_run(&dir, "r1", None));
    let store = Store::new(&dir, "r1").unwrap();
    let lock = store.path().with_extension("json.lock");
    fs::write(&lock, "99999").unwrap();
    assert!(
        store.update(Duration::from_millis(100), |_| ()).is_err(),
        "a fresh lock is respected"
    );
    let old = std::time::SystemTime::now() - Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(&lock)
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert!(store.update(Duration::from_millis(100), |_| ()).is_ok());
}

#[cfg(unix)]
#[test]
fn cleanup_leaves_the_notes_of_a_quiet_run_whose_process_is_alive() {
    let dir = runs_dir("quiet");
    let quiet = crate::history::now_ms() - 3_600_000;
    let record = |id: &str, pid: u32| {
        let r = crate::history::RunRecord {
            id: id.into(),
            kind: "flow".into(),
            status: Some(crate::history::Status::Running),
            pid: Some(pid),
            started_at: quiet,
            updated_at: quiet,
            ..Default::default()
        };
        fs::write(
            dir.join(format!("{id}.json")),
            serde_json::to_string(&r).unwrap(),
        )
        .unwrap();
        assert!(deliver::open_run(&dir, id, None));
        let store = Store::new(&dir, id).unwrap();
        add(&store, soft("use tabs"));
        let hour_ago = std::time::SystemTime::now() - Duration::from_secs(7200);
        fs::File::options()
            .write(true)
            .open(store.path())
            .unwrap()
            .set_modified(hour_ago)
            .unwrap();
        store
    };
    // Suspended with Ctrl+Z: quiet, but its process (here, the one running
    // these tests) is there. Another run's process is gone.
    let suspended = record("r1", std::os::unix::process::parent_id());
    let gone = record("r2", u32::MAX - 1);
    store::prune(&dir);
    assert!(suspended.exists(), "still in use");
    assert!(!gone.exists(), "settled into its record");
}

#[test]
fn notes_target_units_and_files() {
    let a = UnitState {
        unit: 0,
        targets: vec!["/w/a.md".into()],
        ..UnitState::default()
    };
    let b = UnitState {
        unit: 1,
        targets: vec!["/w/b.md".into()],
        ..UnitState::default()
    };
    let everyone = soft("x");
    assert!(everyone.applies_to(&a) && everyone.applies_to(&b));
    let only_b = Note {
        file: Some("/w/b.md".into()),
        ..soft("x")
    };
    assert!(!only_b.applies_to(&a) && only_b.applies_to(&b));
    let running_a = Note {
        level: Level::Now,
        units: vec![a.key()],
        ..soft("x")
    };
    assert!(running_a.applies_to(&a) && !running_a.applies_to(&b));
    // A chain's link is a unit of its own.
    let link = UnitState {
        link: Some(1),
        ..a.clone()
    };
    assert!(!running_a.applies_to(&link));
}

#[test]
fn status_goes_waiting_delivered_and_not_delivered_at_the_end() {
    let dir = runs_dir("status");
    assert!(deliver::open_run(&dir, "r1", None));
    let store = Store::new(&dir, "r1").unwrap();
    add(&store, soft("first"));
    add(&store, soft("second"));
    store
        .update(Duration::from_secs(1), |f| {
            f.notes[0].mark(
                UnitKey {
                    link: None,
                    unit: 0,
                },
                "after a tool call",
                5,
            );
            f.notes[0].mark(
                UnitKey {
                    link: None,
                    unit: 0,
                },
                "again",
                6,
            );
        })
        .unwrap();
    let file = store.read().unwrap();
    assert_eq!(file.notes[0].status, Status::Delivered);
    assert_eq!(file.notes[0].deliveries.len(), 1, "once per unit");
    assert_eq!(file.notes[1].status, Status::Waiting);
    let settled = store.finish();
    assert!(!store.exists(), "the file goes with the run");
    assert_eq!(settled[1].status, Status::NotDelivered);
    let json = serde_json::to_value(&settled[1]).unwrap();
    assert_eq!(json["status"], "not delivered");
}

fn hook_args(dir: &std::path::Path, unit: usize, event: Event) -> HookArgs {
    HookArgs {
        notes: Store::new(dir, "r1").unwrap().path().to_path_buf(),
        unit: UnitKey { link: None, unit },
        event,
    }
}

#[test]
fn the_hook_delivers_each_level_at_its_event() {
    let dir = runs_dir("hook");
    assert!(deliver::open_run(&dir, "r1", None));
    let store = Store::new(&dir, "r1").unwrap();
    // Nothing to say: nothing printed.
    assert_eq!(
        hook::deliver(&hook_args(&dir, 0, Event::Post), 1).unwrap(),
        None
    );
    add(&store, soft("use tabs"));
    add(
        &store,
        Note {
            level: Level::Now,
            units: vec![UnitKey {
                link: None,
                unit: 0,
            }],
            ..soft("stop editing the lockfile")
        },
    );
    // Before a tool call: only the `now` note, refusing the call.
    let pre = hook::deliver(&hook_args(&dir, 0, Event::Pre), 2)
        .unwrap()
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&pre).unwrap();
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
    assert!(pre.contains("stop editing the lockfile") && !pre.contains("use tabs"));
    // After a tool call: the soft note, once.
    let post = hook::deliver(&hook_args(&dir, 0, Event::Post), 3)
        .unwrap()
        .unwrap();
    assert!(post.contains("Note from the person running auto: use tabs"));
    assert_eq!(
        hook::deliver(&hook_args(&dir, 0, Event::Post), 4).unwrap(),
        None
    );
    // Another unit still gets the soft note, before it finishes.
    let stop = hook::deliver(&hook_args(&dir, 1, Event::Stop), 5)
        .unwrap()
        .unwrap();
    assert!(stop.contains("\"decision\":\"block\"") && stop.contains("use tabs"));
    let notes = store.read().unwrap().notes;
    assert_eq!(notes[0].deliveries.len(), 2);
    assert_eq!(notes[0].deliveries[1].how, "before the agent finished");
    assert_eq!(notes[1].deliveries[0].how, "refused the next tool call");
}

#[test]
fn the_hook_stays_quiet_on_errors_and_refusals() {
    let dir = runs_dir("hookerr");
    // No notes file at all.
    assert_eq!(
        hook::deliver(&hook_args(&dir, 0, Event::Post), 1).unwrap(),
        None
    );
    // A file that isn't JSON.
    let store = Store::new(&dir, "r1").unwrap();
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), "{ not json").unwrap();
    assert_eq!(
        hook::deliver(&hook_args(&dir, 0, Event::Post), 1).unwrap(),
        None
    );
    // A run whose flow refuses notes delivers none.
    assert!(deliver::open_run(&dir, "r1", Some("no".into())));
    add(&store, soft("x"));
    assert_eq!(
        hook::deliver(&hook_args(&dir, 0, Event::Stop), 1).unwrap(),
        None
    );
}

#[test]
fn pauses_hand_out_notes_and_mark_them() {
    let dir = runs_dir("pause");
    let ch = Channel::open(&ids(&dir, "r1"), &flow()).unwrap();
    let store = Store::new(&dir, "r1").unwrap();
    ch.unit_started(0, "a.md", &[PathBuf::from("/w/a.md")]);
    ch.attempt_started(0, "claude", true);
    assert!(ch.at_pause(0, "at the start of a.md", true).is_empty());
    add(&store, soft("keep it short"));
    let texts = ch.at_pause(1, "at the start of b.md", true);
    assert_eq!(texts, ["keep it short"]);
    let block = prompt_block(&texts);
    assert!(block.starts_with("\n\n# Notes from the person running auto\n"));
    assert!(block.ends_with("- keep it short\n"));
    // A continued conversation already has it; a new one gets it again.
    assert!(ch.at_pause(1, "again", false).is_empty());
    assert_eq!(
        ch.at_pause(1, "at the start of retry 1 of b.md", true)
            .len(),
        1
    );
    let note = &store.read().unwrap().notes[0];
    assert_eq!(note.status, Status::Delivered);
    assert_eq!(note.deliveries.len(), 1);
    assert_eq!(note.deliveries[0].how, "at the start of b.md");
    // The unit list says what runs, with which agent, and how it gets notes.
    let unit = store.read().unwrap().units[0].clone();
    assert!(unit.running && unit.hooks);
    assert_eq!(unit.brand.as_deref(), Some("claude"));
    ch.unit_finished(0);
    assert!(!store.read().unwrap().units[0].running);
    assert!(ch.env()[0].1.ends_with("r1"));
    assert!(ch.hook_settings(0).unwrap().contains("__note-hook"));
}

#[test]
fn a_link_continuing_a_conversation_is_not_sent_its_notes_again() {
    let dir = runs_dir("continue");
    assert!(deliver::open_run(&dir, "c1", None));
    let link = |i: usize| RunIds {
        parent: Some("c1".into()),
        link: Some(i),
        ..ids(&dir, &format!("l{i}"))
    };
    let store = Store::new(&dir, "c1").unwrap();
    let first = Channel::open(&link(0), &flow()).unwrap();
    first.unit_started(0, "a.md", &[]);
    add(&store, soft("keep it short"));
    assert_eq!(
        first.at_pause(0, "at the start of a.md", true),
        ["keep it short"]
    );
    add(&store, soft("use tabs"));
    // Link 2 goes on in link 1's conversation: only the note it hasn't had.
    let second = Channel::open(&link(1), &flow()).unwrap();
    second.unit_started(0, "a.md", &[]);
    assert_eq!(
        second.at_pause_continuing(0, "at the start of a.md"),
        ["use tabs"]
    );
    // Marked for link 2 too, so its hooks don't hand it over again...
    let notes = store.read().unwrap().notes;
    assert!(notes[0].delivered_to(UnitKey {
        link: Some(1),
        unit: 0
    }));
    // ...while a new conversation (a fresh retry) gets every note.
    assert_eq!(
        second
            .at_pause(0, "at the start of retry 1 of a.md", true)
            .len(),
        2
    );
}

#[test]
fn a_hard_note_asks_to_stop_its_unit_until_delivered() {
    let dir = runs_dir("hard");
    let ch = Channel::open(&ids(&dir, "r1"), &flow()).unwrap();
    let store = Store::new(&dir, "r1").unwrap();
    ch.unit_started(0, "a.md", &[]);
    assert!(!ch.stop_requested(0));
    add(
        &store,
        Note {
            level: Level::Hard,
            units: vec![UnitKey {
                link: None,
                unit: 0,
            }],
            ..soft("use the v2 API")
        },
    );
    assert!(ch.stop_requested(0));
    assert!(!ch.stop_requested(1), "only the unit it was for");
    let texts = ch.at_pause(0, "stopped the agent and continued its conversation", false);
    assert_eq!(texts, ["use the v2 API"]);
    assert!(!ch.stop_requested(0));
}

#[test]
fn flows_can_refuse_and_some_runs_never_take_notes() {
    let dir = runs_dir("refuse");
    let no = Flow {
        live_notes: Some(false),
        ..flow()
    };
    let ch = Channel::open(&ids(&dir, "r1"), &no).unwrap();
    assert!(!ch.allowed());
    assert!(ch.hook_settings(0).is_none());
    let file = Store::new(&dir, "r1").unwrap().read().unwrap();
    assert!(file.refused.unwrap().contains("\"live_notes\": false"));
    let compare = RunIds {
        kind: "compare".into(),
        ..ids(&dir, "r2")
    };
    assert!(Channel::open(&compare, &flow()).is_none());
    let handover = RunIds {
        tags: vec!["handover:x".into()],
        ..ids(&dir, "r3")
    };
    assert!(Channel::open(&handover, &flow()).is_none());
    // A link uses its chain's file, and the chain's refusal.
    assert!(deliver::open_run(&dir, "c1", Some("chain says no".into())));
    let link = RunIds {
        parent: Some("c1".into()),
        link: Some(1),
        ..ids(&dir, "l1")
    };
    assert!(!Channel::open(&link, &flow()).unwrap().allowed());
}

#[test]
fn a_user_settings_flag_is_noticed() {
    assert!(deliver::user_settings(&[
        "--settings".into(),
        "x.json".into()
    ]));
    assert!(deliver::user_settings(&["--settings={}".into()]));
    assert!(!deliver::user_settings(&["--model".into(), "opus".into()]));
}
