//! The run engine end to end: the real binary, stand-in agents (shell
//! scripts) and a history folder of its own.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    /// A home with a prompt `hi` ("Say hi") and an empty
    /// `work` folder; `config` is the home's auto.config.json.
    fn new(name: &str, config: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!("auto-engine-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["home/flows", "home/prompts", "work", "history"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        let config = config.replace("ROOT", &root.display().to_string());
        fs::write(root.join("home/auto.config.json"), config).unwrap();
        fs::write(root.join("home/prompts/hi.md"), "Say hi").unwrap();
        Fixture { root }
    }

    fn script(&self, rel: &str, body: &str) -> PathBuf {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn flow(&self, name: &str, json: &str) {
        let json = json.replace("ROOT", &self.root.display().to_string());
        fs::write(self.root.join(format!("home/flows/{name}.json")), json).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_auto"));
        cmd.arg("--home")
            .arg(self.root.join("home"))
            .args(args)
            .current_dir(self.root.join("work"))
            .env("AUTO_HISTORY_DIR", self.root.join("history"))
            .env("AUTO_TEST_ROOT", &self.root)
            .env_remove("AUTO_DEPTH")
            .env("NO_COLOR", "1");
        cmd
    }

    fn auto(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Whether process `pid` still runs (a zombie counts as gone).
fn alive(pid: &str) -> bool {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    !stat.trim().is_empty() && !stat.trim().starts_with('Z')
}

#[test]
fn a_relative_agent_path_works_in_a_flow_with_its_own_work_folder() {
    let f = Fixture::new(
        "relbin",
        r#"{"default_brand":"fake","custom_brands":[{"id":"fake","binary":"./bin/agent.sh","args":[]}]}"#,
    );
    // `./bin/agent.sh` is relative to where auto runs (`work`), not to the
    // flow's work folder.
    f.script("work/bin/agent.sh", "cat > /dev/null; echo hello");
    fs::create_dir_all(f.root.join("elsewhere")).unwrap();
    f.flow("hi", r#"{"prompts":["hi"],"workdir":"ROOT/elsewhere"}"#);
    let out = f.auto(&["hi", "--json"]);
    let report = json(&out);
    assert_eq!(report["ok"], true, "{report}");
}

#[test]
fn an_agent_that_cannot_start_is_not_retried_and_the_fallback_takes_over() {
    let f = Fixture::new(
        "nostart",
        r#"{"default_brand":"broken","custom_brands":[
            {"id":"broken","binary":"ROOT/broken.sh","args":[]},
            {"id":"good","binary":"/bin/cat","args":[]}]}"#,
    );
    // Executable, but its interpreter doesn't exist: the spawn fails.
    fs::write(f.root.join("broken.sh"), "#!/no/such/interpreter\n").unwrap();
    fs::set_permissions(f.root.join("broken.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    f.flow(
        "hi",
        r#"{"prompts":["hi"],"retries":2,"fallback":["good"]}"#,
    );
    let started = Instant::now();
    let out = f.auto(&["hi", "--json"]);
    let report = json(&out);
    assert_eq!(report["ok"], true, "{report}");
    let attempts = report["units"][0]["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 2, "{report}");
    assert_eq!(attempts[0]["brand"], "broken");
    assert!(attempts[0]["steps"][0]["error"]
        .as_str()
        .unwrap()
        .starts_with("could not start the agent:"));
    assert_eq!(attempts[1]["brand"], "good");
    // No back-off delays (1 s, then 2 s) spent on retries.
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_timed_out_step_counts_against_the_cost_cap() {
    // A stand-in for Claude Code (an agent that reports its cost) that
    // never gets to print it: every step times out.
    let f = Fixture::new(
        "costcap",
        r#"{"default_brand":"claude","brands":{"claude":{"binary":"ROOT/claude"}}}"#,
    );
    f.script(
        "claude",
        r#"echo "$*" >> "$AUTO_TEST_ROOT/args.log"; cat > /dev/null; sleep 10"#,
    );
    f.flow(
        "hi",
        r#"{"prompts":["hi"],"max_cost":1.0,"retries":2,"timeout":1}"#,
    );
    let out = f.auto(&["hi", "--json"]);
    let report = json(&out);
    assert_eq!(report["ok"], false, "{report}");
    // The first step could have spent the whole cap: no retry is handed it
    // again.
    let args = fs::read_to_string(f.root.join("args.log")).unwrap();
    assert_eq!(args.lines().count(), 1, "{args}");
    assert!(args.contains("--max-budget-usd 1.0000"), "{args}");
    let reason = report["units"][0]["reason"].as_str().unwrap();
    assert!(reason.contains("cost limit reached"), "{reason}");
    let err = stderr(&out);
    assert!(!err.contains("doesn't report what a run costs"), "{err}");
    assert!(
        err.contains("counts it as the $1.00 it was allowed to spend"),
        "{err}"
    );
}

#[test]
fn closing_the_terminal_stops_the_agents_too() {
    let f = Fixture::new(
        "hangup",
        r#"{"default_brand":"fake","custom_brands":[{"id":"fake","binary":"ROOT/agent.sh","args":[]}]}"#,
    );
    f.script(
        "agent.sh",
        r#"cat > /dev/null; echo $$ >> "$AUTO_TEST_ROOT/pids"; sleep 30"#,
    );
    f.flow("hi", r#"{"prompts":["hi"]}"#);
    for name in ["a.md", "b.md"] {
        fs::write(f.root.join("work").join(name), "x").unwrap();
    }
    let mut child = f
        .command(&["hi", "-p", "*.md", "--each", "--jobs", "2"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pids_file = f.root.join("pids");
    let deadline = Instant::now() + Duration::from_secs(10);
    let pids = loop {
        let pids = fs::read_to_string(&pids_file).unwrap_or_default();
        if pids.lines().count() == 2 || Instant::now() > deadline {
            break pids;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(pids.lines().count(), 2, "{pids}");
    // SAFETY: plain syscall on the auto process this test started.
    unsafe {
        libc::kill(child.id() as i32, libc::SIGHUP);
    }
    let _ = child.wait();
    let deadline = Instant::now() + Duration::from_secs(3);
    while pids.lines().any(alive) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    for pid in pids.lines() {
        assert!(!alive(pid), "agent {pid} outlived auto");
    }
}

#[test]
fn another_agent_never_sees_a_parent_claude_code_s_identity() {
    let f = Fixture::new(
        "identity",
        r#"{"default_brand":"fake","custom_brands":[{"id":"fake","binary":"ROOT/agent.sh","args":[]}]}"#,
    );
    f.script(
        "agent.sh",
        r#"cat > /dev/null; if env | grep -q '^CLAUDECODE='; then echo "has CLAUDECODE"; else echo "clean"; fi"#,
    );
    f.flow("hi", r#"{"prompts":["hi"]}"#);
    let out = f
        .command(&["hi", "--json"])
        .env("CLAUDECODE", "1")
        .output()
        .unwrap();
    let report = json(&out);
    let said = report["units"][0]["attempts"][0]["steps"][0]["output"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert_eq!(said.trim(), "clean", "{report}");
}

#[test]
fn agents_run_this_auto() {
    let f = Fixture::new(
        "thisauto",
        r#"{"default_brand":"fake","custom_brands":[{"id":"fake","binary":"ROOT/agent.sh","args":[]}]}"#,
    );
    // Where the `auto` on its PATH leads (a link, gone with the run).
    f.script(
        "agent.sh",
        r#"cat > /dev/null; readlink "$(command -v auto)""#,
    );
    // Another `auto` first on the PATH.
    f.script("other/auto", "echo impostor");
    f.flow("hi", r#"{"prompts":["hi"]}"#);
    let path = format!(
        "{}:{}",
        f.root.join("other").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = f
        .command(&["hi", "--json"])
        .env("PATH", path)
        .output()
        .unwrap();
    let report = json(&out);
    let said = report["units"][0]["attempts"][0]["steps"][0]["output"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string();
    let found = fs::canonicalize(Path::new(&said)).unwrap();
    let this = fs::canonicalize(env!("CARGO_BIN_EXE_auto")).unwrap();
    assert_eq!(found, this, "{report}");
}
