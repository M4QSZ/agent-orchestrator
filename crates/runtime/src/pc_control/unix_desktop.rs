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
use super::types::{
    MouseAction, ScreenCapture, ScreenDiffCapture, UiControlNode, UiTreeSnapshot, WindowInfo,
};

struct UnixPrevFrame {
    sx: i32,
    sy: i32,
    img_w: u32,
    img_h: u32,
    rgb: Vec<u8>,
}

static PREV_UNIX_FRAME: OnceLock<Mutex<Option<UnixPrevFrame>>> = OnceLock::new();

#[cfg(target_os = "macos")]
pub(crate) fn macos_preflight_screen_capture() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
    }
    unsafe { CGPreflightScreenCaptureAccess() }
}

#[cfg(target_os = "macos")]
fn require_screen_capture(granted: bool) -> Result<(), String> {
    if granted {
        return Ok(());
    }
    Err("macOS aún no permite capturar la pantalla. Usa pc_ui_tree sin reintentar pc_screenshot. Para habilitarlo, ve a Ajustes del Sistema > Privacidad y seguridad > Grabación de pantalla y audio del sistema. Activa Cockpit en la lista superior o añádelo con + si falta. El permiso de solo audio no incluye la pantalla.".into())
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn missing_screen_access_explains_audio_only_and_keeps_ax_available() {
    let message = require_screen_capture(false).unwrap_err();
    assert!(message.contains("solo audio") && message.contains("pc_ui_tree"));
    assert!(require_screen_capture(true).is_ok());
}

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
    // Recheck on each request so a new grant takes effect without caching a
    // denial. Never start screencapture or create a file before consent.
    #[cfg(target_os = "macos")]
    require_screen_capture(macos_preflight_screen_capture())?;

    let png = temp_png_path();
    let png_str = png.to_string_lossy().to_string();

    let mut macos_stderr = String::new();
    let captured = if cfg!(target_os = "macos") {
        let mut cmd = Command::new("screencapture");
        cmd.arg("-x").arg("-t").arg("png");
        if let Some((rx, ry, rw, rh)) = region
            && rw > 16
            && rh > 16
        {
            cmd.arg(format!("-R{rx},{ry},{rw},{rh}"));
        }
        match cmd
            .arg(&png_str)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
        {
            Ok(out) => {
                macos_stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                out.status.success() && png.is_file()
            }
            Err(e) => {
                macos_stderr = e.to_string();
                false
            }
        }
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
        #[cfg(target_os = "macos")]
        {
            let detail = if macos_stderr.is_empty() {
                String::new()
            } else {
                format!(" ({macos_stderr})")
            };
            return Err(format!(
                "No se pudo capturar pantalla en macOS{detail}. Verifica que la región esté dentro de una pantalla activa o usa pc_ui_tree."
            ));
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = macos_stderr;
            return Err(
                "No se encontró herramienta de captura en Linux (`grim`, `scrot`, `gnome-screenshot` o `import`).".into(),
            );
        }
    }

    let opened = image::open(&png)
        .map(|im| im.to_rgb8())
        .map_err(|e| format!("Error decodificando captura PNG: {e}"));
    let _ = std::fs::remove_file(&png);
    let mut rgb_img = opened?;

    let (sx, sy, sw, sh) = match region {
        Some((rx, ry, rw, rh)) if rw > 16 && rh > 16 => {
            if !cfg!(target_os = "macos")
                && (rgb_img.width() as i32 > rw || rgb_img.height() as i32 > rh)
            {
                let cx = rx.max(0).min(rgb_img.width().saturating_sub(1) as i32) as u32;
                let cy = ry.max(0).min(rgb_img.height().saturating_sub(1) as i32) as u32;
                let cw = (rw as u32).min(rgb_img.width().saturating_sub(cx)).max(1);
                let ch = (rh as u32).min(rgb_img.height().saturating_sub(cy)).max(1);
                rgb_img = image::imageops::crop_imm(&rgb_img, cx, cy, cw, ch).to_image();
            }
            if cfg!(target_os = "macos") {
                (rx, ry, rw, rh)
            } else {
                (rx, ry, rgb_img.width() as i32, rgb_img.height() as i32)
            }
        }
        _ => {
            if cfg!(target_os = "macos") {
                let (bx, by, bw, bh) = screen_bounds();
                (bx, by, bw, bh)
            } else {
                (0, 0, rgb_img.width() as i32, rgb_img.height() as i32)
            }
        }
    };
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
    capture_screen_quiet(max_width, jpeg_quality, region)
}

