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
fn a_recheck_handles_a_long_check_output_like_a_run_does() {
    let f = Fixture::new("recheck-log");
    fs::write(
        f.root.join("home/flows/long.json"),
        r#"{"prompts":["fix"],"check":"grep -q ok {{path}} || { echo 'error: not ok'; seq 1 3000; exit 1; }"}"#,
    )
    .unwrap();
    let logs = f.root.join("work/.auto-logs");
    let out = f.auto(&["long", "-p", "bad.md", "--json"]);
    assert!(!out.status.success());
    let id = json(&out)["id"].as_str().unwrap().to_string();
    assert!(logs.join("long-1.log").exists(), "the run saved its output");

    // Not fixed: the recheck's own long output is saved, and named.
    let out = f.auto(&["resume", &id, "--recheck", "--json"]);
    assert!(!out.status.success());
    let report = json(&out);
    let check = &report["units"][0]["attempts"][0]["check"];
    let log = check["log"].as_str().unwrap_or_else(|| panic!("{report}"));
    assert!(log.ends_with("long-1.log"), "{log}");

    // Fixed by hand: the recheck passes, and the old output is gone.
    fs::write(f.root.join("work/bad.md"), "ok\n").unwrap();
    let next = report["id"].as_str().unwrap().to_string();
    let out = f.auto(&["resume", &next, "--recheck", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!logs.exists(), "the stale check output was left behind");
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

/// A stand-in agent that, while `hold` exists, says it started (its pid in
/// `hold.pid`) and waits, so the test can kill auto under it; otherwise it
/// writes "ok" into its target.
const SLOW: &str = r#"#!/bin/sh
cat > /dev/null
if [ -e "$AUTO_TEST_HOLD" ]; then
  echo $$ > "$AUTO_TEST_HOLD.pid"
  exec sleep 30
fi
echo ok > "$AUTO_TARGETS"
"#;

impl Fixture {
    /// Add the `slow` agent, a flow `gen` that uses it, and a chain
    /// `pipeline` of `gen` then `fix`.
    fn with_slow_agent(self) -> Fixture {
        let slow = self.root.join("slow.sh");
        fs::write(&slow, SLOW).unwrap();
        fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(
            self.root.join("home/auto.config.json"),
            format!(
                r#"{{"default_brand":"fake","custom_brands":[{{"id":"fake","binary":"{}","args":[]}},{{"id":"slow","binary":"{}","args":[]}}]}}"#,
                self.root.join("agent.sh").display(),
                slow.display()
            ),
        )
        .unwrap();
        fs::write(
            self.root.join("home/flows/gen.json"),
            r#"{"prompts":["fix"],"brand":"slow","check":"grep -q ok {{path}}"}"#,
        )
        .unwrap();
        fs::write(
            self.root.join("home/flows/pipeline.json"),
            r#"{"chain":["gen","fix"]}"#,
        )
        .unwrap();
        self
    }

    /// Start `auto <args>`, wait until its agent is working and `ready`
    /// holds for its records, then kill auto and its agent (as a closed
    /// terminal or a crash would). Returns the killed run's id.
    fn kill_during(&self, args: &[&str], ready: impl Fn(&serde_json::Value) -> bool) -> String {
        let hold = self.root.join("hold");
        fs::write(&hold, "").unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_auto"))
            .arg("--home")
            .arg(self.root.join("home"))
            .args(args)
            .current_dir(self.root.join("work"))
            .env("AUTO_HISTORY_DIR", self.root.join("history"))
            .env("AUTO_TEST_LOG", self.root.join("prompts.log"))
            .env("AUTO_TEST_HOLD", &hold)
            .env_remove("AUTO_DEPTH")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid_file = self.root.join("hold.pid");
        let mut found = None;
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if !pid_file.exists() {
                continue;
            }
            found = fs::read_dir(self.root.join("history"))
                .unwrap()
                .filter_map(|e| fs::read_to_string(e.unwrap().path()).ok())
                .filter_map(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .find(|r| r["parent"].is_null() && ready(r));
            if found.is_some() {
                break;
            }
        }
        child.kill().unwrap();
        child.wait().unwrap();
        if let Ok(pid) = fs::read_to_string(&pid_file) {
            let _ = Command::new("kill").args(["-9", pid.trim()]).status();
        }
        fs::remove_file(&hold).unwrap();
        let record = found.expect("the run got as far as its agent");
        assert_eq!(record["status"], "running", "killed, not finished");
        record["id"].as_str().unwrap().to_string()
    }
}

#[test]
fn a_chain_killed_during_its_first_link_can_be_resumed() {
    let f = Fixture::new("killed-chain").with_slow_agent();
    fs::write(f.root.join("work/in.md"), "todo\n").unwrap();
    let id = f.kill_during(&["pipeline", "-p", "in.md"], |r| {
        r["kind"] == "chain" && r["chain"][0]["run_id"].is_string()
    });
    let out = f.auto(&["resume", &id, "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report = json(&out);
    assert_eq!(report["ok"], true, "{report}");
    assert_eq!(f.file("in.md"), "ok\n");
}

#[test]
fn a_flow_run_killed_during_its_first_unit_can_be_resumed() {
    let f = Fixture::new("killed-flow").with_slow_agent();
    fs::write(f.root.join("work/in.md"), "todo\n").unwrap();
    let id = f.kill_during(&["gen", "-p", "in.md"], |r| {
        r["kind"] == "flow" && !r["current"].as_array().is_none_or(Vec::is_empty)
    });
    let out = f.auto(&["resume", &id, "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(json(&out)["totals"]["ok"], 1);
    assert_eq!(f.file("in.md"), "ok\n");
}

#[test]
fn a_bare_resume_never_picks_a_run_from_another_folder() {
    let f = Fixture::new("elsewhere");
    let id = failed_run(&f);
    let empty = f.root.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_auto"))
        .arg("--home")
        .arg(f.root.join("home"))
        .arg("resume")
        .current_dir(&empty)
        .env("AUTO_HISTORY_DIR", f.root.join("history"))
        .env("AUTO_TEST_LOG", f.root.join("prompts.log"))
        .env_remove("AUTO_DEPTH")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(err.contains("resumed only by their id"), "{err}");
    assert!(err.contains(&format!("auto resume {id}")), "{err}");
    assert_eq!(f.prompts().len(), 3, "no agent ran");
}

#[test]
fn a_run_where_no_agent_started_is_not_offered_a_resume() {
    let f = Fixture::new("nothing-ran");
    // The flow's prompt uses {{path}}, and no target is given.
    // Refused before the run starts (since 0.5.2): an error, not a run.
    let out = f.auto(&["fix", "--json"]);
    assert!(!out.status.success());
    let report = json(&out);
    assert_eq!(report["kind"], "error", "{report}");
    assert!(report.get("resume").is_none(), "{report}");
    let out = f.auto(&["fix"]);
    let err = stderr(&out);
    assert!(err.contains("needs a target"), "{err}");
    assert!(!err.contains("auto resume"), "{err}");
    assert!(f.prompts().is_empty());
    assert_eq!(
        fs::read_dir(f.root.join("history")).unwrap().count(),
        0,
        "nothing ran, so nothing is recorded"
    );
}

/// Make the stand-in Claude Code (a session id in a JSON result) and the
/// flow its: `--continue` reopens only the conversations of agents that can.
fn as_claude(f: &Fixture) {
    let agent = f.root.join("agent.sh");
    let script = AGENT.replace(
        "echo \"edited $target\"",
        r#"printf '{"type":"result","is_error":false,"result":"edited","session_id":"sess-%s"}\n' "$(basename "$target")""#,
    );
    fs::write(&agent, script).unwrap();
    fs::write(
        f.root.join("home/auto.config.json"),
        format!(
            r#"{{"default_brand":"claude","brands":{{"claude":{{"binary":"{}"}}}}}}"#,
            agent.display()
        ),
    )
    .unwrap();
}

#[test]
fn a_continued_unit_is_sent_only_what_went_wrong_and_the_note() {
    let f = Fixture::new("continue");
    as_claude(&f);
    let id = failed_run(&f);
    let out = f.auto(&[
        "resume",
        &id,
        "--continue",
        "--note",
        "use the fixture",
        "--json",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(json(&out)["totals"]["ok"], 3);
    let prompts = f.prompts();
    assert_eq!(prompts.len(), 4, "one more agent run");
    let again = &prompts[3];
    // Back in its own conversation: the failure and the note, not the task.
    assert!(
        again.starts_with("# The previous attempt failed"),
        "{again}"
    );
    assert!(again.contains("grep -q ok"), "the failed check: {again}");
    assert!(again.contains("When resuming: use the fixture"), "{again}");
    assert!(
        !again.contains("Fix /"),
        "no second copy of the task: {again}"
    );
}

#[test]
fn a_recheck_never_passes_a_unit_no_agent_worked_on() {
    let f = Fixture::new("recheck-unstarted");
    // A check that passes on the files as they are: only an agent's work
    // can make the units done.
    fs::write(
        f.root.join("home/flows/touch.json"),
        r#"{"prompts":["fix"],"check":"test -f {{path}}"}"#,
    )
    .unwrap();
    let work = f.root.join("work");
    let path = |n: &str| work.join(n).display().to_string();
    let id = "20261224-120000-0000001-abcd";
    let record = serde_json::json!({
        "id": id, "kind": "flow", "flow": "touch", "status": "interrupted",
        "cwd": work.display().to_string(),
        "home": f.root.join("home").display().to_string(),
        "meta": { "each": true },
        "planned": [[path("a.md")], [path("bad.md")], [path("c.md")]],
        "units_total": 3,
        "units": [
            { "index": 0, "targets": [path("a.md")], "ok": true, "brand": "fake",
              "attempts": [{ "brand": "fake", "attempt": 1, "ok": true,
                             "steps": [{ "label": "fix", "ok": true }] }] },
            { "index": 1, "targets": [path("bad.md")], "ok": false, "brand": "fake",
              "attempts": [{ "brand": "fake", "attempt": 1, "ok": false,
                             "error": "'fake' is not installed", "steps": [] }] }
        ],
        "current": [{ "index": 2, "label": "c.md", "started_at": 5, "attempt": 1 }]
    });
    fs::write(
        f.root.join("history").join(format!("{id}.json")),
        record.to_string(),
    )
    .unwrap();
    let out = f.auto(&["resume", id, "--recheck", "--json"]);
    assert!(!out.status.success(), "{}", stderr(&out));
    let report = json(&out);
    assert_eq!(report["totals"]["ok"], 1, "{report}");
    for i in [1, 2] {
        let reason = report["units"][i]["reason"].as_str().unwrap_or_default();
        assert!(reason.contains("nothing to recheck"), "{report}");
    }
    assert!(f.prompts().is_empty(), "no agent ran");
}

#[test]
fn json_says_why_continue_starts_fresh() {
    // A custom agent can't reopen a conversation: every unit starts fresh,
    // and the JSON says so (the terminal's warnings are not shown there).
    let f = Fixture::new("continue-json");
    let id = failed_run(&f);
    let dry = f.auto(&["resume", &id, "--continue", "--dry-run", "--json"]);
    assert!(dry.status.success(), "{}", stderr(&dry));
    let plan = json(&dry);
    assert_eq!(plan["redo"][0]["conversation"], serde_json::Value::Null);
    let warning = plan["warnings"][0].as_str().unwrap_or_default();
    assert!(warning.contains("can't reopen a conversation"), "{plan}");
    let out = f.auto(&["resume", &id, "--continue", "--json"]);
    let report = json(&out);
    assert!(
        report["warnings"][0]
            .as_str()
            .is_some_and(|w| w.contains("can't reopen")),
        "{report}"
    );
    // The terminal says how many really continue.
    let f = Fixture::new("continue-intro");
    let id = failed_run(&f);
    let dry = f.auto(&["resume", &id, "--continue", "--dry-run"]);
    let err = stderr(&dry);
    assert!(
        err.contains("1 to run again (0 in their own conversations)"),
        "{err}"
    );
}
