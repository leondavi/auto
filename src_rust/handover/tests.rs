//! The protocol's checks against a real (temporary) git repository.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::check::{self, CheckOpts};
use super::state::{self, Party, Stage, State};

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

/// A repo with one commit, one changed file, and a draft handover.
fn repo(name: &str) -> (PathBuf, State) {
    let dir = std::env::temp_dir().join(format!("auto-handover-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "init"]);
    fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
    let id = "20261201-000000-0000001-test".to_string();
    state::ensure_folder(&dir, &id).unwrap();
    let st = State {
        v: 1,
        id: id.clone(),
        repo: dir.display().to_string(),
        from: Party {
            brand: "claude".into(),
            ..Party::default()
        },
        ..State::default()
    };
    fs::write(
        st.brief_path(&dir),
        super::brief::template(&id, "claude", None, Some("main"), None, ""),
    )
    .unwrap();
    (dir, st)
}

const GOOD: &str = "---\nauto_handover: 1\n---\n# Handover: demo\n\n## Goal\nShip it.\n\n## Current state\nHalf done.\n\n## Decisions\n- kept it simple\n\n## Changed files\n- `a.txt` — added a line\n\n## Open tasks\n- [ ] T1: finish\n- [ ] T2: test\n\n## How to verify\n- `test -f a.txt` — expect: exit 0 — result: exit 0\n\n## Running processes\nNone\n\n## Gotchas\nNone\n";

fn write_brief(dir: &Path, st: &State, text: &str) {
    fs::write(st.brief_path(dir), text).unwrap();
}

fn ids(steps: &[super::state::StepResult]) -> Vec<String> {
    steps
        .iter()
        .filter(|s| !s.ok)
        .map(|s| s.id.clone())
        .collect()
}

#[test]
fn a_template_is_not_a_brief_and_a_good_brief_releases() {
    let (dir, mut st) = repo("release");
    let steps = check::release(&mut st, &dir, &CheckOpts::default());
    assert!(ids(&steps).contains(&"R1".to_string()), "{steps:?}");
    write_brief(&dir, &st, GOOD);
    let steps = check::release(&mut st, &dir, &CheckOpts::default());
    assert!(steps.iter().all(|s| s.ok), "{}", check::render(&steps));
    assert!(st.brief_sha.is_some());
}

#[test]
fn unlisted_changes_unrecorded_results_and_secrets_are_refused() {
    let (dir, mut st) = repo("refuse");
    fs::write(dir.join("b.txt"), "new").unwrap();
    let text = GOOD.replace("result: exit 0", "").replace(
        "Half done.",
        "Half done. token ghp_abcdefghijklmnopqrstuvwxyz",
    );
    write_brief(&dir, &st, &text);
    let steps = check::release(&mut st, &dir, &CheckOpts::default());
    let out = check::render(&steps);
    assert_eq!(ids(&steps), ["R2", "R3", "R5"], "{out}");
    assert!(out.contains("b.txt changed but isn't listed"));
    assert!(!out.contains("abcdefghij"), "secrets are masked: {out}");
    // The summary is the last line (retry feedback keeps only the tail).
    assert!(
        out.trim_end()
            .lines()
            .last()
            .unwrap()
            .starts_with("3 problem(s)"),
        "{out}"
    );
}

#[test]
fn verify_commands_run_only_when_allow_listed() {
    let (dir, mut st) = repo("verify");
    write_brief(
        &dir,
        &st,
        &GOOD.replace("`test -f a.txt`", "`test -f missing.txt`"),
    );
    let o = CheckOpts {
        run: true,
        ..CheckOpts::default()
    };
    let steps = check::release(&mut st, &dir, &o);
    assert!(
        steps[2]
            .warnings
            .iter()
            .any(|w| w.contains("not allow-listed")),
        "{steps:?}"
    );
    let o = CheckOpts {
        run: true,
        allow: vec!["test -f *".into()],
        ..CheckOpts::default()
    };
    let steps = check::release(&mut st, &dir, &o);
    assert!(
        !steps[2].ok,
        "the allow-listed command ran and failed: {steps:?}"
    );
    assert_eq!(st.verify_runs.len(), 1);
}

#[test]
fn acceptance_must_restate_answer_and_adopt_every_task() {
    let (dir, mut st) = repo("accept");
    write_brief(&dir, &st, GOOD);
    assert!(check::release(&mut st, &dir, &CheckOpts::default())
        .iter()
        .all(|s| s.ok));
    st.stage = Stage::Released;
    st.head = super::git::head(&dir);
    let sha = st.brief_sha.clone().unwrap();
    let folder = state::dir(&dir, &st.id);
    // Missing acceptance.
    assert_eq!(
        ids(&check::accept(&mut st, &dir, &CheckOpts::default())),
        ["A1"]
    );
    // An open question and a task not adopted.
    let acc = format!("## Understanding\nShip it; read brief_sha {}.\n## Verification\n- ok\n## Processes\nNone\n## Questions\n- Q1: which branch?\n## Tasks\n- T1: now\n", &sha[..7]);
    fs::write(folder.join("acceptance.md"), &acc).unwrap();
    assert_eq!(
        ids(&check::accept(&mut st, &dir, &CheckOpts::default())),
        ["A4", "A5"]
    );
    // Answered, and T2 adopted → accepted.
    fs::write(folder.join("answers.md"), "- Q1: main\n").unwrap();
    fs::write(folder.join("acceptance.md"), acc + "- T2: later\n").unwrap();
    let steps = check::accept(&mut st, &dir, &CheckOpts::default());
    assert!(steps.iter().all(|s| s.ok), "{}", check::render(&steps));
    assert_eq!(st.questions.answered, 1);
    // The brief changed after release → stale.
    fs::write(
        st.brief_path(&dir),
        GOOD.replace("Ship it.", "Ship it now."),
    )
    .unwrap();
    let steps = check::accept(&mut st, &dir, &CheckOpts::default());
    assert!(
        steps[0]
            .problems
            .iter()
            .any(|p| p.contains("changed after it was released")),
        "{steps:?}"
    );
}

#[test]
fn a_dead_process_is_a_problem_and_its_log_is_not_an_unlisted_change() {
    let (dir, mut st) = repo("procs");
    fs::write(dir.join("job.log"), "running").unwrap();
    let text = GOOD.replace(
        "## Running processes\nNone",
        "## Running processes\n### job\n- pid: 999999\n- command: `sleep 1000`\n- log: job.log\n- expect: running",
    );
    write_brief(&dir, &st, &text);
    let steps = check::release(&mut st, &dir, &CheckOpts::default());
    assert_eq!(ids(&steps), ["R4"], "{}", check::render(&steps));
    assert!(steps[3].problems[0].contains("is not running"));
    assert_eq!(st.processes[0].alive, Some(false));
}

#[test]
fn the_only_open_handover_is_found_and_several_are_listed() {
    let (dir, mut st) = repo("resolve");
    st.save(&dir).unwrap();
    assert_eq!(state::resolve(&dir, None).unwrap().id, st.id);
    let mut other = st.clone();
    other.id = "20261201-000000-0000002-test".into();
    other.save(&dir).unwrap();
    let err = state::resolve(&dir, None).unwrap_err().to_string();
    assert!(err.contains("2 open handovers"), "{err}");
    assert_eq!(
        state::resolve(&dir, Some("0000002-test")).unwrap().id,
        other.id
    );
}

#[test]
fn handovers_have_short_unique_names_that_work_as_ids() {
    let (dir, mut st) = repo("names");
    st.name = state::new_name(&dir);
    assert!(st.name.split('-').count() == 2, "{}", st.name);
    st.save(&dir).unwrap();
    assert_ne!(state::new_name(&dir), st.name);
    assert_eq!(state::resolve(&dir, Some(&st.name)).unwrap().id, st.id);
    assert_eq!(st.label(), st.name);
}

#[test]
fn allow_patterns_never_cover_chained_commands() {
    let (dir, mut st) = repo("chain");
    let pwned = dir.join("PWNED");
    write_brief(
        &dir,
        &st,
        &GOOD.replace("`test -f a.txt`", "`true; touch PWNED`"),
    );
    let o = CheckOpts {
        run: true,
        allow: vec!["true*".into()],
        ..CheckOpts::default()
    };
    let steps = check::release(&mut st, &dir, &o);
    assert!(!pwned.exists(), "a pattern must not run a chained command");
    assert!(
        steps[2]
            .warnings
            .iter()
            .any(|w| w.contains("not allow-listed")),
        "{steps:?}"
    );
}

#[test]
fn briefs_are_read_strictly() {
    // A word inside the command is not a recorded result.
    let e = super::brief::verify_entries("- `ls results/ || true` — expect: exit 0\n");
    assert_eq!(e[0].result_exit, None);
    let e = super::brief::verify_entries("- `ls results/` — expect: exit 0 — result: exit 0\n");
    assert_eq!(e[0].result_exit, Some(0));
    // Prose instead of a numbered list is not "no tasks".
    assert_eq!(super::brief::tasks("will do the rest"), None);
    assert_eq!(
        super::brief::tasks("1. T1: first\n2. [X] T2: done"),
        Some(vec!["T1".into(), "T2".into()])
    );
    // Secrets with non-ASCII characters are masked without a panic.
    assert_eq!(super::procs::mask("sk-éééééééééééé"), "sk-é…");
}

#[test]
fn t1_is_not_adopted_by_mentioning_t10() {
    let (dir, mut st) = repo("t10");
    write_brief(&dir, &st, GOOD);
    assert!(check::release(&mut st, &dir, &CheckOpts::default())
        .iter()
        .all(|s| s.ok));
    st.stage = Stage::Released;
    st.head = super::git::head(&dir);
    let sha = st.brief_sha.clone().unwrap();
    let acc = format!("## Understanding\nread brief_sha {}\n## Verification\n- ok\n## Processes\nNone\n## Questions\nNone\n## Tasks\n- T10 and T2\n", &sha[..7]);
    fs::write(state::dir(&dir, &st.id).join("acceptance.md"), acc).unwrap();
    let steps = check::accept(&mut st, &dir, &CheckOpts::default());
    assert_eq!(ids(&steps), ["A5"], "{}", check::render(&steps));
}

#[test]
fn non_ascii_file_names_can_be_listed() {
    let (dir, mut st) = repo("utf8");
    fs::write(dir.join("café.txt"), "x").unwrap();
    write_brief(
        &dir,
        &st,
        &GOOD.replace(
            "- `a.txt` — added a line",
            "- `a.txt` — added a line\n- `café.txt` — new",
        ),
    );
    let steps = check::release(&mut st, &dir, &CheckOpts::default());
    assert!(steps.iter().all(|s| s.ok), "{}", check::render(&steps));
}

#[test]
fn a_known_target_session_survives_a_caller_that_cannot_tell_its_own() {
    let mut to = Some(Party {
        brand: "gemini".into(),
        session: Some("g-1".into()),
        resume: Some("cd x && gemini --resume g-1".into()),
        pid: None,
    });
    state::merge(
        &mut to,
        &Party {
            brand: "gemini".into(),
            ..Party::default()
        },
    );
    assert_eq!(to.as_ref().unwrap().session.as_deref(), Some("g-1"));
}

#[test]
fn folders_from_elsewhere_are_ignored() {
    let (dir, mut st) = repo("foreign");
    st.save(&dir).unwrap();
    let mut other = st.clone();
    other.id = "20261201-000000-0000003-test".into();
    other.repo = "/somewhere/else".into();
    other.save(&dir).unwrap();
    let all = state::all(&dir);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].id, st.id);
}

