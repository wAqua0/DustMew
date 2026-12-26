use super::*;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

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
    pub fn power_changed(&mut self) {
        let next = Cadence::current();
        if next != self.cadence {
            self.cadence = next;
            let delay = next.remaining(self.scan_started.elapsed().as_millis());
            unsafe {
                SetTimer(self.h, 1, delay, None);
            }
            self.reset_log_interval();
        }
    }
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