pub(super) fn capture_screen_quiet(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenCapture, String> {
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
    capture_screen_diff_quiet(max_width, jpeg_quality, region)
}

pub(super) fn capture_screen_diff_quiet(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenDiffCapture, String> {
    let (raw_img, sx, sy, sw, sh) = capture_raw_unix(region)?;
    let img_w = raw_img.width();
    let img_h = raw_img.height();
    let curr_rgb = raw_img.as_raw().clone();
    let store = PREV_UNIX_FRAME.get_or_init(|| Mutex::new(None));
    let diff_info = store.lock().ok().and_then(|guard| {
        let prev = guard.as_ref()?;
        if prev.sx == sx && prev.sy == sy && prev.img_w == img_w && prev.img_h == img_h {
            compute_rgb_diff_bbox(&prev.rgb, &curr_rgb, img_w, img_h, 18)
        } else {
            None
        }
    });
    if let Ok(mut guard) = store.lock() {
        *guard = Some(UnixPrevFrame { sx, sy, img_w, img_h, rgb: curr_rgb });
    }
    if let Some((bx, by, bw, bh, changed_pct)) = diff_info {
        if changed_pct < 0.15 {
            return Ok(ScreenDiffCapture::Unchanged { changed_pct });
        }
        let area_ratio = ((bw as u64) * (bh as u64)) as f64
            / ((img_w.max(1) as u64) * (img_h.max(1) as u64)) as f64;
        if area_ratio < 0.65 && bw >= 32 && bh >= 32 {
            let cropped = image::imageops::crop_imm(&raw_img, bx, by, bw, bh).to_image();
            let scale_x = sw.max(1) as f64 / img_w.max(1) as f64;
            let scale_y = sh.max(1) as f64 / img_h.max(1) as f64;
            let diff_sx = sx + (bx as f64 * scale_x).round() as i32;
            let diff_sy = sy + (by as f64 * scale_y).round() as i32;
            let diff_sw = ((bw as f64 * scale_x).round() as i32).max(1);
            let diff_sh = ((bh as f64 * scale_y).round() as i32).max(1);
            let cap = encode_jpeg(cropped, diff_sx, diff_sy, diff_sw, diff_sh, max_width, jpeg_quality)?;
            return Ok(ScreenDiffCapture::Changed { capture: cap, changed_pct, cropped_diff: true });
        }
        let cap = encode_jpeg(raw_img, sx, sy, sw, sh, max_width, jpeg_quality)?;
        return Ok(ScreenDiffCapture::Changed { capture: cap, changed_pct, cropped_diff: false });
    }
    let cap = encode_jpeg(raw_img, sx, sy, sw, sh, max_width, jpeg_quality)?;
    Ok(ScreenDiffCapture::Changed { capture: cap, changed_pct: 100.0, cropped_diff: false })
}

/// Lista ventanas visibles en macOS (`osascript` JXA/AppleScript) o Linux (`wmctrl` / `hyprctl` / `swaymsg`).
pub(super) fn list_windows() -> Vec<WindowInfo> {
    if cfg!(target_os = "macos") {
        let jxa = r#"
var se = Application("System Events");
var procs = se.applicationProcesses.whose({ visible: true })();
var out = [];
for (var i = 0; i < procs.length; i++) {
  var p = procs[i];
  var pname = "";
  try { pname = String(p.name() || ""); } catch (e) { continue; }
  if (!pname || pname.toLowerCase() === "cockpit" || pname.toLowerCase() === "orchestrator-ui") continue;
  var active = false;
  try { active = Boolean(p.frontmost()); } catch (e) {}
  var wins = [];
  try { wins = p.windows(); } catch (e) {}
  if (wins.length > 0) {
    for (var w = 0; w < wins.length && out.length < 40; w++) {
      var wt = "";
      try { wt = String(wins[w].name() || ""); } catch (e) {}
      var pos = [0, 0], sz = [1440, 900];
      try { var gp = wins[w].position(); if (gp && gp.length >= 2) pos = gp; } catch (e) {}
      try { var gs = wins[w].size(); if (gs && gs.length >= 2) sz = gs; } catch (e) {}
      var title = wt ? (pname + " — " + wt) : pname;
      out.push({
        hwnd: out.length + 1,
        title: title,
        x: Math.round(pos[0]),
        y: Math.round(pos[1]),
        width: Math.max(1, Math.round(sz[0])),
        height: Math.max(1, Math.round(sz[1])),
        minimized: false,
        active: active && w === 0
      });
    }
  } else {
    out.push({
      hwnd: out.length + 1,
      title: pname,
      x: 0, y: 0, width: 1440, height: 900,
      minimized: false,
      active: active
    });
  }
}
JSON.stringify(out);
"#;
        if let Ok(out) = Command::new("osascript")
            .args(["-l", "JavaScript", "-e", jxa])
            .stdin(Stdio::null())
            .output()
            && out.status.success()
            && let Ok(parsed) = serde_json::from_slice::<Vec<WindowInfo>>(&out.stdout)
            && !parsed.is_empty()
        {
            return parsed;
        }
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

    if let Ok(out) = Command::new("wmctrl").arg("-lG").output()
        && out.status.success()
    {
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
        if !windows.is_empty() {
            return windows;
        }
    }

    // Wayland fallback: Hyprland (`hyprctl clients -j`)
    if let Ok(out) = Command::new("hyprctl").args(["clients", "-j"]).output()
        && out.status.success()
        && let Ok(arr) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
    {
        let mut windows = Vec::new();
        for (ix, item) in arr.into_iter().enumerate() {
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if title.is_empty() || title.contains("Cockpit") {
                continue;
            }
            let at = item.get("at").and_then(|v| v.as_array());
            let sz = item.get("size").and_then(|v| v.as_array());
            let x = at.and_then(|a| a.first()).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let y = at.and_then(|a| a.get(1)).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let width = sz.and_then(|a| a.first()).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let height = sz.and_then(|a| a.get(1)).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let active = item.get("focusHistoryID").and_then(|v| v.as_i64()) == Some(0);
            windows.push(WindowInfo {
                hwnd: ix + 1,
                title,
                x,
                y,
                width,
                height,
                minimized: false,
                active,
            });
        }
        if !windows.is_empty() {
            return windows;
        }
    }

    // Wayland/i3 fallback: `swaymsg -t get_tree`
    if let Ok(out) = Command::new("swaymsg").args(["-t", "get_tree"]).output()
        && out.status.success()
        && let Ok(root) = serde_json::from_slice::<serde_json::Value>(&out.stdout)
    {
        let mut windows = Vec::new();
        collect_sway_windows(&root, &mut windows);
        if !windows.is_empty() {
            return windows;
        }
    }

    Vec::new()
}

fn collect_sway_windows(node: &serde_json::Value, out: &mut Vec<WindowInfo>) {
    if out.len() >= 40 {
        return;
    }
    let has_app = node.get("app_id").and_then(|v| v.as_str()).is_some()
        || node.get("window_properties").is_some();
    if has_app
        && let Some(title) = node.get("name").and_then(|v| v.as_str())
        && !title.trim().is_empty()
        && !title.contains("Cockpit")
    {
        let rect = node.get("rect");
        let x = rect.and_then(|r| r.get("x")).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let y = rect.and_then(|r| r.get("y")).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let width = rect.and_then(|r| r.get("width")).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let height = rect.and_then(|r| r.get("height")).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let active = node.get("focused").and_then(|v| v.as_bool()).unwrap_or(false);
        let hwnd = node.get("id").and_then(|v| v.as_u64()).unwrap_or(out.len() as u64 + 1) as usize;
        out.push(WindowInfo {
            hwnd,
            title: title.trim().to_string(),
            x,
            y,
            width,
            height,
            minimized: false,
            active,
        });
    }
    for key in ["nodes", "floating_nodes"] {
        if let Some(children) = node.get(key).and_then(|v| v.as_array()) {
            for child in children {
                collect_sway_windows(child, out);
            }
        }
    }
}

fn escape_sway_title(q: &str) -> Result<String, String> {
    if q.contains(';') || q.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(
            "La consulta de ventana contiene caracteres no permitidos (`;` o caracteres de control)."
                .into(),
        );
    }
    Ok(q.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Enfoca la primera ventana/aplicación que coincida con `query` en macOS o Linux.
pub(super) fn focus_window(query: &str) -> Result<String, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("La consulta de ventana no puede estar vacía.".into());
    }
    if q.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err("La consulta de ventana contiene caracteres de control inválidos.".into());
    }
    if cfg!(target_os = "macos") {
        let query = serde_json::to_string(q).map_err(|e| e.to_string())?;
        let script = format!(
            r#"{MAC_AX_WINDOW}
JSON.stringify(focusSelected(currentWindow(Application("System Events"), {query})))"#
        );
        let out = Command::new("osascript")
            .args(["-l", "JavaScript", "-e", &script])
            .output()
            .map_err(|e| format!("Error ejecutando osascript: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
        }
        let result: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
        return result["title"].as_str().map(str::to_string).ok_or_else(|| {
            result["error"].as_str().unwrap_or("No se pudo verificar la ventana activa.").to_owned()
        });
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
    if Command::new("hyprctl")
        .args(["dispatch", "focuswindow", &format!("title:{q}")])
        .status()
        .is_ok_and(|s| s.success())
    {
        return Ok(q.to_string());
    }
    let sway_escaped = escape_sway_title(q)?;
    if Command::new("swaymsg")
        .arg(format!("[title=\"{sway_escaped}\"] focus"))
        .status()
        .is_ok_and(|s| s.success())
    {
        return Ok(q.to_string());
    }
    Err(format!(
        "No se pudo enfocar `{q}` (instala `wmctrl`/`xdotool` en X11 o usa `hyprctl`/`swaymsg` en Wayland)."
    ))
}

/// Límites lógicos de pantalla principal en macOS (CoreGraphics) o Linux (`xrandr`/`wlr-randr`).
pub(super) fn screen_bounds() -> (i32, i32, i32, i32) {
    #[cfg(target_os = "macos")]
    {
        let script = r#"ObjC.import('CoreGraphics');
var b = $.CGDisplayBounds($.CGMainDisplayID());
JSON.stringify([Math.round(b.origin.x), Math.round(b.origin.y), Math.round(b.size.width), Math.round(b.size.height)]);"#;
        if let Ok(out) = Command::new("osascript")
            .args(["-l", "JavaScript", "-e", script])
            .stdin(Stdio::null())
            .output()
            && out.status.success()
            && let Ok(arr) = serde_json::from_slice::<Vec<i32>>(&out.stdout)
            && arr.len() == 4
            && arr[2] > 0
            && arr[3] > 0
        {
            return (arr[0], arr[1], arr[2], arr[3]);
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Ok(out) = Command::new("xrandr")
            .arg("--current")
            .stdin(Stdio::null())
            .output()
            && out.status.success()
            && let Some(bounds) = parse_xrandr_current_bounds(&String::from_utf8_lossy(&out.stdout))
        {
            return bounds;
        }
        if let Ok(out) = Command::new("wlr-randr")
            .stdin(Stdio::null())
            .output()
            && out.status.success()
            && let Some(bounds) = parse_wlr_randr_bounds(&String::from_utf8_lossy(&out.stdout))
        {
            return bounds;
        }
    }
    (0, 0, 1440, 900)
}

#[cfg(not(target_os = "macos"))]
fn parse_xrandr_current_bounds(stdout: &str) -> Option<(i32, i32, i32, i32)> {
    for line in stdout.lines() {
        if let Some(idx) = line.find("current ") {
            let rest = &line[idx + "current ".len()..];
            let seg = rest.split(',').next().unwrap_or(rest);
            let mut parts = seg.split('x');
            let w = parts.next()?.trim().parse::<i32>().ok()?;
            let h = parts.next()?.trim().parse::<i32>().ok()?;
            if w > 100 && h > 100 {
                return Some((0, 0, w, h));
            }
        }
    }
    None
}

#[cfg(not(target_os = "macos"))]
fn parse_wlr_randr_bounds(stdout: &str) -> Option<(i32, i32, i32, i32)> {
    for line in stdout.lines() {
        if line.contains("(current)") {
            let first = line.split_whitespace().next()?;
            let (w_s, h_s) = first.split_once('x')?;
            let w = w_s.trim().parse::<i32>().ok()?;
            let h = h_s.trim().parse::<i32>().ok()?;
            if w > 100 && h > 100 {
                return Some((0, 0, w, h));
            }
        }
    }
    None
}

// Usar la misma ventana para leer y actuar. Una consulta explícita nunca
// debe pasar a la app frontal si el proceso desaparece durante una actualización.
const MAC_AX_WINDOW: &str = r#"
function windowAccessError(e) {
  if (e.errorNumber === -25211)
    return { error: "macOS denegó Accesibilidad (-25211). Revisa el permiso de la app que ejecuta osascript en Ajustes del Sistema > Privacidad y seguridad > Accesibilidad." };
  if (e.errorNumber === -1743)
    return { error: "macOS denegó la automatización de System Events (-1743). Revisa Privacidad y seguridad > Automatización." };
  return null;
}
function firstWindow(p) {
  try {
    var wins = p.windows();
    return wins.length ? { name: String(p.name()), proc: p, win: wins[0] } : null;
  } catch (e) { return windowAccessError(e); }
}
function windowKey(value) {
  return String(value || "").trim().toLowerCase().replace(/\s+/g, " ");
}
function resolveWindow(procs, query) {
  query = windowKey(query);
  var partial = [], best = null, rank = 0, tied = false;
  for (var i = 0; i < procs.length; i++) {
    try {
      var p = procs[i], lower = windowKey(p.name());
      if (!query && (!p.frontmost() || lower === "cockpit" || lower === "orchestrator-ui")) continue;
      if (!query || lower === query) return firstWindow(p);
      if (lower.indexOf(query) !== -1) partial.push(p);
    } catch (e) {
      var denied = windowAccessError(e);
      if (denied) return denied;
    }
  }
  if (!query) return null;
  var ambiguous = { error: "Varias ventanas coinciden. Usa el título completo de pc_list_windows." };
  for (var j = 0; j < procs.length; j++) {
    try {
      var proc = procs[j], pname = String(proc.name()), wins = proc.windows();
      for (var w = 0; w < wins.length; w++) {
        var title = windowKey(wins[w].name());
        var full = windowKey(pname) + " \u2014 " + title;
        var score = full === query ? 3 : title === query ? 2 : title.indexOf(query) !== -1 ? 1 : 0;
        if (score > rank) {
          best = { name: pname, proc: proc, win: wins[w] };
          rank = score;
          tied = false;
        } else if (score && score === rank) tied = true;
      }
    } catch (e) {
      var denied = windowAccessError(e);
      if (denied) return denied;
    }
  }
  if (best) return tied ? ambiguous : best;
  if (partial.length > 1) return ambiguous;
  return partial.length ? firstWindow(partial[0]) : null;
}
function focusSelected(selected) {
  if (!selected) return { error: "No se encontró la ventana solicitada. Actualiza pc_list_windows y pc_ui_tree." };
  if (selected.error) return selected;
  try {
    var p = selected.proc, title = String(selected.win.name() || "");
    p.frontmost = true;
    if (String(p.windows()[0].name() || "") !== title)
      selected.win.actions.byName("AXRaise").perform();
    for (var i = 0; i < 10; i++) {
      if (p.frontmost() && String(p.windows()[0].name() || "") === title)
        return { title: title ? selected.name + " \u2014 " + title : selected.name };
      delay(0.05);
    }
  } catch (e) {
    var denied = windowAccessError(e);
    if (denied) return denied;
  }
  return { error: "No se pudo verificar la ventana activa. Actualiza pc_list_windows." };
}
function currentWindow(se, query) {
  try { return resolveWindow(se.applicationProcesses.whose({ visible: true })(), query); }
  catch (e) { return windowAccessError(e); }
}
// System Events often reports a role description ("text", "switch") instead
// of a label. Read the displayed text or toggle state, never editable values.
function axControlInfo(el, role) {
  var label = "", identifier = "", state = "";
  var toggle = role === "AXCheckBox" || role === "AXRadioButton" || role === "AXSwitch";
  if (role === "AXStaticText") {
    try {
      var text = el.value();
      if (typeof text === "string") label = text.trim();
    } catch (e) {}
  }
  if (!label) { try { label = String(el.title() || "").trim(); } catch (e) {} }
  if (toggle || (!label && role !== "AXStaticText")) {
    try { identifier = String(el.attributes.byName("AXIdentifier").value() || "").trim(); } catch (e) {}
  }
  if (toggle) {
    if (!label && /[_-]toggle$/i.test(identifier)) label = identifier.replace(/[_-]toggle$/i, "");
    try {
      var v = el.value();
      if (v === true || v === 1 || v === "1") state = "on";
      if (v === false || v === 0 || v === "0") state = "off";
      if (v === 2 || v === "2") state = "mixed";
    } catch (e) {}
  }
  if (!label) { try { label = String(el.description() || "").trim(); } catch (e) {} }
  return { label: (label || identifier).slice(0, 120), id: identifier.slice(0, 120), state: state };
}
function axDisplayName(info) {
  return info.state ? info.label + " [" + info.state + "]" : info.label;
}
"#;

#[cfg(all(test, target_os = "macos"))]
#[test]
fn mac_ax_reads_visible_labels_and_switches_without_reading_inputs() {
    let cases = r#"
var valueReads = 0;
function control(desc, value, id) {
  return { title: function() { return ""; }, description: function() { return desc; },
    value: function() { valueReads++; return value; },
    attributes: { byName: function(n) {
      if (n !== "AXIdentifier") throw Error(n);
      return { value: function() { return id; } };
    } } };
}
var label = axControlInfo(control("text", "Visible heading", null), "AXStaticText");
if (label.label !== "Visible heading") throw Error("generic static label");
var checked = axControlInfo(control("switch", 1, "Demo_Toggle"), "AXCheckBox");
if (checked.id !== "Demo_Toggle" || axDisplayName(checked) !== "Demo [on]") throw Error("switch");
var unchecked = axControlInfo(control("switch", false, "Demo_Toggle"), "AXSwitch");
if (axDisplayName(unchecked) !== "Demo [off]") throw Error("off");
var input = axControlInfo(control("secure text field", "private", "login"), "AXTextField");
if (input.label !== "secure text field" || valueReads !== 3) throw Error("input value read");
"#;
    let output = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", &format!("{MAC_AX_WINDOW}{cases}")])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn mac_ax_keeps_the_requested_window_or_stops() {
    let cases = r#"
function proc(name, titles, front) {
  return { name: function() { return name; }, frontmost: function() { return front; },
    windows: function() { return titles.map(function(t) { return { name: function() { return t; } }; }); } };
}
var procs = [proc("Editor", ["Demo", "Notes"], true), proc("Demo", ["Work"], false)];
if (resolveWindow(procs, "Editor \u2014  NOTES").win.name() !== "Notes") throw Error("full title");
var tabs = [proc("One", ["January", "January Sheet"], true), proc("Two", ["January Calendar"], false)];
if (!resolveWindow(tabs, "jan").error) throw Error("ambiguous partial");
if (resolveWindow(tabs, "January").win.name() !== "January") throw Error("exact title");
if (focusSelected(null).title) throw Error("stale focus");
var front = false, windows = [{name:function(){ return "Other"; }}, {name:function(){ return "Target"; }}];
var testProc = { windows:function(){ return windows; }, name:function(){ return "Test"; } };
Object.defineProperty(testProc, "frontmost", {set:function(v){front=v;},get:function(){return function(){return front;};}});
windows[1].actions = {byName:function(action){
  if (action !== "AXRaise") throw Error("bad action");
  return {perform:function(){windows.reverse();}};
}};
if (focusSelected(resolveWindow([testProc], "Target")).title !== "Test \u2014 Target" || !front)
  throw Error("did not raise and verify");
if (resolveWindow(procs, "missing") !== null) throw Error("stale target");
if (resolveWindow(procs, "demo").win.name() !== "Work") throw Error("exact process");
if (resolveWindow(procs, "notes").win.name() !== "Notes") throw Error("second window");
if (resolveWindow(procs, "").name !== "Editor") throw Error("frontmost");
if (resolveWindow([proc("Demo", [], true)], "demo") !== null) throw Error("no window");
procs[1].windows = function() { throw { errorNumber: -25211 }; };
if (resolveWindow(procs, "demo").error.indexOf("-25211") < 0) throw Error("access denied");
procs[1].windows = function() { throw { errorNumber: -600 }; };
if (resolveWindow(procs, "demo") !== null) throw Error("stale process matched another app title");
var denied = { applicationProcesses: { whose: function() { throw { errorNumber: -1743 }; } } };
if (currentWindow(denied, "demo").error.indexOf("-1743") < 0) throw Error("automation denied");
"#;
    let output = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", &format!("{MAC_AX_WINDOW}{cases}")])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

/// Executes a subprocess with a hard wall-clock timeout so macOS `osascript` / Linux `python3`
/// accessibility queries never hang MCP calls (e.g. huge Chrome/Colab/Electron DOMs).
fn run_command_with_timeout(
    cmd: &mut Command,
    timeout_secs: u64,
    label: &str,
) -> Result<std::process::Output, String> {
    use std::io::Read;
    use std::time::{Duration, Instant};

    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Error ejecutando {label}: {e}"))?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let stdout_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stdout_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let stderr_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stderr_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(format!(
                        "{label} timed out after {timeout_secs}s (accessibility tree too large or app unresponsive; use cockpit_browser, chrome-devtools/playwright, or pc_mouse instead)."
                    ));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Error esperando {label}: {e}"));
            }
        }
    };

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();
    Ok(std::process::Output {
        status,
        stdout,
        stderr,
    })
}

