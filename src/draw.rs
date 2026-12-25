use super::*;
use windows_sys::Win32::Graphics::GdiPlus as gp;
pub const WHITE: u32 = 0xf5f5f6;
pub const SOFT: u32 = 0xc4c4c8;
pub const MUTED: u32 = 0xa9a9af;
pub const BG: u32 = 0x18181a;
pub const FIELD: u32 = 0x29292c;
pub const LILAC: u32 = 0xb9baff;
pub fn bgr(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | c >> 16
}
pub fn px(x: i32, scale: f32) -> i32 {
    (x as f32 * scale).round() as i32
}
pub unsafe fn font(s: f32, sz: i32, weight: i32) -> HFONT {
    CreateFontW(
        -px(sz, s),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as _,
        0,
        0,
        CLEARTYPE_QUALITY as _,
        0,
        wide("Segoe UI").as_ptr(),
    )
}
pub struct Canvas {
    pub dc: HDC,
    pub scale: f32,
    g: *mut gp::GpGraphics,
    fonts: HashMap<(i32, i32), HFONT>,
    pub(crate) bmp: HBITMAP,
    old: HGDIOBJ,
}
impl Canvas {
    pub unsafe fn new(target: HDC, w: i32, h: i32, s: f32) -> Self {
        let dc = CreateCompatibleDC(target);
        let bmp = CreateCompatibleBitmap(target, w, h);
        let old = SelectObject(dc, bmp);
        SetBkMode(dc, TRANSPARENT as _);
        let mut g = null_mut();
        gp::GdipCreateFromHDC(dc, &mut g);
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
        gp::GdipSetTextRenderingHint(g, gp::TextRenderingHintAntiAliasGridFit);
        Self {
            dc,
            scale: s,
            g,
            fonts: HashMap::new(),
            bmp,
            old,
        }
    }
    pub fn p(&self, x: i32) -> i32 {
        px(x, self.scale)
    }
    pub fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.p(x),
            top: self.p(y),
            right: self.p(x + w),
            bottom: self.p(y + h),
        }
    }
    pub fn text(
        &mut self,
        s: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        sz: i32,
        weight: i32,
        c: u32,
        align: u32,
    ) {
        unsafe {
            let f = *self
                .fonts
                .entry((sz, weight))
                .or_insert_with(|| font(self.scale, sz, weight));
            let old = SelectObject(self.dc, f);
            let mut face = null_mut();
            gp::GdipCreateFontFromDC(self.dc, &mut face);
            SelectObject(self.dc, old);
            let mut format = null_mut();
            gp::GdipCreateStringFormat(gp::StringFormatFlagsNoWrap, 0, &mut format);
            gp::GdipSetStringFormatAlign(
                format,
                match align {
                    DT_CENTER => gp::StringAlignmentCenter,
                    DT_RIGHT => gp::StringAlignmentFar,
                    _ => gp::StringAlignmentNear,
                },
            );
            gp::GdipSetStringFormatLineAlign(format, gp::StringAlignmentCenter);
            gp::GdipSetStringFormatTrimming(format, gp::StringTrimmingEllipsisCharacter);
            let mut brush = null_mut();
            gp::GdipCreateSolidFill(0xff000000 | c, &mut brush);
            let pad = sz as f32 * self.scale / 6.;
            let bounds = gp::RectF {
                X: self.p(x) as f32 - pad,
                Y: self.p(y) as f32,
                Width: self.p(w) as f32 + 2. * pad,
                Height: self.p(h) as f32,
            };
            gp::GdipDrawString(
                self.g,
                wide(s).as_ptr(),
                -1,
                face,
                &bounds,
                format,
                brush as _,
            );
            gp::GdipDeleteBrush(brush as _);
            gp::GdipDeleteStringFormat(format);
            gp::GdipDeleteFont(face);
        }
    }
    pub fn label(&mut self, s: &str, x: i32, y: i32, w: i32, h: i32, sz: i32, col: u32) {
        self.text(s, x, y, w, h, sz, 600, col, 0)
    }
    pub fn line(&self, x: i32, y: i32, xx: i32, yy: i32, th: f32, c: u32) {
        unsafe {
            let mut pen = null_mut();
            gp::GdipCreatePen1(0xff000000 | c, th * self.scale, gp::UnitPixel, &mut pen);
            gp::GdipDrawLineI(self.g, pen, self.p(x), self.p(y), self.p(xx), self.p(yy));
            gp::GdipDeletePen(pen);
        }
    }
    pub fn fill(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        unsafe {
            let mut b = null_mut();
            gp::GdipCreateSolidFill(0xff000000 | c, &mut b);
            let brush = b as *mut gp::GpBrush;
            let (x, y, w, h, r) = (self.p(x), self.p(y), self.p(w), self.p(h), self.p(r));
            if r == 0 {
                gp::GdipFillRectangleI(self.g, brush, x, y, w, h);
            } else {
                for xx in [x, x + w - r * 2] {
                    for yy in [y, y + h - r * 2] {
                        gp::GdipFillEllipseI(self.g, brush, xx, yy, 2 * r, 2 * r);
                    }
                }
                if w > 2 * r {
                    gp::GdipFillRectangleI(self.g, brush, x + r, y, w - 2 * r, h);
                }
                if h > 2 * r {
                    gp::GdipFillRectangleI(self.g, brush, x, y + r, w, h - 2 * r);
                }
            }
            gp::GdipDeleteBrush(brush);
        }
    }
    pub fn logo(&self) {
        unsafe {
            for (i, (x, y, w)) in [(22, 14, 14), (21, 23, 17), (28, 32, 14)]
                .into_iter()
                .enumerate()
            {
                let mut b = null_mut();
                gp::GdipCreateSolidFill([0xfffafafa, 0xffd5d5d8, 0xffadadb2][i], &mut b);
                let pts =
                    [(x, y + 8), (x + 18, y), (x + 18 + w, y), (x + w, y + 8)].map(|(x, y)| {
                        gp::Point {
                            X: self.p(x),
                            Y: self.p(y),
                        }
                    });
                gp::GdipFillPolygonI(self.g, b as _, pts.as_ptr(), 4, gp::FillModeWinding);
                gp::GdipDeleteBrush(b as _);
            }
        }
    }
    pub fn check(&self, x: i32, y: i32, state: u8, t: f32) {
        // Squash, rebound and settle without moving the hit target.
        let d = (3.4 * (1. - t) * (t * std::f32::consts::TAU).sin()).round() as i32;
        self.fill(
            x - d,
            y + d,
            21 + 2 * d,
            21 - 2 * d,
            7,
            if state == 0 { 0xa2a2a9 } else { WHITE },
        );
        if state == 0 {
            self.fill(x + 2 - d, y + 2 + d, 17 + 2 * d, 17 - 2 * d, 5, BG)
        } else if state == 2 {
            self.fill(x + 5, y + 9, 11, 3, 1, BG)
        } else {
            let a = (4. * (t * 3.).min(1.)).round() as i32;
            let b = (8. * (t * 2. - 0.6).clamp(0., 1.)).round() as i32;
            self.line(x + 5, y + 10, x + 5 + a, y + 10 + a, 2.4, BG);
            if b > 0 {
                self.line(x + 8, y + 15, x + 9 + b, y + 14 - b, 2.4, BG)
            }
        }
    }
    pub fn switch(&self, x: i32, y: i32, on: bool, t: f32) {
        let ease = t * t * (3. - 2. * t);
        let pos = if on { ease } else { 1. - ease };
        let stretch = (20. * pos * (1. - pos)).round() as i32;
        let offset = ((27 - stretch) as f32 * pos).round() as i32;
        self.fill(x, y, 51, 24, 12, if on { WHITE } else { 0x45454a });
        self.fill(
            x + 3 + offset,
            y + 3,
            18 + stretch,
            18,
            9,
            if on { BG } else { 0xcacacf },
        );
    }
    pub fn loader(&self, x: i32, y: i32, seconds: f32) {
        use std::f32::consts::FRAC_PI_4;
        for i in [0, 1] {
            let points = [0, 2, 4, 6].map(|j| {
                let angle = (i + j) as f32 * FRAC_PI_4 - seconds * 2.4;
                gp::PointF {
                    X: (x as f32 + 10. * angle.cos()) * self.scale,
                    Y: (y as f32 + 10. * angle.sin()) * self.scale,
                }
            });
            unsafe {
                let mut brush = null_mut();
                gp::GdipCreateSolidFill(
                    if i == 0 {
                        0xff8586db
                    } else {
                        0xff000000 | LILAC
                    },
                    &mut brush,
                );
                gp::GdipFillPolygon(self.g, brush as _, points.as_ptr(), 4, gp::FillModeWinding);
                gp::GdipDeleteBrush(brush as _);
            }
        }
        self.fill(x - 5, y - 5, 10, 10, 5, BG);
    }
    pub fn icon(&self, h: HICON, x: i32, y: i32, d: i32) {
        if !h.is_null() {
            unsafe {
                DrawIconEx(
                    self.dc,
                    self.p(x),
                    self.p(y),
                    h,
                    self.p(d),
                    self.p(d),
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
        } else {
            self.fill(x, y, d, d, 5, 0x53535b);
            for i in [5, 13] {
                for j in [5, 13] {
                    self.fill(x + i, y + j, 6, 6, 1, SOFT)
                }
            }
        }
    }
    pub fn system(&self, i: usize, y: i32) {
        let x = 22;
        if i < 2 {
            self.fill(x, y, 18, 23, 3, SOFT);
            self.line(x + 11, y, x + 18, y + 7, 2., BG);
            if i == 0 {
                self.fill(x + 10, y + 11, 16, 16, 8, BG);
                self.fill(x + 12, y + 13, 12, 12, 6, WHITE);
                self.fill(x + 14, y + 15, 8, 8, 4, BG);
                self.line(x + 18, y + 15, x + 18, y + 19, 1., WHITE);
                self.line(x + 18, y + 19, x + 21, y + 21, 1., WHITE);
            } else {
                for j in [6, 10, 14] {
                    self.fill(x + 3, y + j, 9, 2, 1, BG)
                }
                self.fill(x + 11, y + 10, 16, 16, 8, BG);
                self.fill(x + 13, y + 12, 12, 12, 6, SOFT);
                self.fill(x + 18, y + 14, 2, 5, 1, BG);
                self.fill(x + 18, y + 20, 2, 2, 1, BG)
            }
        } else {
            for i in [4, 10, 16] {
                self.line(x - 2, y + i, x + 25, y + i, 1.6, SOFT);
                self.line(x + i + 1, y - 1, x + i + 1, y + 24, 1.6, SOFT)
            }
            self.fill(x + 1, y, 21, 22, 4, SOFT);
            self.fill(x + 4, y + 3, 15, 16, 2, BG);
            self.line(x + 7, y + 13, x + 11, y + 6, 1.5, SOFT);
            self.line(x + 11, y + 6, x + 16, y + 14, 1.5, SOFT);
            self.line(x + 6, y + 14, x + 16, y + 14, 1.5, SOFT)
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            gp::GdipDeleteGraphics(self.g);
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
            for f in self.fonts.values() {
                DeleteObject(*f);
            }
        }
    }
}
pub unsafe fn app_icon(a: &App) -> HICON {
    let mut info = SHFILEINFOW::default();
    let mut id = null_mut();
    if a.icon.starts_with("::")
        || a.icon.starts_with("shell:")
        || (a.icon.contains('!') && !a.icon.contains('\\'))
    {
        let parse = if !a.icon.contains('\\') && a.icon.contains('!') {
            format!(r"shell:AppsFolder\{}", a.icon)
        } else {
            a.icon.clone()
        };
        if SHParseDisplayName(wide(parse).as_ptr(), null_mut(), &mut id, 0, null_mut()) >= 0 {
            SHGetFileInfoW(
                id as _,
                0,
                &mut info,
                size_of_val(&info) as _,
                SHGFI_PIDL | SHGFI_ICON,
            );
            windows_sys::Win32::System::Com::CoTaskMemFree(id as _);
        }
    }
    if info.hIcon.is_null() {
        let link = Path::new(&a.icon);
        let prefer_exe = leaf(link).ends_with(".lnk") && leaf(&a.exe) != "update.exe";
        let paths = if prefer_exe {
            [a.exe.as_path(), link]
        } else {
            [link, a.exe.as_path()]
        };
        for path in paths {
            if path.is_absolute() && path.is_file() {
                if leaf(path).ends_with(".exe") {
                    ExtractIconExW(wide(path).as_ptr(), 0, &mut info.hIcon, null_mut(), 1);
                }
                if info.hIcon.is_null() {
                    SHGetFileInfoW(
                        wide(path).as_ptr(),
                        0,
                        &mut info,
                        size_of_val(&info) as _,
                        SHGFI_ICON,
                    );
                }
                if !info.hIcon.is_null() {
                    break;
                }
            }
        }
    }
    if info.hIcon.is_null() {
        let resource = match a.id.as_str() {
            "gradle" => 104,
            "firefox" => 105,
            _ => return null_mut(),
        };
        return LoadImageW(
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()),
            resource as _,
            IMAGE_ICON,
            32,
            32,
            0,
        );
    }
    info.hIcon
}
