use super::*;
use scanner::*;
use std::os::windows::fs::OpenOptionsExt;
struct Test(Paths);
impl Test {
    fn new() -> Self {
        let root = std::env::current_dir()
            .unwrap()
            .join("tmp")
            .join(format!("case-{}", unique()));
        let p = Paths::fixture(root);
        fs::create_dir_all(&p.dir).unwrap();
        Self(p)
    }
    fn file(&self, path: impl AsRef<Path>) -> PathBuf {
        let f = self.0.home.join(path);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, b"test").unwrap();
        f
    }
    fn custom(&self) -> Custom {
        let exe = self.file("Portable/app.exe");
        let root = self
            .file("Portable\\Cache\\a.bin")
            .parent()
            .unwrap()
            .to_owned();
        Custom {
            id: "custom.1".into(),
            name: "Тест".into(),
            app: discovery::from_exe(exe.clone(), "Test".into()),
            recursive: true,
            folder_id: identity(&root, true).unwrap(),
            exe_id: identity(&exe, false).unwrap(),
            root,
        }
    }
}
impl Drop for Test {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0.home).unwrap()
    }
}
const NO: AtomicBool = AtomicBool::new(false);
#[test]
fn smart_cleanup_only_counts_enabled_categories_above_threshold() {
    let t = Test::new();
    let mut p = Prefs::default();
    p.selected
        .extend(["system.bin", "system.shader", "custom.one"].map(String::from));
    let mut rules = rules(
        &t.0,
        &p,
        &[App {
            id: "chrome".into(),
            ..Default::default()
        }],
    );
    rules.push(Rule {
        id: "custom.one".into(),
        kind: "custom".into(),
        ..Default::default()
    });
    let stats = rules
        .iter()
        .map(|_| Stat {
            bytes: 1 << 30,
            count: 1,
            ..Default::default()
        })
        .collect();
    let mut s = Scan {
        rules,
        stats,
        manifests: vec![],
        excluded: Default::default(),
        complete: true,
    };
    assert!(s.smart_ids(&p).is_none());
    p.smart_gb = 1;
    assert!(s.smart_ids(&p).is_none());
    p.smart_apps = true;
    let ids = s.smart_ids(&p).unwrap();
    assert!(ids.contains("system.shader") && ids.contains("chrome.web"));
    assert!(ids
        .iter()
        .all(|x| x == "system.shader" || x.starts_with("chrome.")));
    p.excluded_apps.insert("chrome".into());
    assert!(s.smart_ids(&p).is_none());
    p.selected.insert("system.crash".into());
    assert_eq!(s.smart_ids(&p).unwrap().len(), 2);
    s.complete = false;
    assert!(s.smart_ids(&p).is_none());
}
#[test]
fn excluded_apps_override_cached_selections_after_restart() {
    let t = Test::new();
    let mut prefs = Prefs::default();
    prefs.excluded_apps.insert("chrome".into());
    prefs.selected.insert("chrome.web".into());
    prefs.save_settings(&t.0).unwrap();
    let mut prefs = Prefs::load(&t.0);
    let apps = ["chrome", "edge"].map(|id| App {
        id: id.into(),
        ..Default::default()
    });
    let rules = rules(&t.0, &prefs, &apps);
    let included = |id: &str, p: &Prefs| rules.iter().any(|r| r.owner == id && r.included(p));
    assert!(!included("chrome", &prefs));
    assert!(included("edge", &prefs));
    prefs.excluded_apps.clear();
    assert!(included("chrome", &prefs));
}
#[test]
fn scheduled_scan_reuses_only_unchanged_rules() {
    let t = Test::new();
    let p = &t.0;
    let worker = ui::worker();
    let nested = t.file("Local/Temp/sub/data.tmp");
    let dump = t.file("Local/CrashDumps/test.dmp");
    let check = |old: Option<&Scan>| {
        let (tx, rx) = std::sync::mpsc::channel();
        let paths = p.clone();
        let old = old.cloned();
        worker
            .send(Box::new(move || {
                let rules = rules(&paths, &Prefs::default(), &[]);
                let result = scan(&paths, rules, &NO, None, &Default::default(), old.as_ref());
                tx.send(result).unwrap();
            }))
            .unwrap();
        rx.recv().unwrap().unwrap()
    };
    let reused = |a: &Scan, b: &Scan, i: usize| {
        Arc::ptr_eq(
            a.manifests[i].as_ref().unwrap(),
            b.manifests[i].as_ref().unwrap(),
        )
    };
    // Let Windows report any delayed metadata changes from creating the test tree.
    let initial = check(None);
    let first = check(Some(&initial));
    let idle = check(Some(&first));
    assert!(reused(&first, &idle, 0) && reused(&first, &idle, 1));
    fs::write(&nested, b"changed").unwrap();
    t.file("Local/D3DSCache/test.bin");
    let changed = check(Some(&idle));
    assert!(!reused(&idle, &changed, 0) && reused(&idle, &changed, 1));
    assert_eq!(changed.stats[0].bytes, 7);
    assert_eq!(changed.stats[2].bytes, 4);
    let fresh = check(None);
    assert!(!reused(&changed, &fresh, 1));
    fs::write(&dump, b"modified after scan").unwrap();
    assert_eq!(delete(p, changed, "system.crash").count, 0);
    assert!(dump.exists());
}

