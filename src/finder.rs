use super::*;
use draw::*;
use std::hash::Hasher;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use ui::{Action::*, Page::*, Ui};
use windows_sys::Win32::Storage::FileSystem::*;

const LARGE: u64 = 100 * 1024 * 1024;
const PAGE: usize = 4;
#[derive(Default)]
pub struct Report {
    files: Vec<(PathBuf, u64, usize)>,
    pub duplicates: bool,
    skipped: usize,
    offset: usize,
}

// Fingerprints only narrow the search. Read both files again to confirm equality.
fn compare(
    path: &Path,
    other: Option<&Path>,
    len: u64,
    stop: &AtomicBool,
) -> io::Result<Option<u64>> {
    let open = |p: &Path| -> io::Result<File> {
        if stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let (file, stamp) = scanner::open(p, scanner::Access::Read)?;
        if stamp.size != len {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(file)
    };
    let mut a = open(path)?;
    let mut b = other.map(open).transpose()?;
    let mut hash = std::hash::DefaultHasher::new();
    let mut left = len;
    let (mut x, mut y) = ([0; 32768], [0; 32768]);
    while left > 0 {
        if stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = left.min(x.len() as u64) as usize;
        a.read_exact(&mut x[..n])?;
        if let Some(file) = &mut b {
            file.read_exact(&mut y[..n])?;
            if x[..n] != y[..n] {
                return Ok(None);
            }
        } else {
            hash.write(&x[..n]);
        }
        left -= n as u64;
    }
    Ok(Some(hash.finish()))
}

fn matching(report: &mut Report, stop: &AtomicBool) {
    let files = std::mem::take(&mut report.files);
    let mut group = 0;
    for same_size in files.chunk_by(|a, b| a.1 == b.1) {
        if same_size.len() < 2 {
            continue;
        }
        let mut candidates: BTreeMap<u64, Vec<&Path>> = BTreeMap::new();
        for (path, len, _) in same_size {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if let Ok(Some(hash)) = compare(path, None, *len, stop) {
                candidates.entry(hash).or_default().push(path);
            } else {
                report.skipped += 1
            }
        }
        let len = same_size[0].1;
        for mut paths in candidates.into_values() {
            while paths.len() > 1 {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let first = paths.pop().unwrap();
                let mut matched = false;
                paths.retain(|path| match compare(first, Some(path), len, stop) {
                    Ok(Some(_)) => {
                        if !matched {
                            group += 1;
                            report.files.push((first.to_owned(), len, group));
                            matched = true;
                        }
                        report.files.push((path.to_path_buf(), len, group));
                        false
                    }
                    Ok(None) => true,
                    Err(_) => {
                        report.skipped += 1;
                        false
                    }
                });
            }
        }
    }
}

fn search(root: PathBuf, stop: &AtomicBool, duplicates: bool) -> Report {
    let mut report = Report {
        duplicates,
        ..Default::default()
    };
    let mut dirs = vec![root];
    while let Some(dir) = dirs.pop() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            report.skipped += 1;
            continue;
        };
        for entry in entries {
            if stop.load(Ordering::Relaxed) {
                return Report::default();
            }
            let Ok((path, m)) = entry.and_then(|e| Ok((e.path(), e.metadata()?))) else {
                report.skipped += 1;
                continue;
            };
            if m.file_attributes()
                & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_SYSTEM)
                != 0
            {
                report.skipped += 1;
            } else if m.is_dir() {
                dirs.push(path);
            } else if m.is_file() && (duplicates || m.len() >= LARGE) {
                report.files.push((path, m.len(), 0));
            }
        }
    }
    report
        .files
        .sort_unstable_by_key(|(_, n, _)| std::cmp::Reverse(*n));
    if duplicates {
        matching(&mut report, stop);
    }
    report
}

