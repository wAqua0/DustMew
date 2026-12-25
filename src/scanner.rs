use super::*;
use std::io::{BufWriter, Seek, SeekFrom};
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use windows_sys::Win32::Storage::FileSystem::*;
pub type Id = (u32, u64, u64);
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub id: Id,
    pub size: u64,
    pub time: u64,
}
#[derive(Serialize, Deserialize)]
pub struct Entry {
    pub rule: usize,
    pub root: usize,
    pub folder: Id,
    pub path: PathBuf,
    pub stamp: Stamp,
}
pub fn plain(p: &Path, dir: bool) -> bool {
    if !p.is_absolute()
        || !matches!(p.components().next(),Some(std::path::Component::Prefix(x)) if matches!(x.kind(),std::path::Prefix::Disk(_)))
    {
        return false;
    }
    for (i, a) in p.ancestors().enumerate() {
        if let Some(name) = a.file_name() {
            let Some(s) = name.to_str() else { return false };
            if s.contains(':') || s.ends_with(['.', ' ']) {
                return false;
            }
        }
        if a.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return false;
        }
        let Ok(m) = fs::symlink_metadata(a) else {
            return false;
        };
        if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || m.is_dir() != (dir || i != 0)
        {
            return false;
        }
    }
    true
}
#[derive(Clone, Copy, PartialEq)]
pub enum Access {
    Directory,
    Metadata,
    Probe,
    Delete,
}

pub fn skip_reason(error: io::Error) -> &'static str {
    match error.raw_os_error().map(|code| code as u32) {
        Some(ERROR_SHARING_VIOLATION) => "файл используется другой программой (Windows 32)",
        Some(ERROR_LOCK_VIOLATION) => "часть файла заблокирована (Windows 33)",
        Some(ERROR_USER_MAPPED_FILE) => "файл используется в памяти (Windows 1224)",
        Some(ERROR_ACCESS_DENIED) => "нет прав на удаление (Windows 5)",
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_DELETE_PENDING) => {
            "файл уже удалён или перемещён"
        }
        _ if error.kind() == io::ErrorKind::InvalidInput => "ссылка или изменённый путь",
        _ => "ошибка доступа к файлу",
    }
}

