//! Unit tests for timers: options, child arguments, approval, liveness,
//! the flow lock, report parsing and the flush log.

use std::fs;
use std::path::{Path, PathBuf};

use super::command::stop_permission;
use super::create::{approve, refuse_stray, schedule};
use super::serve::probe_env;
use super::*;
use crate::cli::{FlowArgs, TimerArgs};

/// A run with a $2 cap, and a timer of two runs 15 minutes apart.
fn base() -> (FlowArgs, TimerArgs) {
    let a = FlowArgs {
        max_cost: Some(2.0),
        ..FlowArgs::default()
    };
    let t = TimerArgs {
        every: Some(900),
        times: Some(2),
        ..TimerArgs::default()
    };
    (a, t)
}

/// [`schedule`] with the run options of [`base`] and these timer options.
fn sched(t: TimerArgs) -> anyhow::Result<create::Schedule> {
    schedule(&base().0, &t, 60)
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("auto-timer-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn err(r: anyhow::Result<create::Schedule>) -> String {
    r.unwrap_err().to_string()
}

#[test]
fn count_defaults_to_one_and_is_capped() {
    let t = TimerArgs {
        every: Some(900),
        ..TimerArgs::default()
    };
    // --every with one run repeats nothing: refused, with what to do.
    let e = err(sched(t.clone()));
    assert!(e.contains("--times N") && e.contains("--delay"), "{e}");
    // One run, later (or once a condition passes), is the default.
    let later = TimerArgs {
        delay: Some(600),
        ..TimerArgs::default()
    };
    let sc = sched(later).unwrap();
    assert_eq!((sc.times, sc.delay_s), (1, 600));
    assert_eq!(sc.max_failures, DEFAULT_MAX_FAILURES);
    let when = TimerArgs {
        if_cmd: Some("test -f GO".into()),
        ..t.clone()
    };
    let sc = sched(when).unwrap();
    assert_eq!(sc.times, 1);
    // Default lifetime: every run plus an hour.
    assert_eq!(sc.lifetime_s, 900 + 3600);
    let over = TimerArgs {
        times: Some(MAX_TIMES + 1),
        ..t.clone()
    };
    assert!(sched(over).is_err());
    let four = TimerArgs {
        times: Some(4),
        ..t
    };
    assert_eq!(sched(four).unwrap().lifetime_s, 4 * 900 + 3600);
}

#[test]
fn a_timer_needs_a_cap_and_a_sane_schedule() {
    let (mut a, t) = base();
    a.max_cost = None;
    assert!(err(schedule(&a, &t, 60)).contains("--max-cost"));
    let fast = TimerArgs {
        every: Some(10),
        ..TimerArgs::default()
    };
    assert!(err(sched(fast)).contains("at least"));
    let long = TimerArgs {
        lifetime: Some(MAX_LIFETIME + 1),
        ..base().1
    };
    assert!(sched(long).is_err());
    let late = TimerArgs {
        delay: Some(600),
        lifetime: Some(300),
        ..base().1
    };
    assert!(err(sched(late)).contains("before the first run"));
    // Several runs, or --if, need --every.
    let delayed = TimerArgs {
        delay: Some(60),
        ..TimerArgs::default()
    };
    let several = TimerArgs {
        times: Some(3),
        ..delayed.clone()
    };
    assert!(err(sched(several)).contains("needs --every"));
    let probing = TimerArgs {
        if_cmd: Some("true".into()),
        ..delayed.clone()
    };
    assert!(err(sched(probing)).contains("--if needs --every"));
    // One delayed run is fine.
    let sc = sched(delayed).unwrap();
    assert_eq!((sc.times, sc.every_s, sc.delay_s), (1, 0, 60));
}

#[test]
fn report_options_and_raise_cost_are_refused() {
    for f in [
        |a: &mut FlowArgs| a.report = Some("r.json".into()),
        |a: &mut FlowArgs| a.markdown = Some("m.md".into()),
        |a: &mut FlowArgs| a.raise_cost = Some(1.0),
    ] {
        let (mut a, t) = base();
        f(&mut a);
        assert!(schedule(&a, &t, 60).is_err());
    }
    let blank = TimerArgs {
        until: Some("  ".into()),
        ..base().1
    };
    assert!(sched(blank).is_err());
}

#[test]
fn timer_options_without_a_timer_are_refused() {
    let t = TimerArgs {
        times: Some(3),
        until: Some("true".into()),
        ..TimerArgs::default()
    };
    let e = refuse_stray(&t).unwrap_err().to_string();
    assert!(
        e.contains("--times, --until") && e.contains("--every"),
        "{e}"
    );
    assert!(refuse_stray(&TimerArgs::default()).is_ok());
}

#[test]
fn approval_needs_a_terminal_or_yes_and_some_timers_a_person() {
    assert_eq!(
        approve(true, false, false, || unreachable!()).unwrap(),
        By::Yes
    );
    assert!(approve(false, false, false, || unreachable!()).is_err());
    assert_eq!(approve(false, false, true, || true).unwrap(), By::Terminal);
    assert!(approve(false, false, true, || false).is_err());
    // `full` autonomy or agent CLI arguments: --yes is not enough.
    assert!(approve(true, true, false, || unreachable!()).is_err());
    assert_eq!(approve(true, true, true, || true).unwrap(), By::Terminal);
}

fn timer_in(cwd: &str) -> Timer {
    Timer {
        kind: "timer".into(),
        id: "20261222-120000-0000000-abcd".into(),
        cwd: cwd.into(),
        times: 3,
        max_cost: 1.0,
        created_at: 1_000,
        deadline: 10_000_000,
        heartbeat_at: 1_000,
        pid: Some(42),
        ..Timer::default()
    }
}

#[test]
fn stopping_a_timer_from_its_folder_needs_no_approval() {
    let t = timer_in("/work/project");
    for here in ["/work/project", "/work/project/sub"] {
        assert_eq!(
            stop_permission(&t, Path::new(here), false, || unreachable!()).unwrap(),
            By::Folder
        );
    }
    // A folder above it is not its folder (`cd / && auto timer stop`).
    for above in ["/", "/work"] {
        assert!(stop_permission(&t, Path::new(above), false, || unreachable!()).is_err());
    }
    let e = stop_permission(&t, Path::new("/elsewhere"), false, || unreachable!())
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("auto timer stop") && e.contains("terminal"),
        "{e}"
    );
    // Going to its folder is only for a timer the caller started itself:
    // never a way around the user for someone else's.
    assert!(e.contains("only if you started it"), "{e}");
    assert_eq!(
        stop_permission(&t, Path::new("/elsewhere"), true, || true).unwrap(),
        By::Terminal
    );
}

