use super::*;

#[test]
fn tray_indicator_matches_cleanup_size() {
    let gb = 1u64 << 30;
    for (bytes, color) in [
        (0, 0x49df94),
        (gb - 1, 0x49df94),
        (gb, 0xffd447),
        (5 * gb - 1, 0xffd447),
        (5 * gb, 0xff5366),
        (u64::MAX, 0xff5366),
    ] {
        assert_eq!(tray::indicator_color(bytes), color);
    }
}

#[test]
fn tray_indicator_preserves_icon_and_transparency() {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    unsafe {
        let mut token = 0;
        let mut init = GdiplusStartupInput::default();
        init.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &init, null_mut()), 0);
        let base = draw::app_icon(&App {
            id: "firefox".into(),
            ..Default::default()
        });
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 32, 32);
        let old = SelectObject(dc, bitmap);
        for rgb in [0x49df94, 0xffd447, 0xff5366] {
            let icon = draw::tray_icon(base, rgb, false);
            assert!(!icon.is_null());
            for background in [WHITENESS, BLACKNESS] {
                let render = |h| {
                    PatBlt(dc, 0, 0, 32, 32, background);
                    assert_ne!(DrawIconEx(dc, 0, 0, h, 32, 32, 0, null_mut(), DI_NORMAL), 0);
                    [(0, 0), (12, 14), (25, 24)].map(|(x, y)| GetPixel(dc, x, y))
                };
                let original = render(base);
                let marked = render(icon);
                assert_eq!(&marked[..2], &original[..2]);
                assert_eq!(marked[2].swap_bytes() >> 8, rgb);
            }
            DestroyIcon(icon);
        }
        let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null());
        for (white, fur) in [(false, 0xbeb9ff), (true, 0xffffff)] {
            for state in 0..3 {
                let id = draw::cat_base(white) + state;
                let cat = LoadImageW(module, id as _, IMAGE_ICON, 32, 32, 0);
                assert!(!cat.is_null());
                let icon = draw::tray_icon(cat, 0x49df94, white);
                assert_ne!(
                    DrawIconEx(dc, 0, 0, icon, 32, 32, 0, null_mut(), DI_NORMAL),
                    0
                );
                assert_eq!(GetPixel(dc, 12, 14).swap_bytes() >> 8, fur);
                assert_eq!(GetPixel(dc, 25, 24).swap_bytes() >> 8, 0x49df94);
                DestroyIcon(icon);
                DestroyIcon(cat);
            }
        }
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        DestroyIcon(base);
        GdiplusShutdown(token);
    }
}

#[test]
fn bell_swings_once_and_returns_to_rest() {
    use motion::{bell_angle, BELL_DURATION};
    assert_eq!(bell_angle(0.), 0.);
    assert_eq!(bell_angle(0.13), 15.);
    assert_eq!(bell_angle(0.35), -9.);
    assert_eq!(bell_angle(BELL_DURATION), 0.);
    assert_eq!(bell_angle(1.5), 0.);
    for (from, to) in [(0., 0.13), (0.13, 0.35), (0.35, BELL_DURATION)] {
        let mut last = bell_angle(from);
        for i in 1..=60 {
            let angle = bell_angle(from + (to - from) * i as f32 / 60.);
            assert!((angle - last).abs() < 0.7);
            assert!(if from == 0.13 {
                angle <= last
            } else {
                angle >= last
            });
            last = angle;
        }
    }
}

#[test]
fn navigation_and_folds_ease_to_the_exact_tray_bounds() {
    let work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1024,
    };
    let main = tray::panel_rect(work, 1124, view::WIDTH, view::MAIN_HEIGHT, 12);
    let list = tray::panel_rect(work, 1124, view::WIDTH, view::HEIGHT, 12);
    let expanded = tray::panel_rect(work, 1124, 440, 386, 12);
    for (from, to) in [
        (main, list),
        (list, expanded),
        (expanded, list),
        (list, main),
    ] {
        let mut last = 0.;
        for n in 0..=20 {
            let t = motion::ease(n as f32 / 20.);
            assert!(t >= last && t <= 1.);
            let rect = motion::between(from, to, t);
            assert_eq!(rect.bottom, work.bottom - 12);
            assert!((from.top.min(to.top)..=from.top.max(to.top)).contains(&rect.top));
            last = t;
        }
        let end = motion::between(from, to, motion::ease(1.2));
        assert_eq!((end.left, end.top, end.right), (to.left, to.top, to.right));
    }
}

