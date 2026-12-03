//! `auto note` end to end: the real binary, a stand-in agent (a shell
//! script that logs every prompt it gets) and a history folder of its own.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// A stand-in agent. It logs its prompt; a prompt that says it was stopped
/// partway finishes at once; otherwise the agent on `a.md` takes
/// `$AUTO_TEST_SLEEP` seconds.
const AGENT: &str = r#"#!/bin/sh
prompt=$(cat)
printf '%s\n=====\n' "$prompt" >> "$AUTO_TEST_LOG"
case "$prompt" in
  *"stopped partway"*) echo "continued with the note"; exit 0 ;;
esac
case "$prompt" in
  *a.md*) sleep "${AUTO_TEST_SLEEP:-3}" ;;
esac
echo "done"
"#;

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!("auto-notes-{name}-{}", std::process::id()));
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
        fs::write(root.join("home/flows/fix.json"), r#"{"prompts":["fix"]}"#).unwrap();
        fs::write(
            root.join("home/flows/closed.json"),
            r#"{"prompts":["fix"],"live_notes":false}"#,
        )
        .unwrap();
        for f in ["a.md", "b.md", "c.md"] {
            fs::write(root.join("work").join(f), "todo\n").unwrap();
        }
        Fixture { root }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_auto"));
        c.arg("--home")
            .arg(self.root.join("home"))
            .args(args)
            .current_dir(self.root.join("work"))
            .env("AUTO_HISTORY_DIR", self.root.join("history"))
            .env("AUTO_TEST_LOG", self.root.join("prompts.log"))
            .env_remove("AUTO_DEPTH")
            .env_remove("AUTO_RUNS")
            .env("NO_COLOR", "1")
            .stdin(Stdio::null());
        c
    }

    fn auto(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// Start a run in the background.
    fn start(&self, args: &[&str], sleep: u32) -> Child {
        self.command(args)
            .env("AUTO_TEST_SLEEP", sleep.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    /// The running run's id, once its unit `unit` is running with an agent.
    fn wait_running(&self, unit: usize) -> String {
        let dir = self.root.join("history/notes");
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(15) {
            for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = e.path();
                let Some(v) = fs::read_to_string(&path)
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                else {
                    continue;
                };
                let running =
                    v["units"].as_array().into_iter().flatten().any(|u| {
                        u["unit"] == unit && u["running"] == true && u["brand"].is_string()
                    });
                if running && self.prompts().len() > unit {
                    return v["run"].as_str().unwrap().to_string();
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("no unit {unit} started running");
    }

    fn prompts(&self) -> Vec<String> {
        fs::read_to_string(self.root.join("prompts.log"))
            .unwrap_or_default()
            .split("=====\n")
            .filter(|p| !p.trim().is_empty())
            .map(String::from)
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn json(bytes: &[u8]) -> serde_json::Value {
    serde_json::from_slice(bytes)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(bytes)))
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn a_soft_note_reaches_the_units_that_start_after_it() {
    let f = Fixture::new("soft");
    let run = f.start(&["fix", "-p", "*.md", "--each", "--json"], 3);
    let id = f.wait_running(0);

    // No run id: the run in progress in this folder.
    let out = f.auto(&["note", "keep every heading in sentence case"]);
    assert!(out.status.success(), "{}", text(&out));
    let said = text(&out);
    assert!(
        said.contains(&format!("note 1 added to run {id}")),
        "{said}"
    );
    assert!(
        said.contains("fake: delivered at the next natural pause"),
        "{said}"
    );

    let done = run.wait_with_output().unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let prompts = f.prompts();
    assert_eq!(prompts.len(), 3);
    assert!(
        !prompts[0].contains("sentence case"),
        "unit 1 had already started"
    );
    for p in &prompts[1..] {
        assert!(p.contains("# Notes from the person running auto"), "{p}");
        assert!(p.contains("- keep every heading in sentence case"), "{p}");
    }

    // The report and --list say where it went.
    let report = json(&done.stdout);
    assert_eq!(report["live_notes"][0]["status"], "delivered", "{report}");
    let list = f.auto(&["note", "--list", &id, "--json"]);
    assert!(list.status.success(), "{}", text(&list));
    let list = json(&list.stdout);
    let note = &list["notes"][0];
    assert_eq!(note["level"], "soft");
    let deliveries = note["deliveries"].as_array().unwrap();
    assert_eq!(deliveries.len(), 2);
    assert_eq!(deliveries[0]["how"], "at the start of b.md");
    assert_eq!(deliveries[1]["unit"], 2);
    let human = text(&f.auto(&["note", "--list", &id]));
    assert!(
        human.contains("delivered") && human.contains("c.md"),
        "{human}"
    );
}

#[test]
fn a_hard_note_stops_the_agent_and_the_unit_continues_with_it() {
    let f = Fixture::new("hard");
    let run = f.start(&["fix", "-p", "a.md", "--json", "--retries", "0"], 30);
    let id = f.wait_running(0);
    let started = Instant::now();

    // Without a terminal, --hard needs --yes.
    let out = f.auto(&["note", &id, "--hard", "use the fixture"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("pass --yes"), "{}", text(&out));

    let out = f.auto(&["note", &id, "--hard", "--yes", "use the fixture"]);
    assert!(out.status.success(), "{}", text(&out));
    let said = text(&out);
    assert!(said.contains("conversation so far is sent again"), "{said}");
    assert!(
        said.contains("starts the step again with your note"),
        "{said}"
    );

    let done = run.wait_with_output().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "stopped in {:?}",
        started.elapsed()
    );
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let report = json(&done.stdout);
    let unit = &report["units"][0];
    let attempts = unit["attempts"].as_array().unwrap();
    assert_eq!(
        attempts.len(),
        1,
        "not counted as a failed attempt: {report}"
    );
    let steps = attempts[0]["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0]["stopped_for_note"], true);
    assert!(steps[0]["error"].is_null());
    assert_eq!(steps[1]["ok"], true);
    assert_eq!(steps[1]["output"], "continued with the note\n");

    let prompts = f.prompts();
    assert_eq!(prompts.len(), 2);
    let again = &prompts[1];
    assert!(again.starts_with("Fix "), "the step's own prompt: {again}");
    assert!(again.contains("# You were stopped partway"), "{again}");
    assert!(again.contains("- use the fixture"), "{again}");
    assert_eq!(report["live_notes"][0]["level"], "hard");
    assert_eq!(
        report["live_notes"][0]["deliveries"][0]["how"],
        "stopped the agent and started the step again"
    );
}

#[test]
fn notes_are_refused_where_they_cant_go() {
    let f = Fixture::new("refuse");
    // Nothing runs here.
    let out = f.auto(&["note", "hello"]);
    assert!(!out.status.success());
    assert!(
        text(&out).contains("no run is running in this folder"),
        "{}",
        text(&out)
    );

    // A finished run.
    let out = f.auto(&["fix", "-p", "b.md", "--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let id = json(&out.stdout)["run_id"].as_str().unwrap().to_string();
    let out = f.auto(&["note", &id, "hello"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("isn't running"), "{}", text(&out));

    // A flow that says no.
    let run = f.start(&["closed", "-p", "a.md", "--json"], 3);
    let closed = wait_record(&f.root, "closed");
    let out = f.auto(&["note", &closed, "hello"]);
    assert!(!out.status.success());
    assert!(
        text(&out).contains("\"live_notes\": false"),
        "{}",
        text(&out)
    );
    assert!(run.wait_with_output().unwrap().status.success());

    // --now needs an agent that takes notes between tool calls.
    let run = f.start(&["fix", "-p", "a.md", "--json"], 3);
    let id = f.wait_running(0);
    let out = f.auto(&["note", &id, "--now", "hello"]);
    assert!(!out.status.success());
    assert!(
        text(&out).contains("needs Claude Code's hooks"),
        "{}",
        text(&out)
    );

    // An agent inside the run can't stop it, and is capped.
    let inside = |args: &[&str]| {
        f.command(args)
            .env("AUTO_DEPTH", "1")
            .env("AUTO_RUNS", format!("x,{id}"))
            .output()
            .unwrap()
    };
    let out = inside(&["note", &id, "--hard", "--yes", "hello"]);
    assert!(!out.status.success());
    assert!(
        text(&out).contains("the run you are part of"),
        "{}",
        text(&out)
    );
    for i in 0..10 {
        let out = inside(&["note", &id, &format!("agent note {i}")]);
        assert!(out.status.success(), "{}", text(&out));
    }
    let out = inside(&["note", &id, "one too many"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("the most allowed"), "{}", text(&out));
    // Too long.
    let long = "x".repeat(9000);
    let out = f.auto(&["note", &id, &long]);
    assert!(!out.status.success());
    assert!(text(&out).contains("at most 8 KB"), "{}", text(&out));
    assert!(run.wait_with_output().unwrap().status.success());
}

/// The id of the first run of `flow` recorded in the history folder.
fn wait_record(root: &Path, flow: &str) -> String {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        for e in fs::read_dir(root.join("history"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let v = fs::read_to_string(e.path())
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
            if let Some(v) = v.filter(|v| v["flow"] == flow && v["status"] == "running") {
                return v["id"].as_str().unwrap().to_string();
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("no running {flow} run");
}

#[test]
fn a_note_on_a_chain_reaches_its_later_links() {
    let f = Fixture::new("chain");
    let run = f.start(&["fix", "-p", "a.md", "--then", "fix", "--json"], 2);
    // The notes file is the chain's: its links' units are listed there.
    let chain = f.wait_running(0);
    let out = f.auto(&["note", &chain, "mention the changelog"]);
    assert!(out.status.success(), "{}", text(&out));
    let done = run.wait_with_output().unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let prompts = f.prompts();
    assert_eq!(prompts.len(), 2);
    assert!(!prompts[0].contains("mention the changelog"));
    assert!(
        prompts[1].contains("- mention the changelog"),
        "{}",
        prompts[1]
    );
    let report = json(&done.stdout);
    assert_eq!(report["kind"], "chain");
    let note = &report["live_notes"][0];
    assert_eq!(note["status"], "delivered", "{report}");
    assert_eq!(note["deliveries"][0]["link"], 1);
}
