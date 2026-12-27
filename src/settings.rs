use super::*;
use winreg::{enums::*, RegKey};
#[derive(Clone)]
pub struct Paths {
    pub home: PathBuf,
    pub local: PathBuf,
    pub roaming: PathBuf,
    pub dir: PathBuf,
    pub fixture: bool,
    pub inspect: bool,
}
impl Paths {
    pub fn fixture(home: PathBuf) -> Self {
        let local = home.join("Local");
        Self {
            dir: local.join("Slate"),
            local,
            roaming: home.join("Roaming"),
            home,
            fixture: true,
            inspect: false,
        }
    }
    pub fn load() -> Option<Self> {
        let args = std::env::args_os().collect::<Vec<_>>();
        let inspect = args.len() == 3 && args[1] == "--inspect-installed";
        if args.len() > 1 && !inspect {
            if args.len() != 3 || args[1] != "--fixture" {
                return None;
            }
            let path = PathBuf::from(&args[2]);
            if !path.is_absolute() || !path.join(".slate-fixture").is_file() {
                return None;
            }
            return Some(Self::fixture(path));
        }
        let env = |name| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let local = env("LOCALAPPDATA")?;
        Some(Self {
            home: env("USERPROFILE")?,
            roaming: env("APPDATA")?,
            dir: if inspect {
                PathBuf::from(&args[2])
            } else {
                local.join("Slate")
            },
            local,
            fixture: false,
            inspect,
        })
    }
    pub fn trace(&self, s: &str) {
        if self.fixture {
            let _ = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.home.join("events.log"))
                .and_then(|mut f| writeln!(f, "{s}"));
        }
    }
    pub fn startup(&self, on: bool) -> io::Result<()> {
        if self.fixture {
            self.trace(&format!("startup {on}"));
            return Ok(());
        }
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
        if on {
            key.set_value(
                "Slate",
                &format!("\"{}\"", std::env::current_exe()?.display()),
            )
        } else {
            match key.delete_value("Slate") {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                r => r,
            }
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub white_theme: bool,
    pub english: bool,
    pub notify: bool,
    pub read_update: Option<(String, u32)>,
    pub watch_hangs: bool,
    pub log_alerts: bool,
    pub log_folders: BTreeSet<PathBuf>,
    pub disabled_logs: BTreeSet<PathBuf>,
    pub archives: BTreeMap<PathBuf, scanner::Id>,
    pub confirm: bool,
    pub startup: bool,
    pub last_cleanup: String,
    pub cleanup_days: BTreeMap<u32, u64>,
    pub smart_gb: u32,
    pub smart_apps: bool,
    pub selected: BTreeSet<String>,
    pub pinned: Vec<App>,
    pub hidden: BTreeSet<String>,
    pub excluded_apps: BTreeSet<String>,
    #[serde(skip)]
    pub custom: Vec<Custom>,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            white_theme: false,
            english: false,
            notify: true,
            read_update: None,
            watch_hangs: false,
            log_alerts: false,
            log_folders: Default::default(),
            disabled_logs: Default::default(),
            archives: Default::default(),
            confirm: true,
            startup: false,
            last_cleanup: String::new(),
            cleanup_days: BTreeMap::new(),
            smart_gb: 0,
            smart_apps: false,
            selected: Default::default(),
            pinned: vec![],
            hidden: Default::default(),
            excluded_apps: Default::default(),
            custom: vec![],
        }
    }
}
fn read<T: serde::de::DeserializeOwned + Default>(p: PathBuf) -> T {
    fs::read(p)
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default()
}
fn put(p: PathBuf, data: &impl Serialize) -> io::Result<()> {
    let tmp = p.with_extension("new");
    fs::write(&tmp, serde_json::to_vec_pretty(data)?)?;
    fs::rename(tmp, p)
}
impl Prefs {
    pub fn record_cleanup(&mut self, bytes: u64, day: u32) {
        self.cleanup_days
            .retain(|&d, _| d >= day.saturating_sub(30));
        let total = self.cleanup_days.entry(day).or_default();
        *total = total.saturating_add(bytes);
    }
    pub fn history(&self, [today, monday, first]: [u32; 3]) -> [u64; 3] {
        [today, monday, first].map(|start| {
            self.cleanup_days
                .range(start..=today)
                .fold(0u64, |sum, (_, bytes)| sum.saturating_add(*bytes))
        })
    }
    pub fn load(p: &Paths) -> Self {
        let mut prefs: Self = read(p.dir.join("settings.json"));
        prefs.custom = read(p.dir.join("rules.json"));
        prefs
    }
    pub fn save(&self, p: &Paths) -> io::Result<()> {
        put(p.dir.join("rules.json"), &self.custom)?;
        self.save_settings(p)
    }
    pub fn save_settings(&self, p: &Paths) -> io::Result<()> {
        put(p.dir.join("settings.json"), self)
    }
}
pub fn size(n: u64) -> String {
    if n < 1024 {
        return format!("{n} Б");
    }
    let mut x = n as f64;
    for unit in ["КБ", "МБ", "ГБ", "ТБ"] {
        x /= 1024.;
        if x < 1024. || unit == "ТБ" {
            let s = format!("{x:.2}");
            return format!(
                "{} {unit}",
                s.trim_end_matches('0')
                    .trim_end_matches('.')
                    .replace('.', ",")
            );
        }
    }
    unreachable!()
}
pub fn now() -> String {
    unsafe {
        let mut t = SYSTEMTIME::default();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        format!(
            "{:02}.{:02} {:02}:{:02}",
            t.wDay, t.wMonth, t.wHour, t.wMinute
        )
    }
}

// Treat local calendar fields as a date, so daylight saving never shortens a day.
pub fn periods() -> [u32; 3] {
    let mut t = SYSTEMTIME::default();
    let mut f = FILETIME::default();
    unsafe {
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        windows_sys::Win32::System::Time::SystemTimeToFileTime(&t, &mut f);
    }
    let ticks = (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    let day = (ticks / 864_000_000_000) as u32;
    [
        day,
        day - (u32::from(t.wDayOfWeek) + 6) % 7,
        day + 1 - u32::from(t.wDay),
    ]
}

#[test]
fn cleanup_history_crosses_month_and_week_boundaries() {
    let mut p = Prefs::default();
    for (day, bytes) in [(50, 9), (96, 4), (99, 8), (100, 2), (100, 1)] {
        p.record_cleanup(bytes, day);
    }
    let loaded: Prefs = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert_eq!(loaded.cleanup_days.len(), 3);
    assert_eq!(loaded.history([100, 96, 99]), [3, 15, 11]);
    assert_eq!(loaded.history([101, 101, 99]), [0, 0, 11]);
}
