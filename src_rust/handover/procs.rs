//! Running processes in a handover: a live look (never supervision), and
//! `auto handover detach` to start a job so it survives the agent session.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};

use super::brief::ProcSpec;
use super::state::ProcStatus;

/// One row of the process table.
#[derive(Debug, Clone)]
struct Row {
    pid: u32,
    ppid: u32,
    pgid: u32,
    args: String,
}

/// The process table (one `ps` call); `None` when `ps` isn't available
/// (Windows, slim containers).
fn table() -> Option<Vec<Row>> {
    if cfg!(windows) {
        return None;
    }
    let out = Command::new("ps")
        .args(["-A", "-o", "pid=,ppid=,pgid=,args="])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let rows: Vec<Row> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let pid = it.next()?.parse().ok()?;
            let ppid = it.next()?.parse().ok()?;
            let pgid = it.next()?.parse().ok()?;
            Some(Row {
                pid,
                ppid,
                pgid,
                args: it.collect::<Vec<_>>().join(" "),
            })
        })
        .collect();
    (!rows.is_empty()).then_some(rows)
}

/// Is `pid` running, without `ps`? (`kill(pid, 0)`; EPERM means it exists.)
#[cfg(unix)]
fn alive_signal(pid: u32) -> Option<bool> {
    let pid = libc::pid_t::try_from(pid).ok()?;
    // SAFETY: signal 0 only checks that the process exists.
    let r = unsafe { libc::kill(pid, 0) };
    Some(r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

/// Does the running command line look like the one the brief states? The
/// program may be shown resolved (`/opt/…/Python -c …` for `python3 -c …`)
/// or behind `VAR=value` prefixes, so the arguments after it count too.
fn same_command(running: &str, stated: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.split_whitespace()
            .skip_while(|w| w.contains('=') && !w.starts_with('-'))
            // A brief may quote arguments (`-c "import time"`); ps shows none.
            .map(|w| w.trim_matches(['"', '\'']).to_string())
            .filter(|w| !w.is_empty())
            .collect()
    };
    let (run, want) = (words(running), words(stated));
    let Some((prog, args)) = want.split_first() else {
        return true;
    };
    let base = |p: &str| {
        p.rsplit(['/', '\\'])
            .next()
            .unwrap_or(p)
            .to_ascii_lowercase()
    };
    let stem = |p: String| {
        p.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.')
            .to_string()
    };
    let w = stem(base(prog));
    let prog_ok = run.iter().take(3).any(|r| {
        let r = stem(base(r));
        !r.is_empty() && (r == w || r.starts_with(&w) || w.starts_with(&r))
    });
    // Arguments decide when the brief states some: a matching program name
    // alone (any `python` for `python train.py`) is not the same command —
    // a reused PID must not pass as the job. Paths compare by file name
    // (`/abs/train.py` is `train.py`).
    let same_arg = |a: &str, r: &str| {
        a == r || (a.contains(['/', '\\']) || r.contains(['/', '\\'])) && base(a) == base(r)
    };
    let args_ok = !args.is_empty()
        && args
            .iter()
            .take(3)
            .all(|a| run.iter().any(|r| same_arg(a, r)));
    // The program must match too: `vim train.py` is not `python train.py`.
    prog_ok && (args.is_empty() || args_ok)
}

fn alive_windows(pid: u32) -> Option<bool> {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).contains(&pid.to_string()))
}

/// Does this command line look like an agent CLI?
fn is_agent(args: &str) -> bool {
    let words: Vec<&str> = args.split_whitespace().take(3).collect();
    words.iter().any(|w| {
        let base = w
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(w)
            .to_ascii_lowercase();
        matches!(base.as_str(), "claude" | "codex" | "gemini" | "copilot")
            || base.starts_with("claude-code")
            || w.contains("@anthropic-ai/claude-code")
            || w.contains("@google/gemini-cli")
            || w.contains("@github/copilot")
            || w.contains("@openai/codex")
    })
}

/// Would `pid` stop when the agent session `agent_pid` ends? (`yes`, `no`,
/// `unknown`). With the agent's pid known (Claude passes `CLAUDE_PID`) the
/// answer is exact; otherwise any agent CLI among its ancestors counts.
fn orphan_risk(rows: &[Row], pid: u32, agent_pid: Option<u32>) -> &'static str {
    if rows.is_empty() {
        return "unknown";
    }
    let by_pid = |p: u32| rows.iter().find(|r| r.pid == p);
    let Some(me) = by_pid(pid) else {
        return "unknown";
    };
    // Walk up the parents, and the process group's leader.
    let mut chain = vec![me.pgid];
    let mut cur = me.ppid;
    for _ in 0..64 {
        if cur <= 1 {
            break;
        }
        chain.push(cur);
        cur = by_pid(cur).map_or(0, |r| r.ppid);
    }
    let leader_chain: Vec<u32> = {
        let mut c = vec![];
        let mut cur = by_pid(me.pgid).map_or(0, |r| r.ppid);
        for _ in 0..64 {
            if cur <= 1 {
                break;
            }
            c.push(cur);
            cur = by_pid(cur).map_or(0, |r| r.ppid);
        }
        c
    };
    let all: Vec<u32> = chain
        .into_iter()
        .chain(leader_chain)
        .filter(|p| *p != pid)
        .collect();
    let risky = match agent_pid {
        Some(a) => all.contains(&a),
        None => all
            .iter()
            .filter_map(|p| by_pid(*p))
            .any(|r| is_agent(&r.args)),
    };
    if risky {
        "yes"
    } else {
        "no"
    }
}

