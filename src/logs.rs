use super::*;
use scanner::{identity, Id};
use std::sync::Mutex;

pub fn excluded(disabled: &BTreeSet<PathBuf>, path: &Path) -> bool {
    disabled.iter().any(|dir| within(path, dir))
}

impl Prefs {
    fn toggle_log_folder(&mut self, dir: &Path) {
        if excluded(&self.disabled_logs, dir) {
            self.disabled_logs
                .retain(|d| !(within(dir, d) && within(d, dir)));
        } else {
            self.disabled_logs.insert(dir.into());
            // Re-enabling manual cleanup must never silently resume archive deletion.
            self.archives.retain(|path, _| !within(path, dir));
        }
    }
}

fn allowed(paths: &Paths, dir: &Path) -> bool {
    let Some(relative) = [&paths.local, &paths.roaming]
        .iter()
        .find_map(|root| dir.strip_prefix(root).ok())
    else {
        return false;
    };
    matches!(leaf(dir).as_str(), "logs" | "log")
        && (2..=6).contains(&relative.components().count())
        && relative.iter().all(|s| {
            let part = s.to_string_lossy().to_lowercase();
            !protected(&part)
                && !matches!(
                    part.as_str(),
                    "windows" | "microsoft" | "temp" | "slate" | "packages"
                )
                && !sensitive(&part)
        })
}

fn sensitive(s: &str) -> bool {
    [
        "security",
        "audit",
        "defender",
        "antivirus",
        "eventlog",
        "firewall",
        "безопас",
        "аудит",
    ]
    .iter()
    .any(|k| s.contains(k))
}

fn log_name(name: &str) -> bool {
    !sensitive(name)
        && (name.ends_with(".log")
            || name.ends_with(".log.old")
            || name
                .rsplit_once(".log.")
                .is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
}

fn folders(paths: &Paths, extra: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let mut dirs = extra.clone();
    for root in [&paths.local, &paths.roaming] {
        for entry in fs::read_dir(root).into_iter().flatten().flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            for sub in ["logs", "log"] {
                let dir = entry.path().join(sub);
                if dir.is_dir() {
                    dirs.insert(dir);
                }
            }
        }
    }
    let mut seen = HashSet::new();
    dirs.into_iter()
        .filter(|dir| allowed(paths, dir) && identity(dir, true).is_some_and(|id| seen.insert(id)))
        .collect()
}

pub struct LogFile {
    pub path: PathBuf,
    pub stamp: scanner::Stamp,
}

fn files(dir: &Path) -> Vec<LogFile> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !log_name(&leaf(&path)) || !scanner::plain(&path, false) {
                return None;
            }
            let (_, stamp) = scanner::open(&path, scanner::Access::Metadata).ok()?;
            Some(LogFile { path, stamp })
        })
        .collect()
}

fn remove_checked(
    paths: &Paths,
    disabled: &BTreeSet<PathBuf>,
    dir: &Path,
    folder: Id,
    file: &LogFile,
    delete: impl FnOnce(File) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    if excluded(disabled, dir) {
        return Err("Папка исключена из очистки.");
    }
    if !allowed(paths, dir)
        || file.path.parent() != Some(dir)
        || !log_name(&leaf(&file.path))
        || identity(dir, true) != Some(folder)
        || !scanner::plain(&file.path, false)
    {
        return Err("Папка или путь изменились.");
    }
    let (handle, stamp) = scanner::open(&file.path, scanner::Access::Delete)
        .map_err(|_| "Файл занят или недоступен.")?;
    if stamp != file.stamp || identity(dir, true) != Some(folder) {
        return Err("Журнал изменился.");
    }
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM,
    };
    let attrs = handle
        .metadata()
        .map_err(|_| "Не удалось проверить журнал.")?
        .file_attributes();
    if attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_READONLY) != 0 {
        return Err("Защищённый файл.");
    }
    delete(handle)
}

