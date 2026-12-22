//! When this computer last started, so a timer record written before a
//! restart is recognised as dead (timers never survive a reboot), even if
//! a new process happens to have the old timer's process id.

/// Seconds since the Unix epoch at which the system booted, if known.
pub fn boot_time() -> Option<u64> {
    imp::boot_time()
}

/// How far two readings of the boot time may differ and still be the same
/// boot (Windows derives it from the uptime, which drifts a little).
pub const SAME_BOOT_SLACK: u64 = 60;

/// Whether a recorded boot time belongs to the current boot. Unknown on
/// either side counts as the same boot (the process check decides then).
pub fn same_boot(recorded: Option<u64>) -> bool {
    match (recorded, boot_time()) {
        (Some(a), Some(b)) => a.abs_diff(b) <= SAME_BOOT_SLACK,
        _ => true,
    }
}

#[cfg(target_os = "macos")]
mod imp {
    pub fn boot_time() -> Option<u64> {
        let mut tv = libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
        let mut size = std::mem::size_of::<libc::timeval>();
        let name = c"kern.boottime";
        // SAFETY: sysctlbyname writes at most `size` bytes into `tv`, a
        // properly sized and aligned timeval.
        let rc = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                (&mut tv as *mut libc::timeval).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (rc == 0 && tv.tv_sec > 0).then_some(tv.tv_sec as u64)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub fn boot_time() -> Option<u64> {
        let stat = std::fs::read_to_string("/proc/stat").ok()?;
        stat.lines()
            .find_map(|l| l.strip_prefix("btime "))
            .and_then(|v| v.trim().parse().ok())
    }
}

#[cfg(windows)]
mod imp {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount64() -> u64;
    }

    pub fn boot_time() -> Option<u64> {
        // SAFETY: no arguments, no side effects.
        let up_ms = unsafe { GetTickCount64() };
        let now = crate::history::now_ms();
        Some(now.saturating_sub(up_ms) / 1000)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod imp {
    pub fn boot_time() -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn boot_time_is_in_the_past_and_stable() {
        let Some(b) = super::boot_time() else {
            return;
        };
        let now = crate::history::now_ms() / 1000;
        assert!(b > 1_000_000_000 && b <= now);
        assert!(super::same_boot(Some(b)));
        assert!(!super::same_boot(Some(b - 3600)));
        assert!(super::same_boot(None));
    }
}
