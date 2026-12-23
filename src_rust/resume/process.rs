//! When a process started, so a resume can tell a run's own process from
//! another program that was given the same process id later.

/// When process `pid` started (ms since the epoch), if that can be told.
#[cfg(unix)]
pub(super) fn started_ms(pid: u32) -> Option<u64> {
    // `etime` (time since the process started) is POSIX, unlike the
    // start time itself.
    let out = std::process::Command::new("ps")
        .args(["-o", "etime=", "-p", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let elapsed = elapsed_secs(String::from_utf8_lossy(&out.stdout).trim())?;
    crate::history::now_ms().checked_sub(elapsed * 1000)
}

/// When process `pid` started (ms since the epoch), if that can be told.
#[cfg(windows)]
pub(super) fn started_ms(pid: u32) -> Option<u64> {
    type Handle = *mut core::ffi::c_void;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    /// 100 ns intervals since 1601.
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn GetProcessTimes(
            process: Handle,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    let mut created = FileTime::default();
    let (mut exit, mut kernel, mut user) = (
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
    );
    // SAFETY: plain Win32 calls; the handle is checked and closed, and the
    // out-parameters are valid for the call.
    let ok = unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let ok = GetProcessTimes(h, &mut created, &mut exit, &mut kernel, &mut user) != 0;
        CloseHandle(h);
        ok
    };
    let ticks = (u64::from(created.high) << 32) | u64::from(created.low);
    ok.then_some(ticks / 10_000)?
        .checked_sub(11_644_473_600_000)
}

#[cfg(not(any(unix, windows)))]
pub(super) fn started_ms(_pid: u32) -> Option<u64> {
    None
}

/// `[[dd-]hh:]mm:ss` (as `ps -o etime` prints it) in seconds.
#[cfg_attr(not(unix), allow(dead_code))]
fn elapsed_secs(text: &str) -> Option<u64> {
    let (days, rest) = match text.split_once('-') {
        Some((d, rest)) => (d.parse::<u64>().ok()?, rest),
        None => (0, text),
    };
    let mut secs = 0;
    for part in rest.split(':') {
        secs = secs * 60 + part.parse::<u64>().ok()?;
    }
    (!rest.is_empty()).then_some(days * 86_400 + secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elapsed_time_as_ps_prints_it() {
        assert_eq!(elapsed_secs("01:05"), Some(65));
        assert_eq!(elapsed_secs("2:01:05"), Some(7265));
        assert_eq!(elapsed_secs("1-00:00:01"), Some(86_401));
        assert_eq!(elapsed_secs(""), None);
        assert_eq!(elapsed_secs("x"), None);
    }

    #[cfg(unix)]
    #[test]
    fn this_process_started_before_now() {
        let t = started_ms(std::process::id()).expect("ps works here");
        assert!(t <= crate::history::now_ms());
    }
}

#[cfg(all(test, windows))]
mod windows_tests;
