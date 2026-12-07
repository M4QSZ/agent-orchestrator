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
            "No se pudo capturar pantalla en macOS. Activa el permiso en Ajustes del Sistema → Privacidad y seguridad → Grabación de pantalla y audio del sistema → Cockpit, y reinicia Cockpit.".into()
        } else {
            "No se encontró herramienta de captura en Linux (`grim`, `scrot`, `gnome-screenshot` o `import`).".into()
        });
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

/// Límites lógicos de pantalla principal en macOS (CoreGraphics) o Linux.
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
    (0, 0, 1440, 900)
}

/// Inspecciona el árbol de controles accesibles en macOS (System Events / Accessibility).
pub(super) fn inspect_ui_tree(
    window_query: Option<&str>,
    max_nodes: usize,
) -> Result<UiTreeSnapshot, String> {
    if !cfg!(target_os = "macos") {
        return Err("UI tree inspection is currently supported on Windows and macOS.".into());
    }
    let limit = max_nodes.clamp(10, 200);
    let q_json = serde_json::to_string(window_query.unwrap_or("").trim())
        .unwrap_or_else(|_| "\"\"".into());
    let script = format!(
        r#"
var se = Application("System Events");
var query = {q_json}.toLowerCase();
var limit = {limit};
var procs = se.applicationProcesses.whose({{ visible: true }})();
var targetProc = null;
if (query.length > 0) {{
  for (var i = 0; i < procs.length; i++) {{
    var pname = "";
    try {{ pname = String(procs[i].name() || ""); }} catch (e) {{}}
    if (pname.toLowerCase().indexOf(query) !== -1) {{ targetProc = procs[i]; break; }}
    try {{
      var wins = procs[i].windows();
      for (var w = 0; w < wins.length; w++) {{
        var wt = String(wins[w].name() || "");
        if (wt.toLowerCase().indexOf(query) !== -1) {{ targetProc = procs[i]; break; }}
      }}
    }} catch (e) {{}}
    if (targetProc) break;
  }}
}}
if (!targetProc) {{
  for (var i = 0; i < procs.length; i++) {{
    try {{
      if (procs[i].frontmost()) {{
        var pn = String(procs[i].name() || "");
        if (pn.toLowerCase() !== "cockpit" && pn.toLowerCase() !== "orchestrator-ui") {{
          targetProc = procs[i];
          break;
        }}
      }}
    }} catch (e) {{}}
  }}
}}
if (!targetProc) {{
  for (var i = 0; i < procs.length; i++) {{
    var pn = "";
    try {{ pn = String(procs[i].name() || ""); }} catch (e) {{}}
    if (pn && pn.toLowerCase() !== "cockpit" && pn.toLowerCase() !== "orchestrator-ui") {{
      targetProc = procs[i];
      break;
    }}
  }}
}}
if (!targetProc) {{
  JSON.stringify({{ error: "No se encontró ninguna ventana accesible en macOS." }});
}} else {{
  var winTitle = String(targetProc.name() || "");
  var nodes = [];
  var wins = [];
  try {{ wins = targetProc.windows(); }} catch (e) {{}}
  if (wins.length > 0) {{
    try {{ var wt = String(wins[0].name() || ""); if (wt) winTitle = winTitle + " — " + wt; }} catch (e) {{}}
    var elems = [];
    try {{ elems = wins[0].entireContents(); }} catch (e) {{}}
    var nextId = 1;
    for (var idx = 0; idx < elems.length && nodes.length < limit; idx++) {{
      var el = elems[idx];
      var role = "";
      try {{ role = String(el.role() || ""); }} catch (e) {{ continue; }}
      var keep = role === "AXButton" || role === "AXTextField" || role === "AXTextArea"
        || role === "AXComboBox" || role === "AXPopUpButton" || role === "AXCheckBox"
        || role === "AXRadioButton" || role === "AXLink" || role === "AXMenuItem"
        || role === "AXTab" || role === "AXMenuButton" || role === "AXStaticText";
      if (!keep) continue;
      var pos = null, sz = null;
      try {{ pos = el.position(); sz = el.size(); }} catch (e) {{ continue; }}
      if (!pos || !sz || sz[0] < 4 || sz[1] < 4) continue;
      var label = "";
      try {{ label = String(el.title() || ""); }} catch (e) {{}}
      if (!label) {{ try {{ label = String(el.description() || ""); }} catch (e) {{}} }}
      if (!label) {{ try {{ var v = el.value(); if (typeof v === "string") label = v.slice(0, 80); }} catch (e) {{}} }}
      if (!label && role === "AXStaticText") continue;
      var x = Math.round(pos[0]), y = Math.round(pos[1]);
      var w = Math.round(sz[0]), h = Math.round(sz[1]);
      nodes.push({{
        id: nextId++,
        control_type: role.replace(/^AX/, ""),
        name: label.slice(0, 120),
        automation_id: "",
        x: x, y: y, width: w, height: h,
        cx: x + Math.round(w / 2), cy: y + Math.round(h / 2)
      }});
    }}
  }}
  JSON.stringify({{ window_title: winTitle, nodes: nodes }});
}}
"#
    );

    let out = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", &script])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Error ejecutando osascript UI tree: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "No se pudo leer el árbol UI en macOS (activa Accesibilidad en Ajustes del Sistema → Privacidad y seguridad → Accesibilidad → Cockpit): {}",
            stderr.trim()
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

/// Ejecuta acciones de ratón nativas en macOS (CoreGraphics `CGEvent` vía JXA) o Linux (`xdotool`).
pub(super) fn mouse_action(
    action: MouseAction,
    x: i32,
    y: i32,
    end_x: Option<i32>,
    end_y: Option<i32>,
    scroll_delta: i32,
) -> Result<(), String> {
    crate::pc_overlay::begin_pc_action("Control de ratón")?;
    crate::pc_overlay::check_not_aborted()?;

    if cfg!(target_os = "macos") {
        let ex = end_x.unwrap_or(x);
        let ey = end_y.unwrap_or(y);
        let action_tag = match action {
            MouseAction::Move => "move",
            MouseAction::Click => "click",
            MouseAction::DoubleClick => "double_click",
            MouseAction::RightClick => "right_click",
            MouseAction::Drag => "drag",
            MouseAction::Scroll => "scroll",
        };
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
        let out = Command::new("osascript")
            .args(["-l", "JavaScript", "-e", &script])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("Error ejecutando osascript mouse: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        return Err(format!(
            "No se pudo controlar el ratón en macOS (activa Accesibilidad en Ajustes del Sistema → Privacidad y seguridad → Accesibilidad → Cockpit): {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    // Linux (`xdotool`)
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
        Ok(())
    } else {
        Err("Control de ratón en Linux requiere `xdotool` instalado.".into())
    }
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
        let out = Command::new("osascript")
            .args(["-e", &script])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("Error ejecutando osascript teclado: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        return Err(format!(
            "No se pudo controlar el teclado en macOS (activa Accesibilidad en Ajustes del Sistema → Privacidad y seguridad → Accesibilidad → Cockpit): {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    // Linux (`xdotool`)
    if let Some(t) = text
        && !t.is_empty()
        && !Command::new("xdotool")
            .args(["type", "--clearmodifiers", "--", t])
            .status()
            .is_ok_and(|s| s.success())
    {
        return Err("Control de teclado en Linux requiere `xdotool` instalado.".into());
    }
    if let Some(k) = keys
        && !k.trim().is_empty()
        && !Command::new("xdotool")
            .args(["key", "--clearmodifiers", k.trim()])
            .status()
            .is_ok_and(|s| s.success())
    {
        return Err("Control de atajos en Linux requiere `xdotool` instalado.".into());
    }
    Ok(())
}
