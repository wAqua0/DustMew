use super::*;
use std::time::Duration;
use windows_sys::Win32::System::{SystemInformation::GetWindowsDirectoryW, Threading::*};

#[derive(PartialEq, Eq, Hash, Clone, Debug)]
struct Target {
    window: usize,
    pid: u32,
    created: u64,
    name: String,
}

unsafe fn target(h: HWND) -> Option<Target> {
    if IsWindowVisible(h) == 0
        || !GetWindow(h, GW_OWNER).is_null()
        || h == GetShellWindow()
        || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
        || GetWindowTextLengthW(h) == 0
        || IsHungAppWindow(h) == 0
    {
        return None;
    }
    let mut class = [0; 256];
    if GetClassNameW(h, class.as_mut_ptr(), class.len() as i32) == 0 || from_wide(&class) == "Ghost"
    {
        return None;
    }
    let mut pid = 0;
    if GetWindowThreadProcessId(h, &mut pid) == 0 || pid == std::process::id() {
        return None;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if process.is_null() {
        return None;
    }
    let mut critical = 1;
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    let mut buf = [0; 4096];
    let mut len = buf.len() as u32;
    let valid = IsProcessCritical(process, &mut critical) != 0
        && critical == 0
        && GetProcessTimes(process, &mut start, &mut end, &mut kernel, &mut user) != 0
        && QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0;
    CloseHandle(process);
    if !valid {
        return None;
    }
    let path = PathBuf::from(from_wide(&buf[..len as usize]).to_lowercase());
    let mut system = [0; 1024];
    let n = GetWindowsDirectoryW(system.as_mut_ptr(), system.len() as u32) as usize;
    if n == 0 || n >= system.len() || path.starts_with(from_wide(&system).to_lowercase()) {
        return None;
    }
    Some(Target {
        window: h as usize,
        pid,
        created: ((start.dwHighDateTime as u64) << 32) | start.dwLowDateTime as u64,
        name: leaf(&path),
    })
}

unsafe extern "system" fn collect(h: HWND, data: isize) -> i32 {
    if let Some(app) = target(h) {
        (*(data as *mut Vec<Target>)).push(app);
    }
    1
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Watching(Instant),
    Ignored,
    Requested(Instant),
    Answered,
}
impl Phase {
    fn prompt(self, now: Instant) -> bool {
        match self {
            Self::Watching(since) => now.duration_since(since) >= Duration::from_secs(10),
            Self::Requested(since) => now.duration_since(since) >= Duration::from_secs(30),
            Self::Ignored | Self::Answered => false,
        }
    }
}

#[derive(Default)]
pub struct Monitor(HashMap<Target, Phase>);

fn still_hung(app: &Target) -> bool {
    unsafe { target(app.window as HWND).as_ref() == Some(app) }
}

fn restart_if_confirmed(
    approved: bool,
    check: impl FnOnce() -> bool,
    restart: impl FnOnce() -> bool,
) -> bool {
    !approved || !check() || restart()
}

fn restart_windows() -> bool {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut system = [0; 1024];
    let len = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    if len == 0 || len >= system.len() {
        return false;
    }
    // A nonzero shutdown timeout implicitly forces applications to close.
    std::process::Command::new(PathBuf::from(from_wide(&system)).join("shutdown.exe"))
        .args(["/r", "/t", "0"])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|status| status.success())
}

impl ui::Ui {
    pub fn schedule_hangs(&mut self) {
        self.hangs.0.clear();
        unsafe {
            KillTimer(self.h, 9);
            if self.pref.watch_hangs && !self.path.fixture {
                SetTimer(self.h, 9, 5000, None);
            }
        }
    }

