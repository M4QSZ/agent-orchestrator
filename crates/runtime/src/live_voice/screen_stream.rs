//! Visión de pantalla adaptativa (diff-gated) con máscara local de privacidad para Live Voice.
//!
//! - Solo emite un frame JPEG cuando la pantalla cambia (`>= 0.5%`) o cuando se fuerza tras una acción.
//! - Enmascara localmente (rectángulo negro) ventanas sensibles (password managers, incógnito, bancos)
//!   antes de enviar cualquier píxel al modelo.
//! - Mantiene cada frame bajo `MAX_LIVE_JPEG_BYTES` (~46 KiB) para compatibilidad WS y DataChannel.

use std::sync::{Mutex, OnceLock};

use base64::Engine as _;
use image::ImageEncoder as _;

use crate::pc_control::{self, ScreenCapture, ScreenDiffCapture};

pub const MAX_LIVE_JPEG_BYTES: usize = 46 * 1024;
const MIN_DIFF_PCT_TO_SEND: f32 = 0.5;

static CUSTOM_BLACKOUT_APPS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

/// Actualiza la lista de apps/ventanas personalizadas que el usuario desea enmascarar en negro
/// antes de enviar cualquier frame de pantalla al modelo (estilo Open-Skydive).
pub fn set_custom_blackout_apps(apps: Vec<String>) {
    let cleaned: Vec<String> = apps
        .into_iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let lock = CUSTOM_BLACKOUT_APPS.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut g) = lock.lock() {
        *g = cleaned;
    }
}

/// Devuelve la lista actual de filtros de privacidad personalizados.
pub fn custom_blackout_apps() -> Vec<String> {
    CUSTOM_BLACKOUT_APPS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

/// Devuelve `true` si el título de una ventana coincide con la lista base sensible
/// o con alguna regla personalizada del usuario.
pub fn is_sensitive_window_title_with_custom(title: &str, custom: &[String]) -> bool {
    let low = title.trim().to_lowercase();
    if low.is_empty() {
        return false;
    }
    const BUILTIN: &[&str] = &[
        "1password",
        "bitwarden",
        "keepass",
        "keychain access",
        "acceso a llaveros",
        "lastpass",
        "dashlane",
        "proton pass",
        "enpass",
        "nordpass",
        "incognito",
        "inprivate",
        "private browsing",
        "navegación privada",
        "navegacion privada",
        "ventana privada",
        "password manager",
        "gestor de contraseñas",
        "gestor de contrasenas",
    ];
    if BUILTIN.iter().any(|kw| low.contains(kw)) {
        return true;
    }
    custom
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .any(|kw| low.contains(&kw))
}

/// Devuelve `true` si el título de una ventana corresponde a un gestor de contraseñas,
/// navegación privada, ventana bancaria o app excluida por el usuario.
pub fn is_sensitive_window_title(title: &str) -> bool {
    let custom = custom_blackout_apps();
    is_sensitive_window_title_with_custom(title, &custom)
}

/// Pinta rectángulos negros sólidos sobre las ventanas sensibles en un buffer RGB8 escalado.
pub fn mask_sensitive_rects_in_rgb(
    rgb: &mut [u8],
    img_w: u32,
    img_h: u32,
    scr_x: i32,
    scr_y: i32,
    scr_w: i32,
    scr_h: i32,
    sensitive_rects: &[[i32; 4]],
) -> usize {
    if img_w == 0 || img_h == 0 || scr_w <= 0 || scr_h <= 0 || sensitive_rects.is_empty() {
        return 0;
    }
    let sx_scale = img_w as f64 / scr_w as f64;
    let sy_scale = img_h as f64 / scr_h as f64;
    let mut masked_count = 0usize;

    for &[rx, ry, rw, rh] in sensitive_rects {
        if rw <= 0 || rh <= 0 {
            continue;
        }
        let x0 = (((rx - scr_x) as f64) * sx_scale).floor().max(0.0) as u32;
        let y0 = (((ry - scr_y) as f64) * sy_scale).floor().max(0.0) as u32;
        let x1 = (((rx + rw - scr_x) as f64) * sx_scale).ceil().clamp(0.0, img_w as f64) as u32;
        let y1 = (((ry + rh - scr_y) as f64) * sy_scale).ceil().clamp(0.0, img_h as f64) as u32;
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        masked_count += 1;
        for y in y0..y1 {
            let row = (y as usize) * (img_w as usize) * 3;
            let start = row + (x0 as usize) * 3;
            let end = (row + (x1 as usize) * 3).min(rgb.len());
            if start < end {
                rgb[start..end].fill(0);
            }
        }
    }
    masked_count
}

fn collect_sensitive_window_rects() -> Vec<[i32; 4]> {
    pc_control::list_windows()
        .into_iter()
        .filter(|w| !w.minimized && w.width > 8 && w.height > 8 && is_sensitive_window_title(&w.title))
        .map(|w| [w.x, w.y, w.width, w.height])
        .collect()
}

fn sanitize_and_fit_jpeg(cap: &ScreenCapture, sensitive_rects: &[[i32; 4]]) -> Result<Vec<u8>, String> {
    let raw_bytes = base64::engine::general_purpose::STANDARD
        .decode(&cap.base64_data)
        .map_err(|e| format!("JPEG base64 decode failed: {e}"))?;

    if sensitive_rects.is_empty() && raw_bytes.len() <= MAX_LIVE_JPEG_BYTES {
        return Ok(raw_bytes);
    }

    let mut img = image::load_from_memory(&raw_bytes)
        .map(|im| im.to_rgb8())
        .map_err(|e| format!("JPEG decode failed: {e}"))?;
    let (w, h) = (img.width(), img.height());
    if !sensitive_rects.is_empty() {
        mask_sensitive_rects_in_rgb(
            img.as_mut(),
            w,
            h,
            cap.screen_x,
            cap.screen_y,
            cap.screen_width,
            cap.screen_height,
            sensitive_rects,
        );
    }

    for quality in [62u8, 50u8, 40u8, 32u8] {
        let mut out = Vec::new();
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        enc.write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgb8)
            .map_err(|e| format!("JPEG re-encode failed: {e}"))?;
        if out.len() <= MAX_LIVE_JPEG_BYTES || quality == 32 {
            return Ok(out);
        }
    }
    Ok(raw_bytes)
}

/// Captura un frame de visión en vivo si la pantalla cambió (`>= 0.5%`) o si `force == true`.
/// En macOS sin permiso de Grabación de Pantalla devuelve `Ok(None)` limpiamente sin molestar al usuario.
pub fn capture_adaptive_live_frame(force: bool) -> Result<Option<Vec<u8>>, String> {
    if !pc_control::is_screen_capture_granted() {
        return Ok(None);
    }
    let sensitive = collect_sensitive_window_rects();
    if force {
        let cap = pc_control::capture_screen_opt_quiet(1024, 58, None)?;
        return Ok(Some(sanitize_and_fit_jpeg(&cap, &sensitive)?));
    }
    match pc_control::capture_screen_diff_quiet(1024, 58, None)? {
        ScreenDiffCapture::Unchanged { .. } => Ok(None),
        ScreenDiffCapture::Changed { changed_pct, .. } if changed_pct < MIN_DIFF_PCT_TO_SEND => {
            Ok(None)
        }
        ScreenDiffCapture::Changed { capture, .. } => {
            Ok(Some(sanitize_and_fit_jpeg(&capture, &sensitive)?))
        }
    }
}
