//! The web dashboard from the UI (`w`, or the header chip).
//!
//! - Already open in this UI: open the browser.
//! - Running in the background: offer Open / Stop.
//! - Not running: ask how to run it: in the background (up to 4 hours,
//!   survives quitting) or only while `auto ui` is open.

use std::time::Instant;

use super::{App, Mode, ToastKind};
use crate::dashboard::{self, background};

impl App {
    /// `w`: open, or ask how to start, the dashboard.
    pub fn open_dashboard(&mut self) {
        if let Some(url) = dashboard::local_url() {
            return self.show_dashboard(&url);
        }
        self.mode = match background::running(&self.ws.home) {
            Some(info) => Mode::DashboardRunning(info),
            None => {
                background::forget_stale(&self.ws.home); // e.g. it was killed
                Mode::DashboardStart
            }
        };
        self.refresh_dashboard();
    }

    /// Start it in the background or inside this process, then open it.
    pub(super) fn start_dashboard(&mut self, in_background: bool) {
        let started = if in_background {
            background::start(&self.ws, None).map(|info| info.url)
        } else {
            dashboard::ensure_started(&self.ws)
        };
        self.refresh_dashboard();
        match started {
            Ok(url) => self.show_dashboard(&url),
            Err(e) => self.toast(format!("dashboard: {e:#}"), ToastKind::Error),
        }
    }

    /// Open `url` in the browser and say where it is.
    pub(super) fn show_dashboard(&mut self, url: &str) {
        let lasts = match &self.bg_dashboard {
            Some(info) if info.url == url => {
                format!(" · runs in the background for {}", info.remaining())
            }
            _ => String::new(),
        };
        match dashboard::open_browser(url) {
            Ok(()) => self.toast(
                format!("dashboard at {url}{lasts} — opened in your browser"),
                ToastKind::Success,
            ),
            Err(e) => self.toast(
                format!("dashboard at {url}{lasts} — {e:#}"),
                ToastKind::Info,
            ),
        }
    }

    pub(super) fn stop_dashboard(&mut self) {
        let stopped = background::stop(&self.ws.home);
        self.refresh_dashboard();
        match stopped {
            Ok(Some(info)) => self.toast(
                format!("stopped the dashboard at {}", info.url),
                ToastKind::Success,
            ),
            Ok(None) => self.toast("the dashboard was not running", ToastKind::Info),
            Err(e) => self.toast(format!("dashboard: {e:#}"), ToastKind::Error),
        }
    }

    /// Re-read the background dashboard's record (a small file, no network).
    pub(super) fn refresh_dashboard(&mut self) {
        self.bg_dashboard =
            background::recorded(&self.ws.home).filter(|i| background::alive(i.pid));
        self.dashboard_checked = Instant::now();
    }
}
