use super::*;
use std::process::Command;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

pub const BUILD: u32 = 9;
#[cfg(target_arch = "aarch64")]
const EXECUTABLE: &str = "RustMew.arm64.exe";
#[cfg(target_arch = "x86_64")]
const EXECUTABLE: &str = "RustMew.exe";
const MAX_EXE: usize = 64 * 1024 * 1024;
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
            || bytes.len() > MAX_EXE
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

// Synchronous WinHTTP requests run on the updater worker, never on the UI thread.
struct HttpHandle(*mut std::ffi::c_void);
impl HttpHandle {
    fn check(raw: *mut std::ffi::c_void) -> Result<Self> {
        if raw.is_null() {
            Err(ACCESS)
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for HttpHandle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn fetch(path: &str, limit: usize) -> Result<Vec<u8>> {
    let path = wide(format!("/wAqua0/RustMew/main/{path}"));
    unsafe {
        let session = HttpHandle::check(WinHttpOpen(
            wide("RustMew").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 10000, 10000, 15000, 30000) == 0 {
            return Err(ACCESS);
        }
        let connection = HttpHandle::check(WinHttpConnect(
            session.0,
            wide("raw.githubusercontent.com").as_ptr(),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ))?;
        let request = HttpHandle::check(WinHttpOpenRequest(
            connection.0,
            wide("GET").as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
        ))?;
        let redirects = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        if WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&raw const redirects).cast(),
            size,
        ) == 0
            || WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
            || WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut size,
                null_mut(),
            ) == 0
            || status != 200
        {
            return Err(ACCESS);
        }
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 16384];
        loop {
            let mut n = 0;
            if WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut n,
            ) == 0
            {
                return Err(ACCESS);
            }
            if n == 0 {
                return Ok(bytes);
            }
            if bytes.len() + n as usize > limit {
                return Err(INVALID);
            }
            bytes.extend_from_slice(&chunk[..n as usize]);
        }
    }
}

fn latest() -> Result<Release> {
    serde_json::from_slice(&fetch("update.json", 64 * 1024)?).map_err(|_| INVALID)
}

impl Release {
    fn download(&self) -> Result<Vec<u8>> {
        // Build the path from numbers and a compiled-in filename. The offer pins the SHA-256.
        let [major, minor, patch] = version(&self.version)?;
        fetch(
            &format!("release/{major}.{minor}.{patch}/{EXECUTABLE}"),
            MAX_EXE,
        )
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
    Checked(Option<Release>),
    Installed(PathBuf, PathBuf),
}

#[derive(Default)]
pub struct Updates {
    job: Option<std::thread::JoinHandle<Result<Outcome>>>,
    offer: Option<Release>,
    last_check: Option<Instant>,
    pub error: Option<&'static str>,
    pub since: Option<Instant>,
    pub step: Arc<AtomicU64>,
    pub restart: Option<(PathBuf, PathBuf)>,
}
impl Updates {
    pub fn available(&self) -> Option<&Release> {
        self.offer.as_ref()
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
            let release = latest()?;
            Ok(Outcome::Checked(release.newer()?.then_some(release)))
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
        let release = self.updates.offer.take().unwrap();
        self.updates.since = Some(Instant::now());
        let step = self.updates.step.clone();
        step.store(0, Ordering::Relaxed);
        self.updates.job = Some(std::thread::spawn(move || {
            let bytes = release.download()?;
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
        let mut updates = Updates::default();
        let mut prefs = Prefs::default();
        assert!(!updates.unread(&prefs));
        let mut release = sample();
        release.build += 1;
        updates.offer = Some(release);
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
        updates.offer.as_mut().unwrap().build += 1;
        assert!(updates.unread(&loaded));
        updates.offer.as_mut().unwrap().version = "10.0.0".into();
        updates.offer.as_mut().unwrap().build -= 1;
        assert!(updates.unread(&loaded));
        fs::remove_dir_all(home).unwrap();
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
    #[ignore = "download and verify the public release without installing"]
    fn check_public_release() {
        let r = latest().unwrap();
        r.verify(&r.download().unwrap()).unwrap();
        println!("{} build {}", r.version, r.build);
    }
}