#[test]
fn liveness_closes_dead_and_rebooted_timers_but_not_sleeping_ones() {
    let t = timer_in("/w");
    let alive = |_: u32| true;
    let dead = |_: u32| false;
    assert_eq!(liveness(&t, 2_000, true, alive), Liveness::Fine);
    // Alive and reporting: never closed, even if the boot time moved (a
    // clock change); silent and from another boot: the computer restarted.
    assert_eq!(liveness(&t, 2_000, false, alive), Liveness::Fine);
    assert_eq!(
        liveness(&t, 1_000 + HEARTBEAT_MS * 7, false, alive),
        Liveness::Dead(EndReason::Restarted)
    );
    assert_eq!(
        liveness(&t, 2_000, true, dead),
        Liveness::Dead(EndReason::Lost)
    );
    // Silent but alive: maybe asleep; closed only well past its deadline,
    // and then as expired (it slept through its lifetime).
    assert_eq!(
        liveness(&t, 1_000 + HEARTBEAT_MS * 7, true, alive),
        Liveness::Silent
    );
    assert_eq!(
        liveness(&t, t.deadline + GRACE_MS + 1, true, alive),
        Liveness::Dead(EndReason::Expired)
    );
    // Never reported: a moment's grace, then lost.
    let mut fresh = t.clone();
    fresh.pid = None;
    assert_eq!(liveness(&fresh, 5_000, true, dead), Liveness::Fine);
    assert_eq!(
        liveness(&fresh, 40_000, true, dead),
        Liveness::Dead(EndReason::Lost)
    );
    let mut ended = t;
    ended.status = Status::Ended;
    assert_eq!(liveness(&ended, 2_000, false, dead), Liveness::Fine);
}

