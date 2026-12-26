//! One-shot packaging check. Uses the real detector, scanner and UI renderer.
//! No tray registration, settings persistence, user input, startup or cleanup.
use super::*;
use serde_json::json;
use windows_sys::Win32::Graphics::GdiPlus as gp;

unsafe fn capture(ui: &mut ui::Ui, name: &str) -> io::Result<()> {
    let dc = GetDC(null_mut());
    let mut canvas = draw::Canvas::new(dc, view::WIDTH, ui.panel_height(), 1.);
    ReleaseDC(null_mut(), dc);
    ui.paint(&mut canvas);
    let mut count = 0;
    let mut len = 0;
    gp::GdipGetImageEncodersSize(&mut count, &mut len);
    let mut codecs = vec![
        gp::ImageCodecInfo::default();
        (len as usize).div_ceil(size_of::<gp::ImageCodecInfo>())
    ];
    if gp::GdipGetImageEncoders(count, len, codecs.as_mut_ptr()) != 0 {
        return Err(io::Error::other("codecs"));
    }

    let codec = codecs
        .iter()
        .take(count as usize)
        .find(|c| {
            !c.MimeType.is_null()
                && windows::core::PCWSTR(c.MimeType)
                    .to_string()
                    .ok()
                    .as_deref()
                    == Some("image/png")
        })
        .ok_or_else(|| io::Error::other("png"))?;
    let mut image = null_mut();
    let dest = ui.path.dir.join(name);
    if gp::GdipCreateBitmapFromHBITMAP(canvas.bmp, null_mut(), &mut image) != 0 {
        return Err(io::Error::other("bitmap"));
    }
    let status = gp::GdipSaveImageToFile(image as _, wide(dest).as_ptr(), &codec.Clsid, null());
    gp::GdipDisposeImage(image as _);
    if status != 0 {
        return Err(io::Error::other("png"));
    }
    Ok(())
}
pub unsafe fn run(ui: &mut ui::Ui) -> io::Result<()> {
    let (main, all) = discovery::detect(&ui.path, &ui.pref, &ui.cancel);
    let scan = scanner::run(
        &ui.path,
        rules(&ui.path, &ui.pref, &main),
        &ui.cancel,
        None,
        &ui.pref.disabled_logs,
    )?;
    let results = scan
        .rules
        .iter()
        .zip(&scan.stats)
        .map(|(r, s)| {
            json!({
                "id":r.id,"bytes":s.bytes,"files":s.count,"status":s.status
            })
        })
        .collect::<Vec<_>>();
    ui.apps = main;
    ui.all = all;
    ui.scan = Some(scan);
    ui.sort();
    capture(ui, "settings.png")?;
    ui.page = ui::Page::Apps;
    capture(ui, "caches.png")?;
    ui.scroll = 0;
    ui.page = ui::Page::Installed;
    loop {
        capture(ui, &format!("apps-{:03}.png", ui.scroll))?;
        if ui.scroll == ui.limit {
            break;
        }
        ui.scroll = (ui.scroll + (view::HEIGHT - 125) / 41).min(ui.limit);
    }
    let report = json!({
        "main":ui.apps.iter().map(|a|&a.name).collect::<Vec<_>>(),
        "installed":ui.all.iter().map(|a|&a.name).collect::<Vec<_>>(),
        "categories":results,"selected":ui.total().0
    });
    let mut file = File::create_new(ui.path.dir.join("report.json"))?;
    serde_json::to_writer_pretty(&mut file, &report)?;
    Ok(())
}
