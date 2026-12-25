use super::*;
use draw::px;
use ui::{Page::*, Ui, ICON};

pub fn panel_rect(work: RECT, anchor: i32, width: i32, height: i32, gap: i32) -> RECT {
    // Leave room above the status icons to the right of the tray chevron.
    let left = (anchor - width / 3).clamp(work.left + gap, work.right - width - gap);
    let bottom = work.bottom - gap;
    RECT {
        left,
        top: bottom - height,
        right: left + width,
        bottom,
    }
}

pub fn popup(h: HWND, items: Vec<(usize, String, bool)>) -> usize {
    unsafe {
        let menu = CreatePopupMenu();
        for (id, s, enabled) in items {
            AppendMenuW(
                menu,
                if id == 0 {
                    MF_SEPARATOR
                } else if enabled {
                    MF_STRING
                } else {
                    MF_GRAYED
                },
                id,
                wide(s).as_ptr(),
            );
        }
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(h);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            h,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(h, WM_NULL, 0, 0);
        cmd as usize
    }
}
fn copy(buf: &mut [u16], s: &str) {
    let n = buf.len() - 1;
    for (slot, ch) in buf[..n].iter_mut().zip(s.encode_utf16()) {
        *slot = ch
    }
}
impl Ui {
    pub fn reload_icon(&mut self, i: usize) {
        unsafe {
            if !self.tray[i].is_null() {
                DestroyIcon(self.tray[i]);
            }
            let f = self.path.dir.join(format!("{i}.ico"));
            let mut ic = null_mut();
            if i < 2 && f.is_file() {
                ic = LoadImageW(
                    null_mut(),
                    wide(f).as_ptr(),
                    IMAGE_ICON,
                    32,
                    32,
                    LR_LOADFROMFILE,
                );
            }
            if ic.is_null() {
                ic = LoadImageW(
                    windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()),
                    (101 + i) as _,
                    IMAGE_ICON,
                    32,
                    32,
                    0,
                );
            }
            self.tray[i] = ic;
        }
    }
    pub fn tray_update(&mut self, balloon: Option<&str>) {
        unsafe {
            let mut d = NOTIFYICONDATAW::default();
            d.cbSize = size_of_val(&d) as _;
            d.hWnd = self.h;
            d.uID = 1;
            d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
            d.uCallbackMessage = ICON;
            let (n, count) = self.total();
            let index = if !self.busy.is_empty() {
                2
            } else {
                (count > 0) as usize
            };
            d.hIcon = self.tray[index];
            let label = if self.busy == "Очистка" {
                format!("Очистка: {}%", self.progress.load(Ordering::Relaxed))
            } else if !self.busy.is_empty() {
                format!("{}…", self.busy)
            } else if !self.notice.is_empty() {
                self.notice.clone()
            } else if count > 0 {
                "Есть файлы".into()
            } else {
                "Чисто".into()
            };
            copy(
                &mut d.szTip,
                &format!(
                    "Slate · {label}\nК очистке: {}\nПроверка: {}",
                    size(n),
                    if self.last.is_empty() {
                        "не завершена"
                    } else {
                        &self.last
                    }
                ),
            );
            if let Some(text) = balloon {
                d.uFlags |= NIF_INFO;
                copy(&mut d.szInfoTitle, "Slate");
                copy(&mut d.szInfo, text);
                d.dwInfoFlags = NIIF_INFO;
            }
            let prior = self.registered;
            self.registered = Shell_NotifyIconW(if prior { NIM_MODIFY } else { NIM_ADD }, &d) != 0;
            if !self.registered {
                SetTimer(self.h, 3, 2000, None);
            } else {
                KillTimer(self.h, 3);
            }
        }
    }
    pub fn menu(&mut self) {
        let (bytes, n) = self.total();
        let mut items = vec![
            (
                1,
                if self.busy.is_empty() {
                    "Проверить заново"
                } else {
                    "Остановить проверку"
                }
                .into(),
                self.busy != "Очистка",
            ),
            (0, String::new(), false),
        ];
        if self.busy == "Очистка" {
            items.push((6, "Остановить очистку".into(), true))
        } else {
            items.push((
                2,
                format!("Очистить…\t{}", size(bytes)),
                n > 0 && self.busy.is_empty() && self.page != Confirm,
            ))
        }
        items.push((3, "Настройки".into(), true));
        items.push((7, "Драйвер NVIDIA…".into(), true));
        items.push((8, "Журналы приложений…".into(), true));
        let hangs = if self.pref.watch_hangs {
            "Отключить проверку зависаний"
        } else {
            "Сообщать о зависаниях…"
        };
        items.push((9, hangs.into(), true));
        if !self.result.is_empty() {
            items.push((4, "Результат очистки".into(), true))
        }
        items.extend([(0, String::new(), false), (5, "Выход".into(), true)]);
        self.path.trace(&format!("menu {bytes}"));
        let cmd = popup(self.h, items);
        match cmd {
            1 if self.busy.is_empty() => {
                if self.page != Confirm {
                    self.refresh()
                }
            }
            1 | 6 => self.cancel.store(true, Ordering::Relaxed),
            2 => self.ask(),
            3 => self.show(Main),
            4 => self.show(ResultPage),
            5 => self.exit(),
            7 => self.driver_menu(),
            8 => self.log_menu(),
            9 => {
                self.pref.watch_hangs = !self.pref.watch_hangs;
                self.schedule_hangs();
                self.save();
            }
            _ => (),
        }
    }
    pub fn confirm_action(&self, text: &str) -> bool {
        unsafe {
            MessageBoxW(
                self.h,
                wide(text).as_ptr(),
                wide("Slate").as_ptr(),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
            ) == IDYES
        }
    }
    pub fn exit(&mut self) {
        if self.driver.job.is_some() {
            self.warn("Дождитесь завершения операции Центра обновления Windows.");
            return;
        }
        unsafe {
            if self.busy == "Очистка"
                && MessageBoxW(
                    self.h,
                    wide("Остановить очистку и выйти?").as_ptr(),
                    wide("Slate").as_ptr(),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                ) != IDYES
            {
                return;
            }
            self.quit = true;
            if !self.busy.is_empty() {
                self.cancel.store(true, Ordering::Relaxed);
            } else if IsWindowVisible(self.h) != 0 && self.motion {
                self.hide();
            } else {
                PostMessageW(self.h, WM_DESTROY, 0, 0);
            }
        }
    }
    pub fn show(&mut self, page: ui::Page) {
        if self.quit {
            return;
        }
        unsafe {
            let opening = IsWindowVisible(self.h) == 0;
            let reversing = self.closing() && self.page == page;
            self.hidden_before = opening || self.closing();
            if reversing {
                self.fade(true);
                SetForegroundWindow(self.h);
                return;
            }
            self.finish_scene();
            if page == Main {
                self.sort()
            }
            self.go(page);
            if self.hidden_before {
                self.fade(true);
            }
            ShowWindow(self.h, SW_SHOW);
            SetForegroundWindow(self.h);
            SetFocus(self.h);
        }
    }
    pub fn position(&mut self) {
        self.finish_scene();
        let target = self.layout();
        self.present(None, target, None);
    }
    pub fn layout(&mut self) -> RECT {
        unsafe {
            let id = NOTIFYICONIDENTIFIER {
                cbSize: size_of::<NOTIFYICONIDENTIFIER>() as _,
                hWnd: self.h,
                uID: 1,
                ..Default::default()
            };
            let mut icon = RECT::default();
            if Shell_NotifyIconGetRect(&id, &mut icon) >= 0 && icon.right > icon.left {
                self.origin = POINT {
                    x: (icon.left + icon.right) / 2,
                    y: (icon.top + icon.bottom) / 2,
                };
            } else if IsWindowVisible(self.h) == 0 {
                GetCursorPos(&mut self.origin);
            }
            let monitor = MonitorFromPoint(self.origin, MONITOR_DEFAULTTONEAREST);
            let mut m = MONITORINFOEXW::default();
            m.monitorInfo.cbSize = size_of_val(&m) as _;
            if GetMonitorInfoW(monitor, &mut m.monitorInfo) == 0 {
                let mut current = RECT::default();
                GetWindowRect(self.h, &mut current);
                return current;
            }
            let mut mode = DEVMODEW::default();
            mode.dmSize = size_of_val(&mode) as _;
            self.refresh_hz =
                if EnumDisplaySettingsW(m.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) != 0
                    && mode.dmDisplayFrequency > 1
                {
                    mode.dmDisplayFrequency
                } else {
                    60
                };
            let (mut dx, mut dy) = (96, 96);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let r = m.monitorInfo.rcWork;
            let raw = if self.path.fixture {
                fs::read_to_string(self.path.home.join("dpi"))
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .unwrap_or(dx)
            } else {
                dx
            };
            let gap = px(12, raw as f32 / 96.);
            let space = r.bottom - r.top - 2 * gap;
            self.scale = (raw as f32 / 96.)
                .min((r.right - r.left - 2 * gap) as f32 / self.width() as f32)
                .min(
                    space as f32
                        / if self.page == Main {
                            view::MAIN_HEIGHT as f32
                        } else {
                            540.
                        },
                );
            self.height = match self.page {
                Main => view::MAIN_HEIGHT,
                Apps => self.apps_height().min((space as f32 / self.scale) as i32),
                Palette => 196,
                Add => 230,
                Setup => 478,
                ResultPage => 363,
                Confirm => 418,
                _ => 540,
            };
            let w = px(self.width(), self.scale);
            let h = px(self.height, self.scale);
            let panel = panel_rect(r, self.origin.x, w, h, gap);
            let old = self.editfont;
            self.editfont = draw::font(self.scale, 15, 400);
            for edit in self.edits {
                SendMessageW(edit, WM_SETFONT, self.editfont as usize, 0);
            }
            if !old.is_null() {
                DeleteObject(old);
            }
            panel
        }
    }
    pub fn destroy(&self) {
        unsafe {
            let mut d = NOTIFYICONDATAW::default();
            d.cbSize = size_of_val(&d) as _;
            d.hWnd = self.h;
            d.uID = 1;
            Shell_NotifyIconW(NIM_DELETE, &d);
            for &ic in self.tray.iter().chain(self.icons.values()) {
                if !ic.is_null() {
                    DestroyIcon(ic);
                }
            }
            self.path.trace("exit");
            PostQuitMessage(0);
        }
    }
}
