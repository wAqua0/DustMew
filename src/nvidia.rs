use super::*;
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::{VARIANT_FALSE, VARIANT_TRUE},
        System::{Com::*, UpdateAgent::*},
    },
};
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

#[derive(Default)]
pub struct Driver {
    pub job: Option<std::thread::JoinHandle<String>>,
    status: String,
}

fn version(text: &str) -> Option<[u16; 4]> {
    text.split('.')
        .map(str::parse)
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()
}

fn installed() -> Option<[u16; 4]> {
    let class = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(
            r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
        )
        .ok()?;
    class
        .enum_keys()
        .flatten()
        .filter_map(|id| {
            let adapter = class.open_subkey(id).ok()?;
            let name: String = adapter.get_value("DriverDesc").ok()?;
            let v: String = adapter.get_value("DriverVersion").ok()?;
            version(&v).filter(|_| name.starts_with("NVIDIA "))
        })
        .max()
}

fn candidate(
    provider: &str,
    class: &str,
    hardware: &str,
    title: &str,
    current: [u16; 4],
) -> Option<[u16; 4]> {
    if !matches!(provider, "NVIDIA" | "NVIDIA Corporation")
        || !class.eq_ignore_ascii_case("Display")
        || !hardware.to_ascii_uppercase().starts_with(r"PCI\VEN_10DE&")
    {
        return None;
    }
    version(title.split_whitespace().last()?).filter(|v| *v > current)
}

unsafe fn update(current: [u16; 4], install: bool, online: bool) -> Result<String> {
    let session: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER)?;
    let search = session.CreateUpdateSearcher()?;
    search.SetOnline(if online { VARIANT_TRUE } else { VARIANT_FALSE })?;
    let result =
        search.Search(&"IsInstalled=0 and IsHidden=0 and Type='Driver' and BrowseOnly=0".into())?;
    if result.ResultCode()? != orcSucceeded {
        return Ok("Проверка NVIDIA не завершена".into());
    }
    let updates = result.Updates()?;
    let mut best = current;
    let mut selected = None;
    for i in 0..updates.Count()? {
        let item = updates.get_Item(i)?;
        let d: IWindowsDriverUpdate = item.cast()?;
        if let Some(v) = candidate(
            &d.DriverProvider()?.to_string(),
            &d.DriverClass()?.to_string(),
            &d.DriverHardwareID()?.to_string(),
            &item.Title()?.to_string(),
            best,
        ) {
            if item.IsBeta()? == VARIANT_FALSE && item.AutoSelectOnWebSites()? == VARIANT_TRUE {
                best = v;
                selected = Some(item);
            }
        }
    }
    let Some(item) = selected else {
        return Ok("Windows не предлагает новый драйвер NVIDIA".into());
    };
    let label = format!("NVIDIA {}.{}.{}.{}", best[0], best[1], best[2], best[3]);
    if !install || !online {
        return Ok(format!("Доступен {label}"));
    }
    if IsUserAnAdmin() == 0 {
        return Ok(format!("{label} • нужны права администратора"));
    }
    if item.EulaAccepted()? != VARIANT_TRUE
        || item.InstallationBehavior()?.CanRequestUserInput()? != VARIANT_FALSE
    {
        return Ok(format!("{label} • установите вручную"));
    }
    let installer: IUpdateInstaller2 = session.CreateUpdateInstaller()?.cast()?;
    if installer.IsBusy()? != VARIANT_FALSE
        || installer.RebootRequiredBeforeInstallation()? != VARIANT_FALSE
    {
        return Ok("Установка NVIDIA отложена Windows".into());
    }
    let list: IUpdateCollection = CoCreateInstance(&UpdateCollection, None, CLSCTX_INPROC_SERVER)?;
    list.Add(&item)?;
    let download = session.CreateUpdateDownloader()?;
    download.SetUpdates(&list)?;
    if download.Download()?.ResultCode()? != orcSucceeded || item.IsDownloaded()? != VARIANT_TRUE {
        return Ok("Не удалось загрузить драйвер NVIDIA".into());
    }
    if installed() != Some(current) {
        return Ok("Версия NVIDIA изменилась, установка отменена".into());
    }
    installer.SetUpdates(&list)?;
    installer.SetAllowSourcePrompts(VARIANT_FALSE)?;
    installer.SetForceQuiet(VARIANT_TRUE)?;
    let result = installer.Install()?;
    Ok(if result.ResultCode()? != orcSucceeded {
        "Не удалось установить драйвер NVIDIA".into()
    } else if result.RebootRequired()? == VARIANT_TRUE {
        format!("{label} установлен. Требуется перезагрузка")
    } else {
        format!("{label} установлен")
    })
}