#[test]
fn automatic_app_caches_keep_system_and_custom_choices_separate() {
    let p = fixture();
    let apps = ["chrome", "edge", "vscode", "gradle", "firefox"].map(|id| App {
        id: id.into(),
        ..Default::default()
    });
    let mut prefs = Prefs::default();
    let mut rules = rules(&p, &prefs, &apps);
    rules.push(Rule {
        id: "custom.test".into(),
        owner: "chrome".into(),
        kind: "custom".into(),
        ..Default::default()
    });
    let scan = scanner::Scan {
        stats: vec![
            scanner::Stat {
                bytes: 42,
                count: 1,
                ..Default::default()
            };
            rules.len()
        ],
        rules,
        manifests: vec![],
        excluded: Default::default(),
        complete: true,
    };
    let auto = scan.cleanup_ids(&prefs);
    assert_eq!(auto.len(), 9);
    for id in [
        "chrome.web",
        "chrome.gpu",
        "edge.code",
        "vscode.vsix",
        "gradle.build",
        "firefox.web",
    ] {
        assert!(auto.contains(id));
    }
    assert_eq!(scan.selected(&auto), (378, 9));
    prefs.selected = BTreeSet::from([
        "chrome.web".into(),
        "system.temp".into(),
        "system.shader".into(),
    ]);
    let ids = scan.cleanup_ids(&prefs);
    assert!(auto.is_subset(&ids));
    assert!(!ids.contains("system.crash") && !ids.contains("custom.test"));
    assert_eq!(scan.selected(&ids), (462, 11));
    prefs.selected.remove("system.temp");
    prefs.selected.insert("custom.test".into());
    let ids = scan.cleanup_ids(&prefs);
    assert!(ids.contains("custom.test") && !ids.contains("system.temp"));
    assert_eq!(scan.selected(&ids), (462, 11));
}

#[test]
fn panel_tracks_tray_and_grows_upward() {
    let work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1024,
    };
    let normal = tray::panel_rect(work, 1124, 440, 546, 12);
    let expanded = tray::panel_rect(work, 1124, 440, 665, 12);
    assert!((1188..=1216).contains(&((normal.left + normal.right) / 2)));
    assert_eq!(normal.bottom, 1012);
    assert_eq!(expanded.left, normal.left);
    assert_eq!(expanded.bottom, normal.bottom);
    assert_eq!(expanded.top, normal.top - 119);
}

#[test]
fn panel_respects_both_edges_on_a_scaled_secondary_display() {
    let work = RECT {
        left: -1280,
        top: -50,
        right: 0,
        bottom: 710,
    };
    for icon in [-1279, -1] {
        let panel = tray::panel_rect(work, icon, 660, 724, 18);
        assert!(panel.left >= work.left + 18 && panel.right <= work.right - 18);
        assert_eq!(panel.right - panel.left, 660);
        assert_eq!(panel.top, work.top + 18);
        assert_eq!(panel.bottom, work.bottom - 18);
    }
}

// These tests never invoke cleanup. Keep the small fixture for inspection.
fn fixture() -> Paths {
    let path = std::env::current_dir()
        .unwrap()
        .join("tmp")
        .join(format!("checks-{}", scanner::unique()));
    fs::create_dir_all(&path).unwrap();
    Paths::fixture(path)
}

