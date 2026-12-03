//! `auto resume` on flow runs, end to end: the real binary, a stand-in
//! agent (a shell script) and a history folder of its own.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

/// A stand-in agent. It logs every prompt it gets, then writes "ok" into
/// its target, except into `bad.md`, which gets "nope" until the prompt
/// carries a resume note saying `fixture`.
const AGENT: &str = r#"#!/bin/sh
prompt=$(cat)
printf '%s\n=====\n' "$prompt" >> "$AUTO_TEST_LOG"
target=$(printf '%s' "$prompt" | grep -o '/[^ ]*\.md' | head -n 1)
case "$target" in
  *bad.md)
    case "$prompt" in
      *"When resuming: use the fixture"*) echo ok > "$target" ;;
      *) echo nope > "$target" ;;
    esac ;;
  *) echo ok > "$target" ;;
esac
echo "edited $target"
"#;

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!("auto-resume-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["home/flows", "home/prompts", "work", "history"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        let agent = root.join("agent.sh");
        fs::write(&agent, AGENT).unwrap();
        fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(
            root.join("home/auto.config.json"),
            format!(
                r#"{{"default_brand":"fake","custom_brands":[{{"id":"fake","binary":"{}","args":[]}}]}}"#,
                agent.display()
            ),
        )
        .unwrap();
        fs::write(root.join("home/prompts/fix.md"), "Fix {{path}}").unwrap();
        fs::write(
            root.join("home/flows/fix.json"),
            r#"{"prompts":["fix"],"check":"grep -q ok {{path}}"}"#,
        )
        .unwrap();
        for f in ["a.md", "bad.md", "c.md"] {
            fs::write(root.join("work").join(f), "todo\n").unwrap();
        }
        Fixture { root }
    }

    fn auto(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_auto"))
            .arg("--home")
            .arg(self.root.join("home"))
            .args(args)
            .current_dir(self.root.join("work"))
            .env("AUTO_HISTORY_DIR", self.root.join("history"))
            .env("AUTO_TEST_LOG", self.root.join("prompts.log"))
            .env_remove("AUTO_DEPTH")
            .env("NO_COLOR", "1")
            .output()
            .unwrap()
    }

    /// Every prompt the agent got, in order.
    fn prompts(&self) -> Vec<String> {
        fs::read_to_string(self.root.join("prompts.log"))
            .unwrap_or_default()
            .split("=====\n")
            .filter(|p| !p.trim().is_empty())
            .map(String::from)
            .collect()
    }

    fn file(&self, name: &str) -> String {
        fs::read_to_string(self.root.join("work").join(name)).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)))
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The first run of every scenario: three files, `bad.md` fails its check.
fn failed_run(f: &Fixture) -> String {
    let out = f.auto(&["fix", "-p", "*.md", "--each", "--json"]);
    assert!(!out.status.success());
    let report = json(&out);
    assert_eq!(report["totals"]["ok"], 2, "{report}");
    let id = report["run_id"].as_str().expect("run_id").to_string();
    assert_eq!(report["resume"], format!("auto resume {id}"));
    assert_eq!(f.prompts().len(), 3);
    id
}