#[test]
fn the_flow_lock_sees_changed_shadowed_and_new_files() {
    use super::lock::{differs, lock};
    let home = temp("lock");
    for d in ["flows", "prompts", "skills/style"] {
        fs::create_dir_all(home.join(d)).unwrap();
    }
    fs::write(home.join("prompts/p.md"), "do it").unwrap();
    fs::write(
        home.join("skills/style/SKILL.md"),
        "---\nname: style\n---\nbe brief",
    )
    .unwrap();
    fs::write(
        home.join("flows/triage.json"),
        r#"{"prompts":["p"],"skills":["style"]}"#,
    )
    .unwrap();
    let ws = crate::config::Workspace {
        home: home.clone(),
        config: crate::config::Config {
            include_user_home: false,
            ..crate::config::Config::default()
        },
    };
    let start = lock(&ws, "triage", &[]).unwrap();
    assert!(
        start.iter().any(|l| l.path.ends_with("SKILL.md")),
        "{start:?}"
    );
    assert_eq!(differs(&start, &lock(&ws, "triage", &[]).unwrap()), None);
    // A changed prompt.
    fs::write(home.join("prompts/p.md"), "do something else").unwrap();
    let why = differs(&start, &lock(&ws, "triage", &[]).unwrap()).unwrap();
    assert!(why.contains("p.md changed"), "{why}");
    fs::write(home.join("prompts/p.md"), "do it").unwrap();
    // A new file in the skill folder.
    fs::write(home.join("skills/style/extra.md"), "more").unwrap();
    let why = differs(&start, &lock(&ws, "triage", &[]).unwrap()).unwrap();
    assert!(why.contains("extra.md is used now"), "{why}");
    fs::remove_file(home.join("skills/style/extra.md")).unwrap();
    // Another file winning the flow's name.
    fs::write(
        home.join("flows/a.json"),
        r#"{"name":"triage","prompts":["p"]}"#,
    )
    .unwrap();
    let why = differs(&start, &lock(&ws, "triage", &[]).unwrap()).unwrap();
    assert!(why.contains("triage.json is no longer used"), "{why}");
    fs::remove_file(home.join("flows/a.json")).unwrap();
    // The flow gone.
    fs::remove_file(home.join("flows/triage.json")).unwrap();
    assert!(lock(&ws, "triage", &[]).is_err());
}

#[test]
fn a_chain_run_is_capped_like_a_chain() {
    use super::lock::{per_run_cap, Used};
    use crate::catalog::{Flow, LinkRef};
    let flow = |cap: Option<f64>, chain: bool| Flow {
        max_cost: cap,
        chain: if chain {
            vec![LinkRef::Named("x".into())]
        } else {
            vec![]
        },
        ..Flow::default()
    };
    let cap_of = |flows: &[Flow]| {
        let used: Vec<Used> = flows
            .iter()
            .map(|f| Used {
                flow: f,
                brand: None,
            })
            .collect();
        per_run_cap(&used)
    };
    let (a, b) = (flow(Some(1.0), false), flow(Some(0.5), false));
    // A chain's own cap wins; without one, the links' caps add up, and a
    // link with no cap leaves the chain uncapped.
    assert_eq!(
        cap_of(&[flow(Some(3.0), true), a.clone(), b.clone()]),
        Some(3.0)
    );
    assert_eq!(cap_of(&[flow(None, true), a.clone(), b.clone()]), Some(1.5));
    assert_eq!(
        cap_of(&[flow(None, true), a.clone(), flow(None, false)]),
        None
    );
    // `--then`: the flow itself is the first link.
    assert_eq!(cap_of(&[a.clone(), b]), Some(1.5));
    assert_eq!(cap_of(&[a]), Some(1.0));
    assert_eq!(cap_of(&[flow(None, false)]), None);
}
#[test]
fn probes_get_the_timer_and_its_vars() {
    let mut t = timer_in("/w");
    t.flow = "triage".into();
    // As the timer stores them (see `args::child_args`).
    t.args = s(&["--var=inbox=in", "--var=label=bug", "--", "--var=x=y"]);
    let env = probe_env(&t);
    let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    assert_eq!(get("AUTO_TIMER"), Some(t.id.as_str()));
    assert_eq!(get("AUTO_FLOW"), Some("triage"));
    assert_eq!(get("AUTO_TIMER_RUNS"), Some("0"));
    assert_eq!(get("AUTO_VAR_INBOX"), Some("in"));
    assert_eq!(get("AUTO_VAR_LABEL"), Some("bug"));
    assert_eq!(get("AUTO_VAR_X"), None, "args after -- are the agent's");
}

