//! The Windows accent color palette, read with the documented WinRT API
//! UISettings.GetColorValue (https://learn.microsoft.com/uwp/api/windows.ui.viewmanagement.uisettings.getcolorvalue).
//! Order: dark3, dark2, dark1, accent, light1, light2, light3.

#[cfg(windows)]
pub fn palette() -> Option<Vec<String>> {
    use windows::UI::ViewManagement::{UIColorType, UISettings};
    let s = UISettings::new().ok()?;
    let kinds = [
        UIColorType::AccentDark3,
        UIColorType::AccentDark2,
        UIColorType::AccentDark1,
        UIColorType::Accent,
        UIColorType::AccentLight1,
        UIColorType::AccentLight2,
        UIColorType::AccentLight3,
    ];
    kinds
        .iter()
        .map(|k| s.GetColorValue(*k).ok().map(|c| format!("#{:02x}{:02x}{:02x}", c.R, c.G, c.B)))
        .collect()
}

#[cfg(target_os = "linux")]
pub fn palette() -> Option<Vec<String>> {
    // Query xdg-desktop-portal Settings for org.freedesktop.appearance accent-color (RGB floats 0..1).
    let out = std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.Read",
            "org.freedesktop.appearance",
            "accent-color",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let (r, g, b) = parse_portal_rgb(&text)?;
    Some(shades_from_rgb(r, g, b))
}

#[cfg(any(target_os = "linux", test))]
fn parse_portal_rgb(text: &str) -> Option<(f64, f64, f64)> {
    // Example output: `(<<(0.207843, 0.517647, 0.894118)>>,)`
    let start = text.rfind('(')?;
    let end = text[start..].find(')')? + start;
    let nums: Vec<f64> = text[start + 1..end]
        .split(',')
        .filter_map(|p| p.trim().parse::<f64>().ok())
        .collect();
    if nums.len() != 3 {
        return None;
    }
    Some((nums[0].clamp(0.0, 1.0), nums[1].clamp(0.0, 1.0), nums[2].clamp(0.0, 1.0)))
}

#[cfg(any(target_os = "linux", test))]
fn shades_from_rgb(r: f64, g: f64, b: f64) -> Vec<String> {
    let mix = |to: f64, amt: f64| -> String {
        let ch = |v: f64| ((v + (to - v) * amt).clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", ch(r), ch(g), ch(b))
    };
    // Order: dark3, dark2, dark1, accent, light1, light2, light3.
    vec![
        mix(0.0, 0.45),
        mix(0.0, 0.30),
        mix(0.0, 0.15),
        mix(0.0, 0.0),
        mix(1.0, 0.20),
        mix(1.0, 0.40),
        mix(1.0, 0.60),
    ]
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn palette() -> Option<Vec<String>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_portal_accent_and_builds_seven_shades() {
        let rgb = parse_portal_rgb("(<<(0.2, 0.5, 0.9)>>,)\n").unwrap();
        let pal = shades_from_rgb(rgb.0, rgb.1, rgb.2);
        assert_eq!(pal.len(), 7);
        assert_eq!(pal[3], "#3380e6");
        assert!(parse_portal_rgb("invalid").is_none());
    }
}
