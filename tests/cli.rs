//! The command line as people and agents meet it, end to end: the real
//! binary, a stand-in agent (a shell script), a history folder of its own
//! and a fake `$HOME`, so nothing touches the user's own auto.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A stand-in agent: logs every prompt, writes "ok" into its target.
const AGENT: &str = r#"#!/bin/sh
prompt=$(cat)
printf '%s\n=====\n' "$prompt" >> "$AUTO_TEST_LOG"
target=$(printf '%s' "$prompt" | grep -o '/[^ ]*\.md' | head -n 1)
[ -n "$target" ] && echo ok > "$target"
echo "edited $target"
"#;

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!("auto-cli-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["home/flows", "home/prompts", "work", "history", "user"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        let agent = root.join("agent.sh");
        fs::write(&agent, AGENT).unwrap();
        fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(
            root.join("home/auto.config.json"),
            format!(
                r#"{{"default_brand":"fake","include_user_home":false,"custom_brands":[{{"id":"fake","binary":"{}","args":[]}}]}}"#,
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
        fs::write(
            root.join("home/flows/picky.json"),
            r#"{"prompts":["fix"],"check":"case {{path}} in *b.md) exit 1;; esac"}"#,
        )
        .unwrap();
        for f in ["a.md", "b.md", "c.md"] {
            fs::write(root.join("work").join(f), "todo\n").unwrap();
        }
        Fixture { root }
    }

    /// `auto` with nothing set but what the test gives: a fake `$HOME`
    /// (so `~/.auto` is the fixture's), its own history, no colour.
    fn bare(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_auto"));
        c.current_dir(self.root.join("work"))
            .env("HOME", self.root.join("user"))
            .env("AUTO_HISTORY_DIR", self.root.join("history"))
            .env("AUTO_TEST_LOG", self.root.join("prompts.log"))
            .env_remove("AUTO_HOME")
            .env_remove("AUTO_DEPTH")
            .env("NO_COLOR", "1");
        c
    }

    /// `auto --home <fixture home> …`.
    fn auto(&self, args: &[&str]) -> Output {
        self.bare()
            .arg("--home")
            .arg(self.root.join("home"))
            .args(args)
            .output()
            .unwrap()
    }

    fn user_home(&self) -> PathBuf {
        self.root.join("user/.auto")
    }

    fn records(&self) -> usize {
        fs::read_dir(self.root.join("history"))
            .map(|d| {
                d.flatten()
                    .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                    .count()
            })
            .unwrap_or(0)
    }

    fn prompts(&self) -> usize {
        fs::read_to_string(self.root.join("prompts.log"))
            .unwrap_or_default()
            .matches("=====")
            .count()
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

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn json_never_creates_the_personal_home_and_the_welcome_goes_to_stderr() {
    let f = Fixture::new("welcome");
    let home = f.user_home();
    let home_arg = home.display().to_string();
    // An agent's first call: pure JSON, and no ~/.auto as a side effect.
    let out = f
        .bare()
        .args(["--home", &home_arg, "list", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(json(&out)["kind"], "catalog");
    assert!(!home.exists());
    // Read-only commands don't create it either.
    let out = f
        .bare()
        .args(["--home", &home_arg, "config", "path"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(!home.exists());
    // A person's `auto list` does, and says so on stderr.
    let out = f
        .bare()
        .args(["--home", &home_arg, "list"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(home.join("auto.config.json").is_file());
    assert!(stderr(&out).contains("welcome!"));
    assert!(!stdout(&out).contains("welcome!"));
}

#[test]
fn home_after_the_flow_name_is_used_before_anything_is_created() {
    let f = Fixture::new("trailing-home");
    let home = f.root.join("home").display().to_string();
    let out = f
        .bare()
        .args(["fix", "--home", &home, "-p", "a.md", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(json(&out)["kind"], "dry_run");
    assert!(!f.user_home().exists(), "~/.auto was created");
}

#[test]
fn errors_with_json_are_one_error_object_on_stdout() {
    let f = Fixture::new("json-errors");
    let out = f.auto(&["show", "nope", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v = json(&out);
    assert_eq!(v["kind"], "error");
    assert_eq!(v["exit"], 1);
    assert!(v["error"]
        .as_str()
        .unwrap()
        .contains("no flow named 'nope'"));
    assert!(v["hint"].as_str().unwrap().contains("auto list"));
    // Usage errors keep exit 2, and say so in JSON too.
    let out = f.auto(&["fix", "--bogus", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let v = json(&out);
    assert_eq!(v["kind"], "error");
    assert_eq!(v["exit"], 2);
    // A failed run prints its report only, never a second document.
    let out = f.auto(&["picky", "-p", "b.md", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out)["kind"], "flow");
}

#[test]
fn a_resume_dry_run_gives_json() {
    let f = Fixture::new("resume-dry");
    let out = f.auto(&["picky", "-p", "*.md", "--each", "--json"]);
    assert!(!out.status.success());
    let id = json(&out)["id"].as_str().unwrap().to_string();
    let before = f.prompts();
    let out = f.auto(&["resume", &id, "--dry-run", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let v = json(&out);
    assert_eq!(v["kind"], "resume_dry_run");
    assert_eq!(v["resumes"], "flow");
    assert_eq!(v["id"], id.as_str());
    assert_eq!(v["kept"].as_array().unwrap().len(), 2);
    let redo = v["redo"].as_array().unwrap();
    assert_eq!(redo.len(), 1);
    assert!(redo[0]["targets"][0].as_str().unwrap().ends_with("b.md"));
    assert!(redo[0]["previous"].as_str().unwrap().contains(&id));
    assert_eq!(v["plan"]["kind"], "dry_run");
    assert_eq!(f.prompts(), before, "a dry run started an agent");

    // A chain: link 2 breaks; the dry run starts there and keeps link 1.
    let out = f.auto(&["fix", "--then", "picky", "-p", "b.md", "--json"]);
    assert!(!out.status.success());
    let chain = json(&out)["id"].as_str().unwrap().to_string();
    let before = f.prompts();
    let out = f.auto(&["resume", &chain, "--dry-run", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let v = json(&out);
    assert_eq!(v["kind"], "resume_dry_run");
    assert_eq!(v["resumes"], "chain");
    assert_eq!(v["from_link"], 2);
    assert_eq!(v["kept_links"], 1);
    assert_eq!(v["plan"]["kind"], "dry_run_chain");
    assert!(v["plan"]["links"][0].is_null());
    assert_eq!(f.prompts(), before, "a dry run started an agent");
}

#[test]
fn a_flow_file_that_does_not_parse_says_why() {
    let f = Fixture::new("broken");
    fs::write(
        f.root.join("home/flows/broken.json"),
        r#"{"prompts": ["fix"], "check": }"#,
    )
    .unwrap();
    for args in [&["show", "broken"][..], &["broken", "-p", "a.md"][..]] {
        let out = f.auto(args);
        assert!(!out.status.success());
        let err = stderr(&out);
        assert!(err.contains("flow 'broken' can't be loaded"), "{err}");
        assert!(!err.contains("no flow named"), "{err}");
    }
}

#[test]
fn command_names_are_refused_as_flow_names() {
    let f = Fixture::new("reserved");
    for name in ["timer", "ls", "runs"] {
        let out = f.auto(&["new", name]);
        assert!(!out.status.success(), "{name} was accepted");
        assert!(
            stderr(&out).contains("is an auto command"),
            "{}",
            stderr(&out)
        );
    }
    assert!(!f.root.join("home/flows/timer.json").exists());
    let out = f.auto(&["create", "a flow", "--name", "list", "--yes"]);
    assert!(stderr(&out).contains("is an auto command"));
    assert_eq!(f.prompts(), 0, "the agent drafted anyway");
}

#[test]
fn create_without_a_terminal_refuses_before_the_agent_drafts() {
    let f = Fixture::new("create");
    let out = f.auto(&["create", "turn notes into action items"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("--yes"), "{}", stderr(&out));
    assert_eq!(f.prompts(), 0, "the agent was paid to draft");
}

#[test]
fn runs_lists_the_history() {
    let f = Fixture::new("runs");
    let out = f.auto(&["fix", "-p", "a.md", "--json", "--tag", "nightly"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let ok_id = json(&out)["id"].as_str().unwrap().to_string();
    let out = f.auto(&["picky", "-p", "b.md", "--json"]);
    let bad_id = json(&out)["id"].as_str().unwrap().to_string();

    let out = f.auto(&["runs", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let v = json(&out);
    assert_eq!(v["kind"], "runs");
    let ids: Vec<&str> = v["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [bad_id.as_str(), ok_id.as_str()]);
    assert_eq!(v["runs"][0]["resume"], format!("auto resume {bad_id}"));

    let out = f.auto(&["runs", "--json", "--status", "done", "--here"]);
    let v = json(&out);
    assert_eq!(v["runs"].as_array().unwrap().len(), 1);
    assert_eq!(v["runs"][0]["id"], ok_id.as_str());
    let out = f.auto(&["runs", "--json", "--limit", "1"]);
    assert_eq!(json(&out)["runs"].as_array().unwrap().len(), 1);
    // By tag, by flow.
    let only = |args: &[&str]| -> Vec<String> {
        let v = json(&f.auto(&[&["runs", "--json"], args].concat()));
        let runs = v["runs"].as_array().unwrap().iter();
        runs.map(|r| r["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(only(&["--tag", "nightly"]), [ok_id.as_str()]);
    assert_eq!(only(&["--flow", "picky"]), [bad_id.as_str()]);
    assert!(only(&["--flow", "picky", "--tag", "nightly"]).is_empty());
    // The resume hint points at it.
    let out = f.auto(&["resume", "zzz"]);
    assert!(stderr(&out).contains("auto runs"), "{}", stderr(&out));
}

#[test]
fn mistakes_on_the_command_line_get_a_hint_and_record_no_run() {
    let f = Fixture::new("hints");
    // A command typed wrong.
    let out = f.auto(&["lsit"]);
    assert!(
        stderr(&out).contains("did you mean `auto list`"),
        "{}",
        stderr(&out)
    );
    // A target without -p.
    let out = f.auto(&["fix", "a.md"]);
    assert!(
        stderr(&out).contains("auto fix -p a.md"),
        "{}",
        stderr(&out)
    );
    // An unquoted note.
    let out = f.auto(&["note", "hello", "world"]);
    assert!(stderr(&out).contains("quote the note"), "{}", stderr(&out));
    // A glob that matches nothing: said so, and no failed run recorded.
    let out = f.auto(&["fix", "-p", "nothere/*.md", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(json(&out)["error"]
        .as_str()
        .unwrap()
        .contains("matched no files"));
    let out = f.auto(&["fix"]);
    assert!(stderr(&out).contains("needs a target"), "{}", stderr(&out));
    // `--batch` for a prompt that names one file, and `--each` with no
    // targets (a flow whose prompt needs none): refused before recording.
    let out = f.auto(&["fix", "-p", "*.md", "--batch", "2", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(json(&out)["error"]
        .as_str()
        .unwrap()
        .contains("--batch gives each agent several files, but the prompt 'fix' of flow 'fix'"));
    fs::write(f.root.join("home/prompts/hi.md"), "Say hi").unwrap();
    fs::write(f.root.join("home/flows/hi.json"), r#"{"prompts":["hi"]}"#).unwrap();
    let out = f.auto(&["hi", "--each"]);
    assert!(
        stderr(&out).contains("--each needs targets"),
        "{}",
        stderr(&out)
    );
    assert_eq!(
        f.records(),
        0,
        "a command-line mistake was recorded as a run"
    );
    assert_eq!(f.prompts(), 0);
    // Options that do nothing are said to.
    let out = f.auto(&[
        "fix",
        "-p",
        "a.md",
        "-j",
        "4",
        "--raise-cost",
        "2",
        "--dry-run",
    ]);
    assert!(
        stderr(&out).contains("--jobs does nothing"),
        "{}",
        stderr(&out)
    );
    assert!(stderr(&out).contains("--raise-cost does nothing"));
    // A time limit of 0 would stop every step at once.
    let out = f.auto(&["fix", "-p", "a.md", "--timeout", "0"]);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    let out = f.auto(&["fix", "-p", "a.md", "--times", "3"]);
    assert!(stderr(&out).contains("--times only works with a timer"));
}

#[test]
fn a_captured_run_says_its_plan_s_warnings_once_and_reports_them() {
    let f = Fixture::new("plan-warnings");
    fs::write(
        f.root.join("home/prompts/typo.md"),
        "Fix {{path}} in {{styel}}",
    )
    .unwrap();
    fs::write(
        f.root.join("home/flows/typo.json"),
        r#"{"prompts":["typo"],"check":"true"}"#,
    )
    .unwrap();
    let unfilled = "prompt 'typo' uses {{styel}} but no value was given";
    // An agent reading stdout: the run is captured, not streamed.
    let out = f.auto(&["typo", "-p", "a.md", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report = json(&out);
    let warnings = report["warnings"]
        .as_array()
        .unwrap_or_else(|| panic!("{report}"));
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().unwrap().contains(unfilled)),
        "{report}"
    );
    assert_eq!(
        stderr(&out).matches(unfilled).count(),
        1,
        "{}",
        stderr(&out)
    );
    // Several units: still said once for the run, as is a cost-cap gap.
    let out = f.auto(&["typo", "-p", "*.md", "--each", "--max-cost", "1"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let err = stderr(&out);
    assert_eq!(err.matches(unfilled).count(), 1, "{err}");
    assert_eq!(
        err.matches("--max-cost can't count fake's steps").count(),
        1,
        "{err}"
    );
}

#[test]
fn commands_that_would_wait_for_a_person_refuse_without_a_terminal() {
    let f = Fixture::new("no-terminal");
    let out = f.auto(&["dashboard", "--no-open"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("--background"), "{}", stderr(&out));
    let out = f.auto(&["config", "reset"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("--yes"));
    assert!(stdout(&out).is_empty(), "a prompt went to stdout");
}

#[test]
fn json_kinds_and_parseable_outputs() {
    let f = Fixture::new("kinds");
    let out = f.auto(&["config", "show"]);
    assert!(out.status.success());
    assert_eq!(json(&out)["default_brand"], "fake");
    let packet = f.root.join("packet.json");
    fs::write(&packet, r#"{"claims": []}"#).unwrap();
    let out = f.auto(&["kat", "check", packet.to_str().unwrap(), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v = json(&out);
    assert_eq!(v["kind"], "kat_check");
    assert_eq!(v["verdict"], "refused");
    let out = f.auto(&["show", "fix", "--json"]);
    assert_eq!(json(&out)["command"], "auto fix --path <file>");
    let out = f.auto(&["scan", "--json"]);
    let v = json(&out);
    assert_eq!(v["kind"], "scan");
    let fake = v["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == "fake");
    assert_eq!(
        fake.map(|a| (a["found"].clone(), a["default"].clone())),
        Some((true.into(), true.into()))
    );
}

#[test]
fn handover_ids_are_taken_positionally_or_with_id() {
    let f = Fixture::new("handover-ids");
    for args in [
        &["handover", "cancel", "--id", "nope"][..],
        &["handover", "cancel", "nope"][..],
        &["handover", "status", "nope"][..],
        &["handover", "next", "nope"][..],
    ] {
        let out = f.auto(args);
        // Parsed (exit 2 would be a usage error); the handover just isn't there.
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
    }
}

#[test]
fn a_home_that_does_not_exist_is_warned_about() {
    let f = Fixture::new("missing-home");
    let missing = f.root.join("typo").display().to_string();
    let out = f
        .bare()
        .args(["--home", &missing, "list", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(stderr(&out).contains("does not exist"), "{}", stderr(&out));
    assert!(!Path::new(&missing).exists());
}

#[test]
fn a_dry_run_splits_and_refuses_like_the_run() {
    let f = Fixture::new("dry-units");
    // --each: as many runs as files, the first one's own prompt and check.
    let out = f.auto(&["fix", "-p", "*.md", "--each", "--dry-run", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    // Compact for a program reading a pipe.
    assert_eq!(stdout(&out).trim_end().lines().count(), 1);
    let v = json(&out);
    assert_eq!(v["units"], 3);
    assert_eq!(v["targets"].as_array().unwrap().len(), 1);
    assert!(v["checks"][0].as_str().unwrap().ends_with("a.md'"), "{v}");
    let prompt = v["steps"][0]["prompt"].as_str().unwrap();
    assert!(
        prompt.contains("a.md") && !prompt.contains("b.md"),
        "{prompt}"
    );
    let out = f.auto(&["fix", "-p", "*.md", "--each", "--dry-run"]);
    assert!(
        stdout(&out).contains("3 runs one per file (--each)"),
        "{}",
        stdout(&out)
    );
    // --batch on a flow whose prompt names one file: refused, as the run is.
    let out = f.auto(&["fix", "-p", "*.md", "--batch", "2", "--dry-run"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("--batch gives each agent several files"),
        "{}",
        stderr(&out)
    );
    // Several files for a prompt that names one, without --each: warned.
    let out = f.auto(&["fix", "-p", "*.md", "--dry-run", "--json"]);
    let v = json(&out);
    assert_eq!(v["units"], 1);
    assert!(v["batch"].is_null());
    let warned = |w: &serde_json::Value| w.as_str().unwrap().contains("add --each");
    assert!(v["warnings"].as_array().unwrap().iter().any(warned), "{v}");
    assert_eq!((f.prompts(), f.records()), (0, 0));
    // The real run warns too.
    let out = f.auto(&["fix", "-p", "*.md"]);
    assert!(stderr(&out).contains("add --each"), "{}", stderr(&out));
}

#[test]
fn compare_has_a_dry_run_and_a_cost_cap() {
    let f = Fixture::new("compare-cap");
    let agent = f.root.join("agent.sh");
    fs::write(
        f.root.join("home/auto.config.json"),
        format!(
            r#"{{"default_brand":"fake","include_user_home":false,"custom_brands":[{{"id":"fake","binary":"{0}","args":[]}},{{"id":"fake2","binary":"{0}","args":[]}}]}}"#,
            agent.display()
        ),
    )
    .unwrap();
    let out = f.auto(&[
        "compare",
        "fix",
        "-b",
        "fake,fake2",
        "-p",
        "a.md",
        "--dry-run",
        "--json",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    let v = json(&out);
    assert_eq!(v["kind"], "compare_dry_run");
    assert_eq!(v["plans"].as_array().unwrap().len(), 2);
    assert_eq!(v["plans"][1]["brand"], "fake2");
    assert_eq!((f.prompts(), f.records()), (0, 0));
    assert!(!f.root.join("work/auto-compare").exists());
    // A real comparison counts its cost against the cap (these agents
    // report none, which auto says rather than pretend).
    let out = f.auto(&[
        "compare",
        "fix",
        "-b",
        "fake,fake2",
        "-p",
        "a.md",
        "--max-cost",
        "1",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("--max-cost can't count"),
        "{}",
        stderr(&out)
    );
    assert_eq!(f.prompts(), 2);
}