#[test]
fn records_round_trip_and_settle_closes_lost_timers() {
    let home = temp("store");
    // (Unit tests keep history in `<home>/runs`; see `history::runs_dir`.)
    let mut t = timer_in(&home.display().to_string());
    t.pid = Some(u32::MAX - 7); // no such process
    t.boot = super::boot::boot_time();
    t.heartbeat_at = crate::history::now_ms();
    assert!(write(&home, &t));
    let back = read(&home, &t.id).unwrap();
    assert_eq!(back.id, t.id);
    // Read-only settling closes it in memory only…
    let shown = settle(&home, back.clone(), false);
    assert_eq!(shown.end.as_ref().map(|e| e.reason), Some(EndReason::Lost));
    assert!(read(&home, &t.id).unwrap().active());
    // …and a stop asked for before it died still counts.
    let mut asked = back;
    asked.stop = Some(Request {
        reason: EndReason::Flushed,
        now: false,
        at: 1,
        by: By::Terminal,
        from: "/w".into(),
        flush_id: None,
    });
    write(&home, &asked);
    let closed = settle(&home, read(&home, &t.id).unwrap(), true);
    assert_eq!(
        closed.end.as_ref().map(|e| e.reason),
        Some(EndReason::Flushed)
    );
    assert!(!read(&home, &t.id).unwrap().active());
    assert_eq!(find(&home, "abcd").unwrap().id, t.id);
    assert!(find(&home, "nope").is_err());

    for i in 0..(KEEP_FLUSHES + 3) {
        log_flush(
            &home,
            &Flush {
                id: format!("f{i}"),
                at: i as u64,
                by: By::Terminal,
                from: "/w".into(),
                scope: "all".into(),
                now: false,
                timers: vec![],
            },
        )
        .unwrap();
    }
    let log = flushes(&home);
    assert_eq!(log.len(), KEEP_FLUSHES);
    assert_eq!(log[0].id, format!("f{}", KEEP_FLUSHES + 2), "newest first");
}

#[test]
fn state_line_reads_well() {
    let mut t = timer_in("/w");
    t.runs.push(TimerRun {
        ok: true,
        ..TimerRun::default()
    });
    t.spent = 0.31;
    t.skipped = 2;
    assert_eq!(
        t.state_line(),
        "waiting · 1 of 3 runs (2 skipped) · $0.31 of $1"
    );
    t.status = Status::Ended;
    t.end = Some(End {
        reason: EndReason::Until,
        at: 0,
        detail: String::new(),
    });
    assert!(t.state_line().starts_with("ended: until met"));
    assert_eq!(trim_usd(2.5), "2.5");
    assert_eq!(trim_usd(0.25), "0.25");
    // A cheap timer's spend doesn't read "$0.00".
    t.spent = 0.0046;
    assert!(
        t.state_line().ends_with("· $0.0046 of $1"),
        "{}",
        t.state_line()
    );
    assert_eq!(spent_usd(0.0), "0.00");
    assert_eq!(spent_usd(0.1), "0.10");
    assert_eq!(spent_usd(1.234), "1.23");
}

#[test]
fn a_finished_record_reads_back() {
    // Fields skipped when empty must read back as their default.
    let mut t = timer_in("/w");
    t.runs.push(TimerRun {
        ok: true,
        ..TimerRun::default()
    });
    t.status = Status::Ended;
    let text = serde_json::to_string(&t).unwrap();
    let back: Timer = serde_json::from_str(&text).unwrap();
    assert_eq!(back.runs, t.runs);
}

