use super::*;
use draw::px;
use ui::{Page::*, Ui, ICON};

pub fn indicator_color(bytes: u64) -> u32 {
    const GB: u64 = 1024 * 1024 * 1024;
    if bytes < GB {
        0x49df94
    } else if bytes < 5 * GB {
        0xffd447
    } else {
        0xff5366
    }
}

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
                wide(language::display(&s).as_ref()).as_ptr(),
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
    let s = language::display(s);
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
            if !self.pref.white_theme && i < 2 && f.is_file() {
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
                    (draw::cat_base(self.pref.white_theme) + i) as _,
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
            // A missing scan (startup, cleanup or failure) is not a measured zero.
            let color = self.scan.as_ref().map(|_| indicator_color(n));
            let badge = color.map_or(null_mut(), |rgb| {
                draw::tray_icon(self.tray[index], rgb, self.pref.white_theme)
            });
            d.hIcon = if badge.is_null() {
                self.tray[index]
            } else {
                badge
            };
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
                    "RustMew · {label}\nК очистке: {}\nПроверка: {}",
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
                copy(&mut d.szInfoTitle, "RustMew");
                copy(&mut d.szInfo, text);
                d.dwInfoFlags = NIIF_INFO;
            }
            let prior = self.registered;
            self.registered = Shell_NotifyIconW(if prior { NIM_MODIFY } else { NIM_ADD }, &d) != 0;
            if !badge.is_null() {
                DestroyIcon(badge);
                if self.path.fixture && self.registered && self.busy.is_empty() {
                    self.path
                        .trace(&format!("indicator {n} {:06x}", color.unwrap()));
                }
            }
            if !self.registered {
                SetTimer(self.h, 3, 2000, None);
            } else {
                KillTimer(self.h, 3);
            }
        }
    }
    pub fn confirm_action(&self, text: &str) -> bool {
        unsafe {
            MessageBoxW(
                self.h,
                wide(language::display(text).as_ref()).as_ptr(),
                wide("RustMew").as_ptr(),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
            ) == IDYES
        }
    }
    pub fn exit(&mut self) {
        if self.driver.is_some() {
            self.warn("Сначала закройте окно драйверов.");
            return;
        }
        unsafe {
            if self.busy == "Очистка"
                && MessageBoxW(
                    self.h,
                    wide(language::display("Остановить очистку и выйти?").as_ref()).as_ptr(),
                    wide("RustMew").as_ptr(),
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
        if self.quit || self.page == Installing {
            return;
        }
        unsafe {
            let opening = IsWindowVisible(self.h) == 0;
            let page = if page == Main {
                self.resume_draft.take().unwrap_or(page)
            } else {
                page
            };
            let reversing = self.closing() && self.page == page;
            self.hidden_before = opening || self.closing();
            if reversing {
                self.fade(true);
                SetForegroundWindow(self.h);
                return;
            }
            self.finish_scene();
            if page == Main {
                self.check_update_if_due();
                self.sort()
            }
            self.go(page);
            if self.hidden_before {
                self.fade(true);
            }
            ShowWindow(self.h, SW_SHOW);
            SetForegroundWindow(self.h);
            SetFocus(self.h);
            if opening && page == Main && self.auto_scan == background::AutoScan::Deferred {
                self.refresh();
            } else if opening && page == Main && self.scan.is_some() {
                self.start("Проверка", |p, _| ui::Reply::Bin(recycle::scan(&p)));
            }
        }
    }
    pub fn position(&mut self) {
        self.finish_scene();
        let target = self.tray_layout();
        self.present(None, target, None);
    }
    pub fn layout(&mut self) -> RECT {
        // Navigation changes only the height. The shell can move the tray icon
        // while a confirmation is open, but the panel must stay under the pointer.
        unsafe {
            let mut panel = RECT::default();
            if IsWindowVisible(self.h) != 0 && GetWindowRect(self.h, &mut panel) != 0 {
                panel.top = panel.bottom - px(self.panel_height(), self.scale);
                return panel;
            }
        }
        self.tray_layout()
    }
    fn tray_layout(&mut self) -> RECT {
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
            let dpi_scale = dx as f32 / 96.;
            let gap = px(12, dpi_scale);
            let space = r.bottom - r.top - 2 * gap;
            self.scale = dpi_scale
                .min((r.right - r.left - 2 * gap) as f32 / view::WIDTH as f32)
                .min(space as f32 / view::HEIGHT as f32);
            let w = px(view::WIDTH, self.scale);
            let h = px(self.panel_height(), self.scale);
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