#[test]
fn scoped_dxcache() {
    let root = Path::new(r"C:\Local\D3DSCache");
    assert!(allow(
        "shader",
        root,
        Path::new(r"C:\Local\D3DSCache\0123456789abcdef\item.dxcache")
    ));
    assert!(allow(
        "shader",
        root,
        Path::new(r"C:\Local\D3DSCache\item.DxCache")
    ));
    assert!(!allow(
        "shader",
        Path::new(r"C:\Local\NVIDIA\GLCache"),
        Path::new(r"C:\Local\NVIDIA\GLCache\item.dxcache")
    ));
    assert!(!allow(
        "temp",
        root,
        Path::new(r"C:\Local\D3DSCache\item.dxcache")
    ));
    assert!(!allow(
        "shader",
        root,
        Path::new(r"C:\Local\D3DSCache\backup.dxcache")
    ));
}
#[test]
fn firefox_needs_install_evidence() {
    let p = fixture();
    fs::create_dir_all(base(&p, "firefox").join(r"one\cache2\entries")).unwrap();
    let roaming = p.roaming.join(r"Mozilla\Firefox\Profiles\one");
    fs::create_dir_all(&roaming).unwrap();
    fs::write(roaming.join("prefs.js"), b"").unwrap();
    let detect = || discovery::detect(&p, &Prefs::default(), &AtomicBool::new(false));
    let (main, all) = detect();
    assert!(
        main.is_empty() && all.is_empty(),
        "profile alone appeared as an installation"
    );
    let folder = p.local.join(r"Mozilla Firefox");
    fs::create_dir_all(&folder).unwrap();
    fs::copy(std::env::current_exe().unwrap(), folder.join("firefox.exe")).unwrap();
    let (main, all) = detect();
    assert_eq!(main.iter().filter(|a| a.id == "firefox").count(), 1);
    assert_eq!(all.iter().filter(|a| a.id == "firefox").count(), 1);
    assert!(rules(&p, &Prefs::default(), &main)
        .iter()
        .any(|r| r.id == "firefox.web" && r.roots.len() == 1));
}
#[test]
fn separate_releases_are_distinct() {
    let mut list = vec![];
    for name in [
        "Editor 3.12 (64-bit)",
        "Editor 3.12.10 (64-bit)",
        "Editor 3.14 (64-bit)",
        "Editor 3.14.6 (64-bit)",
        "Tool 7 (x64)",
        "Tool 7.6.10.0-x64",
        "Tool 7-x64",
        "Client",
        "Client, версия 3.10.15.0",
    ] {
        discovery::add(
            &mut list,
            App {
                id: name.into(),
                name: name.into(),
                ..Default::default()
            },
        )
    }
    assert_eq!(list.len(), 4);
}
#[test]
fn duplicate_names_keep_usable_icon() {
    let mut list = vec![];
    for (name, exe) in [
        ("Blender", ""),
        ("Blender 5.3", r"C:\Blender\blender-launcher.exe"),
        ("BCUninstaller 6.2.0.0", ""),
        ("BCUninstaller", r"C:\BCUninstaller\BCUninstaller.exe"),
        (
            "Деинсталлировать BCUninstaller",
            r"C:\BCUninstaller\unins000.exe",
        ),
        ("NVIDIA App 11.0.9.603", ""),
        ("NVIDIA App", r"C:\NVIDIA\app.exe"),
        ("NVIDIA Control Panel", r"C:\NVIDIA\control.exe"),
    ] {
        discovery::add(
            &mut list,
            App {
                id: name.into(),
                name: name.into(),
                exe: exe.into(),
                icon: exe.into(),
            },
        );
    }
    assert_eq!(list.len(), 4);
    assert!(list
        .iter()
        .all(|a| !a.icon.is_empty() && !a.exe.as_os_str().is_empty()));
    assert!(list.iter().any(|a| a.name == "Blender 5.3"));
}
#[test]
fn fallback_icons_are_colored() {
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 32, 32);
        let old = SelectObject(dc, bitmap);
        for id in ["gradle", "firefox"] {
            let icon = draw::app_icon(&App {
                id: id.into(),
                ..Default::default()
            });
            assert!(!icon.is_null());
            PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
            assert_ne!(
                DrawIconEx(dc, 0, 0, icon, 32, 32, 0, null_mut(), DI_NORMAL),
                0
            );
            let mut color = 0;
            for x in 0..32 {
                for y in 0..32 {
                    let [r, g, b, _] = GetPixel(dc, x, y).to_le_bytes();
                    if r.max(g).max(b) - r.min(g).min(b) > 45 {
                        color += 1
                    }
                }
            }
            assert!(color > 160, "{id} has only {color} saturated pixels");
            DestroyIcon(icon);
        }
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
    }
}
