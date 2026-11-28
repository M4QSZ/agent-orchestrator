//! Constantes SVG integradas, controles de ventana multiplataforma y sombras GPUI.

use super::*;

pub(in crate::app) const COCKPIT_LOGO_SVG: &[u8] = include_bytes!("../../assets/cockpit-mark.svg");
pub(in crate::app) const SIDEBAR_FOLDER_CLOSED_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path d="M2 4.5C2 3.67 2.67 3 3.5 3H6.1c.38 0 .74.16.99.44l.72.82c.25.28.61.44.99.44H12.5c.83 0 1.5.67 1.5 1.5v5.3c0 .83-.67 1.5-1.5 1.5h-9C2.67 13 2 12.33 2 11.5v-7Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/></svg>"#;
pub(in crate::app) const SIDEBAR_FOLDER_OPEN_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path d="M2 11.5V4.5C2 3.67 2.67 3 3.5 3H6c.38 0 .74.16.99.44l.66.76c.25.28.61.44.99.44H12c.83 0 1.5.67 1.5 1.5V7" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/><path d="M2.2 12.2 3.3 7.9c.16-.54.65-.9 1.22-.9h9.15c.78 0 1.35.72 1.17 1.48l-.84 3.55c-.14.57-.65.97-1.24.97H3.35c-.76 0-1.34-.72-1.15-1.45Z" fill="currentColor" fill-opacity="0.06" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/></svg>"#;
pub(in crate::app) const PANEL_LEFT_OPEN_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path d="M3.5 2.5H6V13.5H3.5C2.67 13.5 2 12.83 2 12V4C2 3.17 2.67 2.5 3.5 2.5Z" fill="currentColor" fill-opacity="0.26"/><rect x="2" y="2.5" width="12" height="11" rx="2.4" stroke="currentColor" stroke-width="1.35"/><path d="M6 2.5V13.5" stroke="currentColor" stroke-width="1.35"/></svg>"#;
pub(in crate::app) const PANEL_LEFT_CLOSED_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><rect x="2" y="2.5" width="12" height="11" rx="2.4" stroke="currentColor" stroke-width="1.35"/><path d="M6 2.5V13.5" stroke="currentColor" stroke-width="1.35"/></svg>"#;
pub(in crate::app) const PANEL_RIGHT_OPEN_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path d="M10 2.5H12.5C13.33 2.5 14 3.17 14 4V12C14 12.83 13.33 13.5 12.5 13.5H10V2.5Z" fill="currentColor" fill-opacity="0.26"/><rect x="2" y="2.5" width="12" height="11" rx="2.4" stroke="currentColor" stroke-width="1.35"/><path d="M10 2.5V13.5" stroke="currentColor" stroke-width="1.35"/></svg>"#;
pub(in crate::app) const PANEL_RIGHT_CLOSED_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><rect x="2" y="2.5" width="12" height="11" rx="2.4" stroke="currentColor" stroke-width="1.35"/><path d="M10 2.5V13.5" stroke="currentColor" stroke-width="1.35"/></svg>"#;
pub(in crate::app) const STEER_TOOL_KEY: &str = "__steer__";

/// Parses GTK / GNOME `button-layout` or `gtk-decoration-layout` strings
/// (e.g. `'close,minimize,maximize:'` -> `true`, `':minimize,maximize,close'` -> `false`).
pub(in crate::app) fn parse_gtk_button_layout(raw: &str) -> Option<bool> {
    let cleaned = raw.trim().trim_matches(|c| c == '\'' || c == '"');
    let (left, _) = cleaned.split_once(':')?;
    Some(left.to_ascii_lowercase().contains("close"))
}

/// Parses KDE Plasma `kwinrc` contents for `ButtonsOnLeft=` containing `'X'` (Close).
pub(in crate::app) fn parse_kwin_buttons_on_left(kwinrc: &str) -> Option<bool> {
    for line in kwinrc.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case("ButtonsOnLeft")
        {
            return Some(v.trim().contains('X'));
        }
    }
    None
}

/// Parses XFWM4 `xfwm4.xml` `button_layout` property (e.g. `CMH|O` -> close `'C'` left of `'|'`).
pub(in crate::app) fn parse_xfwm_button_layout(xml: &str) -> Option<bool> {
    let (_, after_name) = xml.split_once("name=\"button_layout\"")?;
    let (_, val_start) = after_name.split_once("value=\"")?;
    let (val, _) = val_start.split_once('"')?;
    let (left, _) = val.split_once('|')?;
    Some(left.contains('C'))
}

