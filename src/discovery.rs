use super::*;
use scanner::plain;
use windows::{
    core::{Interface, PCWSTR},
    Win32::{System::Com::*, UI::Shell as shell},
};
use winreg::{enums::*, RegKey};
pub unsafe fn shortcut(p: &Path) -> Option<PathBuf> {
    let link: shell::IShellLinkW =
        CoCreateInstance(&shell::ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let persist: IPersistFile = link.cast().ok()?;
    persist.Load(PCWSTR(wide(p).as_ptr()), STGM_READ).ok()?;
    let mut path = [0; 4096];
    link.GetPath(&mut path, null_mut(), 0).ok()?;
    let target = PathBuf::from(from_wide(&path));
    (target.is_absolute() && leaf(&target).ends_with(".exe") && plain(&target, false))
        .then_some(target)
}
unsafe fn string(s: windows::core::PWSTR) -> String {
    let out = s.to_string().unwrap_or_default();
    CoTaskMemFree(Some(s.0 as _));
    out
}
pub unsafe fn pick(h: HWND, ext: &str) -> Option<PathBuf> {
    let d: shell::IFileOpenDialog =
        CoCreateInstance(&shell::FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    let mut opts = d.GetOptions().ok()?
        | shell::FOS_FORCEFILESYSTEM
        | shell::FOS_DONTADDTORECENT
        | shell::FOS_NOCHANGEDIR
        | shell::FOS_FILEMUSTEXIST;
    if ext.is_empty() {
        opts |= shell::FOS_PICKFOLDERS
    } else {
        if ext == "lnk" {
            opts |= shell::FOS_NODEREFERENCELINKS
        }
        let pattern = wide(format!("*.{ext}"));
        d.SetFileTypes(&[shell::Common::COMDLG_FILTERSPEC {
            pszName: PCWSTR(pattern.as_ptr()),
            pszSpec: PCWSTR(pattern.as_ptr()),
        }])
        .ok()?;
    }
    d.SetOptions(opts).ok()?;
    d.Show(Some(windows::Win32::Foundation::HWND(h))).ok()?;
    let path = PathBuf::from(string(
        d.GetResult()
            .ok()?
            .GetDisplayName(shell::SIGDN_FILESYSPATH)
            .ok()?,
    ));
    (ext.is_empty() || leaf(&path).ends_with(&format!(".{ext}"))).then_some(path)
}
pub fn product(path: &Path) -> Option<String> {
    unsafe {
        use windows_sys::Win32::Storage::FileSystem::*;
        let p = wide(path);
        let n = GetFileVersionInfoSizeW(p.as_ptr(), null_mut());
        if n == 0 || n > 4_194_304 {
            return None;
        }
        let mut data = vec![0u8; n as usize];
        if GetFileVersionInfoW(p.as_ptr(), 0, n, data.as_mut_ptr() as _) == 0 {
            return None;
        }
        let mut ptr = null_mut();
        let mut len = 0;
        let block = data.as_ptr() as _;
        if VerQueryValueW(
            block,
            wide(r"\VarFileInfo\Translation").as_ptr(),
            &mut ptr,
            &mut len,
        ) == 0
            || len < 4
        {
            return None;
        }
        let tr = std::slice::from_raw_parts(ptr as *const u16, 2);
        for key in ["ProductName", "FileDescription"] {
            let query = wide(format!(r"\StringFileInfo\{:04x}{:04x}\{key}", tr[0], tr[1]));
            if VerQueryValueW(block, query.as_ptr(), &mut ptr, &mut len) != 0 && len > 1 {
                return Some(from_wide(std::slice::from_raw_parts(
                    ptr as *const u16,
                    len as usize,
                )));
            }
        }
        None
    }
}
pub fn from_exe(path: PathBuf, name: String) -> App {
    let name = if name.is_empty() {
        product(&path).unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into()
        })
    } else {
        name
    };
    let id = format!("exe.{}", path.display().to_string().to_lowercase());
    App {
        id,
        name,
        icon: path.to_string_lossy().into(),
        exe: path,
    }
}
// Uninstall records often append a release number to a shortcut's name.
fn product_parts(name: &str) -> (&str, &str, &str) {
    let name = name.trim();
    let (label, arch) = [
        (" (x64)", "x64"),
        ("-x64", "x64"),
        (" (64-bit)", "x64"),
        (" (x86)", "x86"),
        ("-x86", "x86"),
        (" (32-bit)", "x86"),
    ]
    .into_iter()
    .find_map(|(suffix, arch)| name.strip_suffix(suffix).map(|s| (s, arch)))
    .unwrap_or((name, ""));
    if let Some((base, v)) = label.rsplit_once(' ') {
        if (v.contains('.') || !arch.is_empty())
            && v.split('.')
                .all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
        {
            let base = base
                .trim_end()
                .trim_end_matches(", версия")
                .trim_end_matches(" version");
            return (base, v, arch);
        }
    }
    (label, "", arch)
}
fn same_product(a: &str, b: &str) -> bool {
    let (a, av, aa) = product_parts(a);
    let (b, bv, ba) = product_parts(b);
    let prefix = |s: &str, t: &str| s.strip_prefix(t).is_some_and(|rest| rest.starts_with('.'));
    a.eq_ignore_ascii_case(b)
        && aa == ba
        && (av == bv || av.is_empty() || bv.is_empty() || prefix(av, bv) || prefix(bv, av))
}
fn uninstaller(a: &App) -> bool {
    let file = leaf(&a.exe);
    let name = a.name.trim().to_lowercase();
    file.starts_with("unins")
        || name.starts_with("uninstall ")
        || name.starts_with("деинсталлировать ")
        || name.starts_with("удалить ")
}
pub(crate) fn add(list: &mut Vec<App>, a: App) {
    if a.name.trim().is_empty() || uninstaller(&a) {
        return;
    }
    if let Some(old) = list.iter_mut().find(|x| {
        x.id == a.id
            || (!a.exe.as_os_str().is_empty()
                && a.exe.as_os_str().eq_ignore_ascii_case(x.exe.as_os_str()))
            || (same_product(&x.name, &a.name)
                && (a.exe.as_os_str().is_empty()
                    || x.exe.as_os_str().is_empty()
                    || x.exe.parent() == a.exe.parent()))
    }) {
        if old.exe.as_os_str().is_empty() && !a.exe.as_os_str().is_empty() {
            *old = a;
        } else if old.icon.is_empty() || (a.icon.contains('!') && old.exe.as_os_str().is_empty()) {
            old.icon = a.icon
        }
        return;
    }
    list.push(a)
}
unsafe fn registered(list: &mut Vec<App>, stop: &AtomicBool) -> windows::core::Result<()> {
    let root: shell::IShellItem =
        shell::SHGetKnownFolderItem(&shell::FOLDERID_AppsFolder, shell::KF_FLAG_DEFAULT, None)?;
    let en: shell::IEnumShellItems = root.BindToHandler(None, &shell::BHID_EnumItems)?;
    while !stop.load(Ordering::Relaxed) {
        let mut items = [None];
        if en.Next(&mut items, None).is_err() {
            break;
        }
        let Some(item) = items[0].take() else { break };
        let (Ok(name), Ok(parse)) = (
            item.GetDisplayName(shell::SIGDN_NORMALDISPLAY),
            item.GetDisplayName(shell::SIGDN_DESKTOPABSOLUTEPARSING),
        ) else {
            continue;
        };
        let icon = string(parse);
        let name = string(name);
        if icon.starts_with("https://")
            || icon.starts_with("http://")
            || icon.to_lowercase().ends_with(".html")
        {
            continue;
        }
        let mut app = App {
            id: format!("shell.{icon}"),
            name,
            icon,
            ..Default::default()
        };
        if let Ok(path) = item.GetDisplayName(shell::SIGDN_FILESYSPATH) {
            let p = PathBuf::from(string(path));
            if leaf(&p).ends_with(".exe") {
                app.exe = p
            }
        }
        add(list, app);
    }
    Ok(())
}
fn records(list: &mut Vec<App>, stop: &AtomicBool) {
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            let win = RegKey::predef(hive);
            for (path, apps) in [
                (
                    r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
                    false,
                ),
                (r"Software\Microsoft\Windows\CurrentVersion\App Paths", true),
            ] {
                let Ok(k) = win.open_subkey_with_flags(path, KEY_READ | view) else {
                    continue;
                };
                for n in k.enum_keys().flatten() {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let Ok(s) = k.open_subkey(&n) else { continue };
                    let get = |key: &str| s.get_value::<String, _>(key).unwrap_or_default();
                    if !apps
                        && (s.get_value::<u32, _>("SystemComponent").ok() == Some(1)
                            || get("SystemComponent") == "1")
                    {
                        continue;
                    }
                    let icon = get(if apps { "" } else { "DisplayIcon" });
                    let raw = icon
                        .rsplit_once(',')
                        .filter(|(_, i)| i.trim().parse::<i32>().is_ok())
                        .map(|x| x.0)
                        .unwrap_or(&icon)
                        .trim()
                        .trim_matches('"');
                    let mut buf = vec![0; 4096];
                    unsafe {
                        windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW(
                            wide(raw).as_ptr(),
                            buf.as_mut_ptr(),
                            4096,
                        );
                    }
                    let exe = PathBuf::from(from_wide(&buf));
                    let mut name = get("DisplayName");
                    if apps && name.is_empty() {
                        name = exe
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                    }
                    // Cached setup programs are icon sources, never the running application.
                    let installer = exe
                        .iter()
                        .any(|part| part.eq_ignore_ascii_case("Package Cache"));
                    if !installer
                        && leaf(&exe).ends_with(".exe")
                        && plain(&exe, false)
                        && !leaf(&exe).contains("unins")
                    {
                        add(list, from_exe(exe, name))
                    } else if !apps && !name.is_empty() {
                        add(
                            list,
                            App {
                                id: format!("reg.{n}"),
                                name,
                                icon: exe.to_string_lossy().into(),
                                ..Default::default()
                            },
                        )
                    }
                }
            }
        }
    }
}
fn shortcuts(root: PathBuf, list: &mut Vec<App>, stop: &AtomicBool) {
    if !plain(&root, true) {
        return;
    }
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let p = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            shortcuts(p, list, stop)
        } else if leaf(&p).ends_with(".lnk") && plain(&p, false) {
            if let Some(exe) = unsafe { shortcut(&p) } {
                let mut a = from_exe(
                    exe,
                    p.file_stem().unwrap_or_default().to_string_lossy().into(),
                );
                a.icon = p.to_string_lossy().into();
                add(list, a)
            }
        }
    }
}
pub fn detect(p: &Paths, pref: &Prefs, stop: &AtomicBool) -> (Vec<App>, Vec<App>) {
    let mut list = vec![];
    if p.fixture {
        if let Ok(data) = fs::read(p.home.join("apps.json")) {
            list = serde_json::from_slice(&data).unwrap_or_default()
        }
    } else {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        for parent in [
            Some(p.roaming.clone()),
            std::env::var_os("ProgramData").map(PathBuf::from),
        ]
        .into_iter()
        .flatten()
        {
            shortcuts(
                parent.join(r"Microsoft\Windows\Start Menu\Programs"),
                &mut list,
                stop,
            )
        }
        records(&mut list, stop);
        unsafe {
            let _ = registered(&mut list, stop);
            CoUninitialize();
        }
    }
    // A profile can outlive an uninstall. A registry label or profile alone
    // must not expose the remaining cache as a live application.
    list.retain(|a| {
        let name = a.name.to_lowercase();
        if leaf(&a.exe) != "firefox.exe"
            && !name.starts_with("mozilla firefox")
            && name != "firefox"
        {
            return true;
        }
        (leaf(&a.exe) == "firefox.exe" && plain(&a.exe, false))
            || (a.id.starts_with("shell.")
                && a.icon.to_lowercase().contains("mozilla.firefox")
                && a.icon.contains('!'))
    });
    let mut main = vec![];
    for line in CATALOG
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("system") && !l.is_empty())
    {
        let v: Vec<_> = line.split('|').collect();
        if main.iter().any(|a: &App| a.id == v[0]) {
            continue;
        }
        let exe = v[2].split(';').next().unwrap();
        let found = list.iter().position(|a| {
            leaf(&a.exe).eq_ignore_ascii_case(exe) || a.name.eq_ignore_ascii_case(v[1])
        });
        if found.is_none() && v[0] != "firefox" && !plain(&base(p, v[0]), true) {
            continue;
        }
        let mut a = found.map(|i| list.remove(i)).unwrap_or_default();
        a.id = v[0].into();
        a.name = v[1].into();
        if a.exe.as_os_str().is_empty() {
            let sub = match v[0] {
                "chrome" => r"Google\Chrome\Application\chrome.exe",
                "edge" => r"Microsoft\Edge\Application\msedge.exe",
                "vscode" => r"Microsoft VS Code\Code.exe",
                "firefox" => r"Mozilla Firefox\firefox.exe",
                _ => "",
            };
            let mut candidates = vec![p.local.clone(), p.local.join("Programs")];
            if !p.fixture {
                for k in ["ProgramFiles", "ProgramFiles(x86)"] {
                    if let Some(b) = std::env::var_os(k) {
                        candidates.push(PathBuf::from(b))
                    }
                }
            }
            if let Some(f) = candidates
                .iter()
                .map(|b| b.join(sub))
                .find(|x| plain(x, false))
            {
                a.icon = f.to_string_lossy().into();
                a.exe = f;
            }
        }
        if a.id == "firefox" && a.exe.as_os_str().is_empty() && found.is_none() {
            continue;
        }
        if !pref.hidden.contains(v[0]) {
            main.push(a.clone())
        }
        list.push(a)
    }
    for a in &pref.pinned {
        if a.id == "firefox" && !main.iter().any(|a| a.id == "firefox") {
            continue;
        }
        if let Some(x) = main.iter_mut().find(|x| x.id == a.id) {
            *x = a.clone()
        } else {
            main.push(a.clone())
        }
    }
    list.sort_by_key(|a| a.name.to_lowercase());
    (main, list)
}
pub fn settings_uri(a: &App) -> Option<String> {
    if leaf(&a.exe) == "telegram.exe" || a.name.eq_ignore_ascii_case("Telegram Desktop") {
        return Some("tg://settings/data/storage".into());
    }
    let (left, _) = a.icon.split_once('!')?;
    let pfn = left.rsplit('\\').next()?;
    if pfn.contains('_')
        && pfn
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        Some(format!("ms-settings:appsfeatures-app?{pfn}"))
    } else {
        None
    }
}
pub fn suggestions(
    p: &Paths,
    a: &App,
    stop: &AtomicBool,
    disabled: &BTreeSet<PathBuf>,
) -> Vec<(PathBuf, u64)> {
    let mut out = vec![];
    let mut roots = vec![];
    let exe = a
        .exe
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    for r in [&p.local, &p.roaming] {
        for e in fs::read_dir(r).into_iter().flatten().flatten() {
            let name = leaf(&e.path());
            if name == exe || name == a.name.to_lowercase() || exe.len() >= 4 && name.contains(&exe)
            {
                roots.push((e.path(), 0))
            }
        }
    }
    if let Some(x) = a.exe.parent() {
        if x.components().count() >= 4 {
            roots.push((x.to_owned(), 0))
        }
    }
    while let Some((r, depth)) = roots.pop() {
        if logs::excluded(disabled, &r) || !plain(&r, true) || stop.load(Ordering::Relaxed) {
            continue;
        }
        if approved(p, a, &r) {
            let c = Custom {
                id: "custom.find".into(),
                app: a.clone(),
                name: String::new(),
                root: r.clone(),
                recursive: false,
                folder_id: scanner::identity(&r, true).unwrap_or_default(),
                exe_id: scanner::identity(&a.exe, false).unwrap_or_default(),
            };
            if let Ok(scan) = scanner::run(p, vec![c.rule()], stop, None, disabled) {
                out.push((r, scan.stats[0].bytes))
            }
        } else if depth < 3 {
            for e in fs::read_dir(r).into_iter().flatten().flatten() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                if e.file_type().is_ok_and(|t| t.is_dir()) && !protected(&leaf(&e.path())) {
                    roots.push((e.path(), depth + 1))
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}