const MONTH: u64 = 30 * 24 * 60 * 60 * 10_000_000;
fn expired(name: &str, modified: u64, now: u64) -> bool {
    modified > 0
        && now.saturating_sub(modified) > MONTH
        && log_name(name)
        && !name.ends_with(".log")
}
fn clean_archives(
    paths: &Paths,
    dirs: BTreeMap<PathBuf, Id>,
    disabled: &BTreeSet<PathBuf>,
    stop: &Mutex<bool>,
) -> usize {
    let mut time = FILETIME::default();
    unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&mut time);
    }
    let now = ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64;
    let mut count = 0;
    for (dir, id) in dirs {
        if excluded(disabled, &dir) || !allowed(paths, &dir) || identity(&dir, true) != Some(id) {
            continue;
        }
        for file in files(&dir) {
            if *stop.lock().unwrap() {
                return count;
            }
            if expired(&leaf(&file.path), file.stamp.time, now)
                && remove_checked(paths, disabled, &dir, id, &file, |handle| {
                    // Serialize the final deletion with changes to the folder switches.
                    let stopped = stop.lock().unwrap();
                    if *stopped {
                        return Err("Очистка остановлена.");
                    }
                    cleaner::mark_delete(handle)
                })
                .is_ok()
            {
                count += 1;
            }
        }
    }
    count
}

type Snapshot = BTreeMap<PathBuf, BTreeSet<Id>>;
fn snapshot(paths: &Paths, extra: &BTreeSet<PathBuf>) -> Snapshot {
    let mut result = Snapshot::new();
    for dir in folders(paths, extra) {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let ids = entries
            .flatten()
            .filter_map(|entry| {
                let file = entry.path();
                if !log_name(&leaf(&file)) {
                    return None;
                }
                identity(&file, false)
            })
            .collect();
        result.insert(dir, ids);
    }
    result
}