    pub fn hang_tick(&mut self) {
        if self.quit
            || self.path.fixture
            || !self.pref.watch_hangs
            || self.busy == "Очистка"
            || self.driver.is_some()
            || self.gaming()
        {
            return;
        }
        let mut current = Vec::<Target>::new();
        if unsafe { EnumWindows(Some(collect), &mut current as *mut _ as isize) } == 0 {
            return;
        }
        let now = Instant::now();
        let mut closed = vec![];
        self.hangs.0.retain(|app, phase| {
            if current.contains(app) {
                return true;
            }
            if matches!(phase, Phase::Requested(_) | Phase::Answered) {
                let mut pid = 0;
                unsafe {
                    GetWindowThreadProcessId(app.window as HWND, &mut pid);
                }
                if pid != app.pid {
                    closed.push(app.name.clone());
                }
            }
            false
        });
        if !closed.is_empty() && self.pref.notify {
            self.notify(
                background::Notice::Hangs,
                format!("Окно закрыто • {}", closed.join(", ")),
            );
        }
        for app in current {
            let phase = self
                .hangs
                .0
                .entry(app.clone())
                .or_insert(Phase::Watching(now));
            if !phase.prompt(now) {
                continue;
            }
            if matches!(phase, Phase::Requested(_)) {
                *phase = Phase::Answered;
                let approved=self.confirm_action(&format!(
                    "{} по-прежнему не отвечает после запроса на закрытие.\n\nПерезагрузить компьютер сейчас? Сохраните работу во всех приложениях. Несохранённые данные могут быть потеряны.",
                    app.name
                ));
                if !restart_if_confirmed(approved, || still_hung(&app), restart_windows) {
                    self.warn("Windows не приняла запрос на перезагрузку.");
                }
                break;
            }
            *phase = Phase::Ignored;
            if self.confirm_action(&format!("{} не отвечает.\n\nПопросить приложение закрыть это окно? Несохранённые данные могут быть потеряны.",app.name)) && still_hung(&app) {
                if unsafe{PostMessageW(app.window as HWND,WM_CLOSE,0,0)}!=0 {
                    self.hangs.0.insert(app,Phase::Requested(Instant::now()));
                } else {self.warn("Не удалось отправить запрос на закрытие.");}
            }
            break;
        }
    }
}

#[cfg(test)]
mod regression {
    use super::*;
    #[test]
    fn short_hangs_and_declined_prompts_do_not_trigger_close() {
        let start = Instant::now();
        assert!(!Prefs::default().watch_hangs);
        assert!(!Phase::Watching(start).prompt(start + Duration::from_secs(9)));
        assert!(Phase::Watching(start).prompt(start + Duration::from_secs(10)));
        assert!(!Phase::Ignored.prompt(start + Duration::from_secs(90)));
        assert!(!Phase::Requested(start).prompt(start + Duration::from_secs(1)));
    }
    #[test]
    fn restart_requires_persistent_hang_and_second_consent() {
        let start = Instant::now();
        assert!(!Phase::Requested(start).prompt(start + Duration::from_secs(29)));
        assert!(Phase::Requested(start).prompt(start + Duration::from_secs(30)));
        assert!(!Phase::Answered.prompt(start + Duration::from_secs(90)));
        for consent in [false, true] {
            for hung in [false, true] {
                let mut sent = false;
                assert!(restart_if_confirmed(
                    consent,
                    || hung,
                    || {
                        sent = true;
                        true
                    }
                ));
                assert_eq!(sent, consent && hung);
            }
        }
        assert!(!restart_if_confirmed(true, || true, || false));
    }
    #[test]
    #[ignore = "temporary off-screen window on an interactive desktop"]
    fn detect_stalled_window() {
        if std::env::var_os("SLATE_TEST_WINDOW").is_some() {
            unsafe {
                let h = CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    wide("Slate test").as_ptr(),
                    WS_POPUP | WS_VISIBLE,
                    -1000,
                    -1000,
                    20,
                    20,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null(),
                );
                assert!(!h.is_null());
                let start = Instant::now();
                let mut msg = MSG::default();
                while start.elapsed() < Duration::from_secs(1) {
                    if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                std::thread::sleep(Duration::from_secs(14));
            }
            return;
        }
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "hangs::regression::detect_stalled_window",
            ])
            .env("SLATE_TEST_WINDOW", "1")
            .spawn()
            .unwrap();
        let mut detected = false;
        while child.try_wait().unwrap().is_none() {
            let mut list = Vec::<Target>::new();
            unsafe {
                EnumWindows(Some(collect), &mut list as *mut _ as isize);
            }
            detected |= list.iter().any(|app| app.pid == child.id());
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(detected);
    }

    #[test]
    fn window_reuse_does_not_inherit_consent() {
        let app = Target {
            window: 42,
            pid: 3,
            created: 4,
            name: "test.exe".into(),
        };
        let mut monitor = Monitor::default();
        monitor
            .0
            .insert(app.clone(), Phase::Requested(Instant::now()));
        assert!(!monitor.0.contains_key(&Target {
            created: 5,
            ..app.clone()
        }));
        assert!(!monitor.0.contains_key(&Target { pid: 5, ..app }));
    }
}