#[cfg(target_os = "linux")]
pub(in crate::app) fn linux_wm_buttons_on_left() -> bool {
    for schema in [
        "org.gnome.desktop.wm.preferences",
        "org.cinnamon.desktop.wm.preferences",
        "org.mate.Marco.general",
    ] {
        if let Ok(out) = std::process::Command::new("gsettings")
            .args(["get", schema, "button-layout"])
            .output()
            && out.status.success()
            && let Ok(txt) = std::str::from_utf8(&out.stdout)
            && let Some(left) = parse_gtk_button_layout(txt)
        {
            return left;
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let home_p = std::path::PathBuf::from(home);
        for rel in [".config/gtk-4.0/settings.ini", ".config/gtk-3.0/settings.ini"] {
            if let Ok(raw) = std::fs::read_to_string(home_p.join(rel)) {
                for line in raw.lines() {
                    if let Some((k, v)) = line.trim().split_once('=')
                        && k.trim().eq_ignore_ascii_case("gtk-decoration-layout")
                        && let Some(left) = parse_gtk_button_layout(v)
                    {
                        return left;
                    }
                }
            }
        }
        if let Ok(raw) = std::fs::read_to_string(home_p.join(".config/kwinrc"))
            && let Some(left) = parse_kwin_buttons_on_left(&raw)
        {
            return left;
        }
        if let Ok(raw) =
            std::fs::read_to_string(home_p.join(".config/xfce4/xfconf/xfce-perchannel-xml/xfwm4.xml"))
            && let Some(left) = parse_xfwm_button_layout(&raw)
        {
            return left;
        }
    }
    false
}

/// Returns `true` when window controls sit on the top-left (macOS traffic lights,
/// macOS-themed Linux desktops with left close button, or `COCKPIT_MACOS_TITLEBAR=1`).
pub(in crate::app) fn prefers_left_window_controls() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        if let Ok(raw) = std::env::var("COCKPIT_MACOS_TITLEBAR") {
            let v = raw.trim().to_ascii_lowercase();
            if matches!(v.as_str(), "1" | "true" | "yes" | "on") {
                return true;
            }
            if matches!(v.as_str(), "0" | "false" | "no" | "off") {
                return false;
            }
        }
        if cfg!(target_os = "macos") {
            return true;
        }
        #[cfg(target_os = "linux")]
        {
            linux_wm_buttons_on_left()
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (parse_gtk_button_layout, parse_kwin_buttons_on_left, parse_xfwm_button_layout);
            false
        }
    })
}

/// Unified soft layered drop shadow for floating cards, modals and menus.
pub(in crate::app) fn floating_card_shadow(is_dark: bool, deep: bool) -> Vec<gpui::BoxShadow> {
    let primary_alpha = match (is_dark, deep) {
        (true, true) => 0.62,
        (true, false) => 0.48,
        (false, true) => 0.18,
        (false, false) => 0.12,
    };
    let contact_alpha = match (is_dark, deep) {
        (true, true) => 0.38,
        (true, false) => 0.30,
        (false, true) => 0.10,
        (false, false) => 0.07,
    };
    let y1 = if deep { px(20.) } else { px(12.) };
    let blur1 = if deep { px(28.) } else { px(16.) };
    vec![
        gpui::BoxShadow::new(px(0.), y1, gpui::hsla(0., 0., 0., primary_alpha))
            .blur_radius(blur1)
            .spread_radius(px(-3.)),
        gpui::BoxShadow::new(px(0.), px(3.), gpui::hsla(0., 0., 0., contact_alpha))
            .blur_radius(px(6.))
            .spread_radius(px(-1.)),
    ]
}

/// Soft ambient shadow for the docked upper tray attached flush to the composer.
pub(in crate::app) fn docked_tray_shadow(is_dark: bool) -> Vec<gpui::BoxShadow> {
    let alpha = if is_dark { 0.34 } else { 0.09 };
    vec![
        gpui::BoxShadow::new(px(0.), px(-4.), gpui::hsla(0., 0., 0., alpha))
            .blur_radius(px(16.))
            .spread_radius(px(-3.)),
    ]
}

/// Subtle elevation shadow for user message bubbles (calmer than floating chrome).
pub(in crate::app) fn user_bubble_shadow(is_dark: bool) -> Vec<gpui::BoxShadow> {
    let (primary_a, contact_a) = if is_dark { (0.36, 0.22) } else { (0.09, 0.05) };
    vec![
        gpui::BoxShadow::new(px(0.), px(8.), gpui::hsla(0., 0., 0., primary_a))
            .blur_radius(px(18.))
            .spread_radius(px(-3.)),
        gpui::BoxShadow::new(px(0.), px(2.), gpui::hsla(0., 0., 0., contact_a))
            .blur_radius(px(5.))
            .spread_radius(px(-1.)),
    ]
}
