//! Process start times and the boot time on Windows, read straight from
//! kernel32 (`GetProcessTimes`, `GetTickCount64`): they tell a run's own
//! process from a later one given the same id, and a restart from a sleep.

use std::process::{Command, Stdio};
use std::time::Duration;

use super::started_ms;
use crate::history::now_ms;
use crate::timer::boot::{boot_time, same_boot, SAME_BOOT_SLACK};

#[test]
fn this_process_started_recently_and_after_the_boot() {
    let started = started_ms(std::process::id()).expect("GetProcessTimes works here");
    let now = now_ms();
    assert!(started <= now, "{started} > {now}");
    assert!(
        now - started < 6 * 3600 * 1000,
        "started {started}, now {now}"
    );
    let boot = boot_time().expect("always known on Windows");
    assert!(
        boot <= started / 1000 + SAME_BOOT_SLACK,
        "boot {boot}, started {started}"
    );
}

#[test]
fn a_new_process_started_after_this_one() {
    let before = now_ms();
    let mut child = Command::new("cmd")
        .args(["/C", "ping", "-n", "5", "127.0.0.1"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let started = started_ms(child.id());
    let _ = child.kill();
    let _ = child.wait();
    let started = started.expect("the child is alive");
    // Clock reads differ by a few ms between the two APIs.
    assert!(started + 1000 >= before, "child {started}, before {before}");
    assert!(started <= now_ms());
    let own = started_ms(std::process::id()).unwrap();
    assert!(started + 1000 >= own);
}

#[test]
fn no_process_no_start_time() {
    // Windows process ids are multiples of four: this one never exists.
    assert_eq!(started_ms(u32::MAX - 2), None);
}

#[test]
fn the_boot_time_derived_from_the_uptime_is_stable() {
    let a = boot_time().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let b = boot_time().unwrap();
    assert!(a.abs_diff(b) <= 1, "{a} vs {b}");
    assert!(same_boot(Some(a)));
    assert!(!same_boot(Some(a - 2 * SAME_BOOT_SLACK)));
}