fn run(install: bool, online: bool) -> Result<String> {
    let Some(current) = installed() else {
        return Ok("Драйвер NVIDIA не обнаружен".into());
    };
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let message = update(current, install, online);
        CoUninitialize();
        message
    }
}

impl ui::Ui {
    pub fn driver_menu(&mut self) {
        let idle = self.driver.job.is_none() && !self.path.fixture;
        let mode = if self.pref.nvidia {
            "Отключить автоустановку"
        } else {
            "Включить автоустановку…"
        };
        let mut items = vec![
            (1, "Проверить через Windows Update".into(), idle),
            (2, mode.into(), idle),
        ];
        if !self.driver.status.is_empty() {
            items.insert(0, (3, self.driver.status.clone(), false));
        }
        match tray::popup(self.h, items) {
            1 => self.start_driver(false),
            2 => {
                if !self.pref.nvidia && !self.confirm_action("Устанавливать рекомендуемые драйверы дисплея NVIDIA через Центр обновления Windows при запуске и раз в сутки? Экран может погаснуть. Нужны права администратора. Автоперезагрузки нет.") {return;}
                self.pref.nvidia = !self.pref.nvidia;
                self.save();
                if self.pref.nvidia {
                    self.start_driver(true);
                } else {
                    unsafe {
                        KillTimer(self.h, 6);
                    }
                }
            }
            _ => (),
        }
    }
    fn start_driver(&mut self, install: bool) {
        self.driver.status = "Проверка NVIDIA…".into();
        self.driver.job = Some(std::thread::spawn(move || {
            run(install, true)
                .unwrap_or_else(|e| format!("Ошибка Windows Update 0x{:08X}", e.code().0))
        }));
        unsafe {
            SetTimer(self.h, 6, 1000, None);
        }
    }
    pub fn driver_tick(&mut self) {
        if self.path.fixture || self.quit {
            return;
        }
        let Some(job) = &self.driver.job else {
            if self.pref.nvidia {
                self.start_driver(true);
            }
            return;
        };
        if !job.is_finished() {
            return;
        }
        let message = self
            .driver
            .job
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| "Ошибка проверки NVIDIA".into());
        if self.pref.notify {
            self.cleanup_balloon = false;
            self.tray_update(Some(&message));
        }
        self.driver.status = message;
        unsafe {
            KillTimer(self.h, 6);
            if self.pref.nvidia {
                SetTimer(self.h, 6, 86400000, None);
            }
        }
    }
}

#[cfg(test)]
mod regression {
    use super::*;
    #[test]
    fn only_newer_nvidia_display_updates() {
        let current = [32, 0, 16, 2147];
        let test = |provider, class, hw, v| candidate(provider, class, hw, v, current);
        let hw = r"PCI\VEN_10DE&DEV_1234";
        let title = "NVIDIA - Display - 32.0.16.2148";
        assert_eq!(
            test("NVIDIA", "DISPLAY", hw, title),
            Some([32, 0, 16, 2148])
        );
        assert_eq!(test("NVIDIA", "Media", hw, title), None);
        assert_eq!(test("Intel", "Display", hw, title), None);
        assert_eq!(test("NVIDIA", "Display", "PCI", title), None);
        for v in ["32.0.16.2147", "32.0.16.999", "invalid"] {
            assert_eq!(test("NVIDIA", "Display", hw, v), None);
        }
        assert!(!Prefs::default().nvidia);
    }
    #[test]
    #[ignore = "read the local Windows Update catalog without downloading or installing"]
    fn offline_catalog() {
        let result = std::thread::spawn(|| run(false, false))
            .join()
            .unwrap()
            .unwrap();
        println!("{result}");
    }
}