#[test]
fn scheduled_scan_retries_locked_files_and_honors_exclusions() {
    let t = Test::new();
    let p = &t.0;
    let file = t.file("Local/Temp/held.tmp");
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&file)
        .unwrap();
    let check = |old: Option<&Scan>, disabled: &BTreeSet<PathBuf>| {
        scan(
            p,
            rules(p, &Prefs::default(), &[]),
            &NO,
            None,
            disabled,
            old,
        )
        .unwrap()
    };
    let first = check(None, &Default::default());
    assert_eq!(first.stats[0].count, 0);
    drop(lock);
    let free = check(Some(&first), &Default::default());
    assert_eq!(free.stats[0].count, 1);
    let hidden = check(Some(&free), &BTreeSet::from([p.local.join("Temp")]));
    assert_eq!(hidden.stats[0].count, 0);
}
fn delete(p: &Paths, s: Scan, id: &str) -> cleaner::ResultInfo {
    cleaner::clean(
        p,
        s,
        &BTreeSet::from([id.to_string()]),
        &NO,
        &AtomicU64::new(0),
        &Default::default(),
    )
}
#[test]
fn excluded_log_tree_is_safe_even_with_an_older_cache_scan() {
    let t = Test::new();
    let c = t.custom();
    let protected = t.file("Portable/Cache/Example/Logs/child/data.tmp");
    let disabled = BTreeSet::from([c.root.join("Example/logs")]);
    let old = run(&t.0, vec![c.rule()], &NO, None, &Default::default()).unwrap();
    assert_eq!(old.stats[0].count, 2);
    let fresh = run(&t.0, vec![c.rule()], &NO, None, &disabled).unwrap();
    assert_eq!(fresh.stats[0].count, 1);
    let result = cleaner::clean(
        &t.0,
        old,
        &BTreeSet::from([c.id]),
        &NO,
        &AtomicU64::new(0),
        &disabled,
    );
    assert_eq!(result.count, 1);
    assert!(protected.exists());
    assert!(!c.root.join("a.bin").exists());
}
#[test]
fn custom_changes_and_overlap() {
    let t = Test::new();
    let c = t.custom();
    let locked = t.file("Portable/Cache/locked.tmp");
    let changed = t.file("Portable/Cache/change.tmp");
    let safe = t.file("Portable/Cache/document.pdf");
    let nested = t.file("Portable/Cache/sub/b.tmp");
    let outside = t.file("elsewhere/secret.tmp");
    let link = c.root.join("junction");
    let status = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&link)
        .arg(outside.parent().unwrap())
        .status()
        .unwrap();
    assert!(status.success());
    let hard = c.root.join("hard.tmp");
    fs::hard_link(&outside, &hard).unwrap();
    let p = &t.0;
    let s = run(p, vec![c.rule(), c.rule()], &NO, None, &Default::default()).unwrap();
    assert_eq!(s.stats[0].count, 4);
    assert_eq!(s.stats[1].bytes, 0);
    let new = t.file("Portable/Cache/new.tmp");
    let _f = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&locked)
        .unwrap();
    fs::write(&changed, b"changed").unwrap();
    let result = delete(p, s, &c.id);
    assert_eq!((result.count, result.skipped), (2, 2));
    let summary = result.report(p);
    assert_eq!(summary.lines().count(), 3);
    assert!(!summary.contains("Пропущено"));
    let log = fs::read_to_string(p.dir.join("cleanup.log")).unwrap();
    assert!(log.contains("Пропущено: 2"));
    assert!(log.contains("Windows 32"));
    assert!(log.contains("файл изменён"));
    for x in [safe, locked, changed, new, outside, hard, link] {
        assert!(x.exists(), "{x:?}")
    }
    assert!(!nested.exists());
    assert!(c.root.exists());
}
#[test]
fn locked_cache_is_not_offered_until_released() {
    let t = Test::new();
    let p = &t.0;
    let busy = t.file(p.local.join("NVIDIA/DXCache/private.nvph"));
    let free = t.file(p.local.join("NVIDIA/DXCache/free.nvph"));
    let locked = File::options()
        .read(true)
        .share_mode(0)
        .open(&busy)
        .unwrap();
    let scan = || {
        run(
            p,
            rules(p, &Prefs::default(), &[]),
            &NO,
            None,
            &Default::default(),
        )
        .unwrap()
    };
    let s = scan();
    let selected = BTreeSet::from(["system.shader".to_owned()]);
    assert_eq!(s.selected(&selected), (4, 1));
    assert!(s.stats.iter().all(|stat| stat.status.is_empty()));
    let result = delete(p, s, "system.shader");
    assert_eq!((result.count, result.skipped), (1, 1));
    assert!(busy.exists() && !free.exists());
    let summary = result.report(p);
    assert!(summary.contains("Удалено файлов: 1"));
    assert!(!summary.contains("Пропущено") && !summary.contains("Windows 32"));
    let path = p.dir.join("cleanup.log");
    let log = fs::read_to_string(&path).unwrap();
    assert!(log.contains("Пропущено: 1") && log.contains("shader |") && log.contains("Windows 32"));
    assert!(!log.contains("private.nvph") && !log.contains(&p.home.to_string_lossy()[..]));
    assert_eq!(scan().selected(&selected), (0, 0));
    drop(locked);
    assert_eq!(scan().selected(&selected), (4, 1));
    let result = delete(p, scan(), "system.shader");
    assert_eq!((result.count, result.skipped), (1, 0));
    result.report(p);
    assert!(fs::read_to_string(path).unwrap().starts_with(&log));
    assert!(!busy.exists());
}

