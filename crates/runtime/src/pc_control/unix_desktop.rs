//! Captura de pantalla, captura diferencial y gestión de ventanas nativa para macOS y Linux.
//!
//! - **macOS**: usa `screencapture -x` (nativo del sistema) y `osascript` (System Events).
//! - **Linux**: usa `grim` (Wayland), `scrot`, `import` (ImageMagick) o `gnome-screenshot`
//!   y `wmctrl` / `xdotool` para listar y enfocar ventanas.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

use base64::Engine as _;
use image::ImageEncoder as _;

use super::diff::compute_rgb_diff_bbox;
use super::types::{ScreenCapture, ScreenDiffCapture, WindowInfo};

struct UnixPrevFrame {
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
    rgb: Vec<u8>,
}

static PREV_UNIX_FRAME: OnceLock<Mutex<Option<UnixPrevFrame>>> = OnceLock::new();

fn temp_png_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "cockpit-shot-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ))
}

fn capture_raw_unix(
    region: Option<(i32, i32, i32, i32)>,
) -> Result<(image::RgbImage, i32, i32, i32, i32), String> {
    let png = temp_png_path();
    let png_str = png.to_string_lossy().to_string();

    let captured = if cfg!(target_os = "macos") {
        let mut cmd = Command::new("screencapture");
        cmd.arg("-x").arg("-t").arg("png");
        if let Some((rx, ry, rw, rh)) = region
            && rw > 16
            && rh > 16
        {
            cmd.arg(format!("-R{rx},{ry},{rw},{rh}"));
        }
        cmd.arg(&png_str)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success() && png.is_file())
    } else {
        let region_geom = region
            .filter(|(_, _, w, h)| *w > 16 && *h > 16)
            .map(|(x, y, w, h)| format!("{x},{y} {w}x{h}"));
        let attempts: Vec<(&str, Vec<String>)> = vec![
            ("grim", match &region_geom {
                Some(g) => vec!["-g".into(), g.clone(), png_str.clone()],
                None => vec![png_str.clone()],
            }),
            ("scrot", vec!["-o".into(), png_str.clone()]),
            ("gnome-screenshot", vec!["-f".into(), png_str.clone()]),
            ("import", vec!["-window".into(), "root".into(), png_str.clone()]),
        ];
        attempts.into_iter().any(|(bin, args)| {
            Command::new(bin)
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success() && png.is_file())
        })
    };

    if !captured {
        let _ = std::fs::remove_file(&png);
        return Err(if cfg!(target_os = "macos") {
            "No se pudo capturar pantalla en macOS (revisa permisos de Grabación de Pantalla).".into()
        } else {
            "No se encontró herramienta de captura en Linux (`grim`, `scrot`, `gnome-screenshot` o `import`).".into()
        });
    }

    let opened = image::open(&png)
        .map(|im| im.to_rgb8())
        .map_err(|e| format!("Error decodificando captura PNG: {e}"));
    let _ = std::fs::remove_file(&png);
    let mut rgb_img = opened?;

    let (sx, sy) = match region {
        Some((rx, ry, rw, rh)) if rw > 16 && rh > 16 => {
            if !cfg!(target_os = "macos") && (rgb_img.width() as i32 > rw || rgb_img.height() as i32 > rh) {
                let cx = rx.max(0).min(rgb_img.width().saturating_sub(1) as i32) as u32;
                let cy = ry.max(0).min(rgb_img.height().saturating_sub(1) as i32) as u32;
                let cw = (rw as u32).min(rgb_img.width().saturating_sub(cx)).max(1);
                let ch = (rh as u32).min(rgb_img.height().saturating_sub(cy)).max(1);
                rgb_img = image::imageops::crop_imm(&rgb_img, cx, cy, cw, ch).to_image();
            }
            (rx, ry)
        }
        _ => (0, 0),
    };
    let sw = rgb_img.width() as i32;
    let sh = rgb_img.height() as i32;
    Ok((rgb_img, sx, sy, sw, sh))
}

fn encode_jpeg(
    raw_img: image::RgbImage,
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
    max_width: u32,
    jpeg_quality: u8,
) -> Result<ScreenCapture, String> {
    let target_w = max_width.clamp(240, 1920);
    let final_img = if raw_img.width() > target_w {
        let scaled_h = ((raw_img.height() as u64 * target_w as u64) / raw_img.width() as u64)
            .max(1) as u32;
        image::imageops::resize(
            &raw_img,
            target_w,
            scaled_h,
            image::imageops::FilterType::Triangle,
        )
    } else {
        raw_img
    };

    let mut jpg_bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
        &mut jpg_bytes,
        jpeg_quality.clamp(45, 92),
    );
    encoder
        .write_image(
            final_img.as_raw(),
            final_img.width(),
            final_img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| format!("JPEG encode failed: {e}"))?;

    Ok(ScreenCapture {
        base64_data: base64::engine::general_purpose::STANDARD.encode(jpg_bytes),
        mime_type: "image/jpeg".to_string(),
        screen_x: sx,
        screen_y: sy,
        screen_width: sw,
        screen_height: sh,
        image_width: final_img.width(),
        image_height: final_img.height(),
    })
}

