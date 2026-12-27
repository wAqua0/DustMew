use super::*;
use std::cell::RefCell;
use ui::*;
use windows_sys::Win32::{
    Graphics::GdiPlus::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*},
    UI::Controls::*,
};
thread_local! {static STATE:RefCell<Option<Ui>>=const{RefCell::new(None)};}
unsafe fn motion_enabled() -> bool {
    let mut enabled = 0i32;
    SystemParametersInfoW(
        SPI_GETCLIENTAREAANIMATION,
        0,
        (&mut enabled as *mut i32).cast(),
        0,
    );
    enabled != 0
}
impl Ui {
    unsafe fn tip(&mut self, txt: &str) {
        let mut t = TTTOOLINFOW::default();
        t.cbSize = size_of_val(&t) as _;
        t.hwnd = self.h;
        t.uId = 1;
        t.uFlags = TTF_SUBCLASS;
        GetClientRect(self.h, &mut t.rect);
        SendMessageW(self.tooltip, TTM_DELTOOLW, 0, &t as *const _ as _);
        self.text = wide(language::display(txt).as_ref());
        t.lpszText = self.text.as_mut_ptr();
        if !txt.is_empty() {
            SendMessageW(self.tooltip, TTM_ADDTOOLW, 0, &t as *const _ as _);
        }
    }
    unsafe fn key(&mut self, key: u16) {
        if key == VK_ESCAPE {
            self.back();
            return;
        }
        let edit = self.edits.iter().position(|h| *h == GetFocus());
        if edit.is_some() && !matches!(key, VK_TAB | VK_RETURN | VK_DOWN | VK_UP) {
            return;
        }
        if key == VK_APPS {
            if let Some(a) = self.focus {
                self.context(a)
            }
            return;
        }
        if matches!(key, VK_SPACE | VK_RETURN) {
            if let Some(a) = self.focus {
                if !matches!(a, Action::Edit(_)) {
                    self.act(a);
                    return;
                }
            }
            if key != VK_RETURN {
                return;
            }
        }
        let rev = key == VK_UP || key == VK_TAB && GetKeyState(VK_SHIFT as i32) < 0;
        if key == VK_PRIOR || key == VK_NEXT {
            self.scroll = (self.scroll + if key == VK_PRIOR { -4 } else { 4 }).clamp(0, self.limit);
            self.redraw();
            return;
        }
        if !matches!(key, VK_TAB | VK_DOWN | VK_UP | VK_RETURN) {
            return;
        }
        let mut actions: Vec<_> = self.hits.iter().map(|x| x.action).collect();
        actions.dedup();
        if actions.is_empty() {
            return;
        }
        let current = edit.map(Action::Edit).or(self.focus);
        let idx = current.and_then(|a| actions.iter().position(|x| *x == a));
        let in_list = |a: &Action| {
            matches!(
                a,
                Action::Choose(_)
                    | Action::LogRow(_)
                    | Action::LogSwitch(_)
                    | Action::Use(_)
                    | Action::Expand(_)
                    | Action::ExcludeApp(_)
                    | Action::Configure(_)
                    | Action::Category(4..)
            )
        };
        if let Some(i) = idx.filter(|i| in_list(&actions[*i])) {
            let first = actions.iter().position(in_list);
            let last = actions.iter().rposition(in_list);
            if rev && first == Some(i) && self.scroll > 0 {
                self.scroll -= 1;
                self.focus_edge = -1;
                self.redraw();
                return;
            }
            if !rev && last == Some(i) && self.scroll < self.limit {
                self.scroll += 1;
                self.focus_edge = 1;
                self.redraw();
                return;
            }
        }
        let ix = if rev {
            idx.unwrap_or(0).checked_sub(1).unwrap_or(actions.len() - 1)
        } else {
            idx.map(|i| (i + 1) % actions.len()).unwrap_or(0)
        };
        let action = actions[ix];
        self.focus = Some(action);
        if let Action::Edit(i) = action {
            SetFocus(self.edits[i]);
        } else {
            SetFocus(self.h);
        }
        self.redraw();
    }
    unsafe fn message(&mut self, msg: u32, w: usize, l: isize) -> Option<isize> {
        let h = self.h;
        if msg == self.restart {
            self.registered = false;
            self.tray_update(None);
            return Some(0);
        }
        if self.scene.is_some()
            && matches!(
                msg,
                WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_MOUSEWHEEL | WM_KEYDOWN
            )
        {
            if self.closing() {
                return Some(0);
            }
            // A click on a moving row must not activate a different target after layout.
            let moving = self.moving_target((l >> 16) as i16 as i32);
            self.finish_scene();
            if moving && matches!(msg, WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP) {
                return Some(0);
            }
        }
        match msg {
            WM_PAINT | WM_PRINTCLIENT => {
                let frame_start = Instant::now();
                if self.bell_started.is_some_and(|start| {
                    !self.motion || start.elapsed().as_secs_f32() >= motion::BELL_DURATION
                }) {
                    self.bell_started = None;
                }
                let phase = if msg == WM_PAINT {
                    self.step_scene()
                } else {
                    self.scene_phase()
                };
                let mut ps = PAINTSTRUCT::default();
                let dc = if msg == WM_PAINT {
                    BeginPaint(h, &mut ps)
                } else {
                    w as HDC
                };
                let mut rect = RECT::default();
                GetClientRect(h, &mut rect);
                if rect.right > 0 && rect.bottom > 0 {
                    let mut canvas = draw::Canvas::new(dc, rect.right, rect.bottom, self.scale);
                    if !self.draw_scene(&canvas, rect.right, rect.bottom, phase) {
                        self.paint(&mut canvas);
                    }
                    if self.focus_edge != 0 {
                        let mut list = self.hits.iter().map(|h| h.action).filter(|a| {
                            matches!(
                                a,
                                Action::Choose(_)
                                    | Action::LogRow(_)
                                    | Action::LogSwitch(_)
                                    | Action::Use(_)
                                    | Action::Expand(_)
                                    | Action::ExcludeApp(_)
                                    | Action::Configure(_)
                                    | Action::Category(4..)
                            )
                        });
                        self.focus = if self.focus_edge < 0 {
                            list.next()
                        } else {
                            list.next_back()
                        };
                        self.focus_edge = 0;
                        self.paint(&mut canvas);
                    }
                    BitBlt(dc, 0, 0, rect.right, rect.bottom, canvas.dc, 0, 0, SRCCOPY);
                }
                if msg == WM_PAINT {
                    EndPaint(h, &ps);
                    if self.transition.is_some_and(|(a, _)| self.phase(a) >= 1.) {
                        self.transition = None;
                    }
                    if self.page == Page::Updates && self.scene.is_none() && IsWindowVisible(h) != 0
                    {
                        self.mark_update_read();
                    }
                    if self.motion
                        && IsWindowVisible(h) != 0
                        && (self.scene.is_some()
                            || self.bell_started.is_some()
                            || self.transition.is_some()
                            || self.page == Page::Settings && self.driver_opening.is_some()
                            || self.page == Page::Files && !self.busy.is_empty()
                            || self.page == Page::Main
                                && (self.show_header_progress() || self.busy == "Очистка")
                            || matches!(self.page, Page::Updates | Page::Installing)
                                && self.updates.busy())
                    {
                        // Relative waitable timer deadlines are negative, in 100 ns units.
                        let budget = 10_000_000 / i64::from(self.refresh_hz);
                        let spent = (frame_start.elapsed().as_nanos() / 100) as i64;
                        let due = -(budget - spent).max(1);
                        if self.frame_timer.is_null()
                            || SetWaitableTimer(self.frame_timer, &due, 0, None, null(), 0) == 0
                        {
                            SetTimer(h, 5, 10, None);
                        }
                    }
                }
            }
            WM_ERASEBKGND => return Some(1),
            WM_ACTIVATE
                if w as u16 == WA_INACTIVE as u16
                    && IsWindowVisible(h) != 0
                    && IsWindowEnabled(h) != 0
                    && !self.closing()
                    && self.page != Page::Installing
                    && (l == 0 || GetAncestor(l as HWND, GA_ROOTOWNER) != h) =>
            {
                // Preserve unfinished rules without committing or enabling them.
                if matches!(self.page, Page::Setup | Page::Preview | Page::Suggest) {
                    self.resume_draft = Some(self.page);
                    if matches!(self.busy, "Поиск папок" | "Просмотр") {
                        self.cancel.store(true, Ordering::Relaxed);
                    }
                }
                self.tip("");
                self.hide();
            }
            WM_CLOSE => self.act(Action::Close),
            WM_DESTROY => self.destroy(),
            WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                self.finish_scene();
                if msg == WM_SETTINGCHANGE {
                    self.motion = motion_enabled();
                }
                if IsWindowVisible(h) != 0 {
                    self.position()
                }
            }
            WM_COMMAND if (w >> 16) == EN_CHANGE as usize => self.changed(l as HWND),
            WM_MOUSEMOVE | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                let pt = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                if msg != WM_MOUSEMOVE
                    && self
                        .popup_bounds
                        .as_ref()
                        .is_some_and(|rect| PtInRect(rect, pt) == 0)
                {
                    self.tip("");
                    self.back();
                    return Some(0);
                }
                if msg == WM_MBUTTONUP {
                    return None;
                }
                let hit = self.hits.iter().find(|r| PtInRect(&r.rect, pt) != 0);
                let a = hit.map(|it| it.action);
                if msg == WM_MOUSEMOVE {
                    if a.is_some() {
                        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    }
                    if a != self.hover {
                        let tip = hit.map(|it| it.tip.clone()).unwrap_or_default();
                        if a == Some(Action::Bell) && self.motion && self.bell_started.is_none() {
                            self.bell_started = Some(Instant::now());
                        }
                        self.hover = a;
                        self.tip(&tip);
                        self.redraw();
                        let mut t = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                            dwFlags: TME_LEAVE,
                            hwndTrack: h,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut t);
                    }
                } else if let Some(a) = a {
                    self.tip("");
                    self.focus = None;
                    SetFocus(self.h);
                    if msg == WM_LBUTTONUP {
                        self.act(a)
                    } else {
                        self.context(a)
                    }
                }
            }
            WM_MOUSELEAVE => {
                self.hover = None;
                self.redraw()
            }
            WM_MOUSEWHEEL => {
                if matches!(
                    self.page,
                    Page::Apps
                        | Page::Installed
                        | Page::Suggest
                        | Page::Confirm { .. }
                        | Page::LogFolders(_)
                        | Page::LogFiles
                ) {
                    self.scroll =
                        (self.scroll - ((w >> 16) as i16 as i32).signum() * 2).clamp(0, self.limit);
                    self.hover = None;
                    if matches!(self.page, Page::LogFolders(_) | Page::LogFiles) {
                        self.focus = None;
                    }
                    self.tip("");
                    self.redraw();
                }
            }
            WM_KEYDOWN => self.key(w as _),
            WM_POWERBROADCAST
                if matches!(w as u32, PBT_APMPOWERSTATUSCHANGE | PBT_APMRESUMEAUTOMATIC) =>
            {
                self.power_changed();
                return Some(1);
            }
            WM_TIMER => match w {
                1 => self.scheduled_scan(),
                11 => self.deliver_notices(),
                12 => self.pause_scan_if_needed(),
                2 if self.busy == "Очистка" => {
                    self.tray_update(None);
                    if !self.motion && IsWindowVisible(h) != 0 {
                        self.redraw();
                    }
                }
                3 => self.tray_update(None),
                6 if self.page != Page::Installing => self.driver_tick(),
                10 => self.update_tick(),
                7 => self.log_tick(),
                8 => self.archive_tick(),
                9 if self.page != Page::Installing => self.hang_tick(),
                4 => {
                    KillTimer(h, 4);
                    self.finish()
                }
                5 => {
                    KillTimer(h, 5);
                    if IsWindowVisible(h) != 0 {
                        self.redraw()
                    }
                }
                _ => (),
            },
            DONE => self.finish(),
            DRIVER_READY if self.driver_opening.is_some() => self.hide(),
            OPEN => self.show(Page::Main),
            ICON => match l as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => self.show(Page::Main),
                WM_RBUTTONUP if !self.quit => {
                    let enabled = self.page != Page::Installing;
                    if tray::popup(h, vec![(1, "Выход".into(), enabled)]) == 1 {
                        self.act(Action::Quit);
                    }
                }
                NIN_BALLOONUSERCLICK if self.cleanup_balloon => self.show(Page::ResultPage),
                _ => (),
            },
            _ => return None,
        }
        Some(0)
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg == WM_CTLCOLOREDIT || msg == WM_CTLCOLORSTATIC {
        let dc = w as HDC;
        SetTextColor(dc, draw::bgr(draw::WHITE));
        SetBkColor(dc, draw::bgr(draw::FIELD));
        SetDCBrushColor(dc, draw::bgr(draw::FIELD));
        return GetStockObject(DC_BRUSH) as _;
    }
    let handled = STATE.with(|cell| match cell.try_borrow_mut() {
        std::result::Result::Ok(mut slot) => slot.as_mut().and_then(|u| u.message(msg, w, l)),
        Err(_) => {
            if msg == DONE {
                SetTimer(h, 4, 50, None);
            }
            None
        }
    });
    handled.unwrap_or_else(|| DefWindowProcW(h, msg, w, l))
}
pub unsafe fn run() {
    let start = Instant::now();
    let Some(path) = Paths::load() else { return };
    // Only a new output directory is accepted. An inspection never joins a live session.
    if path.inspect && (!path.dir.is_absolute() || fs::create_dir(&path.dir).is_err()) {
        return;
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&path.dir.to_string_lossy().to_lowercase(), &mut hash);
    // Share the instance lock with Slate while both names use the same preferences.
    let name = wide(format!("Slate.{}", std::hash::Hasher::finish(&hash)));
    let mutex = CreateMutexW(null(), 0, name.as_ptr());
    if mutex.is_null() {
        return;
    }
    if GetLastError() == ERROR_ALREADY_EXISTS {
        for _ in 0..50 {
            let existing = FindWindowW(name.as_ptr(), null());
            if !existing.is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(existing, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(existing, OPEN, 0, 0);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        return;
    }
    let _ = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
    let mut token = 0;
    let mut init = GdiplusStartupInput::default();
    init.GdiplusVersion = 1;
    GdiplusStartup(&mut token, &init, null_mut());
    let instance = GetModuleHandleW(null());
    let mut wc = WNDCLASSW::default();
    wc.hInstance = instance;
    wc.lpfnWndProc = Some(proc);
    wc.lpszClassName = name.as_ptr();
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.hIcon = LoadIconW(instance, 101 as _);
    if RegisterClassW(&wc) == 0 {
        return;
    }
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        name.as_ptr(),
        wide("RustMew").as_ptr(),
        WS_POPUP | WS_CLIPCHILDREN,
        0,
        0,
        view::WIDTH,
        view::MAIN_HEIGHT,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if h.is_null() {
        return;
    }
    SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
    InitCommonControls();
    let tooltip = CreateWindowExW(
        WS_EX_TOPMOST,
        TOOLTIPS_CLASSW,
        null(),
        WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX,
        0,
        0,
        0,
        0,
        h,
        null_mut(),
        instance,
        null(),
    );
    SendMessageW(tooltip, TTM_SETMAXTIPWIDTH, 0, 560);
    let edits = [0, 1, 2].map(|i| {
        CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            null(),
            WS_CHILD
                | WS_TABSTOP
                | if i == 2 {
                    WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32
                } else {
                    ES_AUTOHSCROLL as _
                },
            0,
            0,
            0,
            0,
            h,
            (20 + i) as _,
            instance,
            null(),
        )
    });
    if fs::create_dir_all(&path.dir).is_err() {
        MessageBoxW(
            h,
            wide("Не удалось создать папку настроек RustMew.").as_ptr(),
            wide("RustMew").as_ptr(),
            MB_OK,
        );
        return;
    }
    let pref = if path.inspect {
        Prefs::default()
    } else {
        Prefs::load(&path)
    };
    language::set(pref.english);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut ui = Ui {
        worker: ui::worker(),
        cadence: background::Cadence::current(),
        scan_started: start,
        auto_scan: Default::default(),
        pending_notices: Default::default(),
        h,
        path,
        pref,
        driver: Default::default(),
        driver_opening: None,
        found_files: Default::default(),
        updates: Default::default(),
        logs: Default::default(),
        hangs: Default::default(),
        cleanup_balloon: false,
        apps: vec![],
        all: vec![],
        scan: None,
        last: String::new(),
        notice: String::new(),
        busy: "",
        cancel: Arc::default(),
        progress: Arc::default(),
        progress_frame: (0., start),
        quit: false,
        page: Page::Main,
        tray: [null_mut(); 3],
        registered: false,
        restart: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
        scale: 1.,
        origin: POINT::default(),
        hidden_before: false,
        popup_bounds: None,
        resume_draft: None,
        hits: vec![],
        focus: None,
        focus_edge: 0,
        hover: None,
        bell_started: None,
        motion: motion_enabled(),
        scene: None,
        frame_timer: null_mut(),
        refresh_hz: 60,
        transition: None,
        busy_since: start,
        expanded: Default::default(),
        offset: 0,
        scroll: 0,
        limit: 0,
        filter: String::new(),
        edits,
        editfont: null_mut(),
        draft: Default::default(),
        found: vec![],
        icons: Default::default(),
        tooltip,
        text: vec![],
        tx,
        rx,
    };
    if ui.path.inspect {
        let result = super::inspection::run(&mut ui);
        DestroyWindow(h);
        GdiplusShutdown(token);
        CoUninitialize();
        CloseHandle(mutex);
        if result.is_err() {
            std::process::exit(1)
        }
        return;
    }
    for i in 0..3 {
        ui.reload_icon(i)
    }
    ui.tray_update(None);
    ui.path.trace(&format!(
        "tray {} {} us icons={}",
        ui.registered,
        start.elapsed().as_micros(),
        ui.tray.iter().all(|i| !i.is_null())
    ));
    ui.schedule_logs();
    ui.schedule_archives();
    ui.schedule_hangs();
    let timer = CreateWaitableTimerExW(
        null(),
        null(),
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
        TIMER_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
    );
    ui.frame_timer = timer;

    ui.scheduled_scan();
    STATE.with(|slot| *slot.borrow_mut() = Some(ui));
    let mut msg = MSG::default();
    loop {
        let wait = MsgWaitForMultipleObjectsEx(
            (!timer.is_null()) as u32,
            &timer,
            INFINITE,
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        );
        if wait == WAIT_FAILED {
            break;
        }
        if !timer.is_null() && wait == WAIT_OBJECT_0 && IsWindowVisible(h) != 0 {
            InvalidateRect(h, null(), 0);
        }
        if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
            continue;
        }
        if msg.message == WM_QUIT {
            break;
        }
        if msg.message == WM_KEYDOWN
            && edits.contains(&msg.hwnd)
            && matches!(msg.wParam as u16, VK_TAB | VK_ESCAPE | VK_RETURN | VK_APPS)
        {
            SendMessageW(h, WM_KEYDOWN, msg.wParam, msg.lParam);
            continue;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if !timer.is_null() {
        CloseHandle(timer);
    }
    let restart = STATE.with(|s| s.borrow_mut().take().and_then(|u| u.updates.restart));
    DestroyWindow(h);
    GdiplusShutdown(token);
    CoUninitialize();
    CloseHandle(mutex);
    if let Some(paths) = restart {
        update::relaunch(paths);
    }
}
