//! Timers end to end: the real binary, a stand-in agent (a shell script
//! that counts its runs), a history folder of its own, and intervals of a
//! second (`AUTO_TEST_TIMER_MIN_SECS`, honoured by debug builds only).

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

/// Counts its runs in `$AUTO_TEST_COUNT`; creates `DONE` on run
/// `$AUTO_TEST_DONE_AT`; fails when `FAIL` exists; sleeps `$AUTO_TEST_SLEEP`.
const AGENT: &str = r#"#!/bin/sh
cat > /dev/null
n=$(cat "$AUTO_TEST_COUNT" 2>/dev/null || echo 0); n=$((n+1)); echo $n > "$AUTO_TEST_COUNT"
[ -n "$AUTO_TEST_DONE_AT" ] && [ "$n" -ge "$AUTO_TEST_DONE_AT" ] && touch DONE
sleep "${AUTO_TEST_SLEEP:-0}"
if [ -f FAIL ]; then echo "AUTO_FAILED: told to fail"; exit 0; fi
echo "run $n done"
"#;

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!("auto-timers-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["home/flows", "home/prompts", "work", "other", "history"] {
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
        fs::write(root.join("home/prompts/triage.md"), "Triage {{path}}").unwrap();
        fs::write(
            root.join("home/flows/triage.json"),
            r#"{"prompts":["triage"],"files":["a.md"],"tools":["read"],"autonomy":"plan"}"#,
        )
        .unwrap();
        fs::write(root.join("work/a.md"), "todo\n").unwrap();
        Fixture { root }
    }

    fn command_in(&self, dir: &str, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_auto"));
        c.arg("--home")
            .arg(self.root.join("home"))
            .args(args)
            .current_dir(self.root.join(dir))
            .env("AUTO_HISTORY_DIR", self.root.join("history"))
            .env("AUTO_TEST_COUNT", self.root.join("count"))
            .env("AUTO_TEST_TIMER_MIN_SECS", "1")
            .env_remove("AUTO_DEPTH")
            .env_remove("AUTO_TIMER")
            .env_remove("AUTO_TAGS")
            .env("NO_COLOR", "1")
            .stdin(Stdio::null());
        c
    }

    fn auto(&self, args: &[&str]) -> Output {
        self.command_in("work", args).output().unwrap()
    }

    /// Start a timer (approved with --yes) and return its id.
    fn start(&self, args: &[&str], env: &[(&str, &str)]) -> String {
        // Our own options first: anything after a `--` goes to the agent.
        let mut all = vec!["triage", "--yes", "--json"];
        all.extend_from_slice(args);
        let mut c = self.command_in("work", &all);
        for (k, v) in env {
            c.env(k, v);
        }
        let out = c.output().unwrap();
        assert!(out.status.success(), "start failed: {}", text(&out.stderr));
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        // The timer's summary, not its whole record.
        assert_eq!(v["kind"], "timer", "{v:#}");
        assert!(
            v["runs"]["times"].is_u64() && v.get("fingerprint").is_none(),
            "{v:#}"
        );
        v["id"].as_str().unwrap().to_string()
    }

    fn show(&self, id: &str) -> Value {
        let out = self.auto(&["timer", "show", id, "--json"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    }

    /// Wait until the timer ended (or `secs` passed) and return it.
    fn ended(&self, id: &str, secs: u64) -> Value {
        let until = Instant::now() + Duration::from_secs(secs);
        loop {
            let t = self.show(id);
            if t["status"] == "ended" || Instant::now() > until {
                return t;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }

    fn count(&self) -> u32 {
        fs::read_to_string(self.root.join("count"))
            .map(|s| s.trim().parse().unwrap_or(0))
            .unwrap_or(0)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Stop anything still running, then clean up.
        let _ = self
            .command_in("work", &["timer", "list", "--json"])
            .output()
            .ok()
            .and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok())
            .map(|v| {
                for t in v["timers"].as_array().cloned().unwrap_or_default() {
                    if let Some(pid) = t["pid"].as_u64().filter(|_| t["status"] != "ended") {
                        let _ = Command::new("kill").arg(pid.to_string()).status();
                    }
                }
            });
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn reason(t: &Value) -> &str {
    t["end"]["reason"].as_str().unwrap_or("")
}

#[test]
fn runs_its_count_and_tags_every_run() {
    let f = Fixture::new("count");
    let id = f.start(&["--every", "1s", "--times", "3", "--max-cost", "1"], &[]);
    let t = f.ended(&id, 30);
    assert_eq!(reason(&t), "done", "{t:#}");
    assert_eq!(t["runs"].as_array().unwrap().len(), 3);
    assert_eq!(f.count(), 3);
    // The stand-in agent reports no cost: the spend says it is partial.
    assert_eq!(t["cost_partial"], true, "{t:#}");
    // Every run is an ordinary recorded run, tagged with the timer.
    for r in t["runs"].as_array().unwrap() {
        let run_id = r["run_id"].as_str().unwrap();
        let rec: Value = serde_json::from_str(
            &fs::read_to_string(f.root.join("history").join(format!("{run_id}.json"))).unwrap(),
        )
        .unwrap();
        assert!(rec["tags"]
            .as_array()
            .unwrap()
            .contains(&Value::from(format!("timer:{id}"))));
    }
    // `wait` on an ended timer returns at once, exit 0.
    assert!(f.auto(&["timer", "wait", &id]).status.success());
}

#[test]
fn the_count_defaults_to_one() {
    let f = Fixture::new("one");
    // `--every` with the default single run repeats nothing: refused.
    let out = f.auto(&["triage", "--every", "1s", "--max-cost", "1", "--yes"]);
    assert!(
        text(&out.stderr).contains("add --times N"),
        "{}",
        text(&out.stderr)
    );
    let id = f.start(&["--delay", "1s", "--max-cost", "1"], &[]);
    let t = f.ended(&id, 20);
    assert_eq!(reason(&t), "done");
    assert_eq!(f.count(), 1);
}

#[test]
fn until_ends_it_early_and_is_capped_by_the_count() {
    let f = Fixture::new("until");
    let id = f.start(
        &[
            "--every",
            "1s",
            "--times",
            "5",
            "--max-cost",
            "1",
            "--until",
            "test -f DONE",
        ],
        &[("AUTO_TEST_DONE_AT", "2")],
    );
    let t = f.ended(&id, 30);
    assert_eq!(reason(&t), "until", "{t:#}");
    assert_eq!(f.count(), 2);

    // Never met: the count still ends it.
    let g = Fixture::new("until-cap");
    let id = g.start(
        &[
            "--every",
            "1s",
            "--times",
            "2",
            "--max-cost",
            "1",
            "--until",
            "false",
        ],
        &[],
    );
    assert_eq!(reason(&g.ended(&id, 30)), "done");
    assert_eq!(g.count(), 2);
}

#[test]
fn if_skips_ticks_without_starting_an_agent() {
    let f = Fixture::new("if");
    let id = f.start(
        &[
            "--every",
            "1s",
            "--times",
            "1",
            "--for",
            "30s",
            "--max-cost",
            "1",
            "--if",
            "test -f GO",
        ],
        &[],
    );
    std::thread::sleep(Duration::from_secs(3));
    let t = f.show(&id);
    assert_eq!(f.count(), 0, "no agent before the condition passes");
    assert!(t["skipped"].as_u64().unwrap() >= 1, "{t:#}");
    fs::write(f.root.join("work/GO"), "").unwrap();
    let t = f.ended(&id, 20);
    assert_eq!(reason(&t), "done");
    assert_eq!(f.count(), 1);
}

#[test]
fn failed_runs_in_a_row_stop_it() {
    let f = Fixture::new("fail");
    fs::write(f.root.join("work/FAIL"), "").unwrap();
    let id = f.start(&["--every", "1s", "--times", "6", "--max-cost", "1"], &[]);
    let t = f.ended(&id, 30);
    assert_eq!(reason(&t), "failures", "{t:#}");
    assert_eq!(f.count(), 2, "stops after the default 2 failures");
    assert!(t["end"]["detail"]
        .as_str()
        .unwrap()
        .contains("told to fail"));
    // `wait` says it didn't end as planned.
    assert_eq!(f.auto(&["timer", "wait", &id]).status.code(), Some(1));
    // A bare `auto resume` doesn't pick a timer's failed run.
    let out = f.auto(&["resume", "--dry-run"]);
    assert!(!out.status.success());
}

#[test]
fn stop_from_its_folder_needs_no_approval_and_another_folder_does() {
    let f = Fixture::new("stop");
    let id = f.start(&["--delay", "1m", "--max-cost", "1"], &[]);
    // From another folder, without a terminal: refused, with what to type.
    let out = f
        .command_in("other", &["timer", "stop", &id])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("in a terminal of their own"),
        "{}",
        text(&out.stderr)
    );
    // From its own folder: stopped at once.
    let out = f.auto(&["timer", "stop", &id]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let t = f.ended(&id, 10);
    assert_eq!(reason(&t), "stopped");
    assert_eq!(t["stop"]["by"], "folder");
    assert_eq!(f.count(), 0);
}

#[test]
fn stop_now_interrupts_the_run_in_progress() {
    let f = Fixture::new("stop-now");
    let id = f.start(
        &["--every", "1s", "--times", "3", "--max-cost", "1"],
        &[("AUTO_TEST_SLEEP", "30")],
    );
    let until = Instant::now() + Duration::from_secs(10);
    while f.show(&id)["status"] != "running" && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(f.auto(&["timer", "stop", &id, "--now"]).status.success());
    let t = f.ended(&id, 25);
    assert_eq!(reason(&t), "stopped", "{t:#}");
    let run = &t["runs"][0];
    assert_eq!(run["interrupted"], true, "{t:#}");
    assert_eq!(run["ok"], false);
}

#[test]
fn flush_needs_a_person_and_flushed_timers_stay_queryable() {
    let f = Fixture::new("flush");
    let id = f.start(&["--delay", "1m", "--max-cost", "1"], &[]);
    // No terminal (an agent): refused, nothing stopped.
    let out = f.auto(&["timer", "flush"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("auto timer flush` in a terminal"));
    assert_eq!(f.show(&id)["status"], "waiting");
    // An agent inside an auto run may never flush.
    let out = f
        .command_in("work", &["timer", "flush"])
        .env("AUTO_DEPTH", "1")
        .output()
        .unwrap();
    assert!(!out.status.success());
    // (A person's flush is covered in the unit tests and the UI tests;
    // here the timer is stopped and its record queried.)
    assert!(f.auto(&["timer", "stop", &id]).status.success());
    let list: Value = serde_json::from_slice(&f.auto(&["timer", "list", "--json"]).stdout).unwrap();
    assert_eq!(list["timers"][0]["id"], id.as_str());
    assert!(list["flushes"].is_array());
}

#[test]
fn approval_nesting_and_history_rules() {
    let f = Fixture::new("rules");
    // No terminal, no --yes: refused, nothing started.
    let out = f.auto(&["triage", "--delay", "1s", "--max-cost", "1"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("needs approval"));
    // An agent started by auto can't start timers, even with --yes.
    let out = f
        .command_in(
            "work",
            &["triage", "--delay", "1s", "--max-cost", "1", "--yes"],
        )
        .env("AUTO_DEPTH", "1")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("can't start timers"));
    // No cap: refused.
    let out = f.auto(&["triage", "--delay", "1s", "--yes"]);
    assert!(text(&out.stderr).contains("--max-cost"));
    // Timer options without a timer: refused.
    let out = f.auto(&["triage", "--times", "3"]);
    assert!(text(&out.stderr).contains("--times only works with a timer"));
    // The dry run starts nothing.
    let out = f.auto(&[
        "triage",
        "--delay",
        "1s",
        "--max-cost",
        "1",
        "--dry-run",
        "--json",
    ]);
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["kind"], "timer_preview");
    let list: Value = serde_json::from_slice(&f.auto(&["timer", "list", "--json"]).stdout).unwrap();
    assert_eq!(list["timers"].as_array().unwrap().len(), 0);
}

#[test]
fn a_changed_flow_ends_the_timer() {
    let f = Fixture::new("changed");
    let id = f.start(&["--delay", "2s", "--max-cost", "1"], &[]);
    fs::write(
        f.root.join("home/flows/triage.json"),
        r#"{"prompts":["triage"],"files":["a.md"],"autonomy":"full"}"#,
    )
    .unwrap();
    let t = f.ended(&id, 15);
    assert_eq!(reason(&t), "flow_changed", "{t:#}");
    assert!(t["end"]["detail"].as_str().unwrap().contains("triage.json"));
    assert_eq!(f.count(), 0);
}

#[test]
fn a_killed_timer_is_closed_when_read() {
    let f = Fixture::new("killed");
    let id = f.start(&["--delay", "1m", "--max-cost", "1"], &[]);
    let pid = f.show(&id)["pid"].as_u64().unwrap();
    assert!(Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap()
        .success());
    std::thread::sleep(Duration::from_millis(300));
    let t = f.show(&id);
    assert_eq!(reason(&t), "lost", "{t:#}");
}

#[test]
fn agent_cli_arguments_need_a_person_and_go_after_the_runs_own_options() {
    let f = Fixture::new("dashes");
    // --yes isn't enough: arguments for the agent CLI need a terminal.
    let out = f.auto(&[
        "triage",
        "--delay",
        "1s",
        "--max-cost",
        "1",
        "--yes",
        "--",
        "--verbose",
    ]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("a person must confirm"),
        "{}",
        text(&out.stderr)
    );
    // The preview shows them, and where they would go.
    let out = f.auto(&[
        "triage",
        "--delay",
        "1s",
        "--max-cost",
        "1",
        "--dry-run",
        "--json",
        "--",
        "--verbose",
    ]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["needs_person"], true);
    assert_eq!(v["args"], serde_json::json!(["--", "--verbose"]));
    assert!(v["preview"].to_string().contains("--verbose"));
}

#[test]
fn options_before_the_flow_name_reach_the_runs() {
    let f = Fixture::new("before");
    fs::write(f.root.join("work/b.md"), "todo\n").unwrap();
    let out = f
        .command_in(
            "work",
            &[
                "run",
                "-p",
                "b.md",
                "triage",
                "--delay",
                "1s",
                "--max-cost",
                "1",
                "--yes",
                "--json",
            ],
        )
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let id = serde_json::from_slice::<Value>(&out.stdout).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let t = f.ended(&id, 20);
    assert_eq!(t["args"], serde_json::json!(["--path=b.md"]), "{t:#}");
    assert_eq!(reason(&t), "done");
}

#[test]
fn a_run_that_outlives_the_lifetime_is_interrupted() {
    let f = Fixture::new("lifetime");
    let id = f.start(
        &[
            "--every",
            "1s",
            "--times",
            "2",
            "--for",
            "2s",
            "--max-cost",
            "1",
        ],
        &[
            ("AUTO_TEST_SLEEP", "60"),
            ("AUTO_TEST_TIMER_GRACE_MS", "1000"),
        ],
    );
    let t = f.ended(&id, 30);
    assert_eq!(reason(&t), "expired", "{t:#}");
    assert_eq!(t["runs"][0]["interrupted"], true, "{t:#}");
}
#[test]
fn wait_next_ignores_ticks_without_a_run() {
    let f = Fixture::new("next-if");
    let id = f.start(
        &[
            "--every",
            "1s",
            "--times",
            "2",
            "--max-cost",
            "1",
            "--if",
            "test -f GO",
        ],
        &[],
    );
    let mut waiter = f
        .command_in("work", &["timer", "wait", &id, "--next", "--json"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        waiter.try_wait().unwrap().is_none(),
        "a skipped tick woke the waiter"
    );
    fs::write(f.root.join("work/GO"), "").unwrap();
    let out = waiter.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let t: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(t["new_runs"].as_array().unwrap().len(), 1, "{t:#}");
    assert_eq!(t["seen"], 1, "{t:#}");
    assert_eq!(t["timer"]["kind"], "timer");
    assert!(f.auto(&["timer", "stop", &id]).status.success());
}
#[test]
fn wait_next_returns_after_the_run_in_progress() {
    let f = Fixture::new("next");
    let id = f.start(
        &["--every", "1s", "--times", "3", "--max-cost", "1"],
        &[("AUTO_TEST_SLEEP", "2")],
    );
    let out = f.auto(&["timer", "wait", &id, "--next", "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let t: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(t["new_runs"].as_array().unwrap().len(), 1, "{t:#}");
    assert_eq!(t["seen"], 1, "{t:#}");
    assert_eq!(t["timer"]["kind"], "timer");
    // The new run is given once, in `new_runs`.
    assert!(t["timer"].get("last_run").is_none(), "{t:#}");
    assert!(f.auto(&["timer", "stop", &id, "--now"]).status.success());
}

#[test]
fn a_folder_above_the_timer_is_not_its_folder() {
    let f = Fixture::new("above");
    let id = f.start(&["--delay", "1m", "--max-cost", "1"], &[]);
    // The fixture's root holds work/: it is above the timer's folder.
    let mut c = Command::new(env!("CARGO_BIN_EXE_auto"));
    let out = c
        .arg("--home")
        .arg(f.root.join("home"))
        .args(["timer", "stop", &id])
        .current_dir(&f.root)
        .env("AUTO_HISTORY_DIR", f.root.join("history"))
        .env_remove("AUTO_DEPTH")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success(), "stopped from a folder above it");
    assert_eq!(f.show(&id)["status"], "waiting");
}

/// `auto timer status <flow>`: one summary per timer of that flow.
fn status(f: &Fixture, query: &str) -> Value {
    let out = f.auto(&["timer", "status", query, "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn status_by_flow_counts_runs_left_and_time() {
    let f = Fixture::new("status");
    let id = f.start(&["--every", "1s", "--times", "3", "--max-cost", "1"], &[]);
    f.ended(&id, 30);
    let v = status(&f, "triage");
    assert_eq!(v["kind"], "timer_status");
    let s = &v["timers"][0];
    assert_eq!(s["id"], id.as_str());
    let runs = &s["runs"];
    assert_eq!(
        (
            runs["times"].as_u64(),
            runs["done"].as_u64(),
            runs["ok"].as_u64()
        ),
        (Some(3), Some(3), Some(3))
    );
    assert_eq!(
        (runs["failed"].as_u64(), runs["left"].as_u64()),
        (Some(0), Some(0))
    );
    assert_eq!(s["end"]["reason"], "done");
    assert_eq!(s["time"]["expired"], false);
    assert_eq!(s["time"]["left_s"], 0, "an ended timer has no time left");
    // By id works too; an unknown name says so.
    assert_eq!(status(&f, &id)["timers"][0]["id"], id.as_str());
    assert!(!f.auto(&["timer", "status", "nope"]).status.success());
}

#[test]
fn status_counts_runs_that_timed_out() {
    let f = Fixture::new("status-timeout");
    let id = f.start(
        &[
            "--every",
            "1s",
            "--times",
            "3",
            "--max-cost",
            "1",
            "--timeout",
            "1",
        ],
        &[("AUTO_TEST_SLEEP", "5")],
    );
    f.ended(&id, 40);
    let runs = &status(&f, "triage")["timers"][0]["runs"];
    assert_eq!(runs["failed"], 2, "{runs}");
    assert_eq!(runs["timed_out"], 2, "{runs}");
}

#[test]
fn pause_holds_runs_and_resume_goes_on() {
    let f = Fixture::new("pause");
    let id = f.start(
        &[
            "--every",
            "1s",
            "--times",
            "2",
            "--delay",
            "2s",
            "--max-cost",
            "1",
        ],
        &[],
    );
    let out = f.auto(&["timer", "pause", &id, "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let s: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(s["status"], "paused", "{s:#}");
    assert!(s["paused_since"].is_u64());
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(f.count(), 0, "no run while paused, though one came due");
    assert!(f.auto(&["timer", "resume", &id]).status.success());
    let t = f.ended(&id, 20);
    assert_eq!(reason(&t), "done", "{t:#}");
    assert_eq!(f.count(), 2);
    let pauses = t["pauses"].as_array().unwrap();
    assert_eq!(pauses.len(), 1);
    assert!(pauses[0]["resumed_at"].is_u64(), "{t:#}");
    // From a folder that isn't the timer's, without a terminal: refused.
    let g = Fixture::new("pause-other");
    let id = g.start(&["--delay", "1m", "--max-cost", "1"], &[]);
    let out = g
        .command_in("other", &["timer", "pause", &id])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(g.auto(&["timer", "stop", &id]).status.success());
}

#[test]
fn status_says_who_stopped_a_timer() {
    let f = Fixture::new("status-stop");
    let id = f.start(&["--delay", "1m", "--max-cost", "1"], &[]);
    assert!(f.auto(&["timer", "stop", &id]).status.success());
    f.ended(&id, 10);
    let s = &status(&f, "triage")["timers"][0];
    assert_eq!(s["end"]["reason"], "stopped");
    assert_eq!(s["stop"]["by"], "folder");
    assert!(s["stop"]["at"].is_u64());
}

#[test]
fn wait_after_misses_no_run_and_reports_every_failure() {
    let f = Fixture::new("after");
    // Run 1 fails (FAIL exists), later runs pass; failures in a row = 3 so
    // the timer goes on.
    fs::write(f.root.join("work/FAIL"), "").unwrap();
    let id = f.start(
        &[
            "--every",
            "1s",
            "--times",
            "3",
            "--max-failures",
            "3",
            "--max-cost",
            "1",
        ],
        &[],
    );
    let out = f.auto(&["timer", "wait", &id, "--after", "0", "--json"]);
    assert_eq!(out.status.code(), Some(1), "run 1 failed");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let seen = v["seen"].as_u64().unwrap();
    fs::remove_file(f.root.join("work/FAIL")).unwrap();
    // Let every run finish while nobody waits: --after still sees them.
    f.ended(&id, 30);
    let out = f.auto(&["timer", "wait", &id, "--after", &seen.to_string(), "--json"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{v:#}");
    assert_eq!(v["new_runs"].as_array().unwrap().len() as u64, 3 - seen);
    // All seen and the timer ended: exit 3, so a wait loop stops.
    let out = f.auto(&["timer", "wait", &id, "--after", "3"]);
    assert_eq!(out.status.code(), Some(3));
}

#[test]
fn a_last_run_that_passes_in_the_grace_ends_done() {
    let f = Fixture::new("grace-done");
    let id = f.start(
        &["--delay", "1s", "--for", "3s", "--max-cost", "1"],
        &[
            ("AUTO_TEST_SLEEP", "3"),
            ("AUTO_TEST_TIMER_GRACE_MS", "8000"),
        ],
    );
    let t = f.ended(&id, 30);
    assert_eq!(reason(&t), "done", "{t:#}");
    assert_eq!(t["runs"][0]["ok"], true);
}

#[test]
fn a_pause_during_a_check_holds_the_next_run() {
    let f = Fixture::new("pause-probe");
    let id = f.start(
        &[
            "--every",
            "1s",
            "--times",
            "3",
            "--max-cost",
            "1",
            "--if",
            "sleep 2; true",
        ],
        &[],
    );
    std::thread::sleep(Duration::from_millis(500));
    assert!(f.auto(&["timer", "pause", &id]).status.success());
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(f.count(), 0, "no run after the pause");
    let t = f.show(&id);
    assert_eq!(t["status"], "paused");
    // The tick the pause interrupted isn't counted yet…
    assert_eq!(t["ticks"].as_u64().unwrap_or(0), 0, "{t:#}");
    // …and counts once when it runs after the resume.
    assert!(f.auto(&["timer", "resume", &id]).status.success());
    let out = f.auto(&["timer", "wait", &id, "--next", "--timeout", "20"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let t = f.show(&id);
    let runs = t["runs"].as_array().unwrap().len() as u64;
    let skipped = t["skipped"].as_u64().unwrap_or(0);
    assert_eq!(t["ticks"].as_u64().unwrap_or(0), runs + skipped, "{t:#}");
    assert!(f.auto(&["timer", "stop", &id]).status.success());
}

#[test]
fn a_stop_during_a_check_is_not_kept_waiting() {
    let f = Fixture::new("stop-probe");
    // A unique marker, to find the check's process afterwards.
    let marker = format!("leakcheck{}", std::process::id());
    let probe = format!("sleep 29; true # {marker}");
    let id = f.start(
        &[
            "--every",
            "1s",
            "--times",
            "2",
            "--max-cost",
            "1",
            "--if",
            &probe,
        ],
        &[],
    );
    std::thread::sleep(Duration::from_millis(800));
    assert!(f.auto(&["timer", "stop", &id]).status.success());
    let t = f.ended(&id, 10);
    assert_eq!(
        reason(&t),
        "stopped",
        "the stop waited for the check: {t:#}"
    );
    // The check was stopped with the timer, not left running.
    std::thread::sleep(Duration::from_millis(500));
    let left = Command::new("pgrep")
        .args(["-f", &marker])
        .output()
        .unwrap();
    assert!(
        left.stdout.is_empty(),
        "a check outlived its timer: {}",
        text(&left.stdout)
    );
}

#[test]
fn a_check_that_cannot_run_ends_the_timer() {
    let f = Fixture::new("probe-typo");
    let id = f.start(
        &[
            "--every",
            "1s",
            "--times",
            "3",
            "--max-cost",
            "1",
            "--if",
            "sh tools/pendng.sh",
        ],
        &[],
    );
    let t = f.ended(&id, 15);
    // `sh` can't open a script that isn't there: bash exits 127, dash 2
    // ("cannot open").
    assert_eq!(reason(&t), "error", "{t:#}");
    assert!(t["end"]["detail"].as_str().unwrap().contains("can't run"));
    assert!(
        matches!(t["last_probe"]["exit_code"].as_i64(), Some(2 | 127)),
        "{t:#}"
    );
    assert_eq!(f.count(), 0);
}

#[test]
fn the_limit_counts_every_projects_timers_and_says_so() {
    let f = Fixture::new("slots");
    // Four timers from one project, one from another: five in all.
    for _ in 0..4 {
        f.start(&["--delay", "1m", "--max-cost", "1"], &[]);
    }
    let out = f
        .command_in(
            "other",
            &[
                "triage",
                "--delay",
                "1m",
                "--max-cost",
                "1",
                "--yes",
                "--json",
            ],
        )
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    // `slots` says so before anyone hits the limit.
    let list: Value = serde_json::from_slice(&f.auto(&["timer", "list", "--json"]).stdout).unwrap();
    assert_eq!(list["slots"]["active"], 5, "{list:#}");
    assert_eq!(list["slots"]["max_active"], 5);
    assert!(list["slots"]["history_dir"]
        .as_str()
        .unwrap()
        .contains("history"));
    // The sixth is refused, and the refusal says the limit is shared and
    // which timers hold the slots (the other project's included).
    let out = f.auto(&["triage", "--delay", "1m", "--max-cost", "1", "--yes"]);
    assert!(!out.status.success());
    let e = text(&out.stderr);
    assert!(e.contains("all your projects share"), "{e}");
    assert!(e.contains("/other"), "names the other project's timer: {e}");
    assert!(e.contains("auto timer list --all --active"), "{e}");
    // It points an agent at its own timers, never at another project's.
    assert!(e.contains("a timer you started"), "{e}");
    assert!(e.contains("don't stop another project's"), "{e}");
    // Stop them all (from their own folders).
    let all: Value =
        serde_json::from_slice(&f.auto(&["timer", "list", "--all", "--json"]).stdout).unwrap();
    for t in all["timers"].as_array().unwrap() {
        let dir = if t["cwd"].as_str().unwrap().ends_with("other") {
            "other"
        } else {
            "work"
        };
        f.command_in(dir, &["timer", "stop", t["id"].as_str().unwrap()])
            .output()
            .unwrap();
    }
}

#[test]
fn timers_started_at_the_same_moment_respect_the_limit() {
    let f = Fixture::new("race");
    let starts: Vec<_> = (0..8)
        .map(|_| {
            f.command_in(
                "work",
                &[
                    "triage",
                    "--delay",
                    "1m",
                    "--max-cost",
                    "1",
                    "--yes",
                    "--json",
                ],
            )
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
        })
        .collect();
    let started = starts
        .into_iter()
        .map(|c| c.wait_with_output().unwrap().status.success())
        .filter(|ok| *ok)
        .count();
    let list: Value = serde_json::from_slice(&f.auto(&["timer", "list", "--json"]).stdout).unwrap();
    assert_eq!(started, 5, "{list:#}");
    assert_eq!(list["slots"]["active"], 5);
    for t in list["timers"].as_array().unwrap() {
        f.auto(&["timer", "stop", t["id"].as_str().unwrap()]);
    }
}

#[test]
fn a_timer_ends_when_its_cap_is_spent() {
    let f = Fixture::new("costcap");
    // A stand-in for Claude Code, which reports what each run cost.
    let claude = f.root.join("claude.sh");
    let result = r#"{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"s1","total_cost_usd":0.4}"#;
    fs::write(
        &claude,
        format!("#!/bin/sh\ncat > /dev/null\necho '{result}'\n"),
    )
    .unwrap();
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        f.root.join("home/auto.config.json"),
        format!(
            r#"{{"default_brand":"claude","brands":{{"claude":{{"binary":"{}"}}}}}}"#,
            claude.display()
        ),
    )
    .unwrap();
    let id = f.start(&["--every", "1s", "--times", "5", "--max-cost", "1"], &[]);
    let t = f.ended(&id, 60);
    assert_eq!(reason(&t), "cost", "{t:#}");
    assert_eq!(t["runs"].as_array().unwrap().len(), 3, "{t:#}");
    assert!(t["spent"].as_f64().unwrap() >= 1.0, "{t:#}");
    // Every run reported its cost: the spend leaves nothing out.
    assert_ne!(t["cost_partial"], true, "{t:#}");
}

#[test]
fn the_dry_run_says_when_the_count_cannot_fit_and_how_full_the_slots_are() {
    let f = Fixture::new("fit");
    // 6 runs 1s apart need 5s at least; a lifetime of 3s holds 3 of them.
    let out = f.auto(&[
        "triage",
        "--every",
        "1s",
        "--times",
        "6",
        "--for",
        "3s",
        "--max-cost",
        "1",
        "--dry-run",
        "--json",
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["kind"], "timer_preview");
    let warnings = v["warnings"].to_string();
    assert!(
        warnings.contains("at most 3 of its 6 runs fit"),
        "{warnings}"
    );
    // The slots, as data: an agent needs no second call to see them.
    assert_eq!(v["slots"]["active"], 0, "{v:#}");
    assert_eq!(v["slots"]["max_active"], 5, "{v:#}");
    // A count that fits says nothing.
    let out = f.auto(&[
        "triage",
        "--every",
        "1s",
        "--times",
        "3",
        "--max-cost",
        "1",
        "--dry-run",
        "--json",
    ]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(!v["warnings"].to_string().contains("runs fit"), "{v:#}");
}
