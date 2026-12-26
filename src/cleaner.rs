use super::*;
use scanner::{identity, open, plain, skip_reason, Access, Entry, Scan};
use std::io::{BufRead, BufReader};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use windows_sys::Win32::{Storage::FileSystem::*, System::Diagnostics::ToolHelp::*};
fn running(names: &[String]) -> bool {
    unsafe {
        if names.is_empty() {
            return false;
        }
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return true;
        }
        let mut e = PROCESSENTRY32W::default();
        e.dwSize = size_of_val(&e) as _;
        let mut found = Process32FirstW(h, &mut e) == 0;
        while !found {
            found = names.contains(&from_wide(&e.szExeFile).to_lowercase());
            if Process32NextW(h, &mut e) == 0 {
                break;
            }
        }
        CloseHandle(h);
        found
    }
}
fn remove(p: &Paths, r: &Rule, e: &Entry) -> Result<(), &'static str> {
    let bad = "изменился путь или правило";
    let root = r.roots.get(e.root).ok_or(bad)?;
    let sub = e.path.strip_prefix(root).map_err(|_| bad)?;
    if !r.active(p)
        || !profile_valid(p, r, root)
        || identity(root, true) != Some(e.folder)
        || !plain(&e.path, false)
        || !allow(&r.kind, root, &e.path)
        || (!r.recursive && sub.components().count() != 1)
        || sub.parent().is_some_and(|x| {
            x.iter()
                .any(|c| protected(&c.to_string_lossy().to_lowercase()))
        })
    {
        return Err(bad);
    }
    let (f, stamp) = open(&e.path, Access::Delete).map_err(skip_reason)?;
    if stamp != e.stamp {
        return Err("файл изменён");
    }
    if running(&r.processes) {
        return Err("приложение запущено");
    }
    mark_delete(f)
}
pub fn mark_delete(f: File) -> Result<(), &'static str> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    if unsafe {
        SetFileInformationByHandle(
            f.as_raw_handle(),
            FileDispositionInfo,
            &info as *const _ as _,
            size_of_val(&info) as _,
        )
    } == 0
    {
        return Err(skip_reason(io::Error::last_os_error()));
    }
    drop(f);
    Ok(())
}
fn free(drives: &BTreeSet<PathBuf>) -> Option<i128> {
    let mut sum = 0;
    for path in drives {
        let mut n = 0;
        if unsafe {
            GetDiskFreeSpaceExW(
                wide(path.as_os_str()).as_ptr(),
                &mut n,
                null_mut(),
                null_mut(),
            )
        } == 0
        {
            return None;
        }
        sum += n as i128
    }
    Some(sum)
}
#[derive(Default)]
pub struct ResultInfo {
    pub count: u64,
    pub skipped: u64,
    pub bytes: u64,
    reasons: BTreeMap<(String, &'static str), u64>,
    pub delta: Option<i128>,
    pub stopped: bool,
    bin_error: Option<&'static str>,
}
impl ResultInfo {
    fn skip(&mut self, category: &str, reason: &'static str, n: u64) {
        self.skipped += n;
        *self
            .reasons
            .entry((category.to_owned(), reason))
            .or_default() += n;
    }

    fn text(&self) -> String {
        let d = self
            .delta
            .map(|v| {
                format!(
                    "{}{}",
                    if v < 0 { "−" } else { "+" },
                    size(v.unsigned_abs() as u64)
                )
            })
            .unwrap_or_else(|| "нет данных".into());
        format!(
            "{}\r\nУдалено файлов: {} ({})\r\nИзменение свободного места: {}",
            if self.stopped {
                "Очистка остановлена"
            } else {
                "Очистка завершена"
            },
            self.count,
            size(self.bytes),
            d
        )
    }

    fn write_log(&self, p: &Paths, summary: &str) -> io::Result<()> {
        let mut record = format!("[{}] {summary}\r\nПропущено: {}\r\n", now(), self.skipped);
        for ((category, reason), n) in &self.reasons {
            record += &format!("  {category} | {reason}: {n}\r\n");
        }
        let mut log = File::options()
            .append(true)
            .create(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(p.dir.join("cleanup.log"))?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        if unsafe { GetFileInformationByHandle(log.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if info.nNumberOfLinks != 1 || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        log.write_all(record.as_bytes())
    }

    pub fn report(&self, p: &Paths) -> String {
        let mut summary = self.text();
        if let Some(message) = self.bin_error {
            summary.push_str("\r\n");
            summary.push_str(message);
        }
        if self.write_log(p, &summary).is_err() {
            summary.push_str("\r\nЖурнал не сохранён");
        }
        summary
    }
}
pub fn clean(
    p: &Paths,
    scan: Scan,
    selected: &BTreeSet<String>,
    cancel: &AtomicBool,
    progress: &AtomicU64,
    disabled: &BTreeSet<PathBuf>,
) -> ResultInfo {
    let mut info = ResultInfo::default();
    if !scan.complete {
        info.stopped = true;
        return info;
    }
    let mut drives = BTreeSet::new();
    let mut bin = None;
    for (r, s) in scan.rules.iter().zip(&scan.stats) {
        if selected.contains(&r.id) {
            if r.id == recycle::ID && s.count > 0 {
                bin = Some(s);
            }
            for (&reason, &n) in &s.skipped {
                info.skip(&r.kind, reason, n);
            }
            for x in &r.roots {
                drives.insert(x.ancestors().last().unwrap().to_owned());
            }
        }
    }
    let before = if bin.is_none() { free(&drives) } else { None };
    let count = scan.selected(selected).1;
    let mut processed = 0;
    let files = scan
        .manifests
        .iter()
        .flatten()
        .filter_map(|m| m.file.as_ref());
    for line in files.flat_map(|file| BufReader::new(file).lines()) {
        if cancel.load(Ordering::Relaxed) {
            info.stopped = true;
            break;
        }
        let Some(e) = line
            .ok()
            .and_then(|l| serde_json::from_str::<Entry>(&l).ok())
        else {
            info.stopped = true;
            break;
        };
        let Some(r) = scan.rules.get(e.rule) else {
            info.stopped = true;
            break;
        };
        if !selected.contains(&r.id) {
            continue;
        }
        let result = if logs::excluded(disabled, &e.path) {
            Err("папка исключена из очистки")
        } else {
            remove(p, r, &e)
        };
        match result {
            Ok(()) => {
                info.count += 1;
                info.bytes += e.stamp.size
            }
            Err(why) => info.skip(&r.kind, why, 1),
        }
        processed += 1;
        progress.store(processed * 100 / count.max(1), Ordering::Relaxed);
    }
    if let Some(stat) = bin {
        if info.stopped || cancel.load(Ordering::Relaxed) {
            info.stopped = true;
        } else {
            match recycle::empty(p, stat, cancel) {
                Ok(()) => {
                    info.count += stat.count;
                    info.bytes += stat.bytes;
                }
                Err(reason) => {
                    info.skip("Корзина", reason, stat.count);
                    info.bin_error = Some(reason);
                }
            }
            processed += stat.count;
            progress.store(100, Ordering::Relaxed);
        }
    }
    if processed < count {
        info.skip("общие", "не обработаны", count - processed);
    }
    info.delta = free(&drives).zip(before).map(|(a, b)| a - b);
    info
}
