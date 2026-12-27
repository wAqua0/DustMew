use super::*;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use windows_sys::Win32::System::{
    SystemInformation::GetSystemDirectoryW, Threading::CREATE_NO_WINDOW,
};

const ENGINE: &str = include_str!("drivers.ps1");
const WINDOW: &str = include_str!("driver_window.ps1");

// Only the embedded scripts go to PowerShell. No user or catalog data enters the command line.
fn launch(action: &str, white: bool, panel: Option<usize>) -> io::Result<bool> {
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
        .stdout(if panel.is_some() { Stdio::piped() } else { Stdio::inherit() })
        .stdin(Stdio::piped())
        .spawn()?;
    let written = writeln!(
        child.stdin.take().unwrap(),
        "$whiteTheme = ${white}\n{}\n{}\n{action}",
        language::display(ENGINE),
        language::display(WINDOW)
    );
    if let (Some(h), Some(output)) = (panel, child.stdout.take()) {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if line == "driver-ready" {
                unsafe {
                    PostMessageW(h as _, ui::DRIVER_READY, 0, 0);
                }
            }
        }
    }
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
        let english = self.pref.english;
        let panel = self.h as usize;
        self.driver_opening = Some(Instant::now());
        self.driver = Some(std::thread::spawn(move || {
            language::set(english);
            launch(
                "$win.Add_ContentRendered({ [Console]::Out.WriteLine('driver-ready') }); [void]$win.ShowDialog()",
                white,
                Some(panel),
            ).unwrap_or(false)
        }));
        unsafe {
            SetTimer(self.h, 6, 300, None);
        }
        self.redraw();
    }

    pub fn driver_tick(&mut self) {
        if self.driver.as_ref().is_some_and(|job| job.is_finished()) {
            unsafe {
                KillTimer(self.h, 6);
            }
            self.driver_opening = None;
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
fn english_driver_window() {
    language::set(true);
    assert!(language::display(ENGINE).contains(r"только драйвер\w*"));
    assert!(launch("if ($ui.Refresh.Content -ne 'Check again' -or $ui.Install.Content -ne 'Install selected') { exit 1 }", false, None).unwrap());
    language::set(false);
}

#[test]
fn driver_workflow_with_fixtures() {
    assert!(launch(include_str!("../tests/drivers.ps1"), false, None).unwrap());
}

#[test]
fn white_driver_theme() {
    assert!(launch(
        "if ($ui.Install.Background.Color.ToString() -ne '#FFFFFFFF' -or $markup -match '#B9BAFF') { exit 1 }",
        true,
        None,
    ).unwrap());
}