/// Check every process in a brief. Problems and warnings are returned as
/// lines; the statuses go into the state (and the dashboard).
pub fn check(
    specs: &[ProcSpec],
    repo: &Path,
    agent_pid: Option<u32>,
) -> (Vec<ProcStatus>, Vec<String>, Vec<String>) {
    let rows = table();
    let now = crate::history::now_ms();
    let have_ps = rows.is_some();
    let rows = rows.unwrap_or_default();
    let mut statuses = Vec::new();
    let (mut problems, mut warnings) = (Vec::new(), Vec::new());
    for p in specs {
        let mut st = ProcStatus {
            name: p.name.clone(),
            pid: p.pid,
            command: mask(&p.command),
            expect: p.expect.clone(),
            log: p.log.clone(),
            location: if p.remote {
                "remote".into()
            } else {
                "local".into()
            },
            orphan_risk: "unknown".into(),
            observed_at: now,
            ..ProcStatus::default()
        };
        if p.remote {
            warnings.push(format!(
                "{}: remote process — not checked from here",
                p.name
            ));
            statuses.push(st);
            continue;
        }
        let finished = p.expect == "finished";
        match p.pid {
            None if !finished => problems.push(format!("{}: no pid given", p.name)),
            None => {}
            Some(pid) => {
                let alive = if cfg!(windows) {
                    alive_windows(pid)
                } else if have_ps {
                    Some(rows.iter().any(|r| r.pid == pid))
                } else {
                    #[cfg(unix)]
                    let a = alive_signal(pid);
                    #[cfg(not(unix))]
                    let a = None;
                    a
                };
                if alive.is_none() {
                    warnings.push(format!(
                        "{}: can't tell whether process {pid} is running here",
                        p.name
                    ));
                }
                st.alive = alive;
                match (alive, finished) {
                    (Some(false), false) => {
                        problems.push(format!("{}: process {pid} is not running", p.name))
                    }
                    (Some(true), true) => warnings.push(format!(
                        "{}: marked finished but process {pid} is still running",
                        p.name
                    )),
                    _ => {}
                }
                if alive == Some(true) && !cfg!(windows) {
                    if let Some(row) = rows.iter().find(|r| r.pid == pid) {
                        if !p.command.trim().is_empty() && !same_command(&row.args, &p.command) {
                            problems.push(format!(
                                "{}: process {pid} runs `{}`, not `{}`",
                                p.name,
                                mask(&cut(&row.args, 60)),
                                mask(&cut(&p.command, 60))
                            ));
                        }
                    }
                    st.orphan_risk = orphan_risk(&rows, pid, agent_pid).into();
                    if st.orphan_risk == "yes" {
                        problems.push(format!(
                            "{}: process {pid} belongs to the agent's session and may stop with it — restart it with `auto handover detach --name {} -- <command>` and update the pid",
                            p.name, p.name
                        ));
                    }
                } else if cfg!(windows) && alive == Some(true) {
                    warnings.push(format!(
                        "{}: can't tell on Windows whether it depends on the agent's session",
                        p.name
                    ));
                }
            }
        }
        if let Some(log) = &p.log {
            let path = repo.join(log);
            match fs::metadata(&path).and_then(|m| m.modified()) {
                Err(_) => problems.push(format!("{}: log {log} not found", p.name)),
                Ok(t) => {
                    let age = t.elapsed().map(|d| d.as_secs()).unwrap_or(0);
                    st.log_age_s = Some(age);
                    if !finished && st.alive == Some(true) && age > p.quiet_ok_s {
                        warnings.push(format!(
                            "{}: log quiet for {} (quiet_ok is {})",
                            p.name,
                            human(age),
                            human(p.quiet_ok_s)
                        ));
                    }
                }
            }
        }
        statuses.push(st);
    }
    (statuses, problems, warnings)
}

