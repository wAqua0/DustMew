use super::*;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows_sys::Win32::{
    Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE},
    System::Threading::CREATE_NO_WINDOW,
};
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

pub const BUILD: u32 = 8;
#[cfg(target_arch = "aarch64")]
const EXECUTABLE: &str = "RustMew.arm64.exe";
#[cfg(target_arch = "x86_64")]
const EXECUTABLE: &str = "RustMew.exe";
const REMOTE: &str = "https://github.com/wAqua0/RustMew.git";
const ACCESS: &str = "Проверьте сеть и доступ GitHub к RustMew.";
const INVALID: &str = "Не удалось проверить сборку.";
const SAVE: &str = "Нет доступа к папке RustMew.";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize)]
pub struct Release {
    pub version: String,
    pub build: u32,
    pub notes: String,
    #[cfg_attr(target_arch = "aarch64", serde(rename = "sha256_arm64"))]
    sha256: String,
}
fn version(s: &str) -> Result<[u32; 3]> {
    s.split('.')
        .map(str::parse)
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or(INVALID)
}
fn matches_architecture(bytes: &[u8]) -> bool {
    use windows_sys::Win32::System::SystemInformation::{
        IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64,
    };
    let Some(offset) = bytes.get(60..64) else {
        return false;
    };
    let start = u32::from_le_bytes(offset.try_into().unwrap()) as usize;
    let expected = if cfg!(target_arch = "aarch64") {
        IMAGE_FILE_MACHINE_ARM64
    } else {
        IMAGE_FILE_MACHINE_AMD64
    };
    bytes.starts_with(b"MZ")
        && bytes.get(start..start + 6).is_some_and(|pe| {
            pe.starts_with(b"PE\0\0") && u16::from_le_bytes([pe[4], pe[5]]) == expected
        })
}
impl Release {
    fn newer(&self) -> Result<bool> {
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(INVALID);
        }
        Ok((version(&self.version)?, self.build) > (version(env!("CARGO_PKG_VERSION"))?, BUILD))
    }
    fn verify(&self, bytes: &[u8]) -> Result<()> {
        let mut hash = [0u8; 32];
        if !matches_architecture(bytes)
            || bytes.len() > 64 * 1024 * 1024
            || unsafe {
                BCryptHash(
                    BCRYPT_SHA256_ALG_HANDLE,
                    null(),
                    0,
                    bytes.as_ptr(),
                    bytes.len() as u32,
                    hash.as_mut_ptr(),
                    32,
                )
            } != 0
        {
            return Err(INVALID);
        }
        let digest: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        if !digest.eq_ignore_ascii_case(&self.sha256) {
            return Err(INVALID);
        }
        Ok(())
    }
}

// One private, shallow snapshot per check. Never check out or execute repository scripts.
struct Snapshot {
    git: PathBuf,
    path: PathBuf,
    id: scanner::Id,
}
impl Drop for Snapshot {
    fn drop(&mut self) {
        if scanner::identity(&self.path, true) == Some(self.id) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
impl Snapshot {
    fn open() -> Result<Self> {
        let root: String = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\GitForWindows")
            .and_then(|k| k.get_value("InstallPath"))
            .map_err(|_| "Нужен Git для Windows.")?;
        let git = PathBuf::from(root).join(r"cmd\git.exe");
        if !git.is_absolute() || !git.is_file() {
            return Err("Нужен Git для Windows.");
        }
        let path = std::env::temp_dir().join(format!("RustMew-update-{}", scanner::unique()));
        fs::create_dir(&path).map_err(|_| SAVE)?;
        let id = scanner::identity(&path, true).ok_or(SAVE)?;
        let source = Self { git, path, id };
        source.run(&[
            "clone",
            "--quiet",
            "--bare",
            "--depth=1",
            "--filter=blob:none",
            "--single-branch",
            "--branch",
            "main",
            "--no-tags",
            "--template=",
            REMOTE,
            ".",
        ])?;
        Ok(source)
    }
    fn run(&self, args: &[&str]) -> Result<Vec<u8>> {
        let output = Command::new(&self.git)
            .args(args)
            .current_dir(&self.path)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|_| ACCESS)?;
        if !output.status.success() {
            return Err(ACCESS);
        }
        Ok(output.stdout)
    }
    fn release(&self) -> Result<Release> {
        let json = self.run(&["cat-file", "blob", "HEAD:update.json"])?;
        serde_json::from_slice(&json).map_err(|_| INVALID)
    }
    fn download(&self, release: &Release) -> Result<Vec<u8>> {
        // Existing snapshots through 1.4.0 predate the rename.
        let name = if version(&release.version)? <= [1, 4, 0] {
            EXECUTABLE.replace("RustMew", "DustMew")
        } else {
            EXECUTABLE.to_owned()
        };
        let file = format!("HEAD:release/{}/{name}", release.version);
        self.run(&["cat-file", "blob", &file])
    }
}

fn replace(exe: &Path, bytes: &[u8], release: &Release) -> Result<PathBuf> {
    release.verify(bytes)?;
    if !scanner::plain(exe, false) {
        return Err(SAVE);
    }
    let id = scanner::unique();
    let next = exe.with_extension(format!("{id}.new"));
    let backup = exe.with_extension(format!("{id}.bak"));
    let mut file = File::create_new(&next).map_err(|_| SAVE)?;
    let result = (|| {
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| SAVE)?;
        drop(file);
        release.verify(&fs::read(&next).map_err(|_| SAVE)?)?;
        fs::rename(exe, &backup).map_err(|_| SAVE)?;
        if fs::rename(&next, exe).is_err() {
            fs::rename(&backup, exe).map_err(|_| "Восстановите RustMew из файла .bak.")?;
            return Err(SAVE);
        }
        Ok(backup)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&next);
    }
    result
}

