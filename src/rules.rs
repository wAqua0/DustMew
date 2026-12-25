use super::*;
use scanner::{identity, plain, Id};
pub const CATALOG: &str = include_str!("../rules/catalog.txt");
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct App {
    pub id: String,
    pub name: String,
    pub exe: PathBuf,
    pub icon: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Custom {
    pub id: String,
    pub app: App,
    pub name: String,
    pub root: PathBuf,
    pub recursive: bool,
    pub folder_id: Id,
    pub exe_id: Id,
}
#[derive(Clone, Debug, Default)]
pub struct Rule {
    pub id: String,
    pub owner: String,
    pub title: String,
    pub roots: Vec<PathBuf>,
    pub kind: String,
    pub recursive: bool,
    pub processes: Vec<String>,
    pub effect: String,
    pub custom: Option<Custom>,
}
impl Rule {
    pub fn tip(&self) -> String {
        format!(
            "{}\n{}",
            self.effect,
            self.roots
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
    pub fn active(&self, p: &Paths) -> bool {
        if let Some(c) = &self.custom {
            return self.roots == [c.root.clone()]
                && self.owner == c.app.id
                && self.id == c.id
                && approved(p, &c.app, &c.root)
                && identity(&c.root, true) == Some(c.folder_id)
                && identity(&c.app.exe, false) == Some(c.exe_id);
        }
        !self.roots.is_empty()
    }
}
impl Custom {
    pub fn rule(&self) -> Rule {
        Rule {
            id: self.id.clone(),
            owner: self.app.id.clone(),
            title: self.name.clone(),
            roots: vec![self.root.clone()],
            kind: "custom".into(),
            recursive: self.recursive,
            processes: vec![leaf(&self.app.exe)],
            effect: "Пользовательская папка. Приложение может не восстановить файлы.".into(),
            custom: Some(self.clone()),
        }
    }
}
pub fn leaf(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
pub fn cache_name(s: &str) -> bool {
    matches!(
        s,
        "cache"
            | "caches"
            | "cache_data"
            | "temp"
            | "tmp"
            | "code cache"
            | "gpucache"
            | "кэш"
            | "кеш"
            | "временные файлы"
    ) || s.ends_with("cache")
        || s.ends_with("_temp")
        || s.starts_with("cache-")
        || s.starts_with("cache_")
}
pub fn protected(name: &str) -> bool {
    [
        "password",
        "login data",
        "cookie",
        "history",
        "bookmark",
        "extension",
        "account",
        "chat",
        "download",
        "saved game",
        "backup",
        "project",
        "document",
        "wallet",
        "session",
        "userdata",
        "user data",
        "profile",
        "autofill",
        "credential",
        "tdata",
        "offline",
        "сохранен",
        "резерв",
        "документ",
        "загрузки",
    ]
    .iter()
    .any(|k| name.contains(k))
        || matches!(
            name,
            ".git"
                | ".svn"
                | "mods"
                | "saves"
                | "save"
                | "default"
                | "mail"
                | "local storage"
                | "indexeddb"
                | "storage"
                | "sync"
                | "config"
                | "preferences"
                | "photos"
                | "pictures"
                | "music"
                | "videos"
                | "keys"
                | "local state"
        )
}
fn within(a: &Path, b: &Path) -> bool {
    Path::new(&a.to_string_lossy().to_lowercase()).starts_with(b.to_string_lossy().to_lowercase())
}
pub fn approved(p: &Paths, app: &App, dir: &Path) -> bool {
    if !plain(dir, true)
        || !plain(&app.exe, false)
        || !leaf(&app.exe).ends_with(".exe")
        || dir.components().count() < 4
        || within(&app.exe, dir)
        || !cache_name(&leaf(dir))
        || protected(&leaf(dir))
    {
        return false;
    }
    if p.fixture && (!within(dir, &p.home) || !within(&app.exe, &p.home)) {
        return false;
    }
    if [&p.home, &p.local, &p.roaming, &p.dir]
        .iter()
        .any(|x| within(x, dir))
        || within(dir, &p.dir)
        || within(dir, &p.local.join("Temp"))
        || std::env::var_os("SystemRoot").is_some_and(|s| within(dir, Path::new(&s)))
    {
        return false;
    }
    let parent = app.exe.parent().unwrap();
    let under_app = within(dir, parent)
        && parent.components().count() > 2
        && ![p.local.as_path(), p.roaming.as_path(), p.home.as_path()].contains(&parent);
    let under_data = [&p.local, &p.roaming].iter().any(|x| {
        dir.strip_prefix(x)
            .is_ok_and(|r| r.components().count() >= 2)
    });
    // A custom rule may never sidestep a built-in profile or its process guard.
    if ["chrome", "edge", "firefox", "gradle"]
        .iter()
        .any(|id| within(dir, &base(p, id)))
        || within(dir, &p.roaming.join(r"Code\CachedExtensionVSIXs"))
        || [
            "D3DSCache",
            r"NVIDIA\DXCache",
            r"NVIDIA\GLCache",
            "CrashDumps",
        ]
        .iter()
        .any(|s| within(dir, &p.local.join(s)))
    {
        return false;
    }
    if !under_app && !under_data && dir.components().count() < 5 {
        return false;
    }
    if dir
        .ancestors()
        .take_while(|x| *x != p.home && *x != parent)
        .any(|x| {
            matches!(
                leaf(x).as_str(),
                "backup"
                    | "backups"
                    | "saves"
                    | "mods"
                    | "tdata"
                    | "downloads"
                    | "accounts"
                    | "chats"
                    | "extensions"
                    | "offline"
                    | "default"
                    | "user data"
                    | "profiles"
                    | "bookmarks"
                    | "history"
                    | "cookies"
                    | "local storage"
                    | ".git"
                    | "onedrive"
            )
        })
    {
        return false;
    }
    ![
        "Preferences",
        "Local State",
        "NTUSER.DAT",
        "places.sqlite",
        ".git",
        "package.json",
        "Cargo.toml",
    ]
    .iter()
    .any(|f| dir.join(f).exists())
        && fs::read_dir(dir)
            .is_ok_and(|mut rd| !rd.any(|e| e.is_ok_and(|e| leaf(&e.path()).ends_with(".exe"))))
}
pub fn profile_valid(p: &Paths, r: &Rule, root: &Path) -> bool {
    if r.custom.is_some() {
        return true;
    }
    match r.owner.as_str() {
        "chrome" | "edge" | "firefox" => {
            let base = base(p, &r.owner);
            let Some(name) = root.strip_prefix(&base).ok().and_then(|s| s.iter().next()) else {
                return false;
            };
            if r.owner == "firefox" {
                plain(
                    &p.roaming
                        .join(r"Mozilla\Firefox\Profiles")
                        .join(name)
                        .join("prefs.js"),
                    false,
                )
            } else {
                plain(&base.join(name).join("Preferences"), false)
            }
        }
        _ => true,
    }
}
pub fn allow(kind: &str, root: &Path, path: &Path) -> bool {
    let n = leaf(path);
    if (protected(&n) || n.starts_with('.')) && kind != "vsix" {
        return false;
    }
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let hash = |x: &str| x.len() >= 8 && x.bytes().all(|c| c.is_ascii_hexdigit());
    match kind {
        "dmp" => ext == "dmp",
        "firefox" => n.len() == 40 && hash(&n),
        "vsix" => {
            ext == "vsix"
                || (ext
                    .split('-')
                    .next()
                    .is_some_and(|s| s.bytes().all(|c| c.is_ascii_digit()))
                    && n.contains('-')
                    && n.contains('.'))
                || (n.contains('-')
                    && n.split('-').any(|v| {
                        v.split('.').count() >= 3 && v.split('.').all(|s| s.parse::<u32>().is_ok())
                    }))
        }
        "gradle" => {
            matches!(
                ext.as_str(),
                "jar"
                    | "aar"
                    | "pom"
                    | "module"
                    | "class"
                    | "bin"
                    | "dex"
                    | "kotlin_module"
                    | "hprof"
            ) || hash(&n)
        }
        "shader" => {
            if ext == "dxcache" {
                return leaf(root) == "d3dscache" && path.starts_with(root);
            }
            matches!(
                ext.as_str(),
                "bin" | "toc" | "cache" | "idx" | "d3dscache" | "nvph"
            ) || hash(&n)
        }
        "chromium" => {
            matches!(
                n.as_str(),
                "index" | "the-real-index" | "data_0" | "data_1" | "data_2" | "data_3"
            ) || n
                .strip_prefix("f_")
                .is_some_and(|s| s.len() == 6 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                || hash(n.split('_').next().unwrap()) && ext.is_empty()
        }
        "custom" | "temp" => {
            matches!(
                ext.as_str(),
                "tmp" | "temp" | "log" | "cache" | "etl" | "dmp" | "tmpfile"
            ) || hash(&n)
                || (kind == "custom"
                    && (matches!(ext.as_str(), "bin" | "dat" | "blob" | "idx")
                        || allow("chromium", root, path)))
                || n.starts_with("~") && ext.is_empty()
        }
        _ => false,
    }
}
pub fn base(p: &Paths, app: &str) -> PathBuf {
    match app {
        "chrome" => p.local.join(r"Google\Chrome\User Data"),
        "edge" => p.local.join(r"Microsoft\Edge\User Data"),
        "firefox" => p.local.join(r"Mozilla\Firefox\Profiles"),
        "vscode" => p.roaming.join("Code"),
        "gradle" => p.home.join(".gradle"),
        _ => p.local.clone(),
    }
}
fn profiles(p: &Paths, k: &str) -> Vec<PathBuf> {
    let root = base(p, k);
    let mut out = vec![];
    if !plain(&root, true) {
        return out;
    }
    for e in fs::read_dir(&root).into_iter().flatten().flatten() {
        let x = e.path();
        let n = leaf(&x);
        if !plain(&x, true) {
            continue;
        }
        if k == "firefox" {
            if plain(
                &p.roaming
                    .join(r"Mozilla\Firefox\Profiles")
                    .join(e.file_name())
                    .join("prefs.js"),
                false,
            ) {
                out.push(x)
            }
        } else if (n == "default"
            || n.strip_prefix("profile ")
                .is_some_and(|s| s.parse::<u32>().is_ok()))
            && plain(&x.join("Preferences"), false)
        {
            out.push(x)
        }
    }
    out
}
pub fn rules(p: &Paths, pref: &Prefs, apps: &[App]) -> Vec<Rule> {
    let mut out = vec![];
    for line in CATALOG
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let v: Vec<_> = line.split('|').collect();
        if v[0] != "system" && !apps.iter().any(|a| a.id == v[0]) {
            continue;
        }
        let roots = match v[3] {
            "home" => vec![p.home.clone()],
            "local" => vec![p.local.clone()],
            "roaming" => vec![p.roaming.clone()],
            k => profiles(p, k),
        };
        let mut dirs = vec![];
        for b in roots {
            for sub in v[6].split(';') {
                dirs.push(b.join(sub))
            }
        }
        out.push(Rule {
            id: format!("{}.{}", v[0], v[4]),
            owner: v[0].into(),
            title: v[5].into(),
            roots: dirs,
            kind: v[7].into(),
            recursive: !matches!(v[7], "dmp" | "firefox" | "vsix"),
            processes: v[2]
                .split(';')
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
                .collect(),
            effect: v[8].into(),
            custom: None,
        });
    }
    for c in &pref.custom {
        if c.id.starts_with("custom.") && !out.iter().any(|r| r.id == c.id) {
            out.push(c.rule())
        }
    }
    out
}