#[test]
fn flush_stops_only_its_scope_and_is_logged() {
    let home = temp("flush");
    let mk = |id: &str, cwd: &Path| {
        let mut t = timer_in(&cwd.display().to_string());
        t.id = id.into();
        // A live process (this test's), mid-run: the stop waits for it.
        t.pid = Some(std::process::id());
        t.status = Status::Running;
        t.boot = super::boot::boot_time();
        t.heartbeat_at = crate::history::now_ms();
        t.deadline = crate::history::now_ms() + 3_600_000;
        assert!(write(&home, &t));
    };
    let (a, b) = (home.join("a"), home.join("b"));
    let (ia, ib) = (
        "20261222-100000-0000000-000a",
        "20261222-100000-0000000-000b",
    );
    mk(ia, &a);
    mk(ib, &b);
    let (f, after) = super::command::flush_with(
        &home,
        &[ia.to_string(), ib.to_string()],
        Some(&a),
        false,
        By::Terminal,
        false,
    )
    .unwrap();
    assert_eq!(f.timers, vec![ia.to_string()]);
    assert_eq!(after.len(), 1);
    assert_eq!(flushes(&home)[0].id, f.id);
    let req = stop_request(&home, ia).expect("a stop request for the flushed timer");
    assert_eq!(
        (req.reason, req.by, req.flush_id.as_deref()),
        (EndReason::Flushed, By::Terminal, Some(f.id.as_str()))
    );
    assert!(
        stop_request(&home, ib).is_none(),
        "the other folder's timer is left alone"
    );
    // If its process dies before it reads the request, it still reads as flushed.
    let mut gone = read(&home, ia).unwrap();
    gone.pid = Some(u32::MAX - 9);
    write(&home, &gone);
    let closed = settle(&home, read(&home, ia).unwrap(), true);
    assert_eq!(
        closed.end.as_ref().map(|e| e.reason),
        Some(EndReason::Flushed)
    );
}

#[test]
fn a_flush_that_stops_nothing_is_not_logged() {
    let home = temp("flush-empty");
    let (f, after) =
        super::command::flush_with(&home, &[], None, false, By::Terminal, false).unwrap();
    assert!(f.timers.is_empty() && after.is_empty());
    assert!(flushes(&home).is_empty());
}

#[test]
fn the_summary_counts_runs_time_money_and_pauses() {
    let mut t = timer_in("/w");
    t.times = 5;
    t.max_cost = 2.0;
    t.spent = 0.5;
    t.created_at = 1_000;
    t.deadline = 601_000;
    t.next_at = Some(61_000);
    let run = |ok: bool, reason: Option<&str>, interrupted: bool| TimerRun {
        ok,
        timed_out: reason == Some("timed out"),
        reason: reason.map(str::to_string),
        interrupted,
        ..TimerRun::default()
    };
    t.runs = vec![
        run(true, None, false),
        run(false, Some("timed out"), false),
        run(false, Some("interrupted by a stop request"), true),
    ];
    t.skipped = 2;
    t.status = Status::Paused;
    t.pauses = vec![Paused {
        paused_at: 30_000,
        resumed_at: None,
        by: By::Folder,
    }];
    let s = t.summary(31_000);
    assert_eq!(
        (
            s.runs.done,
            s.runs.ok,
            s.runs.failed,
            s.runs.timed_out,
            s.runs.interrupted
        ),
        (3, 1, 2, 1, 1)
    );
    assert_eq!((s.runs.skipped, s.runs.left), (2, 2));
    // Paused: no next run until it is resumed.
    assert_eq!(
        (s.time.left_s, s.time.next_in_s, s.time.expired),
        (570, None, false)
    );
    let mut waiting = t.clone();
    waiting.status = Status::Waiting;
    assert_eq!(waiting.summary(31_000).time.next_in_s, Some(30));
    assert_eq!((s.cost.spent, s.cost.left), (0.5, 1.5));
    assert_eq!(s.paused_since, Some(30_000));
    // Past its deadline it reads expired; once ended, nothing is left.
    assert!(t.summary(700_000).time.expired);
    t.close(EndReason::Flushed, "flushed".into(), 40_000);
    let s = t.summary(41_000);
    assert_eq!((s.runs.left, s.time.left_s, s.time.next_in_s), (0, 0, None));
    assert_eq!(s.end.map(|e| e.reason), Some(EndReason::Flushed));
}

