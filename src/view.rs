use super::*;
use draw::*;
use ui::{Action, Action::*, Hit, Page::*, Ui};
pub const WIDTH: i32 = 400;
pub const MAIN_HEIGHT: i32 = 276;
pub const HEIGHT: i32 = 378;
pub const SIDEBAR_X: i32 = 80;
impl Ui {
    pub fn panel_height(&self) -> i32 {
        if self.page == Main {
            MAIN_HEIGHT
        } else {
            HEIGHT
        }
    }

    pub(super) fn hit(&mut self, c: &Canvas, a: Action, x: i32, y: i32, w: i32, h: i32, tip: &str) {
        self.hits.push(Hit {
            rect: c.rect(x, y, w, h),
            action: a,
            tip: tip.into(),
        });
        if self.focus == Some(a) || self.hover == Some(a) {
            let radius = if matches!(self.page, Confirm { .. } | LogDelete(_) | LogEnable(_))
                && matches!(a, Back | Delete | LogAccept)
            {
                17
            } else {
                6
            };
            c.fill(
                x,
                y,
                w,
                h,
                radius,
                if self.focus == Some(a) {
                    0x98989e
                } else {
                    0x27272a
                },
            );
            if self.focus == Some(a) {
                c.fill(x + 1, y + 1, w - 2, h - 2, radius - 1, 0x303034)
            }
        }
    }
    pub(super) fn button(
        &mut self,
        c: &mut Canvas,
        a: Action,
        x: i32,
        y: i32,
        w: i32,
        label: &str,
        light: bool,
    ) {
        let lit = self.focus == Some(a) || self.hover == Some(a);
        self.hit(c, a, x, y, w, 35, "");
        c.fill(
            x + 2,
            y + 2,
            w - 4,
            31,
            if matches!(self.page, Confirm { .. } | LogDelete(_) | LogEnable(_)) {
                15
            } else {
                6
            },
            if light {
                if lit {
                    WHITE
                } else {
                    0xd6d6da
                }
            } else if lit {
                0x414145
            } else {
                FIELD
            },
        );
        c.text(
            label,
            x + 5,
            y,
            w - 10,
            35,
            15,
            600,
            if light { BG } else { WHITE },
            DT_CENTER,
        )
    }
    fn ico(&mut self, c: &Canvas, a: &App, x: i32, y: i32, n: i32) {
        let icon = *self
            .icons
            .entry(format!("{}\0{}", a.id, a.icon))
            .or_insert_with(|| unsafe { app_icon(a) });
        c.icon(icon, x, y, n)
    }
    fn row(&mut self, c: &mut Canvas, i: usize, y: i32, system: bool) {
        let Some(scan) = &self.scan else { return };
        let r = &scan.rules[i];
        let stat = &scan.stats[i];
        let title = r.title.clone();
        let selected = r.included(&self.pref);
        let automatic = r.automatic();
        let value = if stat.status.is_empty() {
            size(stat.bytes)
        } else {
            stat.status.clone()
        };
        let bin = r.id == recycle::ID;
        let (x, h, sz) = if bin {
            (220, 31, 16)
        } else if system {
            (12, 31, 16)
        } else {
            (50, 30, 15)
        };
        if bin {
            let shift = if self.pref.english { 19 } else { 0 };
            let enabled = selected && stat.count > 0 && self.busy.is_empty();
            let hot = enabled && (self.hover == Some(EmptyBin) || self.focus == Some(EmptyBin));
            if enabled {
                self.hit(c, EmptyBin, 131 + shift, y + 1, 88 - shift, 29, "");
            }
            c.fill(
                133 + shift,
                y + 3,
                84 - shift,
                25,
                8,
                if hot {
                    c.tone(0x41415c, 0x49494d)
                } else if enabled {
                    c.tone(0x2d2d42, 0x333337)
                } else {
                    FIELD
                },
            );
            c.text(
                "Очистить",
                133 + shift,
                y,
                84 - shift,
                h,
                14,
                600,
                if enabled { c.accent() } else { MUTED },
                DT_CENTER,
            );
        }
        self.hit(c, Category(i), x, y, WIDTH - 12 - x, h, "");
        if system {
            c.system(i, y + 3);
            c.square_toggle(358, y + 5, selected, self.phase(Category(i)));
        } else if automatic {
            c.fill(65, y + 13, 5, 5, 2, MUTED);
        } else {
            c.check(56, y + 4, selected, self.phase(Category(i)));
        }
        c.label(
            &title,
            if system { 56 } else { 90 },
            y,
            if bin {
                if self.pref.english {
                    94
                } else {
                    74
                }
            } else if system {
                164
            } else {
                155
            },
            h,
            sz,
            if system { WHITE } else { SOFT },
        );
        c.text(
            &value,
            if system { 222 } else { 247 },
            y,
            if system { 94 } else { 111 },
            h,
            if value.chars().count() > 10 { 12 } else { sz },
            600,
            SOFT,
            DT_RIGHT,
        );
    }
    fn list_top(&self) -> i32 {
        if self.apps.len() > 8 {
            134
        } else {
            103
        }
    }
    fn app_rows(&self, filter: &str) -> Vec<(Action, i32)> {
        let mut rows = vec![];
        if let Some(scan) = &self.scan {
            let filter = filter.to_lowercase();
            for (i, a) in self.apps.iter().enumerate() {
                if !filter.is_empty() && !a.name.to_lowercase().contains(&filter) {
                    continue;
                }
                rows.push((Expand(i), 37));
                if self.expanded.contains(&a.id) {
                    if scan.rules.iter().any(|r| r.owner == a.id && r.automatic()) {
                        rows.push((ExcludeApp(i), 30));
                    }
                    for (j, _) in scan
                        .rules
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r.owner == a.id)
                    {
                        rows.push((Category(j), 30))
                    }
                    rows.push((Configure(i), 29));
                }
            }
        }
        rows
    }
    pub fn show_header_progress(&self) -> bool {
        !matches!(self.busy, "" | "Очистка") && (self.busy != "Проверка" || self.scan.is_some())
    }
    fn cleanup_meter(&mut self, c: &mut Canvas) {
        let percent = self.progress.load(Ordering::Relaxed).min(100);
        let (previous, last) = self.progress_frame;
        let fill =
            motion::cleanup_fraction(previous, percent, last.elapsed().as_secs_f32(), self.motion);
        self.progress_frame = (fill, Instant::now());
        c.label("Идёт очистка…", 24, 76, 254, 30, 17, WHITE);
        c.fill(24, 117, 352, 8, 4, c.tone(0x363643, 0x38383c));
        if percent == 0 && self.motion {
            // Windows empties the Recycle Bin as a single operation.
            let t = self.busy_since.elapsed().as_secs_f32();
            let x = 24 + (144. * (1. - (t * 4.).cos())).round() as i32;
            c.fill(x, 117, 64, 8, 4, c.accent());
        } else {
            c.text(
                &format!("{percent}%"),
                279,
                76,
                97,
                30,
                17,
                600,
                c.accent(),
                DT_RIGHT,
            );
            let width = (352. * fill).round() as i32;
            if width > 0 {
                c.fill(24, 117, width, 8, 4.min(width / 2), c.accent());
            }
        }
    }
    fn main_view(&mut self, c: &mut Canvas) {
        c.logo();
        c.text("RustMew", 57, 5, 124, 47, 23, 700, WHITE, 0);
        if self.busy.is_empty() {
            c.text(&self.notice, 171, 8, 90, 42, 12, 400, MUTED, DT_RIGHT);
        } else if self.show_header_progress() {
            let seconds = if self.motion {
                self.busy_since.elapsed().as_secs_f32()
            } else {
                0.
            };
            c.loader(181, 29, seconds);
            c.label(self.busy, 195, 8, 70, 42, 13, c.accent());
        }
        self.hit(c, Bell, 266, 10, 35, 36, "Обновления RustMew");
        c.bell(
            283,
            28,
            self.pref.notify && self.updates.unread(&self.pref),
            self.hover == Some(Bell) || self.focus == Some(Bell),
            self.bell_started.map_or(0., |start| {
                motion::bell_angle(start.elapsed().as_secs_f32())
            }),
        );
        self.hit(c, OpenSettings, 308, 10, 35, 36, "Настройки");
        for y in [21, 28, 35] {
            c.fill(315, y, 21, 2, 1, WHITE);
        }
        self.hit(c, Close, 354, 10, 34, 36, "Скрыть");
        c.line(364, 21, 378, 35, 1.9, WHITE);
        c.line(378, 21, 364, 35, 1.9, WHITE);
        let top = 50;
        if self.scan.is_some() {
            for i in 0..4 {
                self.row(c, i, top + i as i32 * 31, true)
            }
        } else if self.busy == "Очистка" {
            self.cleanup_meter(c);
        } else {
            c.label(
                if self.busy.is_empty() {
                    "Повторите проверку в настройках"
                } else {
                    "Проверка файлов…"
                },
                24,
                65,
                350,
                60,
                17,
                MUTED,
            )
        }
        let app_size = self
            .scan
            .as_ref()
            .map(|scan| {
                size(
                    scan.rules
                        .iter()
                        .zip(&scan.stats)
                        .filter(|(r, _)| r.owner != "system" && r.included(&self.pref))
                        .map(|(_, stat)| stat.bytes)
                        .sum(),
                )
            })
            .unwrap_or_else(|| "…".into());
        self.hit(c, ShowApps, 12, 174, 376, 31, "");
        for i in 0..4 {
            c.fill(22 + i % 2 * 13, 178 + i / 2 * 13, 10, 10, 3, c.accent());
        }
        c.label("Кэш приложений", 56, 174, 164, 31, 16, WHITE);
        c.text(&app_size, 222, 174, 94, 31, 16, 600, SOFT, DT_RIGHT);
        c.label("Авто", 332, 174, 38, 31, 14, c.accent());
        c.line(375, 185, 379, 189, 1.7, c.accent());
        c.line(379, 189, 375, 193, 1.7, c.accent());
        c.fill(13, 212, 374, 50, 13, c.tone(0x41415c, 0x49494d));
        c.fill(14, 213, 372, 48, 12, c.tone(0x262636, 0x28282c));
        let (bytes, count) = self.total();
        let amount = if self.scan.is_some() {
            size(bytes)
        } else {
            "…".into()
        };
        c.text(&amount, 26, 212, 199, 50, 25, 700, c.accent(), 0);
        let enabled = self.busy.is_empty() && count > 0;
        let hot = enabled && (self.hover == Some(Clean) || self.focus == Some(Clean));
        if enabled {
            self.hit(c, Clean, 231, 216, 149, 42, "");
        }
        let ink = if enabled { BG } else { MUTED };
        c.fill(
            233,
            218,
            145,
            38,
            10,
            if hot {
                c.tone(0xd5d6ff, 0xe5e5e8)
            } else if enabled {
                c.accent()
            } else {
                c.tone(0x383845, 0x39393c)
            },
        );
        c.trash(251, 229, ink, hot);
        c.text("Очистить", 276, 218, 91, 38, 17, 700, ink, 0);
    }
    fn settings_view(&mut self, c: &mut Canvas) {
        self.main_view(c);
        self.hits.clear();
        c.blur_panel();
        self.popup_bounds = Some(c.rect(SIDEBAR_X, 0, WIDTH - SIDEBAR_X, HEIGHT));
        c.fill(
            SIDEBAR_X,
            1,
            WIDTH - SIDEBAR_X - 1,
            HEIGHT - 2,
            14,
            c.tone(0x444451, 0x48484b),
        );
        c.fill(SIDEBAR_X + 1, 1, WIDTH - SIDEBAR_X - 2, HEIGHT - 2, 14, BG);
        c.text("Настройки", 104, 10, 132, 42, 23, 700, WHITE, 0);
        self.hit(c, OpenThemes, 245, 13, 100, 34, "");
        self.hit(c, Back, 352, 13, 34, 34, "Назад");
        c.line(362, 23, 376, 37, 1.8, WHITE);
        c.line(376, 23, 362, 37, 1.8, WHITE);
        c.line(104, 58, 378, 58, 1., 0x38383c);
        let idle = self.busy.is_empty();
        let check = if idle {
            "Проверить заново"
        } else if self.busy == "Очистка" {
            "Остановить очистку"
        } else {
            "Остановить проверку"
        };
        for (i, (action, title, enabled, toggle)) in [
            (if idle { Rescan } else { Stop }, check, true, None),
            (
                LastResult,
                "Результат очистки",
                idle && !self.pref.last_cleanup.is_empty(),
                None,
            ),
            (
                Driver,
                if self.path.fixture {
                    "Драйверы (режим теста)"
                } else if self.driver_opening.is_some() {
                    "Открываем драйверы…"
                } else {
                    "Драйверы"
                },
                self.can_open_drivers(),
                None,
            ),
            (Logs, "Журналы приложений", idle, None),
            (
                ToggleHangs,
                "Сообщать о зависаниях",
                idle,
                Some(self.pref.watch_hangs),
            ),
            (Switch(0), "Уведомления", true, Some(self.pref.notify)),
            (
                Switch(1),
                "Подтверждать удаление",
                true,
                Some(self.pref.confirm),
            ),
            (Switch(2), "Автозагрузка", true, Some(self.pref.startup)),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 62 + i as i32 * 33 + if toggle.is_some() { 8 } else { 0 };
            if enabled {
                self.hit(c, action, 93, y, 293, 33, "");
            }
            c.label(
                title,
                104,
                y,
                224,
                33,
                16,
                if enabled { WHITE } else { 0x81818a },
            );
            if let Some(on) = toggle {
                c.square_toggle(358, y + 5, on, self.phase(action));
            } else if let (Driver, Some(start)) = (action, self.driver_opening) {
                let seconds = if self.motion {
                    start.elapsed().as_secs_f32()
                } else {
                    0.
                };
                c.loader(368, y + 16, seconds);
            } else if enabled {
                c.line(366, y + 11, 371, y + 16, 1.7, c.accent());
                c.line(371, y + 16, 366, y + 21, 1.7, c.accent());
            }
        }
        c.line(104, 198, 378, 198, 1., 0x38383c);
        c.line(104, 338, 378, 338, 1., 0x38383c);
        self.hit(c, OpenTools, 93, 340, 193, 32, "");
        c.label("Инструменты  ›", 104, 340, 182, 32, 16, c.accent());
        self.hit(c, Quit, 295, 340, 91, 32, "");
        c.text("Выход", 300, 340, 77, 32, 15, 600, SOFT, DT_RIGHT);
        let open = self.page == Themes;
        if open {
            self.hits.clear();
            self.popup_bounds = Some(c.popup(155, 53, 188, 94, 13, c.tone(0x555361, 0x56565a)));
            for (white, y, label, swatch) in [
                (false, 60, "Сиреневая", LILAC),
                (true, 101, "Белая", 0xffffff),
            ] {
                let selected = self.pref.white_theme == white;
                if selected {
                    c.fill(162, y, 174, 39, 7, c.tone(0x2d2d42, 0x333337));
                }
                self.hit(c, Theme(white), 162, y, 174, 39, "");
                c.fill(174, y + 12, 15, 15, 7, swatch);
                c.label(label, 200, y, 102, 39, 15, WHITE);
                if selected {
                    c.line(311, y + 19, 316, y + 24, 2., c.accent());
                    c.line(315, y + 24, 324, y + 15, 2., c.accent());
                }
            }
        }
        let hot = open || self.hover == Some(OpenThemes) || self.focus == Some(OpenThemes);
        c.fill(247, 15, 96, 30, 9, if hot { 0x414145 } else { FIELD });
        c.fill(254, 24, 12, 12, 6, c.accent());
        c.label("Тема", 270, 13, 52, 34, 14, WHITE);
        let dy = if open { -2 } else { 2 };
        c.line(321, 30 - dy, 326, 30 + dy, 1.6, SOFT);
        c.line(326, 30 + dy, 331, 30 - dy, 1.6, SOFT);
    }

    fn logs_view(&mut self, c: &mut Canvas) {
        for (i, (a, name)) in [
            (LogAlerts, "Сообщать о новых журналах"),
            (LogReview, "Просмотр и удаление"),
            (LogArchives, "Автоочистка архивов"),
            (LogAdd, "Добавить папку"),
            (LogForget, "Забыть папку"),
        ]
        .into_iter()
        .enumerate()
        {
            if a == LogForget && self.pref.log_folders.is_empty() {
                continue;
            }
            let y = match a {
                LogReview => logs::List::Review.anchor(),
                LogArchives => logs::List::Archives.anchor(),
                LogForget => logs::List::Forget.anchor(),
                _ => 68 + 43 * i as i32,
            };
            self.hit(c, a, 14, y, 372, 42, "");
            c.label(name, 23, y, 283, 42, 16, WHITE);
            if a == LogAlerts {
                c.square_toggle(358, y + 10, self.pref.log_alerts, self.phase(a));
            } else {
                if a == LogArchives {
                    c.text(
                        &format!("Папок: {}", self.pref.archives.len()),
                        257,
                        y,
                        92,
                        42,
                        14,
                        600,
                        SOFT,
                        DT_RIGHT,
                    );
                }
                c.line(366, y + 16, 371, y + 21, 1.7, c.accent());
                c.line(371, y + 21, 366, y + 26, 1.7, c.accent());
            }
        }
        c.text(
            "Автоочистка удаляет только архивы старше",
            22,
            304,
            356,
            22,
            14,
            400,
            MUTED,
            0,
        );
        c.text(
            "30 дней в выбранных папках.",
            22,
            326,
            356,
            22,
            14,
            400,
            MUTED,
            0,
        );
    }

    fn apps_view(&mut self, c: &mut Canvas) {
        self.hit(
            c,
            Plus,
            15,
            70,
            218,
            27,
            "Добавить программу или настроить папку",
        );
        c.fill(24, 74, 18, 18, 9, c.tone(0x383854, 0x3d3d40));
        c.line(29, 83, 37, 83, 1.6, c.accent());
        c.line(33, 79, 33, 87, 1.6, c.accent());
        c.label("Добавить приложение", 53, 69, 180, 28, 14, c.accent());
        if self.apps.len() > 8 {
            self.hit(c, Edit(0), 21, 98, 358, 31, "");
            c.fill(21, 98, 358, 31, 6, FIELD);
        }
        let start = self.list_top();
        let bottom = HEIGHT - 12;
        let rows = self.app_rows(&self.filter);
        let count = rows.len() as i32;
        let available = bottom - start - 3;
        let mut h = 0;
        let mut fit = 0;
        for (_, hh) in rows.iter().rev() {
            if h + hh > available {
                break;
            }
            h += hh;
            fit += 1;
        }
        self.limit = (count - fit).max(0);
        self.scroll = self.scroll.clamp(0, self.limit);
        let mut y = start;
        for (act, hh) in rows.into_iter().skip(self.scroll as usize) {
            if y + hh > bottom - 2 {
                break;
            }
            match act {
                Expand(i) => {
                    let a = self.apps[i].clone();
                    let mut n = 0;
                    let mut bytes = 0;
                    let mut incomplete = false;
                    if let Some(scan) = &self.scan {
                        for (r, s) in scan
                            .rules
                            .iter()
                            .zip(&scan.stats)
                            .filter(|(r, _)| r.owner == a.id)
                        {
                            n += 1;
                            if r.included(&self.pref) {
                                bytes += s.bytes;
                            }
                            incomplete |= !s.status.is_empty();
                        }
                    }
                    self.hit(c, act, 15, y, 368, hh, "");
                    self.ico(c, &a, 21, y + 4, 29);
                    c.name(
                        &a.name,
                        63,
                        y,
                        if n == 0 { 154 } else { 195 },
                        hh,
                        17,
                        WHITE,
                    );
                    let value = if self.pref.excluded_apps.contains(&a.id) && bytes == 0 {
                        "Исключено".into()
                    } else if n == 0 {
                        "Настроить очистку…".into()
                    } else if incomplete {
                        format!("{} *", size(bytes))
                    } else {
                        size(bytes)
                    };
                    c.text(
                        &value,
                        if n == 0 { 264 } else { 262 },
                        y,
                        if n == 0 { 94 } else { 96 },
                        hh,
                        if n == 0 { 12 } else { 16 },
                        600,
                        SOFT,
                        DT_RIGHT,
                    );
                    let d = if self.expanded.contains(&a.id) { -1 } else { 1 };
                    c.line(367, y + 18 - d * 2, 372, y + 18 + d * 2, 1.5, SOFT);
                    c.line(372, y + 18 + d * 2, 377, y + 18 - d * 2, 1.5, SOFT);
                }
                Category(i) => self.row(c, i, y, false),
                ExcludeApp(i) => {
                    let excluded = self.pref.excluded_apps.contains(&self.apps[i].id);
                    self.hit(c, act, 54, y, 328, hh, "");
                    c.label("Исключить кэш из очистки", 60, y, 286, hh, 14, SOFT);
                    c.square_toggle(354, y + 4, excluded, self.phase(act));
                }
                Configure(_) => {
                    self.hit(c, act, 54, y, 355, hh, "");
                    c.label("+ Настроить очистку…", 59, y, 328, hh, 14, SOFT)
                }
                _ => (),
            }
            y += hh;
        }
        if self.limit > 0 {
            let th = (available * fit / count).max(14);
            c.fill(
                390,
                start + (available - th) * self.scroll / self.limit,
                3,
                th,
                1,
                0x747478,
            );
        }
    }
    fn updates_view(&mut self, c: &mut Canvas) {
        let installing = self.page == Installing;
        let seconds = if self.motion {
            self.updates
                .since
                .map_or(0., |start| start.elapsed().as_secs_f32())
        } else {
            0.
        };
        self.hits.clear();
        self.popup_bounds = Some(c.popup(25, 57, 350, 264, 18, c.tone(0x626273, 0x64646a)));
        c.text("Обновления", 46, 73, 262, 34, 23, 700, WHITE, 0);
        self.hit(c, Back, 323, 73, 34, 34, "Назад");
        c.line(333, 83, 347, 97, 1.8, SOFT);
        c.line(347, 83, 333, 97, 1.8, SOFT);
        c.text(
            concat!("RustMew ", env!("CARGO_PKG_VERSION")),
            46,
            109,
            306,
            24,
            14,
            400,
            SOFT,
            0,
        );
        c.line(46, 144, 354, 144, 1., 0x38383c);
        if installing || self.updates.busy() {
            c.loader(200, 191, seconds);
            c.text(
                "Проверяем обновления…",
                44,
                213,
                312,
                34,
                16,
                600,
                c.accent(),
                DT_CENTER,
            );
        } else if let Some(release) = self.updates.available() {
            c.label(
                &format!("RustMew {}", release.version),
                46,
                155,
                308,
                30,
                18,
                c.accent(),
            );
            for (i, line) in release.notes.lines().take(2).enumerate() {
                c.text(line, 46, 187 + i as i32 * 21, 308, 21, 14, 400, WHITE, 0);
            }
            if self.busy.is_empty() && self.driver.is_none() {
                c.text(
                    "После установки RustMew перезапустится.",
                    46,
                    232,
                    308,
                    22,
                    14,
                    400,
                    MUTED,
                    0,
                );
                self.hit(c, InstallUpdate, 44, 260, 312, 42, "");
                let hot = self.hover == Some(InstallUpdate) || self.focus == Some(InstallUpdate);
                c.fill(
                    46,
                    262,
                    308,
                    38,
                    10,
                    if hot {
                        c.tone(0xd5d6ff, 0xe5e5e8)
                    } else {
                        c.accent()
                    },
                );
                c.text("Обновить сейчас", 46, 262, 308, 38, 16, 700, BG, DT_CENTER);
            } else {
                c.text(
                    "Дождитесь окончания операции.",
                    46,
                    249,
                    308,
                    40,
                    15,
                    600,
                    MUTED,
                    DT_CENTER,
                );
            }
        } else {
            let error = self.updates.error;
            c.label(
                if error.is_some() {
                    "Проверка не удалась"
                } else {
                    "Установлена последняя версия"
                },
                46,
                164,
                309,
                32,
                17,
                if error.is_some() {
                    0xffa5aa
                } else {
                    c.accent()
                },
            );
            if let Some(message) = error {
                c.text(message, 46, 199, 310, 25, 14, 400, SOFT, 0);
            }
            self.button(c, CheckUpdate, 44, 258, 312, "Проверить ещё раз", false);
        }
        if installing {
            self.hits.clear();
            self.popup_bounds = None;
            c.blur_panel();
            c.fill(64, 117, 272, 144, 17, c.tone(0x626273, 0x64646a));
            c.fill(65, 118, 270, 142, 16, BG);
            c.loader(200, 147, seconds);
            c.text(
                "Обновление RustMew",
                82,
                166,
                236,
                30,
                18,
                700,
                WHITE,
                DT_CENTER,
            );
            let label = match self.updates.step.load(Ordering::Relaxed) {
                0 => "Загружаем сборку…",
                1 => "Проверяем и устанавливаем…",
                _ => "Перезапускаем RustMew…",
            };
            c.text(label, 77, 196, 246, 24, 14, 400, SOFT, DT_CENTER);
            c.fill(94, 231, 212, 4, 2, FIELD);
            let offset = (78. * (1. - (seconds * 4.).cos())).round() as i32;
            c.fill(94 + offset, 231, 56, 4, 2, c.accent());
        }
    }

    fn confirmation(&mut self, c: &mut Canvas, bin_only: bool) {
        self.hits.clear();
        // Custom rules keep the scrollable text control so the full paths remain readable.
        let custom = !bin_only && self.custom_selected();
        let bin = self.selected_bin_bytes();
        let rows = self
            .scan
            .iter()
            .flat_map(|scan| scan.rules.iter().zip(&scan.stats))
            .filter(|(r, stat)| {
                !custom
                    && stat.count > 0
                    && r.included(&self.pref)
                    && (!bin_only || r.id == recycle::ID)
            })
            .collect::<Vec<_>>();
        let count = rows.len() as i32;
        let inset = if custom {
            0
        } else {
            (4 - count).clamp(0, 3) * 14
        };
        self.limit = (count - 4).max(0);
        self.scroll = self.scroll.clamp(0, self.limit);
        self.popup_bounds = Some(c.popup(
            25,
            32 + inset,
            350,
            314 - 2 * inset,
            18,
            c.tone(0x626273, 0x64646a),
        ));
        c.text("Подтверждение", 46, 44 + inset, 260, 37, 23, 700, WHITE, 0);
        c.label(
            if bin.is_some() {
                "Корзина на всех дисках будет очищена"
            } else {
                "Файлы будут удалены без корзины"
            },
            46,
            78 + inset,
            312,
            25,
            15,
            SOFT,
        );
        c.fill(45, 110 + inset, 310, 124 - 2 * inset, 9, FIELD);
        for (i, (rule, stat)) in rows
            .into_iter()
            .skip(self.scroll as usize)
            .take(4)
            .enumerate()
        {
            let y = 116 + inset + i as i32 * 28;
            let name = match rule.owner.as_str() {
                "chrome" => format!("Chrome · {}", rule.title),
                "edge" => format!("Edge · {}", rule.title),
                "firefox" => format!("Firefox · {}", rule.title),
                _ => rule.title.clone(),
            };
            c.label(&name, 56, y, 192, 28, 14, WHITE);
            c.text(&size(stat.bytes), 251, y, 88, 28, 14, 600, SOFT, DT_RIGHT);
        }
        if self.limit > 0 {
            let thumb = (112 * 4 / count).max(12);
            c.fill(
                347,
                116 + (112 - thumb) * self.scroll / self.limit,
                3,
                thumb,
                1,
                MUTED,
            );
        }
        c.label("К очистке", 46, 241 - inset, 130, 39, 17, WHITE);
        c.text(
            &size(if bin_only {
                bin.unwrap_or_default()
            } else {
                self.total().0
            }),
            172,
            241 - inset,
            182,
            39,
            21,
            700,
            c.accent(),
            DT_RIGHT,
        );
        let y = 295 - inset;
        self.hit(c, Back, 43, y, 137, 35, "");
        c.text("Отмена", 43, y, 137, 35, 15, 600, WHITE, DT_CENTER);
        let hot = self.hover == Some(Delete) || self.focus == Some(Delete);
        let ink = 0x260d12;
        self.hit(c, Delete, 188, y, 169, 35, "");
        c.fill(
            190,
            y + 2,
            165,
            31,
            15,
            if hot { 0xffbabe } else { 0xff929b },
        );
        c.trash(207, y + 9, ink, hot);
        c.text("Удалить файлы", 230, y, 121, 35, 15, 600, ink, 0);
    }

    pub fn paint(&mut self, c: &mut Canvas) {
        c.white_theme = self.pref.white_theme;
        let h = self.panel_height();
        self.hits.clear();
        self.popup_bounds = None;
        c.fill(0, 0, WIDTH, h, 0, 0x737378);
        c.fill(1, 1, WIDTH - 2, h - 2, 14, BG);
        if matches!(self.page, Main | Confirm { .. } | Updates | Installing) {
            self.main_view(c);
            match self.page {
                Confirm { bin_only } => self.confirmation(c, bin_only),
                Updates | Installing => self.updates_view(c),
                _ => (),
            }
            return;
        }
        if matches!(self.page, Settings | Themes) {
            self.settings_view(c);
            return;
        }
        let title = match self.page {
            LogPage | LogFolders(_) | LogFiles | LogDelete(_) | LogEnable(_) => {
                "Журналы приложений"
            }
            Apps => "Кэш приложений",
            Tools => "Инструменты",
            Smart => "Умная очистка",
            Files if self.found_files.duplicates => "Дубликаты",
            Files => "Крупные файлы",
            Add => "Добавить приложение",
            Installed => "Из установленных",
            Setup => "Настроить очистку",
            Preview => "Просмотр файлов",
            Suggest => "Найденные папки",
            ResultPage => "Результат очистки",
            _ => "",
        };
        c.text(title, 22, 10, 329, 42, 23, 700, WHITE, 0);
        self.hit(c, Back, 352, 13, 34, 34, "Назад");
        c.line(362, 23, 376, 37, 1.8, WHITE);
        c.line(376, 23, 362, 37, 1.8, WHITE);
        c.line(22, 58, 378, 58, 1., 0x48484c);
        match self.page {
            LogPage => self.logs_view(c),
            LogFolders(_) | LogFiles | LogDelete(_) | LogEnable(_) => {
                self.logs_view(c);
                self.log_overlay(c);
            }
            Apps => self.apps_view(c),
            Files => self.files_view(c),
            Tools => {
                self.button(c, OpenSmart, 20, 74, 360, "Умная очистка", false);
                self.button(c, FindLarge, 20, 120, 360, "Крупные файлы от 100 МБ", false);
                self.button(c, FindDuplicates, 20, 166, 360, "Найти дубликаты", false);
                c.label(
                    "Поиск в выбранной папке без удаления.",
                    22,
                    214,
                    356,
                    32,
                    14,
                    SOFT,
                );
                c.line(22, 260, 378, 260, 1., FIELD);
                c.label("Язык", 22, 266, 356, 32, 16, WHITE);
                self.button(
                    c,
                    Language(false),
                    20,
                    305,
                    176,
                    "Русский",
                    !self.pref.english,
                );
                self.button(
                    c,
                    Language(true),
                    204,
                    305,
                    176,
                    "English",
                    self.pref.english,
                );
            }
            Smart => {
                c.label("Очищать в фоне при превышении", 22, 72, 356, 32, 16, WHITE);
                for (i, gb) in [0, 1, 2, 5, 10].into_iter().enumerate() {
                    let label = if gb == 0 {
                        "Выкл".into()
                    } else {
                        format!("{gb} ГБ")
                    };
                    self.button(
                        c,
                        Threshold(gb),
                        20 + 72 * i as i32,
                        112,
                        72,
                        &label,
                        self.pref.smart_gb == gb,
                    );
                }
                self.hit(c, SmartApps, 20, 162, 360, 36, "");
                c.label("Включить кэш приложений", 24, 162, 307, 36, 16, WHITE);
                c.square_toggle(352, 169, self.pref.smart_apps, self.phase(SmartApps));
                c.line(22, 212, 378, 212, 1., FIELD);
                for (i, line) in [
                    "Файлы удаляются без подтверждения.",
                    "Выберите временные файлы, отчёты и кэш",
                    "шейдеров на главной панели. Исключённые",
                    "приложения, свои папки и корзина",
                    "остаются без изменений.",
                ]
                .iter()
                .enumerate()
                {
                    c.label(
                        line,
                        22,
                        226 + 25 * i as i32,
                        356,
                        25,
                        14,
                        if i == 0 { c.accent() } else { SOFT },
                    );
                }
            }
            Add => {
                for (i, (ext, s)) in [
                    ("", "Из установленных"),
                    ("exe", "Выбрать EXE"),
                    ("lnk", "Выбрать ярлык"),
                ]
                .iter()
                .enumerate()
                {
                    self.button(c, Pick(ext), 22, 76 + i as i32 * 46, 356, s, false)
                }
            }
            Installed => {
                self.hit(c, Edit(0), 22, 72, 356, 32, "");
                c.fill(22, 72, 356, 32, 6, FIELD);
                let mut t = [0; 160];
                unsafe {
                    GetWindowTextW(self.edits[0], t.as_mut_ptr(), 160);
                }
                let q = from_wide(&t).to_lowercase();
                let list: Vec<_> = self
                    .all
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.name.to_lowercase().contains(&q))
                    .map(|(i, _)| i)
                    .collect();
                let fit = (h - 125) / 41;
                self.limit = (list.len() as i32 - fit).max(0);
                self.scroll = self.scroll.clamp(0, self.limit);
                for (j, i) in list
                    .into_iter()
                    .skip(self.scroll as usize)
                    .take(fit as usize)
                    .enumerate()
                {
                    let y = 111 + j as i32 * 41;
                    let a = self.all[i].clone();
                    self.hit(c, Choose(i), 16, y, 365, 41, "");
                    self.ico(c, &a, 24, y + 7, 27);
                    c.name(&a.name, 62, y, 166, 41, 15, WHITE);
                    c.text(
                        if self.apps.iter().any(|b| b.id == a.id) {
                            "Категории"
                        } else {
                            "Настроить очистку…"
                        },
                        224,
                        y,
                        150,
                        41,
                        13,
                        400,
                        SOFT,
                        DT_RIGHT,
                    );
                }
                if self.limit > 0 {
                    c.fill(
                        389,
                        111 + (h - 155) * self.scroll / self.limit,
                        3,
                        32,
                        1,
                        0x66666a,
                    );
                }
            }
            Setup => {
                self.ico(c, &self.draft.app.clone(), 23, 67, 30);
                for (i, x, y, w) in [(0, 60, 66, 318), (1, 113, 209, 265)] {
                    self.hit(c, Edit(i), x, y, w, 31, "");
                    c.fill(x, y, w, 31, 6, FIELD);
                }
                self.button(c, Find, 20, 102, 175, "Найти папки", false);
                self.button(c, Browse, 201, 102, 179, "Добавить папку", false);
                c.fill(22, 143, 356, 59, 6, FIELD);
                if self.draft.root.as_os_str().is_empty() {
                    c.label("Папка не выбрана", 30, 143, 337, 59, 14, MUTED)
                }
                c.label("Название", 23, 209, 88, 31, 14, SOFT);
                self.hit(c, Sub, 18, 244, 360, 31, "");
                c.check(24, 249, self.draft.recursive, self.phase(Sub));
                c.label("Включать подпапки", 58, 244, 307, 31, 16, WHITE);
                if self.draft.reviewed {
                    c.label(
                        &format!(
                            "Проверено файлов: {}   ·   {}",
                            self.draft.stat.count,
                            size(self.draft.stat.bytes)
                        ),
                        23,
                        275,
                        355,
                        45,
                        15,
                        WHITE,
                    );
                } else {
                    c.label(
                        "Приложение может не восстановить файлы.",
                        23,
                        277,
                        355,
                        21,
                        14,
                        SOFT,
                    );
                    c.label(
                        "Проверьте путь и содержимое папки.",
                        23,
                        298,
                        355,
                        21,
                        14,
                        SOFT,
                    );
                }
                if self.busy.is_empty() {
                    let width = if self.draft.reviewed { 193 } else { 358 };
                    self.button(c, Review, 21, 326, width, "Посмотреть файлы", false);
                    if self.draft.reviewed {
                        self.button(c, Save, 222, 326, 157, "Добавить", true)
                    }
                } else {
                    self.button(c, Stop, 21, 326, 358, "Остановить", false)
                }
            }
            Preview => {
                c.label(
                    &format!(
                        "Файлов: {}    ·    {}   {}",
                        self.draft.stat.count,
                        size(self.draft.stat.bytes),
                        self.draft.stat.status
                    ),
                    22,
                    64,
                    355,
                    30,
                    16,
                    WHITE,
                );
                c.fill(22, 98, 356, h - 205, 6, FIELD);
                if self.draft.page > 0 {
                    self.button(c, Prev, 22, h - 101, 108, "Назад", false)
                }
                if self.draft.page + 1 < self.draft.pages.len() {
                    self.button(c, Next, 268, h - 101, 110, "Далее", false)
                }
                c.text(
                    &format!("Страница {}", self.draft.page + 1),
                    133,
                    h - 101,
                    130,
                    35,
                    14,
                    400,
                    SOFT,
                    DT_CENTER,
                );
                if self.draft.stat.status.is_empty() {
                    self.button(c, Accept, 21, h - 55, 358, "Путь и файлы проверены", true)
                }
            }
            Suggest => {
                c.label(
                    if self.found.is_empty() {
                        "Ничего не найдено. Выберите папку вручную."
                    } else {
                        "Похожие папки приложения. Проверьте файлы."
                    },
                    22,
                    68,
                    358,
                    32,
                    15,
                    SOFT,
                );
                let fit = (h - 170) / 77;
                self.limit = (self.found.len() as i32 - fit).max(0);
                self.scroll = self.scroll.clamp(0, self.limit);
                for j in 0..fit {
                    let i = (self.scroll + j) as usize;
                    let Some((p, n)) = self.found.get(i) else {
                        break;
                    };
                    let path = p.display().to_string();
                    let n = *n;
                    let y = 106 + 77 * j;
                    self.hit(c, Use(i), 16, y, 367, 74, "");
                    c.check(19, y + 4, false, 1.);
                    c.label(
                        &format!("Папка кэша рядом с данными   ·   {}", size(n)),
                        53,
                        y,
                        320,
                        30,
                        14,
                        WHITE,
                    );
                    unsafe {
                        SetTextColor(c.dc, bgr(SOFT));
                        let f = font(c.scale, 13, 400);
                        let old = SelectObject(c.dc, f);
                        DrawTextW(
                            c.dc,
                            wide(&path).as_ptr(),
                            -1,
                            &mut c.rect(23, y + 30, 353, 43),
                            DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL,
                        );
                        SelectObject(c.dc, old);
                        DeleteObject(f);
                    }
                }
                self.button(c, Back, 22, h - 54, 356, "Вернуться к настройке", false)
            }
            ResultPage => {
                c.line(22, 232, 378, 232, 1., FIELD);
                c.label("Освобождено", 22, 238, 320, 31, 17, c.accent());
                let totals = self.pref.history(periods());
                for (i, label) in ["Сегодня", "За эту неделю", "За этот месяц"]
                    .iter()
                    .enumerate()
                {
                    let y = 270 + i as i32 * 30;
                    c.label(label, 22, y, 208, 30, 15, SOFT);
                    c.text(&size(totals[i]), 232, y, 146, 30, 16, 600, WHITE, DT_RIGHT);
                }
                let mut lines = self.pref.last_cleanup.lines();
                c.label(
                    lines.next().unwrap_or_default(),
                    22,
                    68,
                    356,
                    34,
                    19,
                    c.accent(),
                );
                for (i, line) in lines.enumerate() {
                    let y = 108 + i as i32 * 30;
                    let (label, value) = line.split_once(": ").unwrap_or((line, ""));
                    let column = if i == 1 { 264 } else { 183 };
                    c.label(label, 22, y, column - 28, 30, 15, SOFT);
                    c.text(value, column, y, 378 - column, 30, 15, 600, WHITE, DT_RIGHT);
                }
            }
            _ => (),
        }
    }
}