impl Ui {
    pub fn find_files(&mut self, duplicates: bool) {
        let Some(root) = (unsafe { discovery::pick(self.h, "") }) else {
            return;
        };
        if !scanner::plain(&root, true) {
            self.warn("Выберите локальную папку без ссылок.");
            return;
        }
        self.found_files = Report::default();
        self.found_files.duplicates = duplicates;
        self.go(Files);
        self.start("Поиск файлов", move |_, stop| {
            ui::Reply::FilesFound(search(root, &stop, duplicates))
        });
    }
    pub fn file_action(&mut self, action: ui::Action) {
        let result = &mut self.found_files;
        match action {
            FilePage(true) if result.offset + PAGE < result.files.len() => result.offset += PAGE,
            FilePage(false) => result.offset = result.offset.saturating_sub(PAGE),
            Reveal(i) => {
                let Some((path, _, _)) = result.files.get(i) else {
                    return;
                };
                let opened = scanner::plain(path, false)
                    && unsafe {
                        let pidl = ILCreateFromPathW(wide(path).as_ptr());
                        if pidl.is_null() {
                            false
                        } else {
                            let hr = SHOpenFolderAndSelectItems(pidl, 0, null(), 0);
                            ILFree(pidl);
                            hr >= 0
                        }
                    };
                if !opened {
                    self.warn("Не удалось показать файл в Проводнике.")
                }
            }
            _ => return,
        }
        self.redraw();
    }
    pub fn files_view(&mut self, c: &mut Canvas) {
        if !self.busy.is_empty() {
            c.loader(
                200,
                145,
                if self.motion {
                    self.busy_since.elapsed().as_secs_f32()
                } else {
                    0.
                },
            );
            c.text("Поиск файлов…", 20, 170, 360, 40, 17, 600, WHITE, DT_CENTER);
            self.button(c, Back, 20, 320, 360, "Отмена", false);
            return;
        }
        let count = self.found_files.files.len();
        let start = self.found_files.offset;
        c.label(
            &format!(
                "Найдено: {count}    ·    Пропущено: {}",
                self.found_files.skipped
            ),
            22,
            65,
            356,
            26,
            14,
            SOFT,
        );
        for i in start..(start + PAGE).min(count) {
            let (path, bytes, group) = self.found_files.files[i].clone();
            let name = path.file_name().unwrap().to_string_lossy();
            let title = if group == 0 {
                name.into_owned()
            } else {
                format!("#{group}   {name}")
            };
            let y = 97 + (i - start) as i32 * 54;
            self.hit(c, Reveal(i), 16, y, 368, 52, "");
            c.label(&title, 23, y, 248, 26, 15, WHITE);
            c.text(&size(bytes), 273, y, 104, 26, 14, 600, c.accent(), DT_RIGHT);
            c.label(
                &path.parent().unwrap().to_string_lossy(),
                23,
                y + 24,
                354,
                22,
                13,
                MUTED,
            );
        }
        if start > 0 {
            self.button(c, FilePage(false), 18, 325, 68, "‹", false)
        }
        if start + PAGE < count {
            self.button(c, FilePage(true), 314, 325, 68, "›", false)
        }
        c.text(
            "Нажмите для показа в папке",
            86,
            325,
            228,
            35,
            13,
            400,
            SOFT,
            DT_CENTER,
        );
    }
}

#[test]
fn large_files_are_review_only() {
    let root = std::env::temp_dir().join(format!("finder-{}", scanner::unique()));
    fs::create_dir_all(root.join("nested")).unwrap();
    for (name, len) in [("big", LARGE), ("nested/larger", LARGE + 1), ("small", 2)] {
        File::create(root.join(name)).unwrap().set_len(len).unwrap();
    }
    let found = search(root.clone(), &AtomicBool::new(false), false);
    assert_eq!(
        found.files.iter().map(|f| f.1).collect::<Vec<_>>(),
        [LARGE + 1, LARGE]
    );
    assert!(search(root.clone(), &AtomicBool::new(true), false)
        .files
        .is_empty());
    assert!(found.files.iter().all(|(path, _, _)| path.is_file()));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn duplicates_require_identical_bytes() {
    let root = std::env::temp_dir().join(format!("duplicates-{}", scanner::unique()));
    fs::create_dir_all(root.join("nested")).unwrap();
    for name in ["a", "nested/b", "c", "d", "e"] {
        let mut bytes = vec![0; 65537];
        bytes[65536] = match name {
            "c" => 1,
            "d" | "e" => 2,
            _ => 0,
        };
        fs::write(root.join(name), bytes).unwrap();
    }
    let stop = AtomicBool::new(false);
    assert!(
        compare(&root.join("a"), Some(&root.join("c")), 65537, &stop)
            .unwrap()
            .is_none()
    );
    let result = search(root.clone(), &stop, true);
    assert_eq!(result.files.len(), 4);
    for pair in result.files.chunks(2) {
        assert_eq!(pair[0].2, pair[1].2);
        assert_eq!(fs::read(&pair[0].0).unwrap(), fs::read(&pair[1].0).unwrap());
    }
    assert_ne!(result.files[0].2, result.files[2].2);
    assert!(root.join("c").exists());
    fs::remove_dir_all(root).unwrap();
}