enum Outcome {
    Checked(Option<(Release, Snapshot)>),
    Installed(PathBuf, PathBuf),
}

#[derive(Default)]
pub struct Updates {
    job: Option<std::thread::JoinHandle<Result<Outcome>>>,
    offer: Option<(Release, Snapshot)>,
    last_check: Option<Instant>,
    pub error: Option<&'static str>,
    pub since: Option<Instant>,
    pub step: Arc<AtomicU64>,
    pub restart: Option<(PathBuf, PathBuf)>,
}
impl Updates {
    pub fn available(&self) -> Option<&Release> {
        self.offer.as_ref().map(|p| &p.0)
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn unread(&self, prefs: &Prefs) -> bool {
        self.available().is_some_and(|release| {
            !prefs.read_update.as_ref().is_some_and(|(version, build)| {
                *version == release.version && *build == release.build
            })
        })
    }
    fn mark_read(&self, prefs: &mut Prefs) -> bool {
        if self.busy() || !self.unread(prefs) {
            return false;
        }
        let release = self.available().unwrap();
        prefs.read_update = Some((release.version.clone(), release.build));
        true
    }
}

impl ui::Ui {
    pub fn mark_update_read(&mut self) {
        if self.updates.mark_read(&mut self.pref) && self.pref.save_settings(&self.path).is_err() {
            self.warn("Не удалось сохранить настройки.");
        }
    }

    pub fn check_update_if_due(&mut self) {
        if self.pref.notify
            && !self.path.fixture
            && !self.path.inspect
            && self
                .updates
                .last_check
                .is_none_or(|t| t.elapsed().as_secs() >= 6 * 3600)
            && !self.gaming()
        {
            self.check_update();
        }
    }

    pub fn check_update(&mut self) {
        if self.updates.busy() {
            return;
        }
        self.updates.error = None;
        self.updates.since = Some(Instant::now());
        self.updates.last_check = self.updates.since;
        let fixture = self.path.fixture;
        self.updates.job = Some(std::thread::spawn(move || {
            if fixture {
                return Ok(Outcome::Checked(None));
            }
            let source = Snapshot::open()?;
            let release = source.release()?;
            Ok(Outcome::Checked(
                release.newer()?.then_some((release, source)),
            ))
        }));
        unsafe {
            SetTimer(self.h, 10, 80, None);
        }
    }

    pub fn install_update(&mut self) {
        if self.page != ui::Page::Updates
            || self.updates.busy()
            || !self.busy.is_empty()
            || self.driver.is_some()
            || self.path.fixture
        {
            return;
        }
        if self.updates.offer.is_none() {
            return;
        }
        self.go(ui::Page::Installing);
        let (release, source) = self.updates.offer.take().unwrap();
        self.updates.since = Some(Instant::now());
        let step = self.updates.step.clone();
        step.store(0, Ordering::Relaxed);
        self.updates.job = Some(std::thread::spawn(move || {
            let bytes = source.download(&release)?;
            step.store(1, Ordering::Relaxed);
            let exe = std::env::current_exe().map_err(|_| SAVE)?;
            let backup = replace(&exe, &bytes, &release)?;
            step.store(2, Ordering::Relaxed);
            Ok(Outcome::Installed(exe, backup))
        }));
        unsafe {
            SetTimer(self.h, 10, 80, None);
        }
    }