fn additions(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let mut names = vec![];
    let mut count = 0;
    for (dir, files) in after {
        let added = files
            .iter()
            .filter(|id| !before.get(dir).is_some_and(|old| old.contains(id)))
            .count();
        if added > 0 {
            count += added;
            if let Some(app) = dir.parent().and_then(Path::file_name) {
                names.push(app.to_string_lossy());
            }
        }
    }
    (count > 0).then(|| format!("Новые журналы ({count}) • {}", names.join(", ")))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum List {
    Review,
    Archives,
    Forget,
}

impl List {
    pub fn anchor(self) -> i32 {
        match self {
            Self::Review => 111,
            Self::Archives => 154,
            Self::Forget => 240,
        }
    }
    pub fn rows(self) -> i32 {
        if self == Self::Archives {
            3
        } else {
            4
        }
    }
}

pub struct Folder {
    pub dir: PathBuf,
    id: Id,
    pub files: Vec<LogFile>,
}

#[derive(Default)]
pub struct Monitor {
    previous: Option<Snapshot>,
    job: Option<std::thread::JoinHandle<Snapshot>>,
    archive_job: Option<std::thread::JoinHandle<usize>>,
    stop: Arc<Mutex<bool>>,
    pub dirs: Vec<PathBuf>,
    pub current: Option<Folder>,
    pub folder_scroll: i32,
}

impl ui::Ui {
    pub fn schedule_archives(&mut self) {
        *self.logs.stop.lock().unwrap() = true;
        unsafe {
            KillTimer(self.h, 8);
            if !self.path.fixture && !self.pref.archives.is_empty() {
                SetTimer(self.h, 8, 30000, None);
            }
        }
    }
    pub fn archive_tick(&mut self) {
        if self.quit || self.path.fixture || self.pref.archives.is_empty() {
            return;
        }
        if let Some(job) = &self.logs.archive_job {
            if !job.is_finished() {
                return;
            }
            let n = self
                .logs
                .archive_job
                .take()
                .unwrap()
                .join()
                .unwrap_or_default();
            if n > 0 && self.pref.notify {
                self.notify(
                    background::Notice::Archives,
                    format!("Удалено старых архивов журналов: {n}"),
                );
            }
            if !*self.logs.stop.lock().unwrap() {
                unsafe {
                    SetTimer(self.h, 8, 86400000, None);
                }
                return;
            }
        }
        if self.gaming() {
            unsafe {
                SetTimer(self.h, 8, 30_000, None);
            }
            return;
        }
        let dirs = self.pref.archives.clone();
        let disabled = self.pref.disabled_logs.clone();
        let paths = self.path.clone();
        self.logs.stop = Arc::default();
        let stop = self.logs.stop.clone();
        self.logs.archive_job = Some(std::thread::spawn(move || {
            clean_archives(&paths, dirs, &disabled, &stop)
        }));
        unsafe {
            SetTimer(self.h, 8, 1000, None);
        }
    }

    pub fn schedule_logs(&mut self) {
        unsafe {
            KillTimer(self.h, 7);
        }
        self.logs.previous = None;
        self.logs.job = None;
        if self.pref.log_alerts {
            self.log_tick();
        }
    }
    pub fn reset_log_interval(&self) {
        if self.pref.log_alerts && self.logs.job.is_none() {
            let delay = if self.path.fixture {
                500
            } else {
                self.cadence.logs_ms
            };
            unsafe {
                SetTimer(self.h, 7, delay, None);
            }
        }
    }
    pub fn log_tick(&mut self) {
        if self.quit || !self.pref.log_alerts {
            return;
        }
        if let Some(job) = &self.logs.job {
            if !job.is_finished() {
                return;
            }
            if let Ok(now) = self.logs.job.take().unwrap().join() {
                if let Some(old) = self.logs.previous.replace(now) {
                    if let Some(message) = additions(&old, self.logs.previous.as_ref().unwrap()) {
                        self.path.trace(&message);
                        if self.pref.notify {
                            self.notify(background::Notice::Logs, message);
                        }
                    }
                }
            }
            self.reset_log_interval();
        } else {
            if self.gaming() {
                self.reset_log_interval();
                return;
            }
            let paths = self.path.clone();
            let extra = self.pref.log_folders.clone();
            self.logs.job = Some(std::thread::spawn(move || snapshot(&paths, &extra)));
            unsafe {
                SetTimer(self.h, 7, 500, None);
            }
        }
    }
    fn log_list(&mut self, mode: List) {
        let mut dirs = if mode == List::Forget {
            self.pref.log_folders.iter().cloned().collect()
        } else {
            folders(&self.path, &self.pref.log_folders)
        };
        if mode == List::Archives {
            for dir in self.pref.archives.keys() {
                if !dirs.contains(dir) {
                    dirs.push(dir.clone());
                }
            }
        }
        self.logs.dirs = dirs;
        self.logs.current = None;
        self.go(ui::Page::LogFolders(mode));
    }

    fn save_log_settings(&mut self, next: Prefs) -> bool {
        let changed = next.disabled_logs != self.pref.disabled_logs;
        let reschedule = changed || next.archives != self.pref.archives;
        let monitor =
            next.log_alerts != self.pref.log_alerts || next.log_folders != self.pref.log_folders;
        let mut stop = self.logs.stop.lock().unwrap();
        if next.save_settings(&self.path).is_err() {
            drop(stop);
            self.warn("Не удалось сохранить настройки.");
            return false;
        }
        if reschedule {
            *stop = true;
        }
        drop(stop);
        self.pref = next;
        if reschedule {
            self.schedule_archives();
        }
        if monitor {
            self.schedule_logs();
        }
        true
    }

    fn log_switch(&mut self, i: usize, mode: List) {
        let Some(dir) = self.logs.dirs.get(i).cloned() else {
            return;
        };
        let mut next = self.pref.clone();
        match mode {
            List::Review => next.toggle_log_folder(&dir),
            List::Archives => {
                if next.archives.remove(&dir).is_none() {
                    if excluded(&next.disabled_logs, &dir) {
                        return;
                    }
                    let Some(id) = identity(&dir, true) else {
                        return;
                    };
                    self.logs.current = Some(Folder {
                        dir,
                        id,
                        files: vec![],
                    });
                    self.go(ui::Page::LogEnable(i));
                    return;
                }
            }
            List::Forget => {
                next.log_folders.remove(&dir);
                next.archives.remove(&dir);
            }
        }
        if !self.save_log_settings(next) {
            return;
        }
        if mode == List::Forget {
            self.logs.dirs.remove(i);
            self.focus = None;
            self.hover = None;
        }
        if mode == List::Review
            && self.scan.as_ref().is_some_and(|s| {
                s.rules
                    .iter()
                    .flat_map(|r| &r.roots)
                    .any(|root| within(root, &dir) || within(&dir, root))
            })
        {
            self.scan = None;
            self.refresh();
        }
    }

    fn open_logs(&mut self, i: usize) {
        let Some(dir) = self.logs.dirs.get(i) else {
            return;
        };
        if !allowed(&self.path, dir) {
            return;
        }
        let Some(id) = identity(dir, true) else {
            self.warn("Папка недоступна.");
            return;
        };
        let mut list = files(dir);
        list.sort_by_key(|file| std::cmp::Reverse(file.stamp.time));
        self.logs.current = Some(Folder {
            dir: dir.clone(),
            id,
            files: list,
        });
        self.go(ui::Page::LogFiles);
    }

    fn confirm_log_action(&mut self) {
        let Some(folder) = self.logs.current.as_ref() else {
            return;
        };
        if excluded(&self.pref.disabled_logs, &folder.dir) {
            return;
        }
        match self.page {
            ui::Page::LogDelete(i) => {
                let Some(file) = folder.files.get(i) else {
                    return;
                };
                let result = remove_checked(
                    &self.path,
                    &self.pref.disabled_logs,
                    &folder.dir,
                    folder.id,
                    file,
                    cleaner::mark_delete,
                );
                self.back();
                if let Err(message) = result {
                    self.warn(message);
                } else if let Some(current) = &mut self.logs.current {
                    current.files.remove(i);
                    self.finish_scene();
                }
            }
            ui::Page::LogEnable(i) => {
                if self.logs.dirs.get(i) != Some(&folder.dir)
                    || !allowed(&self.path, &folder.dir)
                    || identity(&folder.dir, true) != Some(folder.id)
                {
                    self.warn("Папка изменилась.");
                    self.back();
                    return;
                }
                let mut next = self.pref.clone();
                next.archives.insert(folder.dir.clone(), folder.id);
                if self.save_log_settings(next) {
                    self.back()
                }
            }
            _ => (),
        }
    }

    pub fn log_action(&mut self, action: ui::Action) {
        use ui::{Action::*, Page::*};
        match (self.page, action) {
            (LogPage, LogReview) => self.log_list(List::Review),
            (LogPage, LogArchives) => self.log_list(List::Archives),
            (LogPage, LogForget) => self.log_list(List::Forget),
            (LogPage, LogAlerts) => {
                let mut next = self.pref.clone();
                next.log_alerts = !next.log_alerts;
                self.save_log_settings(next);
            }
            (LogPage, LogAdd) => {
                let Some(dir) = (unsafe { discovery::pick(self.h, "") }) else {
                    return;
                };
                if !allowed(&self.path, &dir) || identity(&dir, true).is_none() {
                    self.warn("Выберите папку Log или Logs приложения в AppData\\Local или AppData\\Roaming.");
                    return;
                }
                let mut next = self.pref.clone();
                next.log_folders.insert(dir);
                self.save_log_settings(next);
            }
            (LogFolders(List::Review), LogRow(i)) => self.open_logs(i),
            (LogFolders(mode), LogSwitch(i)) => self.log_switch(i, mode),
            (LogFiles, LogRow(i)) => {
                if self.logs.current.as_ref().is_some_and(|folder| {
                    i < folder.files.len() && !excluded(&self.pref.disabled_logs, &folder.dir)
                }) {
                    self.go(LogDelete(i));
                }
            }
            (LogFiles, LogExplorer) => {
                let Some(folder) = &self.logs.current else {
                    return;
                };
                if identity(&folder.dir, true) != Some(folder.id) {
                    return;
                }
                unsafe {
                    if ShellExecuteW(
                        self.h,
                        wide("open").as_ptr(),
                        wide(&folder.dir).as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    ) as usize
                        <= 32
                    {
                        self.warn("Не удалось открыть папку.");
                    }
                }
            }
            (_, LogAccept) => self.confirm_log_action(),
            (LogFolders(_) | LogFiles, LogUp | LogDown) => {
                let step = if let LogFolders(mode) = self.page {
                    mode.rows()
                } else {
                    List::Review.rows()
                };
                self.scroll =
                    (self.scroll + if action == LogUp { -step } else { step }).clamp(0, self.limit);
                self.focus = None;
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod regression {
    use super::*;
    #[test]
    fn only_app_log_folders_and_log_files() {
        let paths = Paths::fixture(r"C:\Fixture".into());
        assert!(allowed(&paths, &paths.local.join(r"Example\Logs")));
        assert!(allowed(&paths, &paths.roaming.join(r"Vendor\Example\Log")));
        for dir in [
            r"Logs",
            r"Microsoft\Windows\Logs",
            r"Temp\Logs",
            r"App\Cache",
            r"App\Security\Logs",
            r"Defender\logs",
        ] {
            assert!(!allowed(&paths, &paths.local.join(dir)));
        }
        assert!(!allowed(&paths, Path::new(r"C:\Windows\Logs")));
        for file in ["debug.log", "trace.log.1", "app.log.old"] {
            assert!(log_name(file));
        }
        for file in ["security.log", "audit.log.2", "system.evtx", "file.log.exe"] {
            assert!(!log_name(file));
        }
        assert!(!Prefs::default().log_alerts);
    }
    #[test]
    fn archives_are_opt_in_and_must_be_rotated_and_old() {
        assert!(Prefs::default().archives.is_empty());
        for name in ["app.log.1", "app.log.old", "app.log.234"] {
            assert!(expired(name, 1, MONTH + 2));
            assert!(!expired(name, 1, MONTH + 1));
            assert!(!expired(name, 0, MONTH + 2));
            assert!(!expired(name, MONTH + 10, MONTH));
        }
        for name in [
            "app.log",
            "app.log.",
            "app.log.txt",
            "audit.log.1",
            "security.log.old",
            "app.evtx",
        ] {
            assert!(!expired(name, 1, MONTH + 2));
        }
    }
    #[test]
    fn revalidate_before_manual_removal_without_deleting() {
        let paths = Paths::fixture(std::env::temp_dir().join(format!(
                "log-test-{}-{:?}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            )));
        let dir = paths.local.join(r"Example\Logs");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("example.log");
        fs::write(&path, "test").unwrap();
        fs::write(dir.join("security.log"), "protected").unwrap();
        let id = identity(&dir, true).unwrap();
        let list = files(&dir);
        assert_eq!(list.len(), 1);
        let file = &list[0];
        assert!(remove_checked(&paths, &Default::default(), &dir, id, file, |_| Ok(())).is_ok());
        let locked = File::open(&path).unwrap();
        assert!(remove_checked(&paths, &Default::default(), &dir, id, file, |_| panic!()).is_err());
        drop(locked);
        assert!(remove_checked(
            &paths,
            &Default::default(),
            &dir,
            (0, 0, 0),
            file,
            |_| panic!()
        )
        .is_err());
        fs::write(&path, "updated log").unwrap();
        assert!(remove_checked(&paths, &Default::default(), &dir, id, file, |_| panic!()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "updated log");
    }
    #[test]
    fn folder_exclusions_survive_restart_and_override_pending_cleanup() {
        let paths = Paths::fixture(std::env::temp_dir().join(format!("log-{}", scanner::unique())));
        fs::create_dir_all(&paths.dir).unwrap();
        let dir = paths.local.join(r"Example\Logs");
        let child = dir.join(r"Child\Logs");
        fs::create_dir_all(&child).unwrap();
        let mut prefs = Prefs::default();
        for root in [&dir, &child] {
            prefs
                .archives
                .insert(root.clone(), identity(root, true).unwrap());
            let file = File::create(root.join("example.log.old")).unwrap();
            file.set_modified(
                std::time::SystemTime::now() - std::time::Duration::from_secs(31 * 86400),
            )
            .unwrap();
        }
        let pending = prefs.archives.clone();
        let file = &files(&child)[0];
        prefs.toggle_log_folder(&dir);
        prefs.save_settings(&paths).unwrap();
        let mut restored = Prefs::load(&paths);
        assert!(restored.archives.is_empty());
        let off = &restored.disabled_logs;
        assert!(excluded(off, &paths.local.join(r"example\LOGS\child")));
        assert!(!excluded(off, &paths.local.join(r"Example\LogsExtra")));
        assert!(remove_checked(&paths, off, &child, pending[&child], file, |_| panic!()).is_err());
        assert_eq!(
            clean_archives(&paths, pending.clone(), off, &Mutex::new(false)),
            0
        );
        assert!(file.path.exists() && dir.join("example.log.old").exists());
        restored.toggle_log_folder(&dir);
        assert!(restored.archives.is_empty() && restored.disabled_logs.is_empty());
        fs::write(dir.join("current.log"), "active").unwrap();
        assert_eq!(
            clean_archives(
                &paths,
                pending.clone(),
                &restored.disabled_logs,
                &Mutex::new(true)
            ),
            0
        );
        assert_eq!(
            clean_archives(&paths, pending, &restored.disabled_logs, &Mutex::new(false)),
            2
        );
        assert!(dir.join("current.log").exists());
        fs::remove_dir_all(&paths.home).unwrap();
    }
    #[test]
    fn notifications_count_only_new_files() {
        let dir = PathBuf::from(r"C:\App\Logs");
        let before = Snapshot::from([(dir.clone(), BTreeSet::from([(1, 2, 3)]))]);
        let after = Snapshot::from([(dir, BTreeSet::from([(1, 2, 3), (1, 2, 4)]))]);
        assert_eq!(additions(&before, &before), None);
        assert_eq!(
            additions(&before, &after).unwrap(),
            "Новые журналы (1) • App"
        );
        assert_eq!(additions(&after, &before), None);
    }
}
