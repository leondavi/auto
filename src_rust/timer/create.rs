//! Starting a timer: `auto <flow> --every DUR [--times N] [--for DUR]
//! [--until CMD] [--if CMD] --max-cost USD [--yes] …`.
//!
//! The options are checked, the flow is locked ([`super::lock`]), a
//! preview says what will run unattended and what it may cost
//! ([`super::preview`]), and a person approves it (in a terminal, or
//! `--yes`). Then the detached timer process starts ([`super::serve`]) and
//! this command returns.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde_json::json;

use super::args::child_args;
use super::duration::show;
use super::{lock, preview, By, EndReason, Status, Timer, MAX_ACTIVE, MAX_LIFETIME, MAX_TIMES};
use crate::catalog::Catalog;
use crate::cli::{FlowArgs, TimerArgs};
use crate::config::Workspace;
use crate::history;
use crate::term;

/// A timer's schedule and limits, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    pub every_s: u64,
    pub delay_s: u64,
    pub times: u32,
    pub lifetime_s: u64,
    pub until: Option<String>,
    pub if_cmd: Option<String>,
    pub max_failures: u32,
    pub max_cost: f64,
}

/// Refuse timer options on a run that isn't a timer (no `--every` or
/// `--delay`).
pub fn refuse_stray(t: &TimerArgs) -> Result<()> {
    let given = [
        ("--times", t.times.is_some()),
        ("--for", t.lifetime.is_some()),
        ("--until", t.until.is_some()),
        ("--if", t.if_cmd.is_some()),
        ("--max-failures", t.max_failures.is_some()),
        ("--yes", t.yes),
    ];
    let stray: Vec<&str> = given.iter().filter(|(_, g)| *g).map(|(f, _)| *f).collect();
    if !stray.is_empty() {
        bail!(
            "{} only {} with a timer: add --every DUR (or --delay DUR), e.g. `--every 15m --times 4 --max-cost 2`",
            stray.join(", "),
            if stray.len() == 1 { "works" } else { "work" }
        );
    }
    Ok(())
}

/// Check a timer's options; `min_every` is [`super::min_every`].
pub fn schedule(a: &FlowArgs, t: &TimerArgs, min_every: u64) -> Result<Schedule> {
    let times = t.times.unwrap_or(1);
    if times == 0 || times > MAX_TIMES {
        bail!("--times must be 1–{MAX_TIMES}");
    }
    let every_s = match t.every {
        Some(e) if e < min_every => bail!(
            "--every must be at least {} (a timer is for work minutes apart)",
            show(min_every)
        ),
        Some(e) => e,
        None if times > 1 => bail!("--times {times} needs --every DUR (the wait between runs)"),
        None if t.if_cmd.is_some() => {
            bail!("--if needs --every DUR (how often to check the condition)")
        }
        None => 0,
    };
    if t.every.is_some() && times == 1 && t.if_cmd.is_none() {
        bail!(
            "--every with one run (the default count) repeats nothing: add --times N to repeat, --if CMD to wait for something and then run once, or use --delay DUR for one later run"
        );
    }
    let delay_s = t.delay.unwrap_or(0);
    if delay_s >= MAX_LIFETIME {
        bail!("--delay must be under {}", show(MAX_LIFETIME));
    }
    let lifetime_s = match t.lifetime {
        Some(l) if l > MAX_LIFETIME => bail!("--for may be at most {}", show(MAX_LIFETIME)),
        Some(l) if l <= delay_s => bail!(
            "--for {} ends before the first run (--delay {})",
            show(l),
            show(delay_s)
        ),
        Some(l) => l,
        None => (delay_s + every_s * u64::from(times) + 3600).min(MAX_LIFETIME),
    };
    let Some(max_cost) = a.max_cost else {
        bail!("a timer needs --max-cost USD: the most all of its runs together may spend");
    };
    for (flag, given) in [
        ("--report", a.report.is_some()),
        ("--markdown", a.markdown.is_some()),
    ] {
        if given {
            bail!("{flag} isn't for timers: each run is recorded; read them with `auto timer show <id> --json`");
        }
    }
    if a.raise_cost.is_some() {
        bail!("--raise-cost isn't for timers: nobody is there to be asked");
    }
    Ok(Schedule {
        every_s,
        delay_s,
        times,
        lifetime_s,
        until: command_of(&t.until, "--until")?,
        if_cmd: command_of(&t.if_cmd, "--if")?,
        max_failures: t.max_failures.unwrap_or(super::DEFAULT_MAX_FAILURES).max(1),
        max_cost,
    })
}

/// A `--until`/`--if` command, trimmed; an empty one is refused.
fn command_of(given: &Option<String>, flag: &str) -> Result<Option<String>> {
    match given.as_deref().map(str::trim) {
        Some("") => bail!("{flag} needs a command"),
        Some(c) => Ok(Some(c.to_string())),
        None => Ok(None),
    }
}

