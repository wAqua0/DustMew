use super::*;
use draw::*;
use logs::List;
use ui::{Action::*, Page::*, Ui};

fn caption(paths: &Paths, dir: &Path) -> (String, &'static str) {
    for (root, area) in [(&paths.local, "Local"), (&paths.roaming, "Roaming")] {
        if let Ok(relative) = dir.strip_prefix(root) {
            return (relative.display().to_string(), area);
        }
    }
    (dir.display().to_string(), "")
}

impl Ui {
    pub fn log_overlay(&mut self, c: &mut Canvas) {
        self.hits.clear();
        if matches!(self.page, LogDelete(_) | LogEnable(_)) {
            self.log_confirmation(c);
            return;
        }
        let mode = match self.page {
            LogFolders(mode) => mode,
            _ => List::Review,
        };
        let files = self.page == LogFiles;
        let read_only = files
            && self
                .logs
                .current
                .as_ref()
                .is_some_and(|folder| logs::excluded(&self.pref.disabled_logs, &folder.dir));
        let anchor = mode.anchor();
        let height = 44 + 42 * mode.rows();
        let top = if mode == List::Forget {
            anchor - height
        } else {
            anchor
        };
        let start = if mode == List::Forget { top } else { top + 42 };
        self.popup_bounds =
            Some(c.popup(13, top, 374, height + 42, 15, c.tone(0x555361, 0x56565a)));
        let count = if files {
            let folder = self.logs.current.as_ref().unwrap();
            let (title, _) = caption(&self.path, &folder.dir);
            let count = folder.files.len();
            self.hit(c, Back, 19, anchor + 4, 242, 34, "");
            c.line(38, anchor + 15, 32, anchor + 21, 2., c.accent());
            c.line(32, anchor + 21, 38, anchor + 27, 2., c.accent());
            c.label(&title, 51, anchor, 205, 42, 16, WHITE);
            self.hit(c, LogExplorer, 265, anchor + 4, 112, 34, "");
            c.text(
                "Проводник",
                269,
                anchor,
                104,
                42,
                14,
                600,
                c.accent(),
                DT_CENTER,
            );
            count
        } else {
            let title = match mode {
                List::Review => "Папки журналов",
                List::Archives => "Автоочистка архивов",
                List::Forget => "Убрать из списка",
            };
            self.hit(c, Back, 20, anchor + 4, 360, 34, "");
            c.label(title, 28, anchor, 290, 42, 17, WHITE);
            c.line(353, anchor + 15, 365, anchor + 27, 1.8, SOFT);
            c.line(365, anchor + 15, 353, anchor + 27, 1.8, SOFT);
            self.logs.dirs.len()
        } as i32;
        let divider = if mode == List::Forget { anchor } else { start };
        c.line(26, divider, 374, divider, 1., 0x35353c);
        self.limit = (count - mode.rows()).max(0);
        self.scroll = self.scroll.clamp(0, self.limit);
        let end = (self.scroll + mode.rows()).min(count);
        for i in self.scroll..end {
            let y = start + 3 + (i - self.scroll) * 42;
            if files {
                let file = &self.logs.current.as_ref().unwrap().files[i as usize];
                let name = file
                    .path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                let bytes = size(file.stamp.size);
                let row = LogRow(i as usize);
                if !read_only {
                    self.hit(c, row, 21, y, 357, 41, "");
                    c.trash(352, y + 12, 0xffa5aa, self.hover == Some(row));
                }
                c.label(&name, 30, y, 219, 41, 15, WHITE);
                c.text(
                    &bytes,
                    251,
                    y,
                    if read_only { 118 } else { 83 },
                    41,
                    13,
                    400,
                    SOFT,
                    DT_RIGHT,
                );
            } else {
                self.log_folder_row(c, mode, i as usize, y);
            }
        }
        if count == 0 {
            let empty = if files {
                "Нет доступных журналов"
            } else {
                "Нет папок журналов"
            };
            c.text(empty, 26, start, 348, height, 15, 400, SOFT, DT_CENTER);
            return;
        }
        let y = start + height - 38;
        let mut range = format!("{}–{} из {count}", self.scroll + 1, end);
        if read_only {
            range.push_str("  ·  Только просмотр");
        }
        c.text(&range, 29, y, 260, 32, 13, 500, MUTED, 0);
        for (action, x, direction, enabled) in [
            (LogUp, 296, -1, self.scroll > 0),
            (LogDown, 340, 1, end < count),
        ] {
            if enabled {
                self.hit(c, action, x, y, 36, 31, "");
            }
            let color = if enabled { c.accent() } else { 0x54545e };
            for dx in [-6, 6] {
                c.line(
                    x + 18 + dx,
                    y + 15 - 3 * direction,
                    x + 18,
                    y + 15 + 3 * direction,
                    1.8,
                    color,
                );
            }
        }
    }

