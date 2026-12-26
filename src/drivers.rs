use super::*;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use windows_sys::Win32::System::{
    SystemInformation::GetSystemDirectoryW, Threading::CREATE_NO_WINDOW,
};

const ENGINE: &str = include_str!("drivers.ps1");
const WINDOW: &str = include_str!("driver_window.ps1");

// Only the embedded scripts go to PowerShell. No user or catalog data enters the command line.
fn launch(action: &str, white: bool) -> io::Result<bool> {
    let mut system = [0; 1024];
    let len = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    if len == 0 || len >= system.len() {
        return Ok(false);
    }
    let dir = PathBuf::from(from_wide(&system));
    let mut child = Command::new(dir.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .env("PSModulePath", dir.join(r"WindowsPowerShell\v1.0\Modules"))
        .current_dir(dir)
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-STA", "-Command",
            "$ErrorActionPreference='Stop'; $reader=[IO.StreamReader]::new([Console]::OpenStandardInput(),[Text.Encoding]::UTF8); & ([scriptblock]::Create($reader.ReadToEnd()))"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .spawn()?;
    let written = writeln!(
        child.stdin.take().unwrap(),
        "$whiteTheme = ${white}\n{ENGINE}\n{WINDOW}\n{action}"
    );
    let status = child.wait()?;
    Ok(written.is_ok() && status.success())
}

impl ui::Ui {
    pub fn can_open_drivers(&self) -> bool {
        !self.path.fixture && self.driver.is_none() && self.busy.is_empty()
    }

    pub fn open_drivers(&mut self) {
        if !self.can_open_drivers() {
            return;
        }
        let white = self.pref.white_theme;
        self.driver = Some(std::thread::spawn(move || {
            launch("[void]$win.ShowDialog()", white).unwrap_or(false)
        }));
        unsafe {
            SetTimer(self.h, 6, 300, None);
        }
        self.hide();
    }

    pub fn driver_tick(&mut self) {
        if self.driver.as_ref().is_some_and(|job| job.is_finished()) {
            unsafe {
                KillTimer(self.h, 6);
            }
            if !self.driver.take().unwrap().join().unwrap_or(false) {
                self.warn(
                    "Не удалось открыть окно драйверов. Проверьте доступ к Windows PowerShell.",
                );
            }
            self.redraw();
        }
    }
}

#[test]
fn driver_workflow_with_fixtures() {
    assert!(launch(include_str!("../tests/drivers.ps1"), false).unwrap());
}

#[test]
fn white_driver_theme() {
    assert!(launch(
        "if ($ui.Install.Background.Color.ToString() -ne '#FFFFFFFF' -or $markup -match '#B9BAFF') { exit 1 }",
        true,
    ).unwrap());
}
