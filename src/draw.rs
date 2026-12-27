use super::*;
use windows_sys::Win32::Graphics::GdiPlus as gp;
pub const WHITE: u32 = 0xf5f5f6;
pub const SOFT: u32 = 0xc4c4c8;
pub const MUTED: u32 = 0xa9a9af;
pub const BG: u32 = 0x18181a;
pub const FIELD: u32 = 0x29292c;
pub const LILAC: u32 = 0xb9baff;
pub fn cat_base(white: bool) -> usize {
    if white {
        106
    } else {
        101
    }
}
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
    pub white_theme: bool,
    pub dc: HDC,
    pub scale: f32,
    g: *mut gp::GpGraphics,
    fonts: HashMap<(i32, i32), HFONT>,
    pub(crate) bmp: HBITMAP,
    info: BITMAPINFO,
    bits: *mut std::ffi::c_void,
    old: HGDIOBJ,
}
impl Canvas {
    pub unsafe fn new(target: HDC, w: i32, h: i32, s: f32) -> Self {
        let dc = CreateCompatibleDC(target);
        // Keep the GDI+ drawing surface in CPU memory until the final BitBlt.
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(target, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let old = SelectObject(dc, bmp);
        SetBkMode(dc, TRANSPARENT as _);
        let mut g = null_mut();
        gp::GdipCreateFromHDC(dc, &mut g);
        gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
        gp::GdipSetTextRenderingHint(g, gp::TextRenderingHintAntiAliasGridFit);
        Self {
            white_theme: false,
            dc,
            scale: s,
            g,
            fonts: HashMap::new(),
            bmp,
            info,
            bits,
            old,
        }
    }
    pub fn tone(&self, purple: u32, white: u32) -> u32 {
        if self.white_theme {
            white
        } else {
            purple
        }
    }
    pub fn accent(&self) -> u32 {
        self.tone(LILAC, 0xffffff)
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
        self.literal(&language::display(s), x, y, w, h, sz, weight, c, align);
    }
    fn literal(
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
    pub fn name(&mut self, s: &str, x: i32, y: i32, w: i32, h: i32, sz: i32, col: u32) {
        self.literal(s, x, y, w, h, sz, 600, col, 0)
    }
    pub fn line(&self, x: i32, y: i32, xx: i32, yy: i32, th: f32, c: u32) {
        self.stroke([x, y, xx, yy].map(|v| self.p(v) as f32), th, c)
    }
    fn stroke(&self, [x, y, xx, yy]: [f32; 4], th: f32, c: u32) {
        unsafe {
            let mut pen = null_mut();
            gp::GdipCreatePen1(0xff000000 | c, th * self.scale, gp::UnitPixel, &mut pen);
            gp::GdipDrawLine(self.g, pen, x, y, xx, yy);
            gp::GdipDeletePen(pen);
        }
    }
    pub fn fill(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        self.fill_px([x, y, w, h, r].map(|v| self.p(v) as f32), c)
    }
    fn fill_px(&self, [x, y, w, h, r]: [f32; 5], c: u32) {
        unsafe {
            let mut b = null_mut();
            gp::GdipCreateSolidFill(0xff000000 | c, &mut b);
            let brush = b as *mut gp::GpBrush;
            let d = 2. * r;
            if r == 0. {
                gp::GdipFillRectangle(self.g, brush, x, y, w, h);
            } else {
                for xx in [x, x + w - d] {
                    for yy in [y, y + h - d] {
                        gp::GdipFillEllipse(self.g, brush, xx, yy, d, d);
                    }
                }
                if w > d {
                    gp::GdipFillRectangle(self.g, brush, x + r, y, w - d, h);
                }
                if h > d {
                    gp::GdipFillRectangle(self.g, brush, x, y + r, w, h - d);
                }
            }
            gp::GdipDeleteBrush(brush);
        }
    }
    // Average small blocks of our own panel and interpolate them back to full size.
    pub fn popup(&self, x: i32, y: i32, w: i32, h: i32, radius: i32, border: u32) -> RECT {
        self.blur_panel();
        self.fill(x, y, w, h, radius, border);
        self.fill(x + 1, y + 1, w - 2, h - 2, radius - 1, BG);
        self.rect(x, y, w, h)
    }

    pub fn blur_panel(&self) {
        unsafe {
            let w = self.info.bmiHeader.biWidth;
            let h = -self.info.bmiHeader.biHeight;
            let (sw, sh) = (64, 60);
            let small = Canvas::new(self.dc, sw, sh, 1.);
            gp::GdipFlush(self.g, gp::FlushIntentionSync);
            SetStretchBltMode(small.dc, HALFTONE);
            SetBrushOrgEx(small.dc, 0, 0, null_mut());
            if !small.bits.is_null()
                && StretchBlt(small.dc, 0, 0, sw, sh, self.dc, 0, 0, w, h, SRCCOPY) != 0
            {
                GdiFlush();
                let mut bitmap = null_mut();
                if gp::GdipCreateBitmapFromGdiDib(&small.info, small.bits, &mut bitmap) == gp::Ok {
                    gp::GdipSetInterpolationMode(self.g, gp::InterpolationModeBilinear);
                    gp::GdipDrawImageRectI(self.g, bitmap.cast(), 0, 0, w, h);
                    gp::GdipDisposeImage(bitmap.cast());
                }
            }
            let mut shade = null_mut();
            gp::GdipCreateSolidFill(0x700c0c14, &mut shade);
            gp::GdipFillRectangle(self.g, shade.cast(), 0., 0., w as f32, h as f32);
            gp::GdipDeleteBrush(shade.cast());
        }
    }

    pub fn trash(&self, x: i32, y: i32, ink: u32, hot: bool) {
        let lid = if hot { y - 1 } else { y + 2 };
        self.fill(x, lid, 14, 2, 1, ink);
        self.fill(x + 4, lid - 2, 6, 2, 1, ink);
        self.fill(x + 2, y + 5, 10, 11, 2, ink);
    }

    pub fn logo(&self) {
        unsafe {
            let icon = LoadImageW(
                windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()),
                cat_base(self.white_theme) as _,
                IMAGE_ICON,
                self.p(40),
                self.p(40),
                LR_SHARED,
            );
            self.icon(icon, 14, 8, 40);
        }
    }
    pub fn check(&self, x: i32, y: i32, checked: bool, t: f32) {
        // Match the driver window's 140 ms fade and 240 ms BackEase tick.
        let fade = (t * 240. / 140.).min(1.);
        let opacity = if checked { fade } else { 1. - fade };
        let color = |base: u32| {
            let channel = |shift: u32| {
                let a = ((base >> shift) & 255) as f32;
                let b = ((self.accent() >> shift) & 255) as f32;
                (a + (b - a) * opacity).round() as u32
            };
            channel(16) << 16 | channel(8) << 8 | channel(0)
        };
        self.fill(x, y, 22, 22, 6, color(0xa2a2a9));
        if opacity < 1. {
            self.fill(x + 2, y + 2, 18, 18, 4, color(BG));
        }
        if opacity == 0. {
            return;
        }
        let u = if checked { 1. - t } else { 0. };
        let scale =
            self.scale * (1. + 0.35 * u * (0.72 * (std::f32::consts::PI * u).sin() - u * u));
        let cx = self.p(x) as f32 + self.p(22) as f32 * 0.5;
        let cy = self.p(y) as f32 + self.p(22) as f32 * 0.5;
        let points = [(-6., 0.), (-2., 4.), (6., -4.)].map(|(dx, dy)| gp::PointF {
            X: cx + dx * scale,
            Y: cy + dy * scale,
        });
        unsafe {
            let mut pen = null_mut();
            gp::GdipCreatePen1(0xff000000 | BG, 2.4 * scale, gp::UnitPixel, &mut pen);
            gp::GdipSetPenLineCap197819(pen, gp::LineCapRound, gp::LineCapRound, gp::DashCapRound);
            gp::GdipSetPenLineJoin(pen, gp::LineJoinRound);
            gp::GdipDrawLines(self.g, pen, points.as_ptr(), 3);
            gp::GdipDeletePen(pen);
        }
    }
    pub fn square_toggle(&self, x: i32, y: i32, on: bool, t: f32) {
        let edge = self.p(22) as f32;
        let inner = edge - 2. * self.p(3) as f32;
        let square = |size: f32, color| {
            // GDI+ samples at integer pixel centers. Keep resting edges between pixels.
            let inset = (edge - size) * 0.5 - 0.5;
            let left = self.p(x) as f32 + inset;
            let top = self.p(y) as f32 + inset;
            self.fill_px([left, top, size, size, 0.], color);
        };
        square(edge, self.accent());
        square(inner, BG);
        let scale = motion::ease(if on { t } else { 1. - t });
        if scale > 0. {
            let mark = inner - 2. * (inner * 0.25).round();
            square(mark * scale, self.accent());
        }
    }
    pub fn bell(&self, x: i32, y: i32, badge: bool, hot: bool, angle: f32) {
        let color = if hot || badge { self.accent() } else { WHITE };
        let s = self.scale;
        let mut state = 0;
        let rotating = angle != 0. && unsafe { gp::GdipSaveGraphics(self.g, &mut state) } == gp::Ok;
        unsafe {
            if rotating {
                let (cx, cy) = (x as f32 * s, (y - 10) as f32 * s);
                gp::GdipTranslateWorldTransform(self.g, cx, cy, gp::MatrixOrderPrepend);
                gp::GdipRotateWorldTransform(self.g, angle, gp::MatrixOrderPrepend);
                gp::GdipTranslateWorldTransform(self.g, -cx, -cy, gp::MatrixOrderPrepend);
            }
            let mut pen = null_mut();
            gp::GdipCreatePen1(0xff000000 | color, 1.8 * s, gp::UnitPixel, &mut pen);
            gp::GdipDrawArc(
                self.g,
                pen,
                (x - 7) as f32 * s,
                (y - 9) as f32 * s,
                14. * s,
                14. * s,
                180.,
                180.,
            );
            gp::GdipDrawArc(
                self.g,
                pen,
                (x - 3) as f32 * s,
                (y + 4) as f32 * s,
                6. * s,
                6. * s,
                15.,
                150.,
            );
            gp::GdipDeletePen(pen);
        }
        for d in [-1, 1] {
            self.line(x + 7 * d, y - 2, x + 7 * d, y + 2, 1.8, color);
            self.line(x + 7 * d, y + 2, x + 10 * d, y + 6, 1.8, color);
        }
        self.line(x - 10, y + 6, x + 10, y + 6, 1.8, color);
        self.fill(x - 1, y - 11, 2, 3, 1, color);
        unsafe {
            if rotating {
                gp::GdipRestoreGraphics(self.g, state);
            }
            if badge {
                // Keep the light fixed while the bell moves beneath it.
                let (cx, cy) = ((x + 11) as f32 * s, (y - 10) as f32 * s);
                for (radius, argb) in [
                    (8., 0x10000000 | self.accent()),
                    (6.5, 0x20000000 | self.accent()),
                    (5., 0x43000000 | self.accent()),
                    (3.5, 0xff000000 | self.accent()),
                ] {
                    let mut brush = null_mut();
                    let r = radius * s;
                    gp::GdipCreateSolidFill(argb, &mut brush);
                    gp::GdipFillEllipse(self.g, brush.cast(), cx - r, cy - r, r * 2., r * 2.);
                    gp::GdipDeleteBrush(brush.cast());
                }
            }
        }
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
                        self.tone(0xff8586db, 0xffa6a6aa)
                    } else {
                        0xff000000 | self.accent()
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
        if i == 3 {
            self.fill(x + 7, y + 1, 10, 4, 2, SOFT);
            self.fill(x, y + 4, 24, 3, 1, SOFT);
            self.fill(x + 3, y + 9, 18, 15, 3, SOFT);
            for dx in [8, 14] {
                self.fill(x + dx, y + 11, 2, 10, 1, BG);
            }
        } else if i < 2 {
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
// Draw on both black and white to recover transparency for alpha and mask-based .ico files.
pub unsafe fn tray_icon(base: HICON, rgb: u32, white: bool) -> HICON {
    let c = Canvas::new(null_mut(), 32, 64, 1.);
    if base.is_null() || c.bits.is_null() || c.dc.is_null() {
        return null_mut();
    }
    for (y, background) in [(0, BLACKNESS), (32, WHITENESS)] {
        PatBlt(c.dc, 0, y, 32, 32, background);
        c.icon(base, 0, y, 32);
        c.fill(18, y + 17, 14, 14, 7, if white { BG } else { 0x241f3b });
        c.fill(20, y + 19, 10, 10, 5, rgb);
    }
    gp::GdipFlush(c.g, gp::FlushIntentionSync);
    GdiFlush();
    let pixels = std::slice::from_raw_parts_mut(c.bits.cast::<[u8; 4]>(), 32 * 64);
    let (dark, light) = pixels.split_at_mut(32 * 32);
    for (pixel, white) in dark.iter_mut().zip(light) {
        pixel[3] = 255 - white[0].saturating_sub(pixel[0]);
    }
    let info = ICONINFO {
        fIcon: 1,
        hbmColor: CreateBitmap(32, 32, 1, 32, dark.as_ptr().cast()),
        hbmMask: CreateBitmap(32, 32, 1, 1, [0u32; 32].as_ptr().cast()),
        ..Default::default()
    };
    let icon = if info.hbmColor.is_null() || info.hbmMask.is_null() {
        null_mut()
    } else {
        CreateIconIndirect(&info)
    };
    DeleteObject(info.hbmMask);
    DeleteObject(info.hbmColor);
    icon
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
