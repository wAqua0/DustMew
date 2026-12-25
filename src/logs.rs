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
    pub fn log_menu(&mut self) {
        let toggle = if self.pref.log_alerts {
            "Отключить оповещения"
        } else {
            "Сообщать о новых журналах"
        };
        let mut items = vec![
            (1, toggle.into(), true),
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
