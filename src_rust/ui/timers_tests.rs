//! Timers in the Runs tab: `t` lists them (active and ended, with why
//! they ended); `x` stops one and `F` flushes active ones, each after a
//! confirm dialog (the person at the keyboard approves). Records are
//! written into each test's own home (`<home>/runs/timers`).

use ratatui::crossterm::event::KeyCode;

use super::app::{App, Mode, Tab};
use super::flow_tests::{fixture, press, screen};
use super::run_tests::dump;
use crate::timer::{self, By, End, EndReason, Status, Timer, TimerRun};

/// A timer of `flow` started in `cwd`; `alive`: its process is this test
/// (so it counts as running), mid-run.
fn timer_of(id: &str, flow: &str, cwd: &std::path::Path, alive: bool) -> Timer {
    let now = crate::history::now_ms();
    Timer {
        kind: "timer".into(),
        id: id.into(),
        flow: flow.into(),
        cwd: cwd.display().to_string(),
        every_s: 900,
        times: 4,
        lifetime_s: 7200,
        max_cost: 2.0,
        created_at: now - 60_000,
        deadline: now + 3_600_000,
        status: if alive {
            Status::Running
        } else {
            Status::Ended
        },
        end: (!alive).then(|| End {
            reason: EndReason::Flushed,
            at: now - 30_000,
            detail: "flushed by a person at a terminal (/w)".into(),
        }),
        pid: Some(std::process::id()),
        boot: timer::boot::boot_time(),
        heartbeat_at: now,
        runs: vec![TimerRun {
            ok: true,
            finished_at: now - 50_000,
            cost_usd: Some(0.12),
            ..TimerRun::default()
        }],
        spent: 0.12,
        ..Timer::default()
    }
}

fn timers_shown(ws: crate::config::Workspace) -> App {
    let mut app = App::new(ws);
    app.wait_for_history();
    app.set_tab(Tab::Runs);
    press(&mut app, KeyCode::Char('t'));
    app
}

#[test]
fn t_lists_timers_with_why_they_ended() {
    let (root, ws) = fixture("timers-list");
    timer::write(
        &ws.home,
        &timer_of("20261222-100000-0000000-000a", "triage", &root, true),
    );
    timer::write(
        &ws.home,
        &timer_of("20261222-090000-0000000-000b", "digest", &root, false),
    );
    let mut app = timers_shown(ws);
    let s = screen(&mut app, 120, 32);
    dump(&s);
    assert!(s.contains("Timers · 1 active of 2"), "{s}");
    assert!(s.contains("triage") && s.contains("digest"));
    assert!(s.contains("1 of 4 runs"));
    // The status bar offers the timer keys.
    assert!(s.contains("stop") && s.contains("flush"), "{s}");
    // The ended one says it was flushed.
    press(&mut app, KeyCode::Down);
    let s = screen(&mut app, 120, 32);
    assert!(s.contains("flushed"), "{s}");
    // `t` goes back to runs.
    press(&mut app, KeyCode::Char('t'));
    assert!(!app.timers.shown);
}

#[test]
fn x_stops_the_selected_timer_after_a_confirm() {
    let (root, ws) = fixture("timers-stop");
    let id = "20261222-100000-0000000-000c";
    timer::write(&ws.home, &timer_of(id, "triage", &root, true));
    let home = ws.home.clone();
    let mut app = timers_shown(ws);
    press(&mut app, KeyCode::Char('x'));
    assert!(matches!(app.mode, Mode::ConfirmStopTimer(_)));
    let s = screen(&mut app, 120, 32);
    assert!(
        s.contains("Stop a timer") && s.contains("Interrupt now"),
        "{s}"
    );
    press(&mut app, KeyCode::Char('s'));
    assert!(matches!(app.mode, Mode::Normal));
    let req = timer::stop_request(&home, id).expect("a stop request");
    assert_eq!(
        (req.reason, req.by, req.now),
        (EndReason::Stopped, By::Ui, false)
    );
}

#[test]
fn f_flushes_after_a_confirm_and_logs_it() {
    let (root, ws) = fixture("timers-flush");
    let id = "20261222-100000-0000000-000d";
    timer::write(&ws.home, &timer_of(id, "triage", &root, true));
    let home = ws.home.clone();
    let mut app = timers_shown(ws);
    press(&mut app, KeyCode::Char('F'));
    assert!(matches!(&app.mode, Mode::ConfirmFlushTimers { all, .. } if all.len() == 1));
    // Cancelling flushes nothing.
    press(&mut app, KeyCode::Esc);
    assert!(timer::stop_request(&home, id).is_none());
    press(&mut app, KeyCode::Char('F'));
    press(&mut app, KeyCode::Char('a'));
    let req = timer::stop_request(&home, id).expect("a flush request");
    assert_eq!((req.reason, req.by), (EndReason::Flushed, By::Ui));
    let log = timer::flushes(&home);
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].timers, vec![id.to_string()]);
}

#[test]
fn p_pauses_and_resumes_the_selected_timer() {
    let (root, ws) = fixture("timers-pause");
    let id = "20261222-100000-0000000-000e";
    let mut t = timer_of(id, "triage", &root, true);
    t.status = Status::Waiting;
    timer::write(&ws.home, &t);
    let home = ws.home.clone();
    let mut app = timers_shown(ws);
    press(&mut app, KeyCode::Char('p'));
    let asked = timer::pause_request(&home, id).expect("a pause request");
    assert_eq!(asked.by, By::Ui);
    // The timer process would record the pause; then p asks to resume.
    t.status = Status::Paused;
    timer::write(&home, &t);
    app.read_timers();
    let s = screen(&mut app, 120, 32);
    assert!(s.contains("paused") && s.contains("resume it"), "{s}");
    press(&mut app, KeyCode::Char('p'));
    assert!(timer::pause_request(&home, id).is_none(), "resumed");
}
