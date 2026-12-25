use super::*;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

pub const ID: &str = "system.bin";

fn shell<T>(work: impl FnOnce() -> Option<T>) -> Option<T> {
    unsafe {
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _) < 0 {
            return None;
        }
        let result = work();
        CoUninitialize();
        result
    }
}

fn query() -> Option<(u64, u64)> {
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    if unsafe { SHQueryRecycleBinW(null(), &mut info) } != 0 {
        return None;
    }
    Some((
        info.i64Size.try_into().ok()?,
        info.i64NumItems.try_into().ok()?,
    ))
}

pub fn scan(p: &Paths) -> scanner::Stat {
    let result = if p.fixture {
        match fs::metadata(p.home.join("recycle-bin.fixture")) {
            Ok(m) => Some((m.len(), 1)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some((0, 0)),
            _ => None,
        }
    } else {
        shell(query)
    };
    match result {
        Some((bytes, count)) => scanner::Stat {
            bytes,
            count,
            ..Default::default()
        },
        None => scanner::Stat {
            status: "Недоступно".into(),
            ..Default::default()
        },
    }
}

pub fn empty(p: &Paths, expected: &scanner::Stat, cancel: &AtomicBool) -> Result<(), &'static str> {
    let failed = "Корзина: не очищена";
    let changed = "Корзина: состав изменился";
    if p.inspect || expected.count == 0 || !expected.status.is_empty() {
        return Err(failed);
    }
    if p.fixture {
        let path = p.home.join("recycle-bin.fixture");
        if !scanner::plain(&path, false) {
            return Err(failed);
        }
        let (file, stamp) = scanner::open(&path, scanner::Access::Delete).map_err(|_| failed)?;
        if stamp.size != expected.bytes || cancel.load(Ordering::Relaxed) {
            return Err(changed);
        }
        return cleaner::mark_delete(file);
    }
    shell(|| {
        if query()? != (expected.bytes, expected.count) || cancel.load(Ordering::Relaxed) {
            return Some(Err(changed));
        }
        let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
        if unsafe { SHEmptyRecycleBinW(null_mut(), null(), flags) } != 0 || query()? != (0, 0) {
            return Some(Err(failed));
        }
        Some(Ok(()))
    })
    .unwrap_or(Err(failed))
}