#[test]
fn editing_an_untracked_file_changes_the_fingerprint() {
    use super::git::{fingerprint, fingerprint_without};
    let (dir, _) = repo("fp-untracked");
    fs::write(dir.join("new.md"), "draft\n").unwrap();
    let before = fingerprint(&dir);
    // Still `?? new.md` to git status: only its content tells.
    fs::write(dir.join("new.md"), "rewritten\n").unwrap();
    assert_ne!(before, fingerprint(&dir));
    // A path left out stays left out.
    let before = fingerprint_without(&dir, &["new.md".into()]);
    fs::write(dir.join("new.md"), "again\n").unwrap();
    assert_eq!(before, fingerprint_without(&dir, &["new.md".into()]));
    // Ignored files and auto's own folder are not content.
    fs::write(dir.join(".gitignore"), "*.log\n").unwrap();
    let before = fingerprint(&dir);
    fs::write(dir.join("run.log"), "noise").unwrap();
    fs::create_dir_all(dir.join(".auto")).unwrap();
    fs::write(dir.join(".auto/state.json"), "{}").unwrap();
    assert_eq!(before, fingerprint(&dir));
}

#[test]
fn a_repository_with_no_commits_still_shows_edits() {
    let dir = std::env::temp_dir().join(format!("auto-handover-fp-empty-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&dir, &["add", "-A"]);
    let before = super::git::fingerprint(&dir);
    assert_eq!(before, super::git::fingerprint(&dir));
    // Staged and edited again: still `AM a.txt`, and no HEAD to diff with.
    fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
    let edited = super::git::fingerprint(&dir);
    assert_ne!(before, edited);
    fs::write(dir.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    assert_ne!(edited, super::git::fingerprint(&dir));
}