/// Intenta ejecutar una acción de accesibilidad en segundo plano sin mover el cursor ni robar foco:
/// - macOS: JXA `System Events` (`click()` / `value = ...`)
/// - Linux: AT-SPI2 vía `python3` (`pyatspi` / `gi.repository.Atspi`)
pub(super) fn try_background_act(
    window_query: Option<&str>,
    target: &str,
    control_type: Option<&str>,
    action: &str,
    text: Option<&str>,
) -> Option<Result<String, String>> {
    let act_norm = action.trim().to_ascii_lowercase();
    if matches!(act_norm.as_str(), "double_click" | "right_click") {
        return None;
    }
    let q_json = serde_json::to_string(window_query.unwrap_or("").trim()).ok()?;
    let target_json = serde_json::to_string(target.trim()).ok()?;
    let ct_json = serde_json::to_string(control_type.unwrap_or("").trim()).ok()?;
    let act_json = serde_json::to_string(&act_norm).ok()?;
    let text_json = serde_json::to_string(text.unwrap_or("")).ok()?;

    if cfg!(target_os = "macos") {
        let script = format!(
            r#"
var se = Application("System Events");
var query = {q_json}.toLowerCase();
var target = {target_json}.toLowerCase();
var typeFilter = {ct_json}.toLowerCase();
var act = {act_json};
var inputText = {text_json};
{MAC_AX_WINDOW}
var selected = currentWindow(se, query);
if (selected && selected.error) {{
  JSON.stringify(selected);
}} else if (!selected) {{
  JSON.stringify({{ error: "No se encontró la ventana solicitada. Actualiza pc_list_windows y pc_ui_tree." }});
}} else {{
  var winTitle = selected.name;
  var bestEl = null, bestScore = 0, bestName = "", bestRole = "", tied = false;
  if (selected.win) {{
    try {{ var wt = String(selected.win.name() || ""); if (wt) winTitle += " — " + wt; }} catch (e) {{}}
    var elems = [];
    try {{ elems = selected.win.entireContents(); }} catch (e) {{}}
    for (var idx = 0; idx < elems.length && idx < 400; idx++) {{
      var el = elems[idx];
      var role = "";
      try {{ role = String(el.role() || ""); }} catch (e) {{ continue; }}
      var shortRole = role.replace(/^AX/, "").toLowerCase();
      if (typeFilter && shortRole.indexOf(typeFilter) === -1) continue;
      if (!target || role === "AXStaticText") continue;
      var info = axControlInfo(el, role);
      var label = info.label;
      var llow = label.toLowerCase();
      var score = 0;
      if (info.id && info.id.toLowerCase() === target) score += 120;
      else if (llow === target || axDisplayName(info).toLowerCase() === target) score += 100;
      else if (llow.indexOf(target) !== -1) score += 60;
      if (score === 0) continue;
      if (role === "AXButton" || role === "AXTextField" || role === "AXTextArea" || role === "AXCheckBox" || role === "AXSwitch" || role === "AXRadioButton" || role === "AXMenuItem" || role === "AXPopUpButton") score += 15;
      if (score === bestScore) tied = true;
      if (score > bestScore) {{ tied = false; bestScore = score; bestEl = el; bestName = label; bestRole = role.replace(/^AX/, ""); }}
    }}
  }}
  if (tied) {{
    JSON.stringify({{ error: "Varios controles coinciden. Consulta pc_ui_tree y especifica el identificador o el tipo de control." }});
  }} else if (!bestEl) {{
    JSON.stringify({{ fallback: true }});
  }} else {{
    try {{
      if (act === "type") {{
        bestEl.value = inputText;
        JSON.stringify({{ ok: "OK background `type` on " + bestRole + " `" + bestName + "` in `" + winTitle + "` (macOS AX, 0 vision tokens)." }});
      }} else {{
        bestEl.click();
        JSON.stringify({{ ok: "OK background `click` on " + bestRole + " `" + bestName + "` in `" + winTitle + "` (macOS AX, 0 vision tokens)." }});
      }}
    }} catch (e) {{
      JSON.stringify({{ error: "No se pudo confirmar la acción. Consulta pc_ui_tree antes de reintentar." }});
    }}
  }}
}}
"#
        );
        let mut cmd = Command::new("osascript");
        cmd.args(["-l", "JavaScript", "-e", &script]);
        let out = match run_command_with_timeout(&mut cmd, 12, "osascript background act") {
            Ok(out) => out,
            Err(e) => return Some(Err(e)),
        };
        // El script puede fallar después del clic. Solo repetir por coordenadas
        // cuando el script confirme que no encontró el control y no actuó.
        let result = serde_json::from_slice::<serde_json::Value>(&out.stdout).ok();
        if out.status.success() && let Some(val) = result {
            if val.get("fallback").and_then(|v| v.as_bool()) == Some(true) {
                return None;
            }
            if let Some(error) = val.get("error").and_then(|v| v.as_str()) {
                return Some(Err(error.to_string()));
            }
            if let Some(msg) = val.get("ok").and_then(|v| v.as_str()) {
                return Some(Ok(msg.to_string()));
            }
        }
        return Some(Err("Acción sin confirmar en macOS. Revisa pc_ui_tree antes de reintentar.".into()));
    }

    // Linux AT-SPI2 background action (`pyatspi`)
    let py_script = format!(
        r#"
import json
def _main():
    try:
        import pyatspi
    except Exception:
        print(json.dumps({{"fallback": True}}))
        return
    query = {q_json}.lower()
    target = {target_json}.lower()
    type_filter = {ct_json}.lower()
    act = {act_json}
    input_text = {text_json}
    desk = pyatspi.Registry.getDesktop(0)
    win = None
    win_title = ""
    for app in desk:
        if app is None: continue
        aname = (app.name or "").lower()
        if aname in ("cockpit", "orchestrator-ui"): continue
        for frame in app:
            if frame is None: continue
            fname = frame.name or ""
            full = (app.name or "") + (" — " + fname if fname else "")
            if query and (query in aname or query in fname.lower()):
                win = frame; win_title = full; break
            if not query and win is None:
                try:
                    if frame.getState().contains(pyatspi.STATE_ACTIVE):
                        win = frame; win_title = full; break
                except Exception:
                    pass
        if win is not None: break
    if win is None:
        print(json.dumps({{"fallback": True}}))
        return
    best = None; best_score = 0; best_name = ""; best_role = ""
    stack = [win]
    visited = 0
    while stack and visited < 500:
        el = stack.pop(0); visited += 1
        try:
            role = el.getRoleName() or ""
            name = (el.name or "").strip()
            if not type_filter or type_filter in role.lower():
                nl = name.lower()
                sc = 100 if nl == target else (60 if target in nl else 0)
                if sc > 0:
                    if role.lower() in ("push button", "toggle button", "check box", "radio button", "text", "entry", "menu item", "combo box"):
                        sc += 15
                    if sc > best_score:
                        best_score = sc; best = el; best_name = name; best_role = role
            for c in el:
                if c is not None: stack.append(c)
        except Exception:
            pass
    if best is None:
        print(json.dumps({{"fallback": True}}))
        return
    try:
        if act == "type":
            et = best.queryEditableText()
            et.setTextContents(input_text)
            print(json.dumps({{"ok": f"OK background `type` on {{best_role}} `{{best_name}}` in `{{win_title}}` (Linux AT-SPI2, 0 vision tokens)."}}))
        else:
            ai = best.queryAction()
            if ai.nActions > 0 and ai.doAction(0):
                print(json.dumps({{"ok": f"OK background `click` on {{best_role}} `{{best_name}}` in `{{win_title}}` (Linux AT-SPI2, 0 vision tokens)."}}))
            else:
                print(json.dumps({{"fallback": True}}))
    except Exception:
        print(json.dumps({{"fallback": True}}))
_main()
"#
    );
    let out = Command::new("python3")
        .args(["-c", &py_script])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    val.get("ok")
        .and_then(|v| v.as_str())
        .map(|msg| Ok(msg.to_string()))
}