/// `auto handover detach --name N --log F -- cmd…`: start a job in its own
/// session, so it survives the agent (and auto) that started it. Prints the
/// block to paste into the brief.
pub fn detach(name: &str, log: Option<&str>, command: &[String]) -> Result<String> {
    let Some((program, args)) = command.split_first() else {
        bail!("give the command after `--`, e.g. auto handover detach --name train -- python train.py");
    };
    if name.is_empty()
        || name.starts_with('.')
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    {
        bail!("--name may use letters, digits, '-', '_' and '.' (e.g. train)");
    }
    // Paths in the brief are relative to the repository, wherever this runs.
    let cwd = std::env::current_dir().unwrap_or_default();
    let repo = super::git::root(&cwd);
    let log_path = match log {
        Some(l) => cwd.join(l),
        None => {
            super::state::ensure_auto_ignored(&repo)?;
            repo.join(".auto/logs").join(format!("{name}.log"))
        }
    };
    let log_rel = log_path
        .strip_prefix(&repo)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| log_path.display().to_string());
    if let Some(dir) = log_path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .with_context(|| format!("opening {}", log_path.display()))?;
    let err = out.try_clone()?;
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(out).stderr(err);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid() is async-signal-safe; it gives the child its own
        // session and process group, out of reach of the agent's.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                // Ctrl+C and `kill -INT` must reach the job, even when this
                // auto was started with them ignored.
                libc::signal(libc::SIGINT, libc::SIG_DFL);
                libc::signal(libc::SIGQUIT, libc::SIG_DFL);
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    let child = cmd.spawn().with_context(|| format!("starting {program}"))?;
    let line = command.join(" ");
    Ok(format!(
        "### {name}\n- pid: {pid}\n- command: `{line}`\n- log: {log_rel}\n- status: `tail -n 5 {log_rel}`\n- stop: `{stop}`\n- expect: running\n- quiet_ok: 30m\n- done when: <how to tell it finished>\n- then: <what to do next>\n",
        pid = child.id(),
        stop = if cfg!(windows) { format!("taskkill /PID {} /T /F", child.id()) } else { format!("kill -INT -{}", child.id()) },
    ))
}

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}

/// Hide secret-looking words in a command before it is shown anywhere.
pub fn mask(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let upper = w.to_ascii_uppercase();
            if ["TOKEN=", "KEY=", "SECRET=", "PASSWORD="]
                .iter()
                .any(|k| upper.contains(k))
            {
                format!("{}=…", w.split('=').next().unwrap_or(""))
            } else if super::brief::jwt(w)
                || (super::brief::TOKEN_PREFIXES
                    .iter()
                    .any(|(p, _)| w.starts_with(p))
                    && w.len() > 16)
            {
                format!("{}…", w.chars().take(4).collect::<String>())
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn human(s: u64) -> String {
    match s {
        s if s < 90 => format!("{s}s"),
        s if s < 5400 => format!("{}m", s / 60),
        s => format!("{}h", s / 3600),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn rows() -> Vec<Row> {
        let r = |pid, ppid, pgid, args: &str| Row {
            pid,
            ppid,
            pgid,
            args: args.into(),
        };
        vec![
            r(100, 1, 100, "/opt/claude/claude"),
            r(200, 100, 200, "/bin/zsh -c python train.py"),
            r(201, 200, 200, "python train.py"),
            r(300, 1, 300, "python detached.py"),
        ]
    }

    #[test]
    fn knows_what_dies_with_the_agent() {
        assert_eq!(orphan_risk(&rows(), 201, Some(100)), "yes");
        assert_eq!(
            orphan_risk(&rows(), 201, None),
            "yes",
            "agent found by name"
        );
        assert_eq!(orphan_risk(&rows(), 300, Some(100)), "no");
        assert_eq!(orphan_risk(&rows(), 999, Some(100)), "unknown");
    }

    #[test]
    fn a_resolved_program_still_matches_the_stated_command() {
        assert!(same_command(
            "/opt/homebrew/Cellar/python/Python.app/Contents/MacOS/Python -c import time",
            "python3 -c import time"
        ));
        assert!(same_command(
            "python train.py --cfg v3",
            "FOO=1 python train.py"
        ));
        assert!(!same_command("sleep 1000", "python train.py"));
    }

    #[test]
    fn a_program_name_alone_is_not_the_same_command() {
        // Quoted arguments in a brief match what ps shows (no quotes).
        assert!(same_command(
            "python -c import time; time.sleep(9)",
            "python -c \"import time; time.sleep(9)\""
        ));
        // The arguments alone are not enough either.
        assert!(!same_command("vim train.py", "python train.py"));
        // A reused PID now running another python script is not the job.
        assert!(!same_command("python other.py", "python train.py"));
        assert!(same_command(
            "python /work/runs/train.py",
            "python train.py"
        ));
        assert!(same_command("/usr/bin/sleep 30", "sleep"));
    }

    #[test]
    fn masks_secrets_in_commands() {
        assert_eq!(mask("API_TOKEN=abc123 run"), "API_TOKEN=… run");
        assert_eq!(mask("curl -H ghp_abcdefghijklmnopqrstu"), "curl -H ghp_…");
        assert_eq!(mask("push gho_abcdefghijklmnopqrstu"), "push gho_…");
        assert_eq!(mask("glab glpat-abcdefghijklmnopqrst"), "glab glpa…");
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJlc2lnbmF0dXJl";
        assert_eq!(
            mask(&format!("curl -H Bearer {jwt}")),
            "curl -H Bearer eyJh…"
        );
        assert_eq!(mask("cargo test -p auto"), "cargo test -p auto");
    }
}
