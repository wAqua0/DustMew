use super::*;
use draw::{px, Canvas, BG};
use ui::{Action, Ui};

pub struct Frame {
    image: Canvas,
    bounds: RECT,
    page: ui::Page,
}

enum Effect {
    Fade {
        from: f32,
        to: f32,
    },
    Change {
        old: Frame,
        new: Frame,
        fold: Option<(i32, i32, bool)>,
        edits: Vec<HWND>,
        focus: HWND,
    },
}

pub struct Scene {
    start: Instant,
    duration: f32,
    target: RECT,
    effect: Effect,
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Follow measured progress at the same speed regardless of monitor refresh rate.
pub fn cleanup_fraction(previous: f32, percent: u64, elapsed: f32, motion: bool) -> f32 {
    let target = percent.min(100) as f32 / 100.;
    if !motion || target - previous < 0.001 {
        target
    } else {
        target - (target - previous) * (-elapsed * 18.).exp()
    }
}

#[test]
fn cleanup_tracks_work_without_overshoot() {
    let mut value = 0.;
    for _ in 0..12 {
        let next = cleanup_fraction(value, 60, 1. / 120., true);
        assert!(next >= value && next <= 0.6);
        value = next;
    }
    assert!((value - cleanup_fraction(0., 60, 0.1, true)).abs() < 0.0001);
    assert_eq!(cleanup_fraction(value, 83, 0., false), 0.83);
    assert_eq!(cleanup_fraction(0., 0, 5., true), 0.);
}

pub const BELL_DURATION: f32 = 0.52;

// Rotate about the hook, with a shorter return arc and no idle oscillation.
pub fn bell_angle(seconds: f32) -> f32 {
    if seconds < 0.13 {
        15. * ease(seconds / 0.13)
    } else if seconds < 0.35 {
        15. - 24. * ease((seconds - 0.13) / 0.22)
    } else {
        -9. * (1. - ease((seconds - 0.35) / (BELL_DURATION - 0.35)))
    }
}

pub fn between(a: RECT, b: RECT, t: f32) -> RECT {
    let mix = |x: i32, y: i32| x + ((y - x) as f32 * t).round() as i32;
    RECT {
        left: mix(a.left, b.left),
        top: mix(a.top, b.top),
        right: mix(a.right, b.right),
        bottom: mix(a.bottom, b.bottom),
    }
}

impl Frame {
    unsafe fn blend(&self, dc: HDC, x: i32, opacity: f32) {
        if opacity <= 0. {
            return;
        }
        // Keep the panel's live outline out of the sliding page images.
        let inset = self.image.p(8);
        let w = self.bounds.right - self.bounds.left - 2 * inset;
        let h = self.bounds.bottom - self.bounds.top - 2 * inset;
        GdiAlphaBlend(
            dc,
            x + inset,
            inset,
            w,
            h,
            self.image.dc,
            inset,
            inset,
            w,
            h,
            BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: (opacity * 255.).round() as u8,
                AlphaFormat: 0,
            },
        );
    }
}

impl Ui {
    unsafe fn bounds(&self) -> RECT {
        let mut r = RECT::default();
        GetWindowRect(self.h, &mut r);
        r
    }

    unsafe fn place(&self, r: RECT) {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let old = self.bounds();
        let resize = w != old.right - old.left || h != old.bottom - old.top;
        if self.scene.is_some() && !resize && old.left == r.left && old.top == r.top {
            return;
        }
        SetWindowPos(
            self.h,
            HWND_TOPMOST,
            r.left,
            r.top,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOCOPYBITS,
        );
        if resize || self.scene.is_none() {
            let rad = px(29, self.scale);
            SetWindowRgn(self.h, CreateRoundRectRgn(0, 0, w + 1, h + 1, rad, rad), 0);
            self.redraw();
        }
    }

    // Render only RustMew's own controls. Never sample pixels from the desktop.
    unsafe fn frame(&mut self, bounds: RECT) -> Frame {
        let dc = GetDC(self.h);
        let mut image = Canvas::new(
            dc,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            self.scale,
        );
        ReleaseDC(self.h, dc);
        self.paint(&mut image);
        for edit in self.edits {
            if IsWindowVisible(edit) == 0 {
                continue;
            }
            let mut r = RECT::default();
            GetWindowRect(edit, &mut r);
            let mut pt = POINT {
                x: r.left,
                y: r.top,
            };
            ScreenToClient(self.h, &mut pt);
            SetViewportOrgEx(image.dc, pt.x, pt.y, null_mut());
            SendMessageW(
                edit,
                WM_PRINT,
                image.dc as _,
                (PRF_CLIENT | PRF_NONCLIENT | PRF_ERASEBKGND) as _,
            );
            SetViewportOrgEx(image.dc, 0, 0, null_mut());
        }
        Frame {
            image,
            bounds,
            page: self.page,
        }
    }