/// Inspecciona el árbol de controles accesibles en macOS (System Events / Accessibility)
/// o Linux (AT-SPI2 vía `python3` + `pyatspi` / `gi.repository.Atspi`).
pub(super) fn inspect_ui_tree(
    window_query: Option<&str>,
    max_nodes: usize,
) -> Result<UiTreeSnapshot, String> {
    let limit = max_nodes.clamp(10, 300);
    let q_json = serde_json::to_string(window_query.unwrap_or("").trim())
        .unwrap_or_else(|_| "\"\"".into());

    if !cfg!(target_os = "macos") {
        let py_script = format!(
            r#"
import json
def _main():
    query = {q_json}.lower()
    limit = {limit}
    KEEP = {{"push button", "toggle button", "check box", "radio button", "text", "entry", "password text", "menu item", "combo box", "page tab", "link", "label", "menu"}}
    try:
        import pyatspi
    except Exception:
        print(json.dumps({{"error": "Árbol UI en Linux requiere AT-SPI2 (`python3-pyatspi` o `at-spi2-core`). Instálalo o usa `pc_screenshot`."}}))
        return
    desk = pyatspi.Registry.getDesktop(0)
    win = None
    win_title = ""
    fallback_win = None
    fallback_title = ""
    for app in desk:
        if app is None: continue
        aname = (app.name or "").strip()
        alow = aname.lower()
        if alow in ("cockpit", "orchestrator-ui", "gnome-shell", ""): continue
        for frame in app:
            if frame is None: continue
            fname = (frame.name or "").strip()
            full = f"{{aname}} — {{fname}}" if fname else aname
            if query and (query in alow or query in fname.lower()):
                win = frame; win_title = full; break
            if not query:
                try:
                    if frame.getState().contains(pyatspi.STATE_ACTIVE):
                        win = frame; win_title = full; break
                except Exception:
                    pass
                if fallback_win is None:
                    fallback_win = frame; fallback_title = full
        if win is not None: break
    if win is None:
        win = fallback_win; win_title = fallback_title
    if win is None:
        print(json.dumps({{"error": "No se encontró ninguna ventana accesible vía AT-SPI2 en Linux."}}))
        return
    nodes = []
    stack = [win]
    visited = 0
    nid = 1
    while stack and len(nodes) < limit and visited < 1200:
        el = stack.pop(0); visited += 1
        try:
            role = (el.getRoleName() or "").lower()
            if role in KEEP:
                comp = el.queryComponent()
                ext = comp.getExtents(pyatspi.DESKTOP_COORDS)
                if ext.width >= 4 and ext.height >= 4:
                    name = (el.name or "").strip()
                    if not name and role == "label":
                        pass
                    else:
                        nodes.append({{
                            "id": nid,
                            "control_type": role.title().replace(" ", ""),
                            "name": name[:120],
                            "automation_id": "",
                            "x": int(ext.x), "y": int(ext.y),
                            "width": int(ext.width), "height": int(ext.height),
                            "cx": int(ext.x + ext.width // 2), "cy": int(ext.y + ext.height // 2),
                        }})
                        nid += 1
            for c in el:
                if c is not None: stack.append(c)
        except Exception:
            pass
    print(json.dumps({{"window_title": win_title, "nodes": nodes}}))
_main()
"#
        );
        let mut cmd = Command::new("python3");
        cmd.args(["-c", &py_script]);
        let out = run_command_with_timeout(&mut cmd, 15, "python3 AT-SPI2 UI tree")?;
        if !out.status.success() {
            return Err(format!(
                "No se pudo leer el árbol UI AT-SPI2 en Linux: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let val: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|e| format!("UI tree JSON inválido en Linux AT-SPI2: {e}"))?;
        if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
            return Err(err.to_string());
        }
        let window_title = val
            .get("window_title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let nodes: Vec<UiControlNode> = val
            .get("nodes")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        return Ok(UiTreeSnapshot {
            window_title,
            nodes,
        });
    }
    let script = format!(
        r#"
var se = Application("System Events");
var query = {q_json}.toLowerCase();
var limit = {limit};
{MAC_AX_WINDOW}
var selected = currentWindow(se, query);
if (selected && selected.error) {{
  JSON.stringify(selected);
}} else if (!selected) {{
  JSON.stringify({{ error: "No se encontró la ventana solicitada. Actualiza pc_list_windows y pc_ui_tree." }});
}} else {{
  var winTitle = selected.name;
  var nodes = [];
  if (selected.win) {{
    try {{ var wt = String(selected.win.name() || ""); if (wt) winTitle = winTitle + " — " + wt; }} catch (e) {{}}
    var queue = [selected.win];
    var qHead = 0;
    var visited = 0;
    var nextId = 1;
    var startMs = Date.now();
    while (qHead < queue.length && nodes.length < limit && visited < 600) {{
      if ((visited & 15) === 15 && (Date.now() - startMs) > 8000) break;
      var el = queue[qHead++];
      visited++;
      var children = [];
      try {{ children = el.uiElements(); }} catch (e) {{ children = []; }}
      for (var c = 0; c < children.length && queue.length < 900; c++) {{
        queue.push(children[c]);
      }}
      if (el === selected.win) continue;
      var role = "";
      try {{ role = String(el.role() || ""); }} catch (e) {{ continue; }}
      var keep = role === "AXButton" || role === "AXTextField" || role === "AXTextArea"
        || role === "AXComboBox" || role === "AXPopUpButton" || role === "AXCheckBox"
        || role === "AXRadioButton" || role === "AXLink" || role === "AXMenuItem"
        || role === "AXTab" || role === "AXMenuButton" || role === "AXStaticText" || role === "AXSwitch";
      if (!keep) continue;
      var pos = null, sz = null;
      try {{ pos = el.position(); sz = el.size(); }} catch (e) {{ continue; }}
      if (!pos || !sz || sz[0] < 4 || sz[1] < 4) continue;
      var info = axControlInfo(el, role);
      if (!info.label && role === "AXStaticText") continue;
      var x = Math.round(pos[0]), y = Math.round(pos[1]);
      var w = Math.round(sz[0]), h = Math.round(sz[1]);
      nodes.push({{
        id: nextId++,
        control_type: role.replace(/^AX/, ""),
        name: axDisplayName(info),
        automation_id: info.id,
        x: x, y: y, width: w, height: h,
        cx: x + Math.round(w / 2), cy: y + Math.round(h / 2)
      }});
    }}
  }}
  JSON.stringify({{ window_title: winTitle, nodes: nodes }});
}}
"#
    );

    let mut cmd = Command::new("osascript");
    cmd.args(["-l", "JavaScript", "-e", &script]);
    let out = run_command_with_timeout(&mut cmd, 15, "osascript UI tree")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout.chars().take(200).collect()
        } else {
            format!(
                "exit {:?} sin salida (si es una pestaña web como Colab/Chrome, usa cockpit_browser o chrome-devtools)",
                out.status.code()
            )
        };
        return Err(format!(
            "No se pudo leer el árbol UI en macOS (activa Accesibilidad en Ajustes del Sistema → Privacidad y seguridad → Accesibilidad → Cockpit): {detail}"
        ));
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let val: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("UI tree JSON inválido en macOS: {e}"))?;
    if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
        return Err(err.to_string());
    }
    let window_title = val
        .get("window_title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let nodes: Vec<UiControlNode> = val
        .get("nodes")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    Ok(UiTreeSnapshot {
        window_title,
        nodes,
    })
}

/// Ejecuta acciones de ratón nativas en macOS (CoreGraphics `CGEvent` FFI <10ms con fallback JXA)
/// o Linux (`xdotool` / `ydotool`), moviendo el cursor iluminado de Cockpit al objetivo.
pub(super) fn mouse_action(
    action: MouseAction,
    x: i32,
    y: i32,
    end_x: Option<i32>,
    end_y: Option<i32>,
    scroll_delta: i32,
) -> Result<(), String> {
    let (action_tag, lbl, is_click) = match action {
        MouseAction::Move => ("move", format!("Moviendo cursor ({x}, {y})"), false),
        MouseAction::Click => ("click", format!("Clic en ({x}, {y})"), true),
        MouseAction::DoubleClick => ("double_click", format!("Doble clic en ({x}, {y})"), true),
        MouseAction::RightClick => ("right_click", format!("Clic derecho en ({x}, {y})"), true),
        MouseAction::Drag => ("drag", format!("Arrastrando ({x}, {y})"), true),
        MouseAction::Scroll => ("scroll", "Desplazando pantalla".to_string(), false),
    };
    crate::pc_overlay::begin_pc_action(&lbl)?;
    crate::pc_overlay::set_cursor_target(x, y, None, action_tag, is_click);
    crate::pc_overlay::check_not_aborted()?;

    #[cfg(target_os = "macos")]
    {
        if super::macos_native::mouse_action_native(action, x, y, end_x, end_y, scroll_delta).is_ok() {
            if matches!(action, MouseAction::Drag)
                && let (Some(ex), Some(ey)) = (end_x, end_y)
            {
                crate::pc_overlay::set_cursor_target(ex, ey, None, "drag", false);
            }
            return Ok(());
        }
    }

    if cfg!(target_os = "macos") {
        let ex = end_x.unwrap_or(x);
        let ey = end_y.unwrap_or(y);
        let script = format!(
            r#"
ObjC.import('CoreGraphics');
ObjC.import('Foundation');
function postMouse(evType, px, py, btn, clickCount) {{
  var ev = $.CGEventCreateMouseEvent(null, evType, {{ x: px, y: py }}, btn);
  if (clickCount && clickCount > 1) {{
    $.CGEventSetIntegerValueField(ev, $.kCGMouseEventClickState, clickCount);
  }}
  $.CGEventPost($.kCGHIDEventTap, ev);
}}
var act = "{action_tag}";
var x = {x}, y = {y}, ex = {ex}, ey = {ey}, scroll = {scroll_delta};
if (act === "move") {{
  postMouse($.kCGEventMouseMoved, x, y, $.kCGMouseButtonLeft, 0);
}} else if (act === "click") {{
  postMouse($.kCGEventMouseMoved, x, y, $.kCGMouseButtonLeft, 0);
  postMouse($.kCGEventLeftMouseDown, x, y, $.kCGMouseButtonLeft, 1);
  postMouse($.kCGEventLeftMouseUp, x, y, $.kCGMouseButtonLeft, 1);
}} else if (act === "double_click") {{
  postMouse($.kCGEventMouseMoved, x, y, $.kCGMouseButtonLeft, 0);
  postMouse($.kCGEventLeftMouseDown, x, y, $.kCGMouseButtonLeft, 1);
  postMouse($.kCGEventLeftMouseUp, x, y, $.kCGMouseButtonLeft, 1);
  postMouse($.kCGEventLeftMouseDown, x, y, $.kCGMouseButtonLeft, 2);
  postMouse($.kCGEventLeftMouseUp, x, y, $.kCGMouseButtonLeft, 2);
}} else if (act === "right_click") {{
  postMouse($.kCGEventMouseMoved, x, y, $.kCGMouseButtonRight, 0);
  postMouse($.kCGEventRightMouseDown, x, y, $.kCGMouseButtonRight, 1);
  postMouse($.kCGEventRightMouseUp, x, y, $.kCGMouseButtonRight, 1);
}} else if (act === "drag") {{
  postMouse($.kCGEventMouseMoved, x, y, $.kCGMouseButtonLeft, 0);
  postMouse($.kCGEventLeftMouseDown, x, y, $.kCGMouseButtonLeft, 1);
  for (var step = 1; step <= 8; step++) {{
    var ix = x + (ex - x) * (step / 8);
    var iy = y + (ey - y) * (step / 8);
    postMouse($.kCGEventLeftMouseDragged, ix, iy, $.kCGMouseButtonLeft, 1);
    $.NSThread.sleepForTimeInterval(0.015);
  }}
  postMouse($.kCGEventLeftMouseUp, ex, ey, $.kCGMouseButtonLeft, 1);
}} else if (act === "scroll") {{
  postMouse($.kCGEventMouseMoved, x, y, $.kCGMouseButtonLeft, 0);
  var ev = $.CGEventCreateScrollWheelEvent(null, $.kCGScrollEventUnitLine, 1, scroll);
  $.CGEventPost($.kCGHIDEventTap, ev);
}}
"ok";
"#
        );
        let mut cmd = Command::new("osascript");
        cmd.args(["-l", "JavaScript", "-e", &script]);
        let out = run_command_with_timeout(&mut cmd, 10, "osascript mouse")?;
        if out.status.success() {
            return Ok(());
        }
        return Err(format!(
            "No se pudo controlar el ratón en macOS (activa Accesibilidad en Ajustes del Sistema → Privacidad y seguridad → Accesibilidad → Cockpit): {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    // Linux (`xdotool` X11, con fallback `ydotool` para Wayland)
    let xs = x.to_string();
    let ys = y.to_string();
    let ok = match action {
        MouseAction::Move => Command::new("xdotool")
            .args(["mousemove", &xs, &ys])
            .status()
            .is_ok_and(|s| s.success()),
        MouseAction::Click => Command::new("xdotool")
            .args(["mousemove", &xs, &ys, "click", "1"])
            .status()
            .is_ok_and(|s| s.success()),
        MouseAction::DoubleClick => Command::new("xdotool")
            .args(["mousemove", &xs, &ys, "click", "--repeat", "2", "1"])
            .status()
            .is_ok_and(|s| s.success()),
        MouseAction::RightClick => Command::new("xdotool")
            .args(["mousemove", &xs, &ys, "click", "3"])
            .status()
            .is_ok_and(|s| s.success()),
        MouseAction::Drag => {
            let exs = end_x.unwrap_or(x).to_string();
            let eys = end_y.unwrap_or(y).to_string();
            Command::new("xdotool")
                .args(["mousemove", &xs, &ys, "mousedown", "1", "mousemove", &exs, &eys, "mouseup", "1"])
                .status()
                .is_ok_and(|s| s.success())
        }
        MouseAction::Scroll => {
            let btn = if scroll_delta >= 0 { "4" } else { "5" };
            let reps = scroll_delta.unsigned_abs().clamp(1, 20).to_string();
            Command::new("xdotool")
                .args(["mousemove", &xs, &ys, "click", "--repeat", &reps, btn])
                .status()
                .is_ok_and(|s| s.success())
        }
    };
    if ok {
        return Ok(());
    }
    // Wayland fallback via `ydotool`
    let ydo_move = Command::new("ydotool")
        .args(["mousemove", "--absolute", "-x", &xs, "-y", &ys])
        .status()
        .is_ok_and(|s| s.success());
    if ydo_move {
        let ydo_ok = match action {
            MouseAction::Move => true,
            MouseAction::Click => Command::new("ydotool")
                .args(["click", "0xC0"])
                .status()
                .is_ok_and(|s| s.success()),
            MouseAction::DoubleClick => Command::new("ydotool")
                .args(["click", "--repeat", "2", "0xC0"])
                .status()
                .is_ok_and(|s| s.success()),
            MouseAction::RightClick => Command::new("ydotool")
                .args(["click", "0xC1"])
                .status()
                .is_ok_and(|s| s.success()),
            MouseAction::Drag => {
                let exs = end_x.unwrap_or(x).to_string();
                let eys = end_y.unwrap_or(y).to_string();
                Command::new("ydotool").args(["click", "0x40"]).status().is_ok_and(|s| s.success())
                    && Command::new("ydotool")
                        .args(["mousemove", "--absolute", "-x", &exs, "-y", &eys])
                        .status()
                        .is_ok_and(|s| s.success())
                    && Command::new("ydotool").args(["click", "0x80"]).status().is_ok_and(|s| s.success())
            }
            MouseAction::Scroll => {
                let d = scroll_delta.clamp(-20, 20).to_string();
                Command::new("ydotool")
                    .args(["mousemove", "--wheel", "-y", &d])
                    .status()
                    .is_ok_and(|s| s.success())
            }
        };
        if ydo_ok {
            return Ok(());
        }
    }
    Err("Control de ratón en Linux requiere `xdotool` (X11) o `ydotool` (Wayland).".into())
}

/// Escribe texto y/o pulsa atajos de teclado en macOS (`System Events`) o Linux (`xdotool`).
pub(super) fn keyboard_action(text: Option<&str>, keys: Option<&str>) -> Result<(), String> {
    let lbl = match (keys, text) {
        (Some(k), _) => format!("Atajo {k}"),
        (None, Some(_)) => "Escribiendo texto".to_string(),
        _ => "Entrada de teclado".to_string(),
    };
    crate::pc_overlay::begin_pc_action(&lbl)?;
    crate::pc_overlay::check_not_aborted()?;

    #[cfg(target_os = "macos")]
    {
        if super::macos_native::keyboard_action_native(text, keys).is_ok() {
            return Ok(());
        }
    }

    if cfg!(target_os = "macos") {
        let mut lines = Vec::new();
        if let Some(t) = text
            && !t.is_empty()
        {
            let esc = t.replace('\\', "\\\\").replace('"', "\\\"");
            lines.push(format!("keystroke \"{esc}\""));
        }
        if let Some(k) = keys
            && !k.trim().is_empty()
        {
            let parts: Vec<String> = k
                .split('+')
                .map(|p| p.trim().to_ascii_lowercase())
                .filter(|p| !p.is_empty())
                .collect();
            let mut mods = Vec::new();
            let mut main_key: Option<&str> = None;
            for p in &parts {
                match p.as_str() {
                    "cmd" | "command" | "meta" | "win" | "super" => mods.push("command down"),
                    "ctrl" | "control" => mods.push("control down"),
                    "alt" | "option" | "opt" => mods.push("option down"),
                    "shift" => mods.push("shift down"),
                    other => main_key = Some(other),
                }
            }
            let using_clause = if mods.is_empty() {
                String::new()
            } else {
                format!(" using {{{}}}", mods.join(", "))
            };
            if let Some(mk) = main_key {
                let key_code: Option<u16> = match mk {
                    "enter" | "return" => Some(36),
                    "tab" => Some(48),
                    "space" => Some(49),
                    "backspace" | "delete" => Some(51),
                    "esc" | "escape" => Some(53),
                    "left" => Some(123),
                    "right" => Some(124),
                    "down" => Some(125),
                    "up" => Some(126),
                    "home" => Some(115),
                    "end" => Some(119),
                    "pageup" => Some(116),
                    "pagedown" => Some(121),
                    _ => None,
                };
                if let Some(code) = key_code {
                    lines.push(format!("key code {code}{using_clause}"));
                } else {
                    let esc_k = mk.replace('\\', "\\\\").replace('"', "\\\"");
                    lines.push(format!("keystroke \"{esc_k}\"{using_clause}"));
                }
            }
        }
        if lines.is_empty() {
            return Ok(());
        }
        let script = format!("tell application \"System Events\"\n{}\nend tell", lines.join("\n"));
        let mut cmd = Command::new("osascript");
        cmd.args(["-e", &script]);
        let out = run_command_with_timeout(&mut cmd, 10, "osascript teclado")?;
        if out.status.success() {
            return Ok(());
        }
        return Err(format!(
            "No se pudo controlar el teclado en macOS (activa Accesibilidad en Ajustes del Sistema → Privacidad y seguridad → Accesibilidad → Cockpit): {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    // Linux (`xdotool` X11, con fallback `wtype` / `ydotool` en Wayland)
    if let Some(t) = text
        && !t.is_empty()
    {
        let typed = Command::new("xdotool")
            .args(["type", "--clearmodifiers", "--", t])
            .status()
            .is_ok_and(|s| s.success())
            || Command::new("wtype")
                .args(["--", t])
                .status()
                .is_ok_and(|s| s.success())
            || Command::new("ydotool")
                .args(["type", "--", t])
                .status()
                .is_ok_and(|s| s.success());
        if !typed {
            return Err("Control de teclado en Linux requiere `xdotool` (X11), `wtype` o `ydotool` (Wayland).".into());
        }
    }
    if let Some(k) = keys
        && !k.trim().is_empty()
    {
        let k_trim = k.trim();
        let sent = Command::new("xdotool")
            .args(["key", "--clearmodifiers", k_trim])
            .status()
            .is_ok_and(|s| s.success())
            || send_wtype_hotkey(k_trim);
        if !sent {
            return Err("Control de atajos en Linux requiere `xdotool` (X11) o `wtype` (Wayland).".into());
        }
    }
    Ok(())
}

fn send_wtype_hotkey(combo: &str) -> bool {
    let parts: Vec<String> = combo
        .split('+')
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return false;
    }
    let mut args: Vec<String> = Vec::new();
    let mut mods: Vec<&str> = Vec::new();
    let mut main_key: Option<&str> = None;
    for p in &parts {
        match p.as_str() {
            "ctrl" | "control" => mods.push("ctrl"),
            "alt" | "option" | "opt" => mods.push("alt"),
            "shift" => mods.push("shift"),
            "meta" | "super" | "win" | "cmd" | "command" => mods.push("logo"),
            other => main_key = Some(other),
        }
    }
    for m in &mods {
        args.push("-M".into());
        args.push((*m).into());
    }
    if let Some(mk) = main_key {
        let key_sym = match mk {
            "enter" | "return" => "Return",
            "tab" => "Tab",
            "space" => "space",
            "backspace" => "BackSpace",
            "delete" => "Delete",
            "esc" | "escape" => "Escape",
            "left" => "Left",
            "right" => "Right",
            "up" => "Up",
            "down" => "Down",
            other => other,
        };
        args.push("-k".into());
        args.push(key_sym.into());
    }
    for m in mods.iter().rev() {
        args.push("-m".into());
        args.push((*m).into());
    }
    Command::new("wtype")
        .args(&args)
        .status()
        .is_ok_and(|s| s.success())
}
