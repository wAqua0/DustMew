use super::*;
use scanner::{identity, open, plain, Entry, Scan};
use std::io::{BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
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
    let (f, stamp) = open(&e.path, false, true).map_err(|_| "файл занят или недоступен")?;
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
        return Err("отказ в удалении");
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
    pub reasons: BTreeMap<&'static str, u64>,
    pub delta: Option<i128>,
    pub stopped: bool,
}
impl ResultInfo {
    pub fn text(&self) -> String {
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
        let mut s = format!(
            "{}\r\nУдалено файлов: {} ({})\r\nИзменение свободного места: {}\r\nПропущено: {}",
            if self.stopped {
                "Очистка остановлена"
            } else {
                "Очистка завершена"
            },
            self.count,
            size(self.bytes),
            d,
            self.skipped
        );
        for (why, n) in &self.reasons {
            s += &format!("\r\n• {why}: {n}")
        }
        s
    }
}
pub fn clean(
    p: &Paths,
    scan: Scan,
    selected: &BTreeSet<String>,
    cancel: &AtomicBool,
    progress: &AtomicU64,
) -> ResultInfo {
    let mut info = ResultInfo::default();
    if !scan.complete {
        info.stopped = true;
        return info;
    }
    let mut drives = BTreeSet::new();
    let mut skipped = 0;
    for (r, s) in scan.rules.iter().zip(&scan.stats) {
        if selected.contains(&r.id) {
            skipped += s.skipped;
            for x in &r.roots {
                drives.insert(x.ancestors().last().unwrap().to_owned());
            }
        }
    }
    if skipped > 0 {
        info.skipped = skipped;
        info.reasons
            .insert("заняты или недоступны при проверке", skipped);
    }
    let before = free(&drives);
    let count = scan.selected(selected).1;
    let mut processed = 0;
    for line in BufReader::new(scan.file).lines() {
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
        match remove(p, r, &e) {
            Ok(()) => {
                info.count += 1;
                info.bytes += e.stamp.size
            }
            Err(why) => {
                info.skipped += 1;
                *info.reasons.entry(why).or_default() += 1
            }
        }
        processed += 1;
        progress.store(processed * 100 / count.max(1), Ordering::Relaxed);
    }
    if processed < count {
        info.skipped += count - processed;
        info.reasons.insert("не обработаны", count - processed);
    }
    info.delta = free(&drives).zip(before).map(|(a, b)| a - b);
    info
}