    pub fn before_change(&mut self) -> Option<Frame> {
        unsafe { (self.motion && IsWindowVisible(self.h) != 0).then(|| self.frame(self.bounds())) }
    }

    pub fn present(
        &mut self,
        before: Option<Frame>,
        target: RECT,
        row: Option<(usize, i32, bool)>,
    ) {
        unsafe {
            if let Some(old) = before {
                self.controls();
                let new = self.frame(target);
                let fold = row.and_then(|(i, cut, opening)| {
                    let hit = self.hits.iter().find(|h| h.action == Action::Expand(i))?;
                    if hit.rect.bottom != cut {
                        return None;
                    }
                    let count = self
                        .scan
                        .as_ref()?
                        .rules
                        .iter()
                        .filter(|r| r.owner == self.apps[i].id)
                        .count() as i32;
                    Some((cut, px(count * 30 + 29, self.scale), opening))
                });
                let focus = GetFocus();
                let edits = self
                    .edits
                    .into_iter()
                    .filter(|&h| IsWindowVisible(h) != 0)
                    .collect::<Vec<_>>();
                for &h in &edits {
                    ShowWindow(h, SW_HIDE);
                }
                self.scene = Some(Scene {
                    start: Instant::now(),
                    duration: 0.14,
                    target,
                    effect: Effect::Change {
                        old,
                        new,
                        fold,
                        edits,
                        focus,
                    },
                });
            } else {
                self.place(target);
                self.controls();
            }
            self.redraw();
        }
    }

    pub fn closing(&self) -> bool {
        matches!(
            &self.scene,
            Some(Scene {
                effect: Effect::Fade { to: 0., .. },
                ..
            })
        )
    }

    pub fn moving_target(&self, y: i32) -> bool {
        match self.scene.as_ref().map(|s| &s.effect) {
            Some(Effect::Change {
                fold: Some((cut, _, _)),
                ..
            }) => y >= *cut,
            Some(Effect::Change { .. }) => true,
            _ => false,
        }
    }

    pub fn scene_phase(&self) -> f32 {
        self.scene
            .as_ref()
            .map_or(1., |s| ease(s.start.elapsed().as_secs_f32() / s.duration))
    }

    pub fn hide(&mut self) {
        if self.page == ui::Page::Files {
            self.cancel.store(true, Ordering::Relaxed);
            self.found_files = Default::default();
        }
        self.driver_opening = None;
        if !self.closing() {
            self.fade(false);
        }
    }

    pub fn fade(&mut self, opening: bool) {
        unsafe {
            let mut from = if opening { 0. } else { 1. };
            let target;
            if let Some(Scene {
                effect: Effect::Fade { .. },
                target: r,
                ..
            }) = &self.scene
            {
                target = *r;
                let mut alpha = 255;
                GetLayeredWindowAttributes(self.h, null_mut(), &mut alpha, null_mut());
                from = f32::from(alpha) / 255.;
            } else {
                self.finish_scene();
                target = self.bounds();
            }
            let to = if opening { 1. } else { 0. };
            self.scene = Some(Scene {
                start: Instant::now(),
                target,
                duration: if opening { 0.14 } else { 0.11 },
                effect: Effect::Fade { from, to },
            });
            self.step_scene();
            self.redraw();
        }
    }

    pub fn finish_scene(&mut self) {
        let Some(scene) = self.scene.take() else {
            return;
        };
        unsafe {
            if matches!(scene.effect, Effect::Fade { to: 0., .. }) {
                ShowWindow(self.h, SW_HIDE);
                self.hits.clear();
                self.page = ui::Page::Main;
                if self.quit && self.busy.is_empty() {
                    PostMessageW(self.h, WM_DESTROY, 0, 0);
                }
            }
            self.place(scene.target);
            match scene.effect {
                Effect::Fade { .. } => {
                    SetLayeredWindowAttributes(self.h, 0, 255, LWA_ALPHA);
                }
                Effect::Change { edits, focus, .. } => {
                    for &h in &edits {
                        ShowWindow(h, SW_SHOWNOACTIVATE);
                    }
                    if edits.contains(&focus) && GetForegroundWindow() == self.h {
                        SetFocus(focus);
                    }
                }
            }
            self.redraw();
        }
    }

    pub fn step_scene(&mut self) -> f32 {
        let Some(s) = &self.scene else { return 1. };
        let t = self.scene_phase();
        if !self.motion || t >= 1. {
            self.finish_scene();
            return 1.;
        }
        unsafe {
            match &s.effect {
                Effect::Fade { from, to } => {
                    let alpha = from + (to - from) * t;
                    let mut r = s.target;
                    let dy = (px(9, self.scale) as f32 * (1. - alpha)).round() as i32;
                    r.top += dy;
                    r.bottom += dy;
                    self.place(r);
                    SetLayeredWindowAttributes(self.h, 0, (alpha * 255.).round() as u8, LWA_ALPHA);
                }
                Effect::Change { old, .. } => self.place(between(old.bounds, s.target, t)),
            }
        }
        t
    }

