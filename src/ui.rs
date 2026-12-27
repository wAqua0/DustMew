use super::*;

use scanner::{Scan, Stat};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use windows_sys::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETLIMITTEXT};
use Action::*;
use Page::*;
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Page {
    Main,
    Settings,
    Tools,
    Smart,
    Files,
    Themes,
    Updates,
    Installing,
    LogPage,
    LogFolders(logs::List),
    LogFiles,
    LogDelete(usize),
    LogEnable(usize),
    Apps,
    Add,
    Installed,
    Setup,
    Preview,
    Suggest,
    Confirm { bin_only: bool },
    ResultPage,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Close,
    Back,
    OpenSettings,
    OpenTools,
    Language(bool),
    OpenSmart,
    Threshold(u32),
    SmartApps,
    FindLarge,
    FindDuplicates,
    FilePage(bool),
    Reveal(usize),
    OpenThemes,
    Bell,
    CheckUpdate,
    InstallUpdate,
    Rescan,
    Driver,
    Logs,
    LogAlerts,
    LogReview,
    LogArchives,
    LogAdd,
    LogForget,
    LogRow(usize),
    LogSwitch(usize),
    LogExplorer,
    LogAccept,
    LogUp,
    LogDown,
    ToggleHangs,
    Theme(bool),
    LastResult,
    Quit,
    Category(usize),
    ShowApps,
    Expand(usize),
    ExcludeApp(usize),
    Plus,
    Switch(usize),
    Pick(&'static str),
    Choose(usize),
    Browse,
    Find,
    Sub,
    Review,
    Save,
    Use(usize),
    Accept,
    Clean,
    EmptyBin,
    Delete,
    Stop,
    Prev,
    Next,
    Configure(usize),
    Edit(usize),
}
pub struct Hit {
    pub rect: RECT,
    pub action: Action,
    pub tip: String,
}
pub enum Reply {
    Scanned(io::Result<(Vec<App>, Vec<App>, Scan)>, u128),
    Bin(scanner::Stat),
    Cleaned(String, u64),
    FilesFound(finder::Report),
    Reviewed(io::Result<(File, Stat)>),
    Found(Vec<(PathBuf, u64)>),
}
pub const DONE: u32 = WM_APP + 2;
pub const OPEN: u32 = WM_APP + 3;
pub const ICON: u32 = WM_APP + 1;
pub const DRIVER_READY: u32 = WM_APP + 4;
#[derive(Default)]
pub struct Draft {
    pub app: App,
    pub name: String,
    pub root: PathBuf,
    pub recursive: bool,
    pub id: String,
    pub rule: Option<Custom>,
    pub preview: Option<BufReader<File>>,
    pub pages: Vec<u64>,
    pub page: usize,
    pub stat: Stat,
    pub reviewed: bool,
}
type Job = Box<dyn FnOnce() + Send>;

// Exiting the issuing thread signals pending Windows directory watches.
// Sleep on the channel between jobs so unchanged manifests stay reusable.
pub fn worker() -> std::sync::mpsc::Sender<Job> {
    let (tx, rx) = std::sync::mpsc::channel::<Job>();
    std::thread::spawn(move || {
        for job in rx {
            job();
        }
    });
    tx
}

pub struct Ui {
    pub worker: std::sync::mpsc::Sender<Job>,
    pub cadence: background::Cadence,
    pub scan_started: Instant,
    pub auto_scan: background::AutoScan,
    pub pending_notices: BTreeMap<background::Notice, String>,
    pub h: HWND,
    pub path: Paths,
    pub pref: Prefs,
    pub driver: Option<std::thread::JoinHandle<bool>>,
    pub driver_opening: Option<Instant>,
    pub found_files: finder::Report,
    pub updates: update::Updates,
    pub logs: logs::Monitor,
    pub hangs: hangs::Monitor,
    pub cleanup_balloon: bool,
    pub apps: Vec<App>,
    pub all: Vec<App>,
    pub scan: Option<Scan>,
    pub last: String,
    pub notice: String,
    pub busy: &'static str,
    pub cancel: Arc<AtomicBool>,
    pub progress: Arc<AtomicU64>,
    pub progress_frame: (f32, Instant),
    pub quit: bool,
    pub page: Page,
    pub tray: [HICON; 3],
    pub registered: bool,
    pub restart: u32,
    pub scale: f32,
    pub origin: POINT,
    pub hidden_before: bool,
    pub popup_bounds: Option<RECT>,
    pub resume_draft: Option<Page>,
    pub hits: Vec<Hit>,
    pub focus: Option<Action>,
    pub focus_edge: i32,
    pub hover: Option<Action>,
    pub bell_started: Option<Instant>,
    pub motion: bool,
    pub scene: Option<motion::Scene>,
    pub frame_timer: HANDLE,
    pub refresh_hz: u32,
    pub transition: Option<(Action, Instant)>,
    pub busy_since: Instant,
    pub expanded: BTreeSet<String>,
    pub offset: i32,
    pub scroll: i32,
    pub limit: i32,
    pub filter: String,
    pub edits: [HWND; 3],
    pub editfont: HFONT,
    pub draft: Draft,
    pub found: Vec<(PathBuf, u64)>,
    pub icons: HashMap<String, HICON>,
    pub tooltip: HWND,
    pub text: Vec<u16>,
    pub tx: std::sync::mpsc::Sender<Reply>,
    pub rx: std::sync::mpsc::Receiver<Reply>,
}
impl Ui {
    pub fn total(&self) -> (u64, u64) {
        self.scan
            .as_ref()
            .map(|s| s.selected(&s.cleanup_ids(&self.pref)))
            .unwrap_or_default()
    }
    pub fn save(&mut self) {
        if self.pref.save(&self.path).is_err() {
            self.warn("Не удалось сохранить настройки.")
        }
        self.tray_update(None);
    }
    pub fn redraw(&self) {
        unsafe {
            InvalidateRect(self.h, null(), 0);
        }
    }
    pub fn phase(&self, action: Action) -> f32 {
        match self.transition {
            Some((a, start)) if a == action && self.motion => {
                let duration = match action {
                    Sub => 0.24,
                    Category(_) if self.page == Apps => 0.24,
                    _ => 0.10,
                };
                (start.elapsed().as_secs_f32() / duration).min(1.)
            }
            _ => 1.,
        }
    }
    pub fn warn(&self, t: &str) {
        unsafe {
            MessageBoxW(
                self.h,
                wide(language::display(t).as_ref()).as_ptr(),
                wide("RustMew").as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
    pub fn start(
        &mut self,
        label: &'static str,
        work: impl FnOnce(Paths, Arc<AtomicBool>) -> Reply + Send + 'static,
    ) {
        if !self.busy.is_empty() {
            return;
        }
        if label == "Очистка" {
            self.progress_frame = (0., Instant::now());
            unsafe {
                SetTimer(self.h, 2, 900, None);
            }
        }
        self.busy = label;
        self.busy_since = Instant::now();
        self.cancel = Arc::default();
        self.progress.store(0, Ordering::Relaxed);
        let h = self.h as usize;
        let p = self.path.clone();
        let stop = self.cancel.clone();
        let tx = self.tx.clone();
        self.tray_update(None);
        self.redraw();
        self.worker
            .send(Box::new(move || {
                let result = work(p, stop);
                let _ = tx.send(result);
                unsafe {
                    PostMessageW(h as _, DONE, 0, 0);
                }
            }))
            .expect("RustMew scan worker stopped");
    }
    pub fn refresh(&mut self) {
        self.scan_files(false);
    }
    pub fn scan_files(&mut self, scheduled: bool) {
        if !self.busy.is_empty() {
            return;
        }
        self.scan_started = Instant::now();
        self.auto_scan = if scheduled {
            unsafe {
                SetTimer(self.h, 12, 3000, None);
            }
            background::AutoScan::Running
        } else {
            background::AutoScan::Idle
        };
        unsafe {
            SetTimer(self.h, 1, self.cadence.scan_ms, None);
        }
        let previous = if scheduled { self.scan.clone() } else { None };
        let pref = self.pref.clone();
        self.start("Проверка", move |p, stop| {
            let start = Instant::now();
            let (apps, all) = discovery::detect(&p, &pref, &stop);
            let rules = rules(&p, &pref, &apps);
            let scan = scanner::scan(
                &p,
                rules,
                &stop,
                None,
                &pref.disabled_logs,
                previous.as_ref(),
            );
            Reply::Scanned(scan.map(|s| (apps, all, s)), start.elapsed().as_millis())
        })
    }
    pub fn finish(&mut self) {
        let Ok(msg) = self.rx.try_recv() else { return };
        unsafe {
            KillTimer(self.h, 2);
        }
        self.busy = "";
        if self.quit {
            self.exit();
            return;
        }
        let stopped = self.cancel.load(Ordering::Relaxed);
        let scheduled = self.auto_scan == background::AutoScan::Running;
        if matches!(msg, Reply::Scanned(..)) {
            unsafe {
                KillTimer(self.h, 12);
            }
            if self.auto_scan == background::AutoScan::Deferred {
                // Keep the last complete snapshot until the deferred job can run.
                self.tray_update(None);
                self.redraw();
                return;
            }
            self.auto_scan = background::AutoScan::Idle;
        }
        match msg {
            Reply::Scanned(Ok((apps, all, s)), ms) if s.complete && !stopped => {
                self.apps = apps;
                self.all = all;
                self.notice = if s.stats.iter().any(|s| !s.status.is_empty()) {
                    "Не полностью".into()
                } else {
                    self.last = now();
                    String::new()
                };
                self.scan = Some(s);
                self.sort();
                self.path.trace(&format!(
                    "scan {ms} ms apps={} total={} installed={}",
                    self.apps.len(),
                    self.total().0,
                    self.all.len()
                ));
                self.hits.clear();
                self.focus = None;
                if self.page == Apps && unsafe { IsWindowVisible(self.h) != 0 } {
                    self.position()
                }
                if scheduled
                    && self.pref.smart_gb != 0
                    && self.driver.is_none()
                    && unsafe { IsWindowVisible(self.h) == 0 }
                    && !self.gaming()
                {
                    if let Some(ids) = self.scan.as_ref().unwrap().smart_ids(&self.pref) {
                        self.clean_selected(ids);
                    }
                }
            }
            Reply::Scanned(_, _) => {
                self.scan = None;
                self.notice = if stopped {
                    "Остановлено"
                } else {
                    "Ошибка проверки"
                }
                .into();
            }
            Reply::Bin(stat) if !stopped => {
                if let Some(scan) = &mut self.scan {
                    if let Some(i) = scan.rules.iter().position(|r| r.id == recycle::ID) {
                        scan.stats[i] = stat;
                        if self.notice == "Не полностью"
                            && scan.stats.iter().all(|s| s.status.is_empty())
                        {
                            self.notice.clear();
                        }
                    }
                }
            }
            Reply::FilesFound(files) if !stopped && self.page == Files => self.found_files = files,
            Reply::Cleaned(result, bytes) => {
                self.pref.record_cleanup(bytes, periods()[0]);
                self.pref.last_cleanup = result.clone();
                if self.pref.save_settings(&self.path).is_err() {
                    self.warn("Не удалось сохранить результат очистки.");
                }
                self.path.trace(&result);
                if self.pref.notify {
                    self.notify(background::Notice::Cleanup, result)
                }
                self.refresh()
            }
            Reply::Found(v) if !stopped => {
                self.found = v;
                self.go(Suggest)
            }
            Reply::Reviewed(Ok((file, stat))) if !stopped => {
                self.draft.stat = stat;
                self.draft.preview = Some(BufReader::new(file));
                self.draft.pages = vec![0];
                self.draft.page = 0;
                self.go(Preview)
            }
            Reply::Reviewed(Err(_)) => self.warn("Не удалось прочитать папку."),
            _ => (),
        }
        self.tray_update(None);
        self.redraw();
    }
    pub fn sort(&mut self) {
        if let Some(scan) = &self.scan {
            self.apps.sort_by_cached_key(|a| {
                let mut selected = false;
                let mut total = 0;
                for (r, s) in scan
                    .rules
                    .iter()
                    .zip(&scan.stats)
                    .filter(|(r, _)| r.owner == a.id)
                {
                    selected |= r.included(&self.pref);
                    total += s.bytes
                }
                (!selected, std::cmp::Reverse(total), a.name.to_lowercase())
            });
        }
    }
    pub fn summary(&self) -> String {
        let mut s = String::new();
        if let Some(scan) = &self.scan {
            for (r, v) in scan.rules.iter().zip(&scan.stats) {
                if !r.included(&self.pref) || (r.automatic() && v.count == 0) {
                    continue;
                }
                let app = self
                    .apps
                    .iter()
                    .find(|a| a.id == r.owner)
                    .map(|a| format!("{}  /  ", a.name))
                    .unwrap_or_default();
                s += &format!("{}{}    {}\r\n", app, r.title, size(v.bytes));
                if let Some(c) = &r.custom {
                    s += &format!("{}\r\n", c.root.display())
                }
                s += "\r\n";
            }
        }
        s
    }
    pub fn custom_selected(&self) -> bool {
        self.scan.as_ref().is_some_and(|s| {
            s.rules
                .iter()
                .any(|r| r.custom.is_some() && r.included(&self.pref))
        })
    }
    pub fn selected_bin_bytes(&self) -> Option<u64> {
        let scan = self.scan.as_ref()?;
        scan.rules.iter().zip(&scan.stats).find_map(|(rule, stat)| {
            (rule.id == recycle::ID && rule.included(&self.pref) && stat.count > 0)
                .then_some(stat.bytes)
        })
    }
    fn ask(&mut self, bin_only: bool) {
        let bin = self.selected_bin_bytes();
        if !self.busy.is_empty() || self.total().1 == 0 {
            return;
        }
        if self.pref.confirm || self.custom_selected() || bin.is_some() {
            let bytes = if bin_only {
                let Some(bytes) = bin else { return };
                bytes
            } else {
                self.total().0
            };
            self.path.trace(&format!("confirm {bytes}"));
            self.show(Confirm { bin_only });
        } else if !bin_only {
            self.delete(false)
        }
    }
    fn delete(&mut self, bin_only: bool) {
        if !self.busy.is_empty() {
            return;
        }
        let Some(scan) = &self.scan else { return };
        let mut selected = scan.cleanup_ids(&self.pref);
        if bin_only {
            selected.retain(|id| id == recycle::ID);
        }
        self.clean_selected(selected);
    }
    fn clean_selected(&mut self, selected: BTreeSet<String>) {
        let Some(scan) = self.scan.take() else { return };
        let disabled = self.pref.disabled_logs.clone();
        let progress = self.progress.clone();
        self.start("Очистка", move |p, stop| {
            let info = cleaner::clean(&p, scan, &selected, &stop, &progress, &disabled);
            Reply::Cleaned(info.report(&p), info.bytes)
        })
    }
    pub fn go(&mut self, page: Page) {
        if page != Settings {
            self.driver_opening = None;
        }
        self.finish_scene();
        let before = if self.page != page {
            self.before_change()
        } else {
            None
        };
        if self.page == Apps {
            self.offset = self.scroll
        }
        if matches!(self.page, LogFolders(_)) && page == LogFiles {
            self.logs.folder_scroll = self.scroll;
        }
        self.scroll = match (self.page, page) {
            (LogFiles, LogFolders(_)) => self.logs.folder_scroll,
            (_, LogDelete(_) | LogEnable(_))
            | (LogDelete(_), LogFiles)
            | (LogEnable(_), LogFolders(_)) => self.scroll,
            (_, Apps) => self.offset,
            _ => 0,
        };
        self.page = page;
        self.popup_bounds = None;
        self.bell_started = None;
        self.transition = None;
        self.focus = matches!(page, Confirm { .. } | LogDelete(_) | LogEnable(_)).then_some(Back);
        self.hover = None;
        self.hits.clear();
        let target = self.layout();
        self.present(before, target, None);
    }
    pub fn controls(&mut self) {
        unsafe {
            for h in self.edits {
                ShowWindow(h, SW_HIDE);
            }
            SetFocus(self.h);
            let h = view::HEIGHT;
            let configure = |idx: usize, x, y, w, height, value: &str, placeholder: &str| {
                let edit = self.edits[idx];
                let px = |v| draw::px(v, self.scale);
                SendMessageW(edit, WM_SETFONT, self.editfont as usize, 0);
                SendMessageW(edit, EM_SETLIMITTEXT, if idx == 2 { 0 } else { 120 }, 0);
                SetWindowTextW(edit, wide(value).as_ptr());
                if idx != 2 {
                    SendMessageW(
                        edit,
                        EM_SETCUEBANNER,
                        1,
                        wide(language::display(placeholder).as_ref()).as_ptr() as _,
                    );
                }
                SetWindowPos(
                    edit,
                    null_mut(),
                    px(x),
                    px(y),
                    px(w),
                    px(height),
                    SWP_NOZORDER | SWP_SHOWWINDOW | SWP_NOACTIVATE,
                );
            };
            match self.page {
                Apps if self.apps.len() > 8 => {
                    configure(0, 31, 102, 335, 23, &self.filter, "Найти приложение")
                }
                Installed => {
                    configure(0, 31, 77, 335, 23, "", "Найти приложение");
                    SetFocus(self.edits[0]);
                }
                Setup => {
                    configure(0, 67, 70, 303, 23, &self.draft.app.name, "Приложение");
                    configure(1, 121, 213, 249, 23, &self.draft.name, "Кэш изображений");
                    if !self.draft.root.as_os_str().is_empty() {
                        configure(2, 31, 143, 338, 60, &self.draft.root.to_string_lossy(), "");
                    }
                }
                Preview => {
                    let d = &mut self.draft;
                    let mut text = format!("{}\r\n\r\n", d.root.display());
                    if let Some(reader) = d.preview.as_mut() {
                        let _ = reader.seek(SeekFrom::Start(d.pages[d.page]));
                        for _ in 0..150 {
                            if !matches!(reader.read_line(&mut text),Ok(n) if n>0) {
                                break;
                            }
                        }
                        d.pages.truncate(d.page + 1);
                        if reader.fill_buf().is_ok_and(|b| !b.is_empty()) {
                            if let Ok(pos) = reader.stream_position() {
                                d.pages.push(pos)
                            }
                        }
                    }
                    configure(2, 30, 106, 340, h - 221, &text, "");
                }
                Confirm { bin_only: false } if self.custom_selected() => {
                    configure(2, 54, 118, 292, 108, &self.summary(), "")
                }
                _ => (),
            }
        }
    }
    pub fn changed(&mut self, h: HWND) {
        unsafe {
            let mut buf = [0; 160];
            GetWindowTextW(h, buf.as_mut_ptr(), 160);
            let v = from_wide(&buf);
            match self.page {
                Apps => {
                    if v != self.filter {
                        self.filter = v;
                        self.scroll = 0;
                    }
                }
                Setup => {
                    if h == self.edits[0] {
                        self.draft.app.name = v
                    } else if h == self.edits[1] {
                        self.draft.name = v
                    }
                }
                Installed => self.scroll = 0,
                _ => (),
            }
            self.redraw()
        }
    }
    fn setup(&mut self, mut a: App, c: Option<Custom>) {
        if !scanner::plain(&a.exe, false) {
            self.warn("Для проверки приложения укажите его исполняемый файл.");
            let Some(exe) = (unsafe { discovery::pick(self.h, "exe") }) else {
                return;
            };
            a.exe = exe.clone();
            a.icon = exe.to_string_lossy().into();
        }
        self.draft = Draft {
            app: a,
            name: "Кэш".into(),
            ..Default::default()
        };
        if let Some(c) = c {
            self.draft.id = c.id;
            self.draft.root = c.root;
            self.draft.name = c.name;
            self.draft.recursive = c.recursive;
        }
        self.go(Setup)
    }
    fn choose(&mut self, mut a: App) {
        if let Some(m) = self
            .all
            .iter()
            .find(|x| !x.exe.as_os_str().is_empty() && x.exe == a.exe)
        {
            a = m.clone()
        }
        if CATALOG.lines().any(|l| l.split('|').next() == Some(&a.id)) {
            self.pref.hidden.remove(&a.id);
            self.expanded.insert(a.id.clone());
            self.save();
            self.go(Apps);
            self.refresh();
        } else {
            self.setup(a, None)
        }
    }
    pub fn back(&mut self) {
        if self.page == Files {
            self.cancel.store(true, Ordering::Relaxed);
            self.found_files = Default::default();
            self.go(Tools);
            return;
        }
        if matches!(self.busy, "Поиск папок" | "Просмотр") {
            self.cancel.store(true, Ordering::Relaxed);
            return;
        }
        match self.page {
            Main => self.hide(),
            Installing => return,
            Confirm { .. } | ResultPage if self.hidden_before => {
                self.hidden_before = false;
                self.hide()
            }
            Themes | LogPage | ResultPage | Tools => self.go(Settings),
            Smart => self.go(Tools),
            LogFolders(_) => self.go(LogPage),
            LogFiles => self.go(LogFolders(logs::List::Review)),
            LogDelete(_) => self.go(LogFiles),
            LogEnable(_) => self.go(LogFolders(logs::List::Archives)),
            Preview | Suggest => self.go(Setup),
            Installed => self.go(Add),
            Add | Setup => {
                self.draft = Draft::default();
                self.go(Apps)
            }
            _ => {
                self.draft = Draft::default();
                self.go(Main)
            }
        }
    }
    pub fn act(&mut self, act: Action) {
        if self.page == Installing {
            return;
        }
        if !self.busy.is_empty()
            && !matches!(
                act,
                Close
                    | Stop
                    | Back
                    | OpenSettings
                    | OpenThemes
                    | Bell
                    | CheckUpdate
                    | Quit
                    | Switch(_)
                    | Theme(_)
                    | Category(_)
                    | ShowApps
                    | Expand(_)
                    | Edit(_)
            )
        {
            return;
        }
        match act {
            Edit(i) => unsafe {
                SetFocus(self.edits[i]);
            },
            Close if matches!(self.page, Confirm { .. }) => self.back(),
            Close => self.hide(),
            Back => self.back(),
            Stop => {
                self.cancel.store(true, Ordering::Relaxed);
            }
            OpenSettings => self.go(Settings),
            OpenTools => self.go(Tools),
            Language(english) => {
                self.pref.english = english;
                language::set(english);
                self.save();
                self.redraw();
            }
            OpenSmart => self.go(Smart),
            FindLarge | FindDuplicates => self.find_files(act == FindDuplicates),
            FilePage(_) | Reveal(_) => self.file_action(act),
            Threshold(_) | SmartApps => {
                let old = (self.pref.smart_gb, self.pref.smart_apps);
                if let Threshold(value) = act {
                    self.pref.smart_gb = value;
                } else {
                    self.pref.smart_apps = !self.pref.smart_apps;
                }
                if self.pref.save_settings(&self.path).is_err() {
                    (self.pref.smart_gb, self.pref.smart_apps) = old;
                    self.warn("Не удалось сохранить настройки.");
                }
                self.redraw();
            }
            OpenThemes => self.go(Themes),
            Bell => {
                if self.updates.available().is_none() {
                    self.check_update();
                }
                self.go(Updates);
            }
            CheckUpdate => self.check_update(),
            InstallUpdate => self.install_update(),
            Rescan => {
                self.go(Main);
                self.refresh();
            }
            Driver => self.open_drivers(),
            Logs => self.go(LogPage),
            LogAlerts | LogReview | LogArchives | LogAdd | LogForget | LogRow(_) | LogSwitch(_)
            | LogExplorer | LogAccept | LogUp | LogDown => self.log_action(act),
            ToggleHangs => {
                self.pref.watch_hangs = !self.pref.watch_hangs;
                self.schedule_hangs();
                self.save();
            }
            LastResult => self.go(ResultPage),
            Theme(white) => {
                if self.pref.white_theme != white {
                    self.pref.white_theme = white;
                    for i in 0..self.tray.len() {
                        self.reload_icon(i);
                    }
                    self.save();
                }
                self.go(Settings);
            }
            Quit => self.exit(),
            Switch(i) => {
                match i {
                    0 => {
                        self.pref.notify = !self.pref.notify;
                        if !self.pref.notify {
                            self.deliver_notices();
                        }
                        self.check_update_if_due();
                    }
                    1 => self.pref.confirm = !self.pref.confirm,
                    _ => {
                        if self.path.startup(!self.pref.startup).is_ok() {
                            self.pref.startup = !self.pref.startup
                        } else {
                            self.warn("Не удалось изменить автозагрузку.")
                        }
                    }
                }
                self.save()
            }
            Category(i) => {
                if let Some(r) = self.scan.as_ref().and_then(|s| s.rules.get(i)) {
                    if r.automatic() {
                        self.context(act);
                        return;
                    }
                    if !self.pref.selected.remove(&r.id) {
                        if r.custom.is_some() && !r.active(&self.path) {
                            self.warn("Путь изменился. Откройте «Изменить правило» и проверьте папку заново.");
                            return;
                        }
                        self.pref.selected.insert(r.id.clone());
                    }
                    self.save()
                }
            }
            ShowApps => self.go(Apps),
            ExcludeApp(i) => {
                let id = self.apps[i].id.clone();
                if !self.pref.excluded_apps.remove(&id) {
                    self.pref.excluded_apps.insert(id);
                }
                self.save();
                self.redraw();
            }
            Expand(i) => {
                self.finish_scene();
                let before = self.before_change();
                let id = self.apps[i].id.clone();
                let opening = !self.expanded.remove(&id);
                if opening {
                    self.expanded.insert(id);
                }
                let target = self.layout();
                let cut = self
                    .hits
                    .iter()
                    .find(|h| h.action == act)
                    .map(|h| h.rect.bottom);
                if opening {
                    if let Some(hit) = self.hits.iter().find(|h| h.action == Expand(i)) {
                        let below =
                            view::HEIGHT - 12 - (hit.rect.bottom as f32 / self.scale) as i32;
                        let children = self
                            .scan
                            .as_ref()
                            .map(|s| {
                                s.rules
                                    .iter()
                                    .filter(|r| r.owner == self.apps[i].id)
                                    .count()
                            })
                            .unwrap_or_default() as i32;
                        let automatic = self.scan.as_ref().is_some_and(|s| {
                            s.rules
                                .iter()
                                .any(|r| r.owner == self.apps[i].id && r.automatic())
                        });
                        let need =
                            (children * 30 + 29 + if automatic { 30 } else { 0 } - below).max(0);
                        let visible_before = self
                            .hits
                            .iter()
                            .take_while(|x| x.action != Expand(i))
                            .filter(|x| {
                                matches!(
                                    x.action,
                                    Expand(_) | Category(4..) | Configure(_) | ExcludeApp(_)
                                )
                            })
                            .count() as i32;
                        self.scroll += ((need + 36) / 37).min(visible_before);
                    }
                }
                self.present(before, target, cut.map(|y| (i, y, opening)));
            }
            Configure(i) => self.setup(self.apps[i].clone(), None),
            Plus => self.go(Add),
            Pick("") => self.go(Installed),
            Pick(ext) => {
                if let Some(mut f) = unsafe { discovery::pick(self.h, ext) } {
                    let icon = f.to_string_lossy().to_string();
                    if ext == "lnk" {
                        let Some(target) = (unsafe { discovery::shortcut(&f) }) else {
                            self.warn("Не удалось найти локальный EXE этого ярлыка.");
                            return;
                        };
                        f = target;
                    }
                    let mut a = discovery::from_exe(f, String::new());
                    a.icon = icon;
                    self.choose(a)
                }
            }
            Choose(i) => self.choose(self.all[i].clone()),
            Browse => {
                if let Some(p) = unsafe { discovery::pick(self.h, "") } {
                    if !approved(&self.path, &self.draft.app, &p) {
                        self.warn("Выберите отдельную папку кэша или временных файлов приложения, например Cache или Temp. Корневые папки, ссылки и профили запрещены.");
                        return;
                    }
                    self.draft.root = p;
                    self.draft.reviewed = false;
                    self.controls()
                }
            }
            Find => {
                let a = self.draft.app.clone();
                let disabled = self.pref.disabled_logs.clone();
                self.start("Поиск папок", move |p, c| {
                    Reply::Found(discovery::suggestions(&p, &a, &c, &disabled))
                })
            }
            Use(i) => {
                self.draft.root = self.found[i].0.clone();
                self.draft.reviewed = false;
                self.go(Setup)
            }
            Sub => {
                self.draft.recursive = !self.draft.recursive;
                self.draft.reviewed = false
            }
            Review => {
                let d = &mut self.draft;
                if !approved(&self.path, &d.app, &d.root) {
                    self.warn("Выберите доступную папку кэша приложения.");
                    return;
                }
                let c = Custom {
                    id: if d.id.is_empty() {
                        format!("custom.{}", scanner::unique())
                    } else {
                        d.id.clone()
                    },
                    name: d.name.clone(),
                    app: d.app.clone(),
                    root: d.root.clone(),
                    recursive: d.recursive,
                    folder_id: scanner::identity(&d.root, true).unwrap_or_default(),
                    exe_id: scanner::identity(&d.app.exe, false).unwrap_or_default(),
                };
                d.rule = Some(c.clone());
                d.reviewed = false;
                let disabled = self.pref.disabled_logs.clone();
                self.start("Просмотр", move |p, stop| {
                    Reply::Reviewed(scanner::preview(&p, c.rule(), &stop, &disabled))
                })
            }
            Prev => {
                self.draft.page = self.draft.page.saturating_sub(1);
                self.controls()
            }
            Next => {
                self.draft.page += 1;
                self.controls()
            }
            Accept => {
                self.draft.reviewed = self.draft.stat.status.is_empty();
                self.go(Setup)
            }
            Save => {
                let d = &self.draft;
                if !d.reviewed || d.name.trim().is_empty() || d.app.name.trim().is_empty() {
                    self.warn("Укажите название и проверьте список файлов.");
                    return;
                }
                let Some(mut c) = d.rule.clone() else { return };
                if !c.rule().active(&self.path) {
                    self.warn("Папка или программа изменилась. Повторите проверку.");
                    return;
                }
                c.name = d.name.clone();
                c.app = d.app.clone();
                if self.pref.custom.iter().any(|other| {
                    other.id != c.id
                        && (other.root.starts_with(&c.root) || c.root.starts_with(&other.root))
                }) {
                    self.warn("Папка пересекается с другим правилом.");
                    return;
                }
                self.pref.custom.retain(|v| v.id != c.id);
                self.pref.pinned.retain(|a| a.id != c.app.id);
                self.pref.pinned.push(c.app.clone());
                self.pref.selected.insert(c.id.clone());
                self.expanded.insert(c.app.id.clone());
                self.pref.custom.push(c);
                self.save();
                self.draft = Draft::default();
                self.filter.clear();
                self.offset = 0;
                self.go(Apps);
                self.refresh()
            }
            Clean | EmptyBin => self.ask(act == EmptyBin),
            Delete => {
                if let Confirm { bin_only } = self.page {
                    self.back();
                    self.delete(bin_only)
                }
            }
        }
        if self.motion
            && matches!(
                act,
                Category(_) | Switch(_) | ToggleHangs | LogAlerts | LogSwitch(_) | Sub
            )
        {
            self.transition = Some((act, Instant::now()));
        }
        self.redraw()
    }
    pub fn context(&mut self, a: Action) {
        if !self.busy.is_empty() {
            return;
        }
        let Some(scan) = &self.scan else { return };
        let mut items = vec![];
        let mut paths = vec![];
        let mut custom = None;
        let mut app = None;
        let mut settings = None;
        if let Choose(i) | Expand(i) = a {
            let target = if matches!(a, Choose(_)) {
                &self.all[i]
            } else {
                &self.apps[i]
            };
            settings = discovery::settings_uri(target);
            if settings.is_some() {
                items.push((4, "Открыть настройки приложения".into(), true));
            }
        }
        match a {
            Choose(i) => {
                app = Some(self.all[i].clone());
                items.push((3, "Настроить очистку…".into(), true));
            }
            Category(i) => {
                let r = &scan.rules[i];
                paths = r.roots.clone();
                custom = r.custom.clone();
                for (j, p) in paths.iter().enumerate() {
                    items.push((
                        10 + j,
                        if paths.len() == 1 {
                            "Открыть папку".into()
                        } else {
                            format!("Открыть папку   {}", p.display())
                        },
                        scanner::plain(p, true),
                    ))
                }
                if custom.is_some() {
                    items.push((1, "Изменить правило".into(), true));
                    items.push((2, "Убрать из списка".into(), true))
                }
            }
            Expand(i) => {
                app = Some(self.apps[i].clone());
                items.push((3, "Настроить очистку…".into(), true));
                items.push((2, "Убрать из списка".into(), true));
            }
            _ => return,
        }
        let cmd = crate::tray::popup(self.h, items);
        match cmd {
            1 => {
                if let Some(c) = custom {
                    self.setup(c.app.clone(), Some(c))
                }
            }
            2 => {
                if let Some(c) = custom {
                    self.pref.selected.remove(&c.id);
                    self.pref.custom.retain(|x| x.id != c.id);
                }
                if let Some(a) = app {
                    for r in scan.rules.iter().filter(|r| r.owner == a.id) {
                        self.pref.selected.remove(&r.id);
                    }
                    self.pref.hidden.insert(a.id.clone());
                    self.pref.pinned.retain(|x| x.id != a.id);
                    self.pref.custom.retain(|x| x.app.id != a.id);
                }
                self.save();
                self.go(Apps);
                self.refresh()
            }
            3 => {
                if let Some(a) = app {
                    self.setup(a, None)
                }
            }
            4 => {
                if let Some(uri) = settings {
                    unsafe {
                        if ShellExecuteW(
                            self.h,
                            wide("open").as_ptr(),
                            wide(uri).as_ptr(),
                            null(),
                            null(),
                            SW_SHOWNORMAL,
                        ) as usize
                            <= 32
                        {
                            self.warn("Не удалось открыть настройки приложения.")
                        }
                    }
                }
            }
            n if n >= 10 => unsafe {
                ShellExecuteW(
                    self.h,
                    wide("open").as_ptr(),
                    wide(&paths[n - 10]).as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
            },
            _ => (),
        }
    }
}
