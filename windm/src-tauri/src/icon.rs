//! File-type icons, as Windows shows them: the icon of the app that opens the
//! file type (e.g. VLC for .mp4 when VLC is the default), or a program's own
//! icon for .exe / .lnk / .ico files that exist.
//! Windows API: SHGetFileInfoW (shell32) — https://learn.microsoft.com/windows/win32/api/shellapi/nf-shellapi-shgetfileinfow
//! The icon is turned into a PNG data URL for the WebView.

/// PNG data URL for `path` (a full path or just a file name). `None` on other
/// systems or when Windows has no icon.
pub fn data_url(path: &str) -> Option<String> {
    use base64::Engine as _;
    let png = png_for(path)?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

#[cfg(target_os = "linux")]
fn png_for(path: &str) -> Option<Vec<u8>> {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::{Mutex, OnceLock};

    let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext.is_empty() {
        return None;
    }
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Vec<u8>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&ext) {
            return hit.clone();
        }
    }
    let found = lookup_linux_mime_icon(&ext);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(ext, found.clone());
    }
    found
}

#[cfg(target_os = "linux")]
fn lookup_linux_mime_icon(ext: &str) -> Option<Vec<u8>> {
    use std::path::PathBuf;
    // Fast lookup in /usr/share/mime/globs2 (format: "weight:mime/type:*.ext")
    let mime = std::fs::read_to_string("/usr/share/mime/globs2")
        .ok()
        .and_then(|text| {
            let needle = format!(":*.{ext}");
            text.lines()
                .find(|l| l.ends_with(&needle))
                .and_then(|l| l.split(':').nth(1).map(str::to_string))
        })?;
    let slug = mime.replace('/', "-");
    let major = mime.split('/').next().unwrap_or("application");
    let candidates = [slug.clone(), format!("gnome-mime-{slug}"), format!("{major}-x-generic"), "text-x-generic".to_string()];

    // Check active GTK/Cinnamon icon theme first, then common fallback themes.
    let mut themes: Vec<String> = Vec::new();
    for (schema, key) in [("org.cinnamon.desktop.interface", "icon-theme"), ("org.gnome.desktop.interface", "icon-theme")] {
        if let Ok(out) = std::process::Command::new("gsettings").args(["get", schema, key]).output() {
            if out.status.success() {
                let name = String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string();
                if !name.is_empty() && !themes.contains(&name) {
                    themes.push(name);
                }
            }
        }
    }
    for t in ["Mint-Y", "Papirus", "Adwaita", "Yaru", "breeze", "hicolor"] {
        if !themes.iter().any(|x| x == t) {
            themes.push(t.to_string());
        }
    }
    let bases: Vec<PathBuf> = [
        dirs::home_dir().map(|h| h.join(".local/share/icons")),
        Some(PathBuf::from("/usr/share/icons")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let sizes = ["32x32/mimetypes", "48x48/mimetypes", "32x32/mimes", "48x48/mimes", "mimetypes/32", "mimetypes/48"];
    for theme in &themes {
        for base in &bases {
            for size in &sizes {
                for name in &candidates {
                    let p = base.join(theme).join(size).join(format!("{name}.png"));
                    if p.is_file() {
                        if let Ok(bytes) = std::fs::read(&p) {
                            return Some(bytes);
                        }
                    }
                }
            }
        }
    }
    None
}

#[cfg(not(any(windows, target_os = "linux")))]
fn png_for(_path: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
fn png_for(path: &str) -> Option<Vec<u8>> {
    use std::path::Path;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES};
    use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let p = Path::new(path);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    // Programs and shortcuts have their own icon; everything else uses the file type's icon.
    let own = matches!(ext.as_str(), "exe" | "lnk" | "ico") && p.is_file();
    let query = if own {
        path.to_string()
    } else if ext.is_empty() {
        "file".to_string()
    } else {
        format!("file.{ext}")
    };
    let wide: Vec<u16> = query.encode_utf16().chain(Some(0)).collect();
    let mut flags = SHGFI_ICON | SHGFI_LARGEICON;
    if !own {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }
    let mut info = SHFILEINFOW::default();
    unsafe {
        // SHGetFileInfoW needs COM on the calling thread when it returns icons.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let ok = SHGetFileInfoW(PCWSTR(wide.as_ptr()), FILE_ATTRIBUTE_NORMAL, Some(&mut info), std::mem::size_of::<SHFILEINFOW>() as u32, flags);
        if ok == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let out = hicon_png(info.hIcon);
        let _ = DestroyIcon(info.hIcon);
        out
    }
}

#[cfg(windows)]
unsafe fn hicon_png(icon: windows::Win32::UI::WindowsAndMessaging::HICON) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    let mut ii = ICONINFO::default();
    unsafe { GetIconInfo(icon, &mut ii) }.ok()?;
    let (color, mask) = (ii.hbmColor, ii.hbmMask);

    let read = |bm: HBITMAP, w: i32, h: i32| -> Option<Vec<u8>> {
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // top-down rows
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;
        let mut px = vec![0u8; (w * h * 4) as usize];
        unsafe {
            let dc = GetDC(None);
            let lines = GetDIBits(dc, bm, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            (lines > 0).then_some(px)
        }
    };

    let result = (|| {
        if color.is_invalid() {
            return None;
        }
        let mut bm = BITMAP::default();
        let got = unsafe { GetObjectW(color.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut BITMAP as *mut _)) };
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            return None;
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        let mut px = read(color, w, h)?;
        // Old-style icons have no alpha: take transparency from the mask.
        if px.chunks(4).all(|c| c[3] == 0) {
            if let Some(m) = (!mask.is_invalid()).then(|| read(mask, w, h)).flatten() {
                for (c, k) in px.chunks_mut(4).zip(m.chunks(4)) {
                    c[3] = if k[0] == 0 { 255 } else { 0 };
                }
            } else {
                px.chunks_mut(4).for_each(|c| c[3] = 255);
            }
        }
        px.chunks_mut(4).for_each(|c| c.swap(0, 2)); // BGRA → RGBA
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().ok()?;
            wr.write_image_data(&px).ok()?;
        }
        Some(out)
    })();

    unsafe {
        if !color.is_invalid() {
            let _ = DeleteObject(color.into());
        }
        if !mask.is_invalid() {
            let _ = DeleteObject(mask.into());
        }
    }
    result
}