#[test]
fn settling_a_stale_copy_never_overwrites_a_timer_that_ended() {
    let home = temp("stale");
    let mut on_disk = timer_in(&home.display().to_string());
    on_disk.pid = Some(u32::MAX - 11); // the process has exited
    on_disk.boot = super::boot::boot_time();
    on_disk.runs.push(TimerRun {
        ok: true,
        ..TimerRun::default()
    });
    on_disk.close(EndReason::Done, "made all 1 of its runs".into(), 5_000);
    assert!(write(&home, &on_disk));
    // A reader that read the record just before the timer's last write.
    let mut stale = on_disk.clone();
    stale.status = Status::Waiting;
    stale.end = None;
    stale.runs.clear();
    let settled = settle(&home, stale, true);
    assert_eq!(settled.end.map(|e| e.reason), Some(EndReason::Done));
    assert_eq!(settled.runs.len(), 1);
    let kept = read(&home, &on_disk.id).unwrap();
    assert_eq!(kept.end.map(|e| e.reason), Some(EndReason::Done));
}

fn ws_at(home: &Path) -> crate::config::Workspace {
    crate::config::Workspace {
        home: home.to_path_buf(),
        config: crate::config::Config {
            include_user_home: false,
            ..crate::config::Config::default()
        },
    }
}

/// `auto timer serve` only ever starts a record nobody has served: one
/// whose process died, or from before a restart, is never brought back.
#[test]
fn a_served_record_is_never_served_again() {
    let home = temp("served");
    let mut t = timer_in(&home.display().to_string());
    t.approved_by = Some(By::Yes);
    t.pid = Some(u32::MAX - 7); // gone
    t.boot = Some(1_000); // an earlier boot
    t.heartbeat_at = 1_000;
    // Past its deadline: were it served, it would end at once (no hang).
    t.deadline = 2_000;
    assert!(write(&home, &t));
    super::serve::serve(&ws_at(&home), &t.id).unwrap();
    let after = read(&home, &t.id).unwrap();
    assert!(after.active(), "the record was touched: {:?}", after.end);
    assert_eq!((after.pid, after.boot), (t.pid, t.boot));
    // A record just written by `create`, never served yet.
    let fresh = Timer {
        pid: None,
        boot: None,
        heartbeat_at: 0,
        ..t.clone()
    };
    assert!(!super::serve::served_before(&fresh));
    assert!(super::serve::served_before(&t));
}

/// What the person saw in the preview is what starts: a flow changed while
/// they read it is refused.
#[test]
fn a_flow_changed_during_the_preview_is_not_started() {
    use super::lock::lock;
    let home = temp("preview");
    for d in ["flows", "prompts"] {
        fs::create_dir_all(home.join(d)).unwrap();
    }
    fs::write(home.join("prompts/p.md"), "look").unwrap();
    fs::write(
        home.join("flows/triage.json"),
        r#"{"prompts":["p"],"autonomy":"plan"}"#,
    )
    .unwrap();
    let ws = ws_at(&home);
    let previewed = lock(&ws, "triage", &[]).unwrap();
    assert!(create::unchanged_since_preview(&ws, "triage", &[], &previewed).is_ok());
    fs::write(
        home.join("flows/triage.json"),
        r#"{"prompts":["p"],"autonomy":"full"}"#,
    )
    .unwrap();
    let e = create::unchanged_since_preview(&ws, "triage", &[], &previewed)
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("triage.json changed") && e.contains("no timer was started"),
        "{e}"
    );
}