#[test]
fn a_resume_reruns_only_what_failed_with_the_failure_and_the_note() {
    let f = Fixture::new("note");
    let id = failed_run(&f);
    let out = f.auto(&["resume", &id, "--note", "use the fixture", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report = json(&out);
    assert_eq!(report["totals"]["ok"], 3, "{report}");
    assert_eq!(report["resumed_from"], id.as_str());
    let reused: Vec<bool> = report["units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["reused"].as_bool().unwrap_or(false))
        .collect();
    assert_eq!(reused, [true, false, true], "a.md and c.md are kept");

    // Only bad.md ran again, told why it failed and what to do differently.
    let prompts = f.prompts();
    assert_eq!(prompts.len(), 4, "one more agent run");
    let again = &prompts[3];
    assert!(again.contains("bad.md"));
    assert!(
        again.contains(&format!("This continues auto run {id}")),
        "{again}"
    );
    assert!(again.contains("grep -q ok"), "the failed check: {again}");
    assert!(again.contains("When resuming: use the fixture"), "{again}");
    assert_eq!(f.file("bad.md"), "ok\n");

    // The old run now points at the new one, and can't be resumed twice.
    let twice = f.auto(&["resume", &id]);
    assert!(!twice.status.success());
    assert!(
        stderr(&twice).contains("already resumed"),
        "{}",
        stderr(&twice)
    );
}

#[test]
fn a_recheck_accepts_a_fix_by_hand_without_running_the_agent() {
    let f = Fixture::new("recheck");
    let id = failed_run(&f);
    // Not fixed yet: the recheck fails, and no agent runs.
    let out = f.auto(&["resume", &id, "--recheck", "--json"]);
    assert!(!out.status.success());
    let report = json(&out);
    assert_eq!(report["totals"]["ok"], 2, "{report}");
    let attempt = &report["units"][1]["attempts"][0];
    assert_eq!(attempt["rechecked"], true, "{report}");
    assert_eq!(f.prompts().len(), 3);

    // Fixed by hand: the recheck of the newest run passes.
    fs::write(f.root.join("work/bad.md"), "ok\n").unwrap();
    let next = report["run_id"].as_str().unwrap().to_string();
    let out = f.auto(&["resume", &next, "--recheck", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(json(&out)["totals"]["ok"], 3);
    assert_eq!(f.prompts().len(), 3, "still no agent run");
}

#[test]
fn a_failed_run_says_how_to_continue() {
    let f = Fixture::new("hint");
    let out = f.auto(&["fix", "-p", "*.md", "--each"]);
    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(
        err.contains("fix it, then continue (the 2 that worked are kept):"),
        "{err}"
    );
    assert!(err.contains("auto resume "), "{err}");
    assert!(err.contains("--recheck"), "the flow has a check: {err}");

    // Without an id, `auto resume` picks this folder's newest unfinished run.
    let dry = f.auto(&["resume", "--dry-run"]);
    assert!(dry.status.success(), "{}", stderr(&dry));
    let err = stderr(&dry);
    assert!(err.contains("2 kept, 1 to run again"), "{err}");
    assert!(err.contains("bad.md"), "{err}");
    assert_eq!(f.prompts().len(), 3, "a dry run runs nothing");
}

#[test]
fn a_resume_with_a_bad_option_leaves_the_run_as_it_was() {
    let f = Fixture::new("bad-option");
    let id = failed_run(&f);
    for bad in [&["--brand", "nosuch"][..], &["--raise-cost", "2"]] {
        let out = f.auto(&[&["resume", &id][..], bad].concat());
        assert!(!out.status.success());
    }
    // The run is still the one to resume, and still knows why bad.md failed.
    let dry = f.auto(&["resume", &id, "--dry-run"]);
    assert!(dry.status.success(), "{}", stderr(&dry));
    let err = stderr(&dry);
    assert!(err.contains("check `grep -q ok"), "{err}");
    assert!(!err.contains("not started"), "{err}");
    assert_eq!(f.prompts().len(), 3, "no agent ran");
}

#[test]
fn jobs_given_to_a_resume_win_even_when_fewer() {
    let f = Fixture::new("jobs");
    let out = f.auto(&["fix", "-p", "*.md", "--each", "-j", "3", "--json"]);
    let id = json(&out)["run_id"].as_str().unwrap().to_string();
    let jobs_of = |out: &Output| {
        let new = json(out)["run_id"].as_str().unwrap().to_string();
        let text = fs::read_to_string(f.root.join("history").join(format!("{new}.json"))).unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["meta"]["jobs"].clone()
    };
    // Without --jobs: as the original run.
    let kept = f.auto(&["resume", &id, "--json"]);
    assert_eq!(jobs_of(&kept), 3, "{}", stderr(&kept));
    // `-j 1` (e.g. for a rate limit) is taken, though it is the default.
    let one = f.auto(&["resume", &id, "--again", "-j", "1", "--json"]);
    assert_eq!(jobs_of(&one), 1, "{}", stderr(&one));
}

#[test]
fn what_a_resume_refuses() {
    let f = Fixture::new("refuse");
    let id = failed_run(&f);
    let out = f.auto(&["resume", &id, "--path", "a.md"]);
    assert!(
        stderr(&out).contains("can't be changed"),
        "{}",
        stderr(&out)
    );
    let out = f.auto(&["resume", &id, "--from", "2"]);
    assert!(stderr(&out).contains("for chains"), "{}", stderr(&out));
    let out = f.auto(&["resume", "no-such-run"]);
    assert!(stderr(&out).contains("no run matches"), "{}", stderr(&out));
    // A run that succeeded has nothing to resume.
    let ok = f.auto(&["fix", "-p", "a.md", "--json"]);
    let ok_id = json(&ok)["run_id"].as_str().unwrap().to_string();
    let out = f.auto(&["resume", &ok_id]);
    assert!(
        stderr(&out).contains("nothing to resume"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn a_run_where_no_agent_started_is_not_offered_a_resume() {
    let f = Fixture::new("nothing-ran");
    // The flow's prompt uses {{path}}, and no target is given.
    let out = f.auto(&["fix", "--json"]);
    assert!(!out.status.success());
    let report = json(&out);
    assert!(report.get("resume").is_none(), "{report}");
    let out = f.auto(&["fix"]);
    let err = stderr(&out);
    assert!(err.contains("no agent ran"), "{err}");
    assert!(!err.contains("auto resume"), "{err}");
    assert!(f.prompts().is_empty());
}