    fn log_folder_row(&mut self, c: &mut Canvas, mode: List, i: usize, y: i32) {
        let dir = &self.logs.dirs[i];
        let (title, area) = caption(&self.path, dir);
        let off = logs::excluded(&self.pref.disabled_logs, dir);
        let parent_off = dir
            .parent()
            .is_some_and(|p| logs::excluded(&self.pref.disabled_logs, p));
        let archive = self.pref.archives.contains_key(dir);
        let switch = LogSwitch(i);
        let on = !off && (mode == List::Review || archive);
        if mode == List::Forget {
            self.hit(c, switch, 21, y, 357, 41, "");
            c.text("Убрать", 298, y, 71, 41, 14, 600, c.accent(), DT_RIGHT);
        } else {
            if mode == List::Review {
                self.hit(c, LogRow(i), 21, y, 282, 41, "");
                let color = if off { MUTED } else { c.accent() };
                c.line(286, y + 16, 291, y + 21, 1.5, color);
                c.line(291, y + 21, 286, y + 26, 1.5, color);
            }
            if !parent_off && !(off && mode == List::Archives) {
                self.hit(c, switch, 308, y + 2, 70, 37, "");
                c.square_toggle(347, y + 10, on, self.phase(switch));
            } else {
                c.text("Выкл.", 310, y, 58, 41, 13, 500, MUTED, DT_RIGHT);
            }
        }
        let ink = if off { MUTED } else { c.accent() };
        c.fill(30, y + 13, 10, 6, 2, ink);
        c.fill(30, y + 16, 20, 13, 3, ink);
        c.label(
            &title,
            61,
            y + 1,
            219,
            21,
            15,
            if off { MUTED } else { WHITE },
        );
        let detail = if off {
            format!("{area}  ·  Исключено")
        } else {
            area.to_owned()
        };
        c.text(&detail, 61, y + 21, 220, 17, 12, 400, MUTED, 0);
    }

    fn log_confirmation(&mut self, c: &mut Canvas) {
        let folder = self.logs.current.as_ref().unwrap();
        let (name, area) = caption(&self.path, &folder.dir);
        let (title, text, warning, action) = if let LogDelete(i) = self.page {
            let file = &folder.files[i];
            (
                "Удалить журнал?",
                file.path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                format!("Без корзины  ·  {}", size(file.stamp.size)),
                "Удалить",
            )
        } else {
            (
                "Включить автоочистку?",
                "Только архивы старше 30 дней".into(),
                "Без корзины. Обычные .log останутся.".into(),
                "Включить",
            )
        };
        self.popup_bounds = Some(c.popup(24, 76, 352, 226, 18, c.tone(0x565563, 0x57575b)));
        c.label(title, 43, 90, 316, 34, 21, WHITE);
        c.text(
            &format!("{area}\\{name}"),
            43,
            127,
            316,
            23,
            14,
            400,
            SOFT,
            0,
        );
        c.label(&text, 43, 157, 316, 29, 15, c.accent());
        c.text(&warning, 43, 189, 316, 28, 14, 400, SOFT, 0);
        self.button(c, Back, 40, 244, 151, "Отмена", false);
        self.button(c, LogAccept, 199, 244, 161, action, true);
    }
}