    pub fn draw_scene(&self, c: &Canvas, w: i32, h: i32, t: f32) -> bool {
        let Some(Scene {
            effect: Effect::Change { old, new, fold, .. },
            ..
        }) = &self.scene
        else {
            return false;
        };
        let width = (w as f32 / self.scale).round() as i32;
        let height = (h as f32 / self.scale).round() as i32;
        c.fill(0, 0, width, height, 0, 0x737378);
        c.fill(1, 1, width - 2, height - 2, 14, BG);
        unsafe {
            let edge = px(8, self.scale);
            IntersectClipRect(c.dc, edge, edge, w - edge, h - edge);
            if let Some(&(cut, extra, opening)) = fold.as_ref() {
                // Reveal the expanded rows and move the remaining rows as one block.
                let (small, large, p) = if opening {
                    (old, new, t)
                } else {
                    (new, old, 1. - t)
                };
                let show = (extra as f32 * p).round() as i32;
                BitBlt(c.dc, 0, 0, w, cut + show, large.image.dc, 0, 0, SRCCOPY);
                let tail = (small.bounds.bottom - small.bounds.top - cut).min(h - cut - show);
                if tail > 0 {
                    BitBlt(
                        c.dc,
                        0,
                        cut + show,
                        w,
                        tail,
                        small.image.dc,
                        0,
                        cut,
                        SRCCOPY,
                    );
                }
            } else if let (ui::Page::LogPage, ui::Page::LogFolders(mode))
            | (ui::Page::LogFolders(mode), ui::Page::LogPage) = (old.page, new.page)
            {
                let (base, panel, p) = if old.page == ui::Page::LogPage {
                    (old, new, t)
                } else {
                    (new, old, 1. - t)
                };
                base.blend(c.dc, 0, 1.);
                // Fade the backdrop and reveal the list from its own settings row.
                let top = px(mode.anchor(), self.scale);
                let bottom = px(mode.anchor() + 42, self.scale);
                let height = px(44 + 42 * mode.rows(), self.scale);
                let amount = (height as f32 * p).round() as i32;
                let (y1, y2) = if mode == logs::List::Forget {
                    (top - height, top - amount)
                } else {
                    (bottom + amount, bottom + height)
                };
                ExcludeClipRect(c.dc, px(12, self.scale), y1, px(388, self.scale), y2);
                panel.blend(c.dc, 0, p);
            } else if matches!(
                (old.page, new.page),
                (ui::Page::Main, ui::Page::Settings) | (ui::Page::Settings, ui::Page::Main)
            ) {
                let (base, drawer, p) = if new.page == ui::Page::Settings {
                    (old, new, t)
                } else {
                    (new, old, 1. - t)
                };
                let left = px(view::SIDEBAR_X, self.scale);
                let shift = ((w - left) as f32 * (1. - p)).round() as i32;
                base.blend(c.dc, 0, 1.);
                let saved = SaveDC(c.dc);
                IntersectClipRect(c.dc, 0, 0, left, h);
                drawer.blend(c.dc, 0, p);
                RestoreDC(c.dc, saved);
                IntersectClipRect(c.dc, left + shift, 0, w, h);
                drawer.blend(c.dc, shift, 1.);
            } else if matches!(
                (old.page, new.page),
                (ui::Page::Main, ui::Page::Confirm { .. })
                    | (ui::Page::Settings, ui::Page::Themes)
                    | (ui::Page::Themes, ui::Page::Settings)
                    | (ui::Page::LogFiles, ui::Page::LogDelete(_))
                    | (ui::Page::LogDelete(_), ui::Page::LogFiles)
                    | (ui::Page::LogFolders(_), ui::Page::LogEnable(_))
                    | (ui::Page::LogEnable(_), ui::Page::LogFolders(_))
                    | (ui::Page::Confirm { .. }, ui::Page::Main)
                    | (ui::Page::Main, ui::Page::Updates)
                    | (ui::Page::Updates, ui::Page::Main)
                    | (ui::Page::Updates, ui::Page::Installing)
                    | (ui::Page::Installing, ui::Page::Updates)
            ) {
                old.blend(c.dc, 0, 1.);
                new.blend(c.dc, 0, t);
            } else {
                let dx = px(14, self.scale) as f32;
                old.blend(c.dc, -(dx * t).round() as i32, 1. - 1.8 * t);
                new.blend(c.dc, (dx * (1. - t)).round() as i32, 1. - 1.8 * (1. - t));
            }
        }
        true
    }
}
