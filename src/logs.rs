use super::*;
use scanner::{identity, Id};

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

struct LogFile {
    path: PathBuf,
    stamp: scanner::Stamp,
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
            let (_, stamp) = scanner::open(&path, false, false).ok()?;
            Some(LogFile { path, stamp })
        })
        .collect()
}

fn remove_checked(
    paths: &Paths,
    dir: &Path,
    folder: Id,
    file: &LogFile,
    delete: fn(File) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    if !allowed(paths, dir)
        || file.path.parent() != Some(dir)
        || !log_name(&leaf(&file.path))
        || identity(dir, true) != Some(folder)
        || !scanner::plain(&file.path, false)
    {
        return Err("Папка или путь изменились.");
    }
    let (handle, stamp) =
        scanner::open(&file.path, false, true).map_err(|_| "Файл занят или недоступен.")?;
    if stamp != file.stamp || identity(dir, true) != Some(folder) {
        return Err("Журнал изменился.");
    }
    delete(handle)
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

#[derive(Default)]
pub struct Monitor {
    previous: Option<Snapshot>,
    job: Option<std::thread::JoinHandle<Snapshot>>,
}

impl ui::Ui {
    pub fn schedule_logs(&mut self) {
        unsafe {
            KillTimer(self.h, 7);
        }
        self.logs = Monitor::default();
        if self.pref.log_alerts {
            self.log_tick();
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
                            self.cleanup_balloon = false;
                            self.tray_update(Some(&message));
                        }
                    }
                }
            }
            unsafe {
                SetTimer(self.h, 7, if self.path.fixture { 500 } else { 30000 }, None);
            }
        } else {
            let paths = self.path.clone();
            let extra = self.pref.log_folders.clone();
            self.logs.job = Some(std::thread::spawn(move || snapshot(&paths, &extra)));
            unsafe {
                SetTimer(self.h, 7, 500, None);
            }
        }
    }
    fn review_logs(&mut self) {
        let dirs = folders(&self.path, &self.pref.log_folders);
        if dirs.is_empty() {
            self.warn("Папки журналов не найдены.");
            return;
        }
        let list = dirs
            .iter()
            .enumerate()
            .map(|(i, dir)| {
                let relative = dir
                    .strip_prefix(&self.path.local)
                    .or_else(|_| dir.strip_prefix(&self.path.roaming))
                    .unwrap_or(dir);
                let area = if dir.starts_with(&self.path.local) {
                    "Local"
                } else {
                    "Roaming"
                };
                (
                    i + 1,
                    format!("{}\t{area}", relative.display()).replace('&', "&&"),
                    true,
                )
            })
            .collect();
        let cmd = tray::popup(self.h, list);
        if cmd == 0 {
            return;
        }
        let dir = &dirs[cmd - 1];
        let Some(folder) = identity(dir, true) else {
            return;
        };
        let mut logs = files(dir);
        logs.sort_by_key(|file| std::cmp::Reverse(file.stamp.time));
        let mut items = vec![
            (1, "Открыть в Проводнике".into(), true),
            (0, String::new(), false),
            (
                2,
                if logs.is_empty() {
                    "Нет журналов"
                } else {
                    "Выберите журнал для удаления…"
                }
                .into(),
                false,
            ),
        ];
        for (i, file) in logs.iter().enumerate() {
            let name = file.path.file_name().unwrap().to_string_lossy();
            items.push((
                10 + i,
                format!("{}\t{}", name.replace('&', "&&"), size(file.stamp.size)),
                true,
            ));
        }
        let choice = tray::popup(self.h, items);
        if choice == 1 && identity(dir, true) == Some(folder) {
            unsafe {
                if ShellExecuteW(
                    self.h,
                    wide("open").as_ptr(),
                    wide(dir).as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                ) as usize
                    <= 32
                {
                    self.warn("Не удалось открыть папку.");
                }
            }
        } else if choice >= 10 {
            let file = &logs[choice - 10];
            if self.confirm_action(&format!(
                "Удалить журнал без возможности восстановления?\n\n{}\n{}",
                file.path.display(),
                size(file.stamp.size)
            )) {
                if let Err(message) =
                    remove_checked(&self.path, dir, folder, file, cleaner::mark_delete)
                {
                    self.warn(message);
                }
            }
        }
    }

    pub fn log_menu(&mut self) {
        let toggle = if self.pref.log_alerts {
            "Отключить оповещения"
        } else {
            "Сообщать о новых журналах"
        };
        let mut items = vec![
            (1, toggle.into(), true),
            (3, "Просмотр и удаление по приложениям…".into(), true),
            (2, "Добавить папку Log или Logs…".into(), true),
        ];
        for (i, dir) in self.pref.log_folders.iter().enumerate() {
            items.push((
                10 + i,
                format!("Забыть папку {}", dir.display()).replace('&', "&&"),
                true,
            ));
        }
        match tray::popup(self.h, items) {
            1 => self.pref.log_alerts = !self.pref.log_alerts,
            3 => return self.review_logs(),
            2 => {
                let Some(dir) = (unsafe { discovery::pick(self.h, "") }) else {
                    return;
                };
                if !allowed(&self.path, &dir) || identity(&dir, true).is_none() {
                    self.warn("Выберите папку Log или Logs приложения в AppData\\Local или AppData\\Roaming.");
                    return;
                }
                self.pref.log_folders.insert(dir);
            }
            n if n >= 10 => {
                if let Some(dir) = self.pref.log_folders.iter().nth(n - 10).cloned() {
                    self.pref.log_folders.remove(&dir);
                }
            }
            _ => return,
        }
        self.save();
        self.schedule_logs();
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
    fn revalidate_before_manual_removal_without_deleting() {
        let paths = Paths::fixture(
            std::env::temp_dir().join(format!(
                "log-test-{}-{:?}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            )),
        );
        let dir = paths.local.join(r"Example\Logs");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("example.log");
        fs::write(&path, "test").unwrap();
        fs::write(dir.join("security.log"), "protected").unwrap();
        let id = identity(&dir, true).unwrap();
        let list = files(&dir);
        assert_eq!(list.len(), 1);
        let file = &list[0];
        assert!(remove_checked(&paths, &dir, id, file, |_| Ok(())).is_ok());
        let locked = File::open(&path).unwrap();
        assert!(remove_checked(&paths, &dir, id, file, |_| panic!()).is_err());
        drop(locked);
        assert!(remove_checked(&paths, &dir, (0, 0, 0), file, |_| panic!()).is_err());
        fs::write(&path, "updated log").unwrap();
        assert!(remove_checked(&paths, &dir, id, file, |_| panic!()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "updated log");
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