/// How the timer is approved, or an error that says what is needed.
/// `needs_person`: only a terminal answer will do (`full` autonomy, or
/// arguments for the agent CLI, which auto can't vouch for).
pub fn approve(
    yes: bool,
    needs_person: bool,
    interactive: bool,
    ask: impl FnOnce() -> bool,
) -> Result<By> {
    if needs_person && !interactive {
        bail!("this timer runs an agent with `full` autonomy or with arguments for the agent CLI: a person must confirm it in a terminal (--yes isn't enough)");
    }
    if yes && !needs_person {
        return Ok(By::Yes);
    }
    if !interactive {
        bail!(
            "a timer runs agents unattended, so it needs approval: confirm in a terminal, or pass --yes once the user has agreed to this preview (`--dry-run` prints it)"
        );
    }
    if ask() {
        Ok(By::Terminal)
    } else {
        bail!("no timer was started")
    }
}

/// Held while a timer is counted and its record written, so timers started
/// at the same moment can't all pass the [`MAX_ACTIVE`] check
/// (`<history>/timers/start.lock`; one left by a crashed start is taken
/// over after [`START_LOCK_STALE`]).
struct StartLock(std::path::PathBuf);

/// How old a start lock may be before it counts as left behind.
const START_LOCK_STALE: Duration = Duration::from_secs(30);