/// A skill folder is locked through its links (a linked file by what it
/// points to; a linked folder only inside the skill), in a stable order,
/// and a cut is said in the lock.
#[cfg(unix)]
#[test]
fn the_flow_lock_follows_links_and_says_when_it_was_cut() {
    use super::lock::{differs, lock};
    let home = temp("lock-links");
    for d in ["flows", "skills/style/refs", "shared/big"] {
        fs::create_dir_all(home.join(d)).unwrap();
    }
    fs::write(
        home.join("skills/style/SKILL.md"),
        "---\nname: style\n---\nsee refs",
    )
    .unwrap();
    fs::write(home.join("shared/tone.md"), "be brief").unwrap();
    fs::write(home.join("shared/big/x.md"), "x").unwrap();
    std::os::unix::fs::symlink(
        home.join("shared/tone.md"),
        home.join("skills/style/tone.md"),
    )
    .unwrap();
    std::os::unix::fs::symlink(home.join("shared/big"), home.join("skills/style/big")).unwrap();
    std::os::unix::fs::symlink(
        home.join("skills/style"),
        home.join("skills/style/refs/loop"),
    )
    .unwrap();
    fs::write(
        home.join("flows/triage.json"),
        r#"{"prompts":["go"],"skills":["style"]}"#,
    )
    .unwrap();
    let ws = ws_at(&home);
    let start = lock(&ws, "triage", &[]).unwrap();
    assert!(
        start.iter().any(|l| l.path.ends_with("tone.md")),
        "{start:?}"
    );
    // A folder linked from outside the skill is not walked.
    assert!(!start.iter().any(|l| l.path.ends_with("x.md")), "{start:?}");
    // The linked file changed where it lives.
    fs::write(home.join("shared/tone.md"), "be long").unwrap();
    let why = differs(&start, &lock(&ws, "triage", &[]).unwrap()).unwrap();
    assert!(why.contains("tone.md changed"), "{why}");

    // More files than are locked: the same ones each time, and said so.
    for i in 0..510 {
        fs::write(home.join(format!("skills/style/refs/f{i:03}.md")), "r").unwrap();
    }
    let a = lock(&ws, "triage", &[]).unwrap();
    assert!(
        a.iter()
            .any(|l| l.hash == "truncated" && l.path.contains("first 500 files")),
        "no cut in the lock"
    );
    assert_eq!(differs(&a, &lock(&ws, "triage", &[]).unwrap()), None);
}

/// A pause a person made is lifted only by a person; an agent's own pause
/// (from the timer's folder) by the folder, as a stop.
#[test]
fn resuming_a_persons_pause_needs_a_person() {
    use super::command::resume_permission;
    let t = timer_in("/work/project");
    let here = Path::new("/work/project");
    for person in [By::Terminal, By::Ui] {
        let e = resume_permission(&t, Some(person), here, false, || unreachable!())
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("needs a person") && e.contains("auto timer resume"),
            "{e}"
        );
        assert_eq!(
            resume_permission(&t, Some(person), here, true, || true).unwrap(),
            By::Terminal
        );
    }
    for other in [Some(By::Folder), None] {
        assert_eq!(
            resume_permission(&t, other, here, false, || unreachable!()).unwrap(),
            By::Folder
        );
    }
    assert!(
        resume_permission(&t, Some(By::Folder), Path::new("/else"), false, || {
            unreachable!()
        })
        .is_err()
    );
}

/// The dashboard's timer cache re-reads only records that changed, and
/// drops removed ones.
#[test]
fn the_timer_cache_follows_changes() {
    let home = temp("cache");
    let mut t = timer_in(&home.display().to_string());
    t.status = Status::Ended;
    assert!(write(&home, &t));
    let mut cache = Cache::default();
    assert_eq!(cache.all(&home).len(), 1);
    t.spent = 0.5;
    t.description = "a longer description, so the size changes".into();
    assert!(write(&home, &t));
    let all = cache.all(&home);
    assert_eq!((all.len(), all[0].spent), (1, 0.5));
    fs::remove_file(home.join("runs/timers").join(format!("{}.json", t.id))).unwrap();
    assert!(cache.all(&home).is_empty());
    assert_eq!(cache.len(), 0);
}

/// A timer's runs are found by its tag among records written since it
/// started, without parsing the rest.
#[test]
fn a_timers_runs_are_found_by_tag_and_time() {
    let home = temp("runs-of");
    let runs = home.join("runs");
    fs::create_dir_all(&runs).unwrap();
    let mut t = timer_in(&home.display().to_string());
    t.created_at = crate::history::now_ms();
    let record = |id: &str, tag: &str| {
        let path = runs.join(format!("{id}.json"));
        fs::write(
            &path,
            serde_json::json!({ "id": id, "kind": "flow", "flow": "x", "status": "done",
                "started_at": 1, "updated_at": 2, "pid": 7, "tags": [tag] })
            .to_string(),
        )
        .unwrap();
        path
    };
    record("20261222-120001-0000000-0001", &t.tag());
    record("20261222-120002-0000000-0002", "timer:someone-else");
    let old = record("20261222-120003-0000000-0003", &t.tag());
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000))
        .unwrap();
    let found: Vec<String> = super::store::runs_of(&home, &t)
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(found, vec!["20261222-120001-0000000-0001".to_string()]);
}