/// Captura de pantalla en macOS/Linux comprimida a JPEG Base64.
pub(super) fn capture_screen(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenCapture, String> {
    crate::pc_overlay::begin_pc_action("Observando pantalla")?;
    let (raw_img, sx, sy, sw, sh) = capture_raw_unix(region)?;
    encode_jpeg(raw_img, sx, sy, sw, sh, max_width, jpeg_quality)
}

/// Captura diferencial en macOS/Linux reutilizando `compute_rgb_diff_bbox`.
pub(super) fn capture_screen_diff(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenDiffCapture, String> {
    crate::pc_overlay::begin_pc_action("Observando pantalla")?;
    let (raw_img, sx, sy, sw, sh) = capture_raw_unix(region)?;
    let curr_rgb = raw_img.as_raw().clone();
    let store = PREV_UNIX_FRAME.get_or_init(|| Mutex::new(None));
    let diff_info = store.lock().ok().and_then(|guard| {
        let prev = guard.as_ref()?;
        if prev.sx == sx && prev.sy == sy && prev.sw == sw && prev.sh == sh {
            compute_rgb_diff_bbox(&prev.rgb, &curr_rgb, sw as u32, sh as u32, 18)
        } else {
            None
        }
    });
    if let Ok(mut guard) = store.lock() {
        *guard = Some(UnixPrevFrame { sx, sy, sw, sh, rgb: curr_rgb });
    }
    if let Some((bx, by, bw, bh, changed_pct)) = diff_info {
        if changed_pct < 0.15 {
            return Ok(ScreenDiffCapture::Unchanged { changed_pct });
        }
        let area_ratio = ((bw as u64) * (bh as u64)) as f64
            / ((sw.max(1) as u64) * (sh.max(1) as u64)) as f64;
        if area_ratio < 0.65 && bw >= 32 && bh >= 32 {
            let cropped = image::imageops::crop_imm(&raw_img, bx, by, bw, bh).to_image();
            let cap = encode_jpeg(cropped, sx + bx as i32, sy + by as i32, bw as i32, bh as i32, max_width, jpeg_quality)?;
            return Ok(ScreenDiffCapture::Changed { capture: cap, changed_pct, cropped_diff: true });
        }
        let cap = encode_jpeg(raw_img, sx, sy, sw, sh, max_width, jpeg_quality)?;
        return Ok(ScreenDiffCapture::Changed { capture: cap, changed_pct, cropped_diff: false });
    }
    let cap = encode_jpeg(raw_img, sx, sy, sw, sh, max_width, jpeg_quality)?;
    Ok(ScreenDiffCapture::Changed { capture: cap, changed_pct: 100.0, cropped_diff: false })
}

/// Lista ventanas visibles en macOS (`osascript`) o Linux (`wmctrl -lG`).
pub(super) fn list_windows() -> Vec<WindowInfo> {
    if cfg!(target_os = "macos") {
        let script = r#"tell application "System Events" to get name of every application process whose visible is true"#;
        let Ok(out) = Command::new("osascript").args(["-e", script]).output() else {
            return Vec::new();
        };
        let txt = String::from_utf8_lossy(&out.stdout);
        return txt
            .split(',')
            .enumerate()
            .filter_map(|(ix, raw)| {
                let title = raw.trim().to_string();
                if title.is_empty() || title.eq_ignore_ascii_case("Cockpit") {
                    return None;
                }
                Some(WindowInfo {
                    hwnd: ix + 1,
                    title,
                    x: 0,
                    y: 0,
                    width: 1440,
                    height: 900,
                    minimized: false,
                    active: ix == 0,
                })
            })
            .collect();
    }

    let Ok(out) = Command::new("wmctrl").arg("-lG").output() else {
        return Vec::new();
    };
    let mut windows = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 8 {
            continue;
        }
        let hwnd = usize::from_str_radix(parts[0].trim_start_matches("0x"), 16).unwrap_or(0);
        let x = parts[2].parse::<i32>().unwrap_or(0);
        let y = parts[3].parse::<i32>().unwrap_or(0);
        let width = parts[4].parse::<i32>().unwrap_or(0);
        let height = parts[5].parse::<i32>().unwrap_or(0);
        let title = parts[7..].join(" ");
        if title.is_empty() || title.contains("Cockpit") {
            continue;
        }
        windows.push(WindowInfo {
            hwnd,
            title,
            x,
            y,
            width,
            height,
            minimized: false,
            active: false,
        });
    }
    windows
}

/// Enfoca la primera ventana/aplicación que coincida con `query` en macOS o Linux.
pub(super) fn focus_window(query: &str) -> Result<String, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("La consulta de ventana no puede estar vacía.".into());
    }
    if cfg!(target_os = "macos") {
        let safe = q.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!("tell application \"{safe}\" to activate");
        let status = Command::new("osascript")
            .args(["-e", &script])
            .status()
            .map_err(|e| format!("Error ejecutando osascript: {e}"))?;
        if status.success() {
            return Ok(q.to_string());
        }
        return Err(format!("No se pudo activar la aplicación `{q}` en macOS."));
    }

    if Command::new("wmctrl")
        .args(["-a", q])
        .status()
        .is_ok_and(|s| s.success())
    {
        return Ok(q.to_string());
    }
    if Command::new("xdotool")
        .args(["search", "--name", q, "windowactivate"])
        .status()
        .is_ok_and(|s| s.success())
    {
        return Ok(q.to_string());
    }
    Err(format!("No se pudo enfocar `{q}` (instala `wmctrl` o `xdotool` en Linux)."))
}