impl StartLock {
    fn take(home: &std::path::Path) -> Result<StartLock> {
        let dir = super::dir(home);
        history::create_private_dir(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let path = dir.join("start.lock");
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Ok(StartLock(path)),
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                    return Err(e).with_context(|| format!("taking {}", path.display()))
                }
                Err(_) => {}
            }
            let stale = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().unwrap_or_default() > START_LOCK_STALE);
            if stale {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            if Instant::now() > until {
                bail!(
                    "another timer is starting (its lock: {}); try again",
                    path.display()
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for StartLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Refuse when [`MAX_ACTIVE`] timers are active already.
fn check_room(ws: &Workspace) -> Result<()> {
    let active: Vec<Timer> = super::all(&ws.home, true)
        .into_iter()
        .filter(Timer::active)
        .collect();
    if active.len() >= MAX_ACTIVE {
        let which: Vec<String> = active
            .iter()
            .map(|t| format!("{} ({} in {})", t.id, t.flow, t.cwd))
            .collect();
        bail!(
            "{} timers are active already, the most at once. The limit counts every timer in this run-history folder ({}), which all your projects share unless AUTO_HISTORY_DIR points elsewhere; not only this project's. Active now: {}. Free a slot by stopping a timer you started (`auto timer stop <id>`, from the folder it runs in), or wait for one to end (`auto timer list --all --active` shows them); don't stop another project's timer to make room: ask the user",
            active.len(),
            super::history_dir(&ws.home),
            which.join("; ")
        );
    }
    Ok(())
}

/// `auto <flow> --every …`: check, preview, approve, start.
pub fn start(ws: &Workspace, name: &str, a: FlowArgs, t: TimerArgs) -> Result<()> {
    let s = schedule(&a, &t, super::min_every())?;
    if crate::exec::depth() > 0 || std::env::var_os(super::ENV).is_some() {
        bail!("an agent started by auto can't start timers (no timers inside runs or timers)");
    }
    if !history::enabled() {
        bail!("timers need the run history (AUTO_NO_HISTORY is set)");
    }
    crate::commands::check_brand(ws, a.brand.as_deref())?;
    let cwd = std::env::current_dir().context("finding the current folder")?;
    if crate::access::too_broad(&cwd) {
        bail!(
            "won't start a timer in {}: it is the root, home or a top-level folder — cd into a project folder first",
            cwd.display()
        );
    }
    let cat = Catalog::load(ws);
    let flow = cat.require_flow(name)?;
    for (i, n) in a.then.iter().enumerate() {
        if cat.flow(n).is_none() {
            bail!("--then flow #{} `{n}` not found", i + 1);
        }
    }
    let used = lock::used(&cat, flow, &a.then);
    // Locked before the preview is built: what the person sees is what the
    // timer may run (checked again once they have answered).
    let fingerprint = lock::locked(ws, &cat, &used);
    let mut p = preview::preview(ws, flow, &used, &a, &s);
    let slots = super::slots(&ws.home);
    p.slots = Some(slots.clone());
    p.lines.push(format!(
        "timers:     {} of {} active in this run-history folder (all your projects share it)",
        slots.active, slots.max_active
    ));
    if a.dry_run {
        return print_dry_run(flow, &a, &s, &p);
    }
    super::prune(&ws.home);
    check_room(ws)?;
    preview::print(&p);
    let approved_by = approve(t.yes, p.needs_person, term::interactive(), || {
        term::ask("Start this timer?")
    })?;
    // Someone may have started one while the person read the preview, or
    // be starting one right now: count and write under one lock.
    let start_lock = StartLock::take(&ws.home)?;
    check_room(ws)?;
    unchanged_since_preview(ws, name, &a.then, &fingerprint)?;

    let timer = new_record(flow, &used, &a, s, approved_by, &cwd, fingerprint, ws);
    if !super::write(&ws.home, &timer) {
        bail!(
            "couldn't write the timer record in {}",
            super::dir(&ws.home).display()
        );
    }
    drop(start_lock);
    let started = match spawn(ws, &timer) {
        Ok(started) => started,
        Err(e) => {
            // Close the record: nothing will run it.
            let mut dead = timer;
            dead.close(EndReason::Error, format!("{e:#}"), history::now_ms());
            super::write(&ws.home, &dead);
            return Err(e);
        }
    };
    if a.json {
        // Its summary (the shape `status` and `wait` print), not the whole
        // record: an agent re-reads this on every later turn.
        term::json(&started.summary(history::now_ms()))?;
    } else {
        term::success(&format!(
            "timer {} started: {}",
            started.id,
            started.state_line()
        ));
        term::dim(&format!(
            "  see it: auto timer show {id} · wait for it: auto timer wait {id} · stop it: auto timer stop {id}",
            id = started.id
        ));
    }
    Ok(())
}

/// `--dry-run`: the preview (as JSON with `--json`); nothing starts.
fn print_dry_run(
    flow: &crate::catalog::Flow,
    a: &FlowArgs,
    s: &Schedule,
    p: &preview::Preview,
) -> Result<()> {
    if a.json {
        let v = json!({
            "kind": "timer_preview",
            "flow": flow.name,
            "every_s": s.every_s, "delay_s": s.delay_s, "times": s.times,
            "lifetime_s": s.lifetime_s, "until": s.until, "if": s.if_cmd,
            "max_failures": s.max_failures, "max_cost": s.max_cost,
            "args": child_args(a),
            "needs_person": p.needs_person,
            "slots": p.slots,
            "preview": p.lines, "warnings": p.warnings,
        });
        term::json(&v)?;
    } else {
        preview::print(p);
        term::dim("dry run: no timer was started");
    }
    Ok(())
}

/// Refuse to start when the flow (its files, prompts, skills or the auto
/// config) changed while the person read the preview: they approved what
/// they saw, not what is there now.
pub fn unchanged_since_preview(
    ws: &Workspace,
    name: &str,
    then: &[String],
    previewed: &[super::Locked],
) -> Result<()> {
    let ws_now = Workspace::load(Some(&ws.home)).unwrap_or_else(|_| ws.clone());
    let changed = match lock::lock(&ws_now, name, then) {
        Ok(now) => lock::differs(previewed, &now),
        Err(e) => Some(format!("{e:#}")),
    };
    match changed {
        Some(what) => bail!(
            "no timer was started: {what} while the preview was shown; run the command again to see (and approve) the new version"
        ),
        None => Ok(()),
    }
}

/// The record of a timer about to start: its schedule, what each run
/// gets, and the flow lock taken before the preview.
#[allow(clippy::too_many_arguments)]
fn new_record(
    flow: &crate::catalog::Flow,
    used: &[lock::Used],
    a: &FlowArgs,
    s: Schedule,
    approved_by: By,
    cwd: &std::path::Path,
    fingerprint: Vec<super::Locked>,
    ws: &Workspace,
) -> Timer {
    let now = history::now_ms();
    Timer {
        kind: "timer".into(),
        id: history::new_id(now),
        flow: flow.name.clone(),
        description: flow.description.clone(),
        cwd: cwd.display().to_string(),
        home: ws.home.display().to_string(),
        args: child_args(a),
        then: a.then.clone(),
        every_s: s.every_s,
        delay_s: s.delay_s,
        times: s.times,
        lifetime_s: s.lifetime_s,
        until: s.until,
        if_cmd: s.if_cmd,
        max_failures: s.max_failures,
        max_cost: s.max_cost,
        flow_max_cost: lock::per_run_cap(used),
        approved_by: Some(approved_by),
        created_at: now,
        deadline: now + s.lifetime_s * 1000,
        status: Status::Waiting,
        next_at: Some(now + s.delay_s * 1000),
        fingerprint,
        ..Timer::default()
    }
}

/// Start the detached timer process and wait until it reports.
fn spawn(ws: &Workspace, t: &Timer) -> Result<Timer> {
    let exe = std::env::current_exe().context("finding the auto executable")?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(super::log_path(&ws.home, &t.id))
        .context("opening the timer's log")?;
    let mut cmd = Command::new(exe);
    cmd.arg("--home")
        .arg(&ws.home)
        .args(["timer", "serve", &t.id])
        .current_dir(&t.cwd)
        .env(super::ENV, &t.id)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    detach_hidden(&mut cmd);
    let mut child = cmd.spawn().context("starting the timer process")?;
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(rec) = super::read(&ws.home, &t.id) {
            if rec.pid == Some(child.id()) || !rec.active() {
                // Reap it when it ends (it outlives this process normally;
                // this only matters inside a long-lived `auto ui`).
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return Ok(rec);
            }
        }
        if let Ok(Some(status)) = child.try_wait() {
            bail!(
                "the timer process stopped right away ({status}); its log: {}",
                super::log_path(&ws.home, &t.id).display()
            );
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            bail!("the timer process did not start in time");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Detach the timer process from this session (it outlives the agent and
/// terminal that started it). On Windows it gets a hidden console of its
/// own, which the runs it starts share, so no console window pops up.
fn detach_hidden(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    crate::dashboard::background::detach(cmd);
}