#[test]
fn cleanup_log_does_not_follow_hard_links() {
    let t = Test::new();
    let other = t.file("unrelated.txt");
    fs::hard_link(&other, t.0.dir.join("cleanup.log")).unwrap();
    let status = cleaner::ResultInfo::default().report(&t.0);
    assert!(status.contains("Журнал не сохранён"));
    assert_eq!(fs::read(&other).unwrap(), b"test");
}
#[test]
fn custom_review_and_replacement() {
    let t = Test::new();
    let mut c = t.custom();
    let p = &t.0;
    assert!(!approved(p, &c.app, &p.home));
    assert!(!approved(p, &c.app, c.app.exe.parent().unwrap()));
    let other = t.file("Portable/Cache/child/ignored.tmp");
    c.recursive = false;
    let (_, stat) = preview(p, c.rule(), &NO, &Default::default()).unwrap();
    assert_eq!(stat.count, 1);
    assert!(other.exists());
    let mut prefs = Prefs::default();
    prefs.pinned.push(c.app.clone());
    prefs.custom.push(c.clone());
    prefs.selected.insert(c.id.clone());
    prefs.save(p).unwrap();
    let pref = Prefs::load(p);
    assert_eq!(pref.custom.len(), 1);
    assert!(pref.selected.contains(&c.id));
    let s = run(p, vec![c.rule()], &NO, None, &Default::default()).unwrap();
    fs::rename(&c.app.exe, p.home.join("moved.exe")).unwrap();
    assert_eq!(delete(p, s, &c.id).count, 0);
    fs::rename(p.home.join("moved.exe"), &c.app.exe).unwrap();
    fs::rename(&c.root, p.home.join("old")).unwrap();
    let new = t.file("Portable\\Cache\\a.bin");
    assert!(!c.rule().active(p));
    assert!(new.exists());
}
#[test]
fn independent_browsers() {
    let t = Test::new();
    let p = &t.0;
    let pref = Prefs::default();
    let (apps, _) = discovery::detect(p, &pref, &NO);
    assert!(apps.is_empty());
    for app in ["chrome", "edge"] {
        let b = base(p, app).join("Default");
        t.file(b.join("Preferences"));
        for sub in [r"Cache\Cache_Data", "Code Cache", "GPUCache"] {
            t.file(b.join(sub).join("data_0"));
        }
    }
    let (apps, _) = discovery::detect(p, &pref, &NO);
    assert_eq!(apps.len(), 2);
    let s = run(p, rules(p, &pref, &apps), &NO, None, &Default::default()).unwrap();
    assert_eq!(s.selected(&BTreeSet::from(["chrome.web".into()])), (4, 1));
    assert_eq!(delete(p, s, "chrome.web").count, 1);
    assert!(base(p, "edge")
        .join(r"Default\Cache\Cache_Data\data_0")
        .exists());
    assert!(base(p, "chrome").join(r"Default\GPUCache\data_0").exists());
    assert!(base(p, "chrome")
        .join(r"Default\Code Cache\data_0")
        .exists());
}
#[test]
fn system_filters_and_cancel() {
    let t = Test::new();
    let p = &t.0;
    for path in [
        "Temp/a.tmp",
        "Temp/b.pdf",
        "CrashDumps/a.dmp",
        "CrashDumps/b.txt",
        "NVIDIA/DXCache/a.bin",
        "D3DSCache/b.bin",
    ] {
        t.file(p.local.join(path));
    }
    let rs = rules(p, &Prefs::default(), &[]);
    let s = run(p, rs.clone(), &NO, None, &Default::default()).unwrap();
    assert_eq!(
        s.stats.iter().map(|s| s.bytes).collect::<Vec<_>>(),
        [4, 4, 8, 0]
    );
    let cancelled = run(p, rs, &AtomicBool::new(true), None, &Default::default()).unwrap();
    assert!(!cancelled.complete);
    assert_eq!(delete(p, cancelled, "system.temp").count, 0);
    assert_eq!(size(1642824990), "1,53 ГБ");
}
#[test]
fn recycle_bin_is_opt_in_and_counted_once_in_combined_cleanup() {
    let t = Test::new();
    let bin = t.file("recycle-bin.fixture");
    let temp = t.file("Local/Temp/one.tmp");
    let p = &t.0;
    let mut prefs = Prefs::default();
    prefs.selected.insert("system.temp".into());
    let scan = || {
        run(
            p,
            rules(p, &Prefs::default(), &[]),
            &NO,
            None,
            &Default::default(),
        )
        .unwrap()
    };
    let s = scan();
    let selected = s.cleanup_ids(&prefs);
    assert_eq!(s.selected(&selected), (4, 1));
    let result = cleaner::clean(
        p,
        s,
        &selected,
        &NO,
        &AtomicU64::new(0),
        &Default::default(),
    );
    assert_eq!(result.count, 1);
    assert!(bin.exists() && !temp.exists());

    prefs.selected.insert(recycle::ID.into());
    prefs.save_settings(p).unwrap();
    t.file("Local/Temp/one.tmp");
    let s = scan();
    let selected = s.cleanup_ids(&Prefs::load(p));
    assert_eq!(s.selected(&selected), (8, 2));
    let result = cleaner::clean(
        p,
        s,
        &selected,
        &NO,
        &AtomicU64::new(0),
        &Default::default(),
    );
    assert_eq!((result.bytes, result.count, result.skipped), (8, 2, 0));
    assert!(!bin.exists() && !temp.exists());
    assert_eq!(scan().selected(&selected), (0, 0));
}
#[test]
fn changed_or_cancelled_recycle_bin_is_preserved() {
    let t = Test::new();
    let bin = t.file("recycle-bin.fixture");
    let p = &t.0;
    let scan = || {
        run(
            p,
            rules(p, &Prefs::default(), &[]),
            &NO,
            None,
            &Default::default(),
        )
        .unwrap()
    };
    let s = scan();
    fs::write(&bin, "new contents").unwrap();
    let result = delete(p, s, recycle::ID);
    assert_eq!((result.count, result.skipped), (0, 1));
    let result = cleaner::clean(
        p,
        scan(),
        &BTreeSet::from([recycle::ID.to_owned()]),
        &AtomicBool::new(true),
        &AtomicU64::new(0),
        &Default::default(),
    );
    assert!(result.stopped);
    assert_eq!(fs::read_to_string(bin).unwrap(), "new contents");
}
#[test]
fn process_guard_and_cancellation() {
    let t = Test::new();
    let c = t.custom();
    let mut r = c.rule();
    r.processes.push(leaf(&std::env::current_exe().unwrap()));
    let s = run(&t.0, vec![r], &NO, None, &Default::default()).unwrap();
    let result = delete(&t.0, s, &c.id);
    assert_eq!(result.skipped, 1);
    assert_eq!(result.count, 0);
    let s = run(&t.0, vec![c.rule()], &NO, None, &Default::default()).unwrap();
    let result = cleaner::clean(
        &t.0,
        s,
        &BTreeSet::from([c.id]),
        &AtomicBool::new(true),
        &AtomicU64::new(0),
        &Default::default(),
    );
    assert!(result.stopped);
    assert_eq!(result.count, 0);
    assert!(c.root.join("a.bin").exists());
}
#[test]
fn packages_profiles_and_exclusions() {
    let t = Test::new();
    let p = &t.0;
    t.file(p.local.join(r"Mozilla Firefox\firefox.exe"));
    t.file(p.roaming.join(r"Mozilla\Firefox\Profiles\one\prefs.js"));
    t.file(p.local.join(
        r"Mozilla\Firefox\Profiles\one\cache2\entries\0000111122223333444455556666777788889999",
    ));
    t.file(
        p.roaming
            .join(r"Code\CachedExtensionVSIXs\publisher.extension-1.0.0.vsix"),
    );
    t.file(r".gradle\caches\8.2\jar\a.jar");
    let root = base(p, "chrome").join("Profile 3");
    let guard = t.file(root.join("Preferences"));
    t.file(root.join(r"Cache\Cache_Data\data_1"));
    t.file(root.join(r"Cache\Cache_Data\Cookies"));
    let prefs = Prefs::default();
    let (apps, _) = discovery::detect(p, &prefs, &NO);
    let s = run(p, rules(p, &prefs, &apps), &NO, None, &Default::default()).unwrap();
    for id in ["vscode.vsix", "gradle.build", "firefox.web", "chrome.web"] {
        assert_eq!(s.selected(&BTreeSet::from([id.into()])), (4, 1), "{id}");
    }
    fs::rename(&guard, root.join("renamed")).unwrap();
    assert_eq!(delete(p, s, "chrome.web").count, 0);
    for n in [
        "cookies.dat",
        "photo.jpg",
        "account.bin",
        "report.docx",
        "backup.tmp",
        "chat.cache",
        "save.sav",
        "passwords.bin",
        "game.exe",
    ] {
        assert!(!allow("custom", Path::new("Cache"), Path::new(n)));
    }
}
#[test]
fn shortcut_without_launch() {
    unsafe {
        use windows::{
            core::{Interface, PCWSTR},
            Win32::{
                System::Com::*,
                UI::Shell::{IShellLinkW, ShellLink},
            },
        };
        let t = Test::new();
        let p = t.file(r"tool\program.exe");
        let link = t.0.home.join("test.lnk");
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            l.SetPath(PCWSTR(wide(&p).as_ptr())).unwrap();
            let f: IPersistFile = l.cast().unwrap();
            f.Save(PCWSTR(wide(&link).as_ptr()), true).unwrap();
            assert_eq!(discovery::shortcut(&link), Some(p));
        }
        CoUninitialize();
    }
}