pub fn open(p: &Path, access: Access) -> io::Result<(File, Stamp)> {
    let dir = access == Access::Directory;
    let deleting = access == Access::Delete;
    let bad = || io::Error::from(io::ErrorKind::InvalidInput);
    let f = fs::OpenOptions::new()
        // Probe the same permission without denying sharing or setting a delete disposition.
        .access_mode(if deleting || access == Access::Probe {
            DELETE | FILE_READ_ATTRIBUTES
        } else {
            FILE_READ_ATTRIBUTES
        })
        .share_mode(if deleting {
            0
        } else {
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
        })
        .custom_flags(
            FILE_FLAG_OPEN_REPARSE_POINT | if dir { FILE_FLAG_BACKUP_SEMANTICS } else { 0 },
        )
        .open(p)?;
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    unsafe {
        if GetFileInformationByHandle(f.as_raw_handle(), &mut i) == 0 {
            return Err(io::Error::last_os_error());
        }
        if i.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || (i.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) != dir
            || !dir && i.nNumberOfLinks != 1
        {
            return Err(bad());
        }
        if deleting || dir {
            let mut b = vec![0u16; 32768];
            let n = GetFinalPathNameByHandleW(f.as_raw_handle(), b.as_mut_ptr(), b.len() as _, 0)
                as usize;
            if n == 0
                || n >= b.len()
                || String::from_utf16_lossy(&b[..n])
                    .trim_start_matches(r"\\?\")
                    .to_lowercase()
                    != p.to_string_lossy().replace('/', r"\").to_lowercase()
            {
                return Err(bad());
            }
        }
    }
    let join = |h: u32, l: u32| ((h as u64) << 32) | l as u64;
    let time = |t: FILETIME| join(t.dwHighDateTime, t.dwLowDateTime);
    Ok((
        f,
        Stamp {
            id: (
                i.dwVolumeSerialNumber,
                join(i.nFileIndexHigh, i.nFileIndexLow),
                time(i.ftCreationTime),
            ),
            size: join(i.nFileSizeHigh, i.nFileSizeLow),
            time: time(i.ftLastWriteTime),
        },
    ))
}
pub fn identity(p: &Path, dir: bool) -> Option<Id> {
    if !plain(p, dir) {
        return None;
    }
    let access = if dir {
        Access::Directory
    } else {
        Access::Metadata
    };
    open(p, access).ok().map(|(_, s)| s.id)
}
#[derive(Clone, Default)]
pub struct Stat {
    pub bytes: u64,
    pub count: u64,
    pub skipped: BTreeMap<&'static str, u64>,
    pub status: String,
}
pub struct Scan {
    pub rules: Vec<Rule>,
    pub stats: Vec<Stat>,
    pub file: File,
    pub complete: bool,
}
impl Scan {
    pub fn cleanup_ids(&self, prefs: &Prefs) -> BTreeSet<String> {
        self.rules
            .iter()
            .filter(|r| r.included(prefs))
            .map(|r| r.id.clone())
            .collect()
    }
    pub fn selected(&self, sel: &BTreeSet<String>) -> (u64, u64) {
        self.rules
            .iter()
            .zip(&self.stats)
            .filter(|(r, _)| sel.contains(&r.id))
            .fold((0, 0), |(x, y), (_, s)| (x + s.bytes, y + s.count))
    }
}
fn scratch(p: &Paths) -> io::Result<File> {
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE | FILE_ATTRIBUTE_TEMPORARY)
        .open(
            p.dir
                .join(format!("scan-{}-{}.tmp", std::process::id(), unique())),
        )
}
pub fn unique() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}
pub fn run(
    p: &Paths,
    rules: Vec<Rule>,
    cancel: &AtomicBool,
    mut preview: Option<&mut dyn Write>,
    disabled: &BTreeSet<PathBuf>,
) -> io::Result<Scan> {
    // The one-shot inspection has no deletion manifest or cleanup path.
    let mut out = BufWriter::new(if p.inspect {
        File::options().write(true).open("NUL")?
    } else {
        scratch(p)?
    });
    let mut seen = HashSet::new();
    let mut stats = vec![Stat::default(); rules.len()];
    let mut complete = true;
    for (ix, r) in rules.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            complete = false;
            break;
        }
        let s = &mut stats[ix];
        if r.id == recycle::ID {
            *s = recycle::scan(p);
            continue;
        }
        if !r.active(p) {
            if r.custom.is_some() {
                s.status = "Нужна проверка".into()
            }
            continue;
        }
        for (j, root) in r.roots.iter().enumerate() {
            if logs::excluded(disabled, root) {
                continue;
            }
            if matches!(fs::symlink_metadata(root),Err(e) if e.kind()==io::ErrorKind::NotFound) {
                continue;
            }
            if !profile_valid(p, r, root) {
                s.status = "Нужна проверка".into();
                continue;
            }
            let Some(folder) = identity(root, true) else {
                s.status = "Нет доступа".into();
                continue;
            };
            let mut stack = vec![root.clone()];
            while let Some(d) = stack.pop() {
                if cancel.load(Ordering::Relaxed) {
                    complete = false;
                    break;
                }
                if !plain(&d, true) {
                    s.status = "Не полностью".into();
                    continue;
                }
                let Ok(rd) = fs::read_dir(&d) else {
                    s.status = "Нет доступа".into();
                    continue;
                };
                for item in rd {
                    if cancel.load(Ordering::Relaxed) {
                        complete = false;
                        break;
                    }
                    let Ok(e) = item else {
                        s.status = "Не полностью".into();
                        continue;
                    };
                    let path = e.path();
                    let Ok(m) = e.metadata() else {
                        s.status = "Не полностью".into();
                        continue;
                    };
                    let mut reason = "исключено";
                    if m.file_attributes()
                        & (FILE_ATTRIBUTE_REPARSE_POINT
                            | FILE_ATTRIBUTE_SYSTEM
                            | FILE_ATTRIBUTE_OFFLINE)
                        != 0
                    {
                        reason = "ссылка или системный файл"
                    } else if m.is_dir() {
                        if r.recursive
                            && !logs::excluded(disabled, &path)
                            && !protected(&leaf(&path))
                            && !((r.kind == "temp" || r.kind == "custom")
                                && [".git", "Cargo.toml", "package.json", "Preferences"]
                                    .iter()
                                    .any(|f| path.join(f).exists()))
                        {
                            stack.push(path);
                            continue;
                        }
                        reason = "подпапка исключена";
                    } else if allow(&r.kind, root, &path)
                        && path.to_str().is_some()
                        && !m.permissions().readonly()
                    {
                        let access = if p.inspect || preview.is_some() {
                            Access::Metadata
                        } else {
                            Access::Probe
                        };
                        match open(&path, access) {
                            Ok((_, stamp)) if seen.insert(stamp.id) => {
                                s.count += 1;
                                s.bytes += stamp.size;
                                reason = "включено";
                                if p.inspect {
                                    continue;
                                }
                                serde_json::to_writer(
                                    &mut out,
                                    &Entry {
                                        rule: ix,
                                        root: j,
                                        folder,
                                        path: path.clone(),
                                        stamp,
                                    },
                                )?;
                                out.write_all(b"\n")?;
                            }
                            Ok(_) => reason = "уже учтено",
                            Err(e) => {
                                reason = "занят, ссылка или нет доступа";
                                if e.kind() != io::ErrorKind::InvalidInput {
                                    if access == Access::Metadata {
                                        s.status = "Не полностью".into();
                                    }
                                    *s.skipped.entry(skip_reason(e)).or_default() += 1;
                                }
                            }
                        }
                    }
                    if let Some(w) = preview.as_mut() {
                        writeln!(
                            w,
                            "{}   ·   {}   ·   {}\r",
                            reason,
                            size(m.len()),
                            path.display()
                        )?;
                    }
                }
            }
        }
    }
    out.flush()?;
    let mut file = out.into_inner().map_err(|e| e.into_error())?;
    if !p.inspect {
        file.seek(SeekFrom::Start(0))?;
    }
    Ok(Scan {
        rules,
        stats,
        file,
        complete: complete && !cancel.load(Ordering::Relaxed),
    })
}
pub fn preview(
    p: &Paths,
    r: Rule,
    cancel: &AtomicBool,
    disabled: &BTreeSet<PathBuf>,
) -> io::Result<(File, Stat)> {
    let mut buf = BufWriter::new(scratch(p)?);
    let scan = run(p, vec![r], cancel, Some(&mut buf), disabled)?;
    let mut file = buf.into_inner().map_err(|e| e.into_error())?;
    file.rewind()?;
    Ok((file, scan.stats[0].clone()))
}
