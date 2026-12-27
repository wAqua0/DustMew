use super::*;
use draw::*;
use std::os::windows::fs::MetadataExt;
use ui::{Action::*, Page::*, Ui};
use windows_sys::Win32::Storage::FileSystem::*;

const LARGE: u64 = 100 * 1024 * 1024;
const PAGE: usize = 4;
#[derive(Default)]
pub struct Report {
    files: Vec<(PathBuf, u64)>,
    skipped: usize,
    offset: usize,
}

fn search(root: PathBuf, stop: &AtomicBool) -> Report {
    let mut report = Report::default();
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
            } else if m.is_file() && m.len() >= LARGE {
                report.files.push((path, m.len()));
            }
        }
    }
    report
        .files
        .sort_unstable_by_key(|(_, n)| std::cmp::Reverse(*n));
    report
}

impl Ui {
    pub fn find_files(&mut self) {
        let Some(root) = (unsafe { discovery::pick(self.h, "") }) else {
            return;
        };
        if !scanner::plain(&root, true) {
            self.warn("Выберите локальную папку без ссылок.");
            return;
        }
        self.found_files = Report::default();
        self.go(Files);
        self.start("Поиск файлов", move |_, stop| {
            ui::Reply::FilesFound(search(root, &stop))
        });
    }
    pub fn file_action(&mut self, action: ui::Action) {
        let result = &mut self.found_files;
        match action {
            FilePage(true) if result.offset + PAGE < result.files.len() => result.offset += PAGE,
            FilePage(false) => result.offset = result.offset.saturating_sub(PAGE),
            Reveal(i) => {
                let Some((path, _)) = result.files.get(i) else {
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
            let (path, bytes) = self.found_files.files[i].clone();
            let y = 97 + (i - start) as i32 * 54;
            self.hit(c, Reveal(i), 16, y, 368, 52, "");
            c.label(
                &path.file_name().unwrap().to_string_lossy(),
                23,
                y,
                248,
                26,
                15,
                WHITE,
            );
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
    let found = search(root.clone(), &AtomicBool::new(false));
    assert_eq!(
        found.files.iter().map(|f| f.1).collect::<Vec<_>>(),
        [LARGE + 1, LARGE]
    );
    assert!(search(root.clone(), &AtomicBool::new(true))
        .files
        .is_empty());
    assert!(found.files.iter().all(|(path, _)| path.is_file()));
    fs::remove_dir_all(root).unwrap();
}