    pub fn update_tick(&mut self) {
        if !self
            .updates
            .job
            .as_ref()
            .is_some_and(|job| job.is_finished())
        {
            return;
        }
        unsafe {
            KillTimer(self.h, 10);
        }
        let result = self
            .updates
            .job
            .take()
            .unwrap()
            .join()
            .unwrap_or(Err(INVALID));
        self.updates.since = None;
        match result {
            Ok(Outcome::Checked(offer)) => self.updates.offer = offer,
            Ok(Outcome::Installed(exe, backup)) => {
                self.updates.restart = Some((exe, backup));
                self.exit();
            }
            Err(message) => {
                self.updates.error = Some(message);
                if self.page == ui::Page::Installing {
                    self.go(ui::Page::Updates);
                }
            }
        }
        self.redraw();
    }
}

pub fn relaunch((exe, backup): (PathBuf, PathBuf)) {
    if Command::new(&exe).spawn().is_err() && fs::rename(backup, &exe).is_ok() {
        let _ = Command::new(exe).spawn();
    }
}

#[cfg(test)]
mod regression {
    use super::*;
    fn sample() -> Release {
        Release {
            version: env!("CARGO_PKG_VERSION").to_string(),
            build: BUILD,
            notes: String::new(),
            sha256: "0".repeat(64),
        }
    }
    #[test]
    fn viewing_an_update_clears_only_its_notice() {
        let home = std::env::temp_dir().join(format!("notice-{}", scanner::unique()));
        let paths = Paths::fixture(home.clone());
        fs::create_dir_all(&paths.dir).unwrap();
        let snapshot = Snapshot {
            git: PathBuf::new(),
            id: scanner::identity(&home, true).unwrap(),
            path: home,
        };
        let mut updates = Updates::default();
        let mut prefs = Prefs::default();
        assert!(!updates.unread(&prefs));
        let mut release = sample();
        release.build += 1;
        updates.offer = Some((release, snapshot));
        assert!(updates.unread(&prefs));
        updates.job = Some(std::thread::spawn(|| Ok(Outcome::Checked(None))));
        assert!(!updates.mark_read(&mut prefs));
        updates.job.take().unwrap().join().unwrap().unwrap();
        assert!(updates.mark_read(&mut prefs));
        assert!(!updates.mark_read(&mut prefs));
        assert!(updates.available().is_some());
        prefs.save_settings(&paths).unwrap();
        let loaded = Prefs::load(&paths);
        assert!(!updates.unread(&loaded));
        updates.offer.as_mut().unwrap().0.build += 1;
        assert!(updates.unread(&loaded));
        updates.offer.as_mut().unwrap().0.version = "10.0.0".into();
        updates.offer.as_mut().unwrap().0.build -= 1;
        assert!(updates.unread(&loaded));
    }

    #[test]
    fn release_order_and_validation() {
        let mut r = sample();
        assert!(!r.newer().unwrap());
        r.build += 1;
        assert!(r.newer().unwrap());
        r.version = "0.1.0".into();
        assert!(!r.newer().unwrap());
        r.version = "../invalid".into();
        assert!(r.newer().is_err());
        r.version = "10.0.0".into();
        r.sha256 = "oops".into();
        assert!(r.newer().is_err());
    }

    #[test]
    fn reject_other_architecture_and_short_headers() {
        let mut bytes = fs::read(std::env::current_exe().unwrap()).unwrap();
        assert!(matches_architecture(&bytes));
        let pe = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
        assert!(!matches_architecture(&bytes[..pe + 5]));
        let other: u16 = if cfg!(target_arch = "aarch64") {
            0x8664
        } else {
            0xaa64
        };
        bytes[pe + 4..pe + 6].copy_from_slice(&other.to_le_bytes());
        assert!(!matches_architecture(&bytes));
        assert!(!matches_architecture(&[]));
    }

    #[test]
    fn damaged_update_preserves_original() {
        let exe = std::env::temp_dir().join(format!("unmodified-{}.exe", scanner::unique()));
        fs::write(&exe, b"old").unwrap();
        let mut damaged = fs::read(std::env::current_exe().unwrap()).unwrap();
        damaged.push(0);
        assert_eq!(replace(&exe, &damaged, &sample()), Err(INVALID));
        assert_eq!(fs::read(&exe).unwrap(), b"old");
    }
    #[test]
    #[ignore = "read the current private release and validate its hash without installing"]
    fn check_private_release() {
        let source = Snapshot::open().unwrap();
        let r = source.release().unwrap();
        r.verify(&source.download(&r).unwrap()).unwrap();
        println!("{} build {}", r.version, r.build);
    }
}
