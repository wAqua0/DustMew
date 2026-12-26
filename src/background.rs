use super::*;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

const RETRY_MS: u32 = 15_000;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub enum Notice {
    Cleanup,
    Logs,
    Archives,
    Hangs,
}

#[derive(Default, PartialEq, Eq)]
pub enum AutoScan {
    #[default]
    Idle,
    Running,
    Deferred,
}

fn covers_monitor(origin: POINT, client: RECT, screen: RECT) -> bool {
    origin.x == screen.left
        && origin.y == screen.top
        && client.right == screen.right - screen.left
        && client.bottom == screen.bottom - screen.top
}

// Direct3D exclusive mode and borderless windows, including on secondary monitors.
// Only inspect the active window's geometry. No process or game list is needed.
fn fullscreen() -> bool {
    unsafe {
        let mut state = 0;
        if SHQueryUserNotificationState(&mut state) == 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN {
            return true;
        }
        let h = GetForegroundWindow();
        if h.is_null() || h == GetShellWindow() || h == GetDesktopWindow() || IsIconic(h) != 0 {
            return false;
        }
        let mut class = [0; 64];
        GetClassNameW(h, class.as_mut_ptr(), class.len() as i32);
        if matches!(
            from_wide(&class).as_str(),
            "WorkerW" | "Progman" | "Shell_TrayWnd"
        ) {
            return false;
        }
        let mut client = RECT::default();
        let mut origin = POINT::default();
        let mut monitor = MONITORINFO::default();
        monitor.cbSize = size_of::<MONITORINFO>() as u32;
        GetClientRect(h, &mut client) != 0
            && ClientToScreen(h, &mut origin) != 0
            && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut monitor) != 0
            && covers_monitor(origin, client, monitor.rcMonitor)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Cadence {
    pub scan_ms: u32,
    pub logs_ms: u32,
}

impl Cadence {
    fn for_source(ac: u8, battery: u8) -> Self {
        // Unknown AC status and machines without a battery keep the normal cadence.
        if ac == 0 && battery != 128 {
            Self {
                scan_ms: 60 * 60_000,
                logs_ms: 120_000,
            }
        } else {
            Self {
                scan_ms: 30 * 60_000,
                logs_ms: 30_000,
            }
        }
    }

    pub fn current() -> Self {
        let mut status = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut status) } != 0 {
            Self::for_source(status.ACLineStatus, status.BatteryFlag)
        } else {
            Self::for_source(255, 255)
        }
    }

    fn remaining(self, elapsed_ms: u128) -> u32 {
        (self.scan_ms as u128).saturating_sub(elapsed_ms).max(1000) as u32
    }
}

impl ui::Ui {
    pub fn gaming(&self) -> bool {
        if self.path.fixture {
            self.path.home.join("fullscreen.fixture").is_file()
        } else {
            fullscreen()
        }
    }

    pub fn power_changed(&mut self) {
        let next = Cadence::current();
        if next != self.cadence {
            self.cadence = next;
            let delay = next.remaining(self.scan_started.elapsed().as_millis());
            if self.auto_scan != AutoScan::Deferred {
                unsafe {
                    SetTimer(self.h, 1, delay, None);
                }
            }
            self.reset_log_interval();
        }
    }

    fn defer_scan(&mut self) {
        self.path.trace("deferred scan");
        self.auto_scan = AutoScan::Deferred;
        unsafe {
            SetTimer(self.h, 1, RETRY_MS, None);
        }
    }

    pub fn scheduled_scan(&mut self) {
        if !self.busy.is_empty() || !matches!(self.page, ui::Page::Main | ui::Page::Apps) {
            unsafe {
                SetTimer(self.h, 1, RETRY_MS, None);
            }
        } else if self.gaming() {
            self.defer_scan();
        } else {
            if unsafe { IsWindowVisible(self.h) } != 0 {
                self.check_update_if_due();
            }
            self.scan_files(true);
        }
    }

    pub fn pause_scan_if_needed(&mut self) {
        if self.auto_scan == AutoScan::Running
            && !self.cancel.load(Ordering::Relaxed)
            && self.gaming()
        {
            self.cancel.store(true, Ordering::Relaxed);
            self.defer_scan();
            unsafe {
                KillTimer(self.h, 12);
            }
        }
    }

    pub fn notify(&mut self, source: Notice, text: String) {
        // Keep only the latest summary per source during long sessions.
        self.pending_notices.insert(source, text);
        self.deliver_notices();
    }

    pub fn deliver_notices(&mut self) {
        if self.pref.notify && !self.pending_notices.is_empty() && self.gaming() {
            self.path.trace("deferred notification");
            unsafe {
                SetTimer(self.h, 11, RETRY_MS, None);
            }
            return;
        }
        unsafe {
            KillTimer(self.h, 11);
        }
        let pending = std::mem::take(&mut self.pending_notices);
        if self.pref.notify && !pending.is_empty() {
            self.cleanup_balloon = pending.contains_key(&Notice::Cleanup);
            if self.path.fixture {
                self.path.trace("notification ready");
            } else {
                self.tray_update(Some(&pending.into_values().collect::<Vec<_>>().join("\n")));
            }
        }
    }
}

#[test]
fn borderless_game_on_left_monitor_excludes_normal_maximized_windows() {
    let screen = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1080,
    };
    let client = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let origin = POINT { x: -1920, y: 0 };
    assert!(covers_monitor(origin, client, screen));
    assert!(!covers_monitor(
        origin,
        RECT {
            bottom: 1032,
            ..client
        },
        screen
    ));
    assert!(!covers_monitor(POINT { x: -1920, y: 30 }, client, screen));
}

#[test]
fn unplugging_reduces_work_without_resetting_elapsed_time() {
    let ac = Cadence::for_source(1, 8);
    let battery = Cadence::for_source(0, 1);
    assert_eq!(battery.scan_ms, 2 * ac.scan_ms);
    assert_eq!(battery.logs_ms, 4 * ac.logs_ms);
    assert_eq!(battery.remaining(20 * 60_000), 40 * 60_000);
    assert_eq!(ac.remaining(40 * 60_000), 1000);
    assert_eq!(Cadence::for_source(255, 255).scan_ms, ac.scan_ms);
    assert_eq!(Cadence::for_source(0, 128).scan_ms, ac.scan_ms);
}
