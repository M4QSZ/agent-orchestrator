//! Renderizador tipográfico real (HTML/CSS + Google Fonts + Chrome/Edge headless, 0 ventanas cmd)
//! para `contact_sheet.png` y `sales_mockup.png` nivel revista/Etsy, con fallback automático a `render.rs`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::palette::{blend_hex, ensure_contrast_ink, normalize_hex, parse_rgb};
use super::render::{
    ContactSheetOptions, MockupOptions, render_contact_sheet as render_contact_sheet_rust,
    render_sales_mockup as render_sales_mockup_rust,
};
use super::types::{DesignPack, ElementKind, SlideSpec, TextAlign, VerticalAlign};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn rgba_css(hex: &str, alpha: f32) -> String {
    let (r, g, b) = parse_rgb(hex);
    if alpha >= 0.995 {
        format!("rgb({r},{g},{b})")
    } else {
        format!("rgba({r},{g},{b},{:.3})", alpha.clamp(0.0, 1.0))
    }
}

fn path_to_file_url(p: &Path) -> String {
    let abs = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let raw = abs.to_string_lossy().replace('\\', "/");
    let clean = raw.strip_prefix("//?/").unwrap_or(&raw);
    let encoded = clean.replace(' ', "%20").replace('#', "%23");
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

/// Busca Chrome o Edge/Chromium instalado en el SO sin pedir descargas al usuario.
pub fn find_headless_browser() -> Option<PathBuf> {
    if let Some(chrome) = crate::bridges::find_chrome_executable() {
        return Some(chrome);
    }
    #[cfg(windows)]
    {
        for var in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(var) {
                let edge = PathBuf::from(&base)
                    .join("Microsoft")
                    .join("Edge")
                    .join("Application")
                    .join("msedge.exe");
                if edge.is_file() {
                    return Some(edge);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        for p in [
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        ] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let names = [
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "microsoft-edge-stable",
            "brave-browser",
        ];
        if let Ok(paths) = std::env::var("PATH") {
            for dir in std::env::split_paths(&paths) {
                for n in names {
                    let cand = dir.join(n);
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
        }
        for base in ["/usr/bin", "/usr/local/bin", "/snap/bin"] {
            for n in names {
                let cand = PathBuf::from(base).join(n);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

fn google_fonts_link(pack: &DesignPack) -> String {
    let mut families = BTreeSet::new();
    families.insert(pack.brand.fonts.heading.trim().to_string());
    families.insert(pack.brand.fonts.body.trim().to_string());
    for slide in &pack.slides {
        for el in &slide.elements {
            if let Some(f) = el.font_family.as_deref() {
                let t = f.trim();
                if !t.is_empty() {
                    families.insert(t.to_string());
                }
            }
        }
    }
    let query: Vec<String> = families
        .into_iter()
        .filter(|f| !f.is_empty())
        .map(|f| format!("family={}:ital,wght@0,400;0,600;0,700;1,400", f.replace(' ', "+")))
        .collect();
    if query.is_empty() {
        String::new()
    } else {
        format!(
            r#"<link rel="stylesheet" href="https://fonts.googleapis.com/css2?{}&display=swap">"#,
            query.join("&")
        )
    }
}

fn font_css_stack(font: &str) -> String {
    let clean = font.trim().replace('"', "");
    let low = clean.to_ascii_lowercase();
    let fallback = if low.contains("playfair")
        || low.contains("lora")
        || low.contains("cormorant")
        || low.contains("merriweather")
        || low.contains("serif")
        || low.contains("cinzel")
        || low.contains("bodoni")
        || low.contains("seasons")
        || low.contains("didot")
        || low.contains("garamond")
    {
        "Georgia, 'Times New Roman', serif"
    } else if low.contains("script") || low.contains("caveat") || low.contains("pacifico") || low.contains("brittany") {
        "'Brush Script MT', cursive"
    } else {
        "'Segoe UI', -apple-system, BlinkMacSystemFont, sans-serif"
    };
    format!("'{clean}', {fallback}")
}

fn render_slide_html(pack: &DesignPack, slide: &SlideSpec, target_w: u32, show_safe_zones: bool) -> (String, u32, u32) {
    let info = pack.format_info();
    let scale = target_w as f32 / info.width_px.max(1) as f32;
    let target_h = ((info.height_px as f32 * scale).round() as u32).max(64);
    let px_per_pt = (info.dpi / 72.0).max(1.0);

    let bg_img_css = slide
        .background_image
        .as_deref()
        .map(Path::new)
        .filter(|p| p.is_file())
        .map(|p| format!("background-image:url('{}');background-size:cover;background-position:center;", path_to_file_url(p)))
        .unwrap_or_default();

    let mut body = String::new();
    for el in &slide.elements {
        let x = el.x * scale;
        let y = el.y * scale;
        let w = (el.w * scale).max(1.0);
        let h = (el.h * scale).max(1.0);

        let mut style = format!(
            "position:absolute;left:{x:.2}px;top:{y:.2}px;width:{w:.2}px;height:{h:.2}px;box-sizing:border-box;"
        );

        match el.kind {
            ElementKind::Line => {
                let col = rgba_css(
                    el.stroke
                        .as_deref()
                        .or(el.fill.as_deref())
                        .unwrap_or(&pack.brand.palette.accent),
                    el.fill_alpha,
                );
                let th = (el.stroke_width * scale).max(1.5);
                body.push_str(&format!(
                    r#"<div style="position:absolute;left:{x:.2}px;top:{:.2}px;width:{w:.2}px;height:{th:.2}px;background:{col};border-radius:999px;"></div>"#,
                    y + (h - th) * 0.5
                ));
                continue;
            }
            ElementKind::Ellipse => {
                if let Some(fill) = el.fill.as_deref() {
                    style.push_str(&format!("background:{};", rgba_css(fill, el.fill_alpha)));
                }
                if let Some(st) = el.stroke.as_deref()
                    && el.stroke_width > 0.0
                {
                    style.push_str(&format!(
                        "border:{:.2}px solid {};",
                        (el.stroke_width * scale).max(1.0),
                        rgba_css(st, 1.0)
                    ));
                }
                style.push_str("border-radius:50%;");
            }
            ElementKind::Pill => {
                let fill = el.fill.as_deref().unwrap_or(&pack.brand.palette.accent);
                style.push_str(&format!("background:{};border-radius:999px;", rgba_css(fill, el.fill_alpha)));
            }
            ElementKind::PhotoPlaceholder => {
                let bg = el.fill.clone().unwrap_or_else(|| {
                    blend_hex(&pack.brand.palette.accent_secondary, &pack.brand.palette.surface, 0.45)
                });
                let rad = if el.corner_radius_pct >= 45.0 {
                    "50%".to_string()
                } else {
                    format!("{:.2}px", (el.corner_radius_pct / 100.0) * w.min(h))
                };
                let border = el.stroke.as_deref().unwrap_or(&pack.brand.palette.accent);
                let lbl = html_escape(el.aspect_label.as_deref().unwrap_or("[FOTO · Canva Frame]"));
                let ink = normalize_hex(&pack.brand.palette.ink_muted);
                let fs = (10.5 * (target_w as f32 / 380.0)).clamp(8.0, 15.0);
                body.push_str(&format!(
                    r#"<div style="{style}background:repeating-linear-gradient(135deg,{bg1},{bg1} 10px,{bg2} 10px,{bg2} 20px);border:1.5px dashed {bd};border-radius:{rad};display:flex;align-items:center;justify-content:center;text-align:center;padding:8px;color:{ink};font-family:{ff};font-size:{fs:.1}px;font-weight:600;letter-spacing:0.4px;overflow:hidden;">{lbl}</div>"#,
                    bg1 = rgba_css(&bg, 0.85),
                    bg2 = rgba_css(&pack.brand.palette.surface, 0.65),
                    bd = rgba_css(border, 0.85),
                    ff = font_css_stack(&pack.brand.fonts.body),
                ));
                continue;
            }
            ElementKind::Image => {
                if let Some(p) = el.image_path.as_deref().map(Path::new).filter(|p| p.is_file()) {
                    body.push_str(&format!(
                        r#"<img src="{}" style="{style}object-fit:cover;border-radius:{:.2}px;">"#,
                        path_to_file_url(p),
                        (el.corner_radius_pct / 100.0) * w.min(h)
                    ));
                    continue;
                }
            }
            ElementKind::RoundRect | ElementKind::Rect | ElementKind::Text => {
                if let Some(fill) = el.fill.as_deref() {
                    style.push_str(&format!("background:{};", rgba_css(fill, el.fill_alpha)));
                }
                if let Some(st) = el.stroke.as_deref()
                    && el.stroke_width > 0.0
                {
                    style.push_str(&format!(
                        "border:{:.2}px solid {};",
                        (el.stroke_width * scale).max(1.0),
                        rgba_css(st, 1.0)
                    ));
                }
                if el.kind == ElementKind::RoundRect {
                    style.push_str(&format!(
                        "border-radius:{:.2}px;",
                        (el.corner_radius_pct / 100.0) * w.min(h)
                    ));
                }
            }
        }

        if let Some(txt) = el.effective_text() {
            let pad = el.padding * scale;
            let font_px = (el.font_size_pt * px_per_pt * scale).max(7.0);
            let ff = font_css_stack(el.font_family.as_deref().unwrap_or(&pack.brand.fonts.body));
            let ink = normalize_hex(el.text_color.as_deref().unwrap_or(&pack.brand.palette.ink));
            let weight = if el.bold { "700" } else { "400" };
            let fstyle = if el.italic { "italic" } else { "normal" };
            let (ta, jc) = match if el.kind == ElementKind::Pill { TextAlign::Center } else { el.align } {
                TextAlign::Left => ("left", "flex-start"),
                TextAlign::Center => ("center", "center"),
                TextAlign::Right => ("right", "flex-end"),
            };
            let ai = match if el.kind == ElementKind::Pill { VerticalAlign::Middle } else { el.valign } {
                VerticalAlign::Top => "flex-start",
                VerticalAlign::Middle => "center",
                VerticalAlign::Bottom => "flex-end",
            };
            let ls = if el.letter_spacing.abs() > 0.05 {
                format!("letter-spacing:{:.2}px;", el.letter_spacing * scale)
            } else {
                String::new()
            };
            let html_txt = html_escape(&txt).replace('\n', "<br>");
            body.push_str(&format!(
                r#"<div style="{style}padding:{pad:.2}px;display:flex;align-items:{ai};justify-content:{jc};overflow:hidden;"><div style="width:100%;font-family:{ff};font-size:{font_px:.2}px;font-weight:{weight};font-style:{fstyle};line-height:{:.2};text-align:{ta};color:{ink};{ls}word-wrap:break-word;">{html_txt}</div></div>"#,
                el.line_height.clamp(1.0, 2.2)
            ));
        } else {
            body.push_str(&format!(r#"<div style="{style}"></div>"#));
        }
    }

    if show_safe_zones {
        let sz = &info.safe_zone;
        body.push_str(&format!(
            r#"<div style="position:absolute;left:{:.2}px;top:{:.2}px;width:{:.2}px;height:{:.2}px;border:1px dashed rgba(220,72,72,0.5);pointer-events:none;box-sizing:border-box;"></div>"#,
            sz.left * scale,
            sz.top * scale,
            (info.width_px as f32 - sz.left - sz.right) * scale,
            (info.height_px as f32 - sz.top - sz.bottom) * scale,
        ));
        for b in &sz.blocked_rects {
            body.push_str(&format!(
                r#"<div style="position:absolute;left:{:.2}px;top:{:.2}px;width:{:.2}px;height:{:.2}px;background:rgba(220,56,56,0.16);pointer-events:none;"></div>"#,
                b.x * scale,
                b.y * scale,
                b.w * scale,
                b.h * scale,
            ));
        }
    }

    let slide_div = format!(
        r#"<div style="position:relative;width:{target_w}px;height:{target_h}px;background:{};overflow:hidden;border-radius:6px;box-shadow:0 12px 30px rgba(0,0,0,0.28);{bg_img_css}">{body}</div>"#,
        normalize_hex(&slide.background_hex)
    );
    (slide_div, target_w, target_h)
}

fn capture_html_with_headless_browser(html: &str, width: u32, height: u32, out_png: &Path) -> Result<(), String> {
    if cfg!(test) {
        return Err("headless skipped in unit tests".into());
    }
    let Some(browser) = find_headless_browser() else {
        return Err("No Chrome/Edge executable found".into());
    };
    let tmp_dir = std::env::temp_dir().join(format!(
        "cockpit_canva_render_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let html_path = tmp_dir.join("render.html");
    let profile_dir = tmp_dir.join("profile");
    fs::write(&html_path, html.as_bytes()).map_err(|e| e.to_string())?;

    let mut cmd = Command::new(&browser);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--hide-scrollbars",
        "--force-device-scale-factor=1",
        "--virtual-time-budget=2500",
        &format!("--user-data-dir={}", profile_dir.display()),
        &format!("--window-size={width},{height}"),
        &format!("--screenshot={}", out_png.display()),
        &path_to_file_url(&html_path),
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // Linux containers/root sessions require --no-sandbox for headless Chromium
        if std::env::var("USER").as_deref() == Ok("root") {
            cmd.arg("--no-sandbox");
        }
    }

    let status = cmd.status().map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&tmp_dir);

    if status.success() && out_png.metadata().map(|m| m.len() > 1024).unwrap_or(false) {
        Ok(())
    } else {
        Err(format!("Headless browser exit={status:?}"))
    }
}

/// Renderiza `contact_sheet.png` con tipografía Google Fonts real (Chrome/Edge headless) o fallback Rust.
pub fn render_contact_sheet_hq(
    pack: &DesignPack,
    out_path: &Path,
    opts: &ContactSheetOptions,
) -> Result<(PathBuf, &'static str), String> {
    if pack.slides.is_empty() {
        return Err("Pack vacío: no se puede renderizar contact_sheet.".into());
    }
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let count = pack.slides.len().min(opts.max_slides.max(1));
    let cols = opts.cols.clamp(1, 4).min(count);
    let rows = count.div_ceil(cols);
    let tile_w = opts.tile_width.clamp(220, 640);
    let gap = 28u32;
    let header_h = 72u32;
    let label_h = 30u32;

    let mut cards_html = String::new();
    let mut tile_h = 300u32;
    for (idx, slide) in pack.slides.iter().take(count).enumerate() {
        let (s_html, _, th) = render_slide_html(pack, slide, tile_w, opts.show_safe_zones);
        tile_h = th;
        let role_lbl = html_escape(if slide.role.is_empty() { &slide.id } else { &slide.role });
        cards_html.push_str(&format!(
            r#"<div style="display:flex;flex-direction:column;gap:8px;">{s_html}<div style="font-size:12px;color:#b8b4ac;font-weight:500;letter-spacing:0.3px;">{:02} · {role_lbl}</div></div>"#,
            idx + 1
        ));
    }

    let canvas_w = gap * 2 + cols as u32 * tile_w + (cols as u32 - 1) * gap;
    let canvas_h = header_h + gap * 2 + rows as u32 * (tile_h + label_h) + (rows as u32 - 1) * gap;
    let fonts = google_fonts_link(pack);
    let html = format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8">{fonts}<style>
body{{margin:0;padding:0;width:{canvas_w}px;height:{canvas_h}px;background:#16161a;color:#f3f1ed;font-family:'DM Sans','Segoe UI',sans-serif;overflow:hidden;}}
.hdr{{height:{header_h}px;padding:0 {gap}px;display:flex;align-items:center;justify-content:space-between;border-bottom:1px solid rgba(255,255,255,0.08);box-sizing:border-box;}}
.grid{{padding:{gap}px;display:grid;grid-template-columns:repeat({cols},{tile_w}px);gap:{gap}px;box-sizing:border-box;}}
</style></head><body>
<div class="hdr">
  <div style="font-size:18px;font-weight:700;letter-spacing:0.5px;">CANVA STUDIO · {}</div>
  <div style="font-size:13px;color:#a8a49c;">{} slides · {}×{}px · {} / {}</div>
</div>
<div class="grid">{cards_html}</div>
</body></html>"#,
        html_escape(&pack.pack_name),
        pack.slides.len(),
        pack.width_px,
        pack.height_px,
        html_escape(&pack.brand.fonts.heading),
        html_escape(&pack.brand.fonts.body),
    );

    if capture_html_with_headless_browser(&html, canvas_w, canvas_h, out_path).is_ok() {
        return Ok((out_path.to_path_buf(), "chrome_headless"));
    }
    render_contact_sheet_rust(pack, out_path, opts).map(|p| (p, "rust_fallback"))
}

/// Renderiza portada mockup Etsy/Gumroad/IG (2000x1500) con tipografía real o fallback Rust.
pub fn render_sales_mockup_hq(
    pack: &DesignPack,
    out_path: &Path,
    opts: &MockupOptions,
) -> Result<(PathBuf, &'static str), String> {
    if pack.slides.is_empty() {
        return Err("Pack vacío: no se puede generar mockup.".into());
    }
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let w = opts.width_px.clamp(1200, 2400);
    let h = opts.height_px.clamp(900, 1800);
    let bg_base = blend_hex(&pack.brand.palette.bg, &pack.brand.palette.accent_secondary, 0.24);
    let ink = ensure_contrast_ink(&bg_base, &pack.brand.palette.ink, 7.0);
    let muted = ensure_contrast_ink(&bg_base, &pack.brand.palette.ink_muted, 4.5);
    let acc = normalize_hex(&pack.brand.palette.accent);
    let pill_ink = ensure_contrast_ink(&acc, "#FFFFFF", 4.6);

    let show_n = pack.slides.len().min(6);
    let cols = show_n.min(3) as u32;
    let rows = (show_n as u32).div_ceil(cols);
    let avail_w = w.saturating_sub(180);
    let avail_h = h.saturating_sub(380);
    let gap = 32u32;
    let aspect = pack.height_px.max(1) as f32 / pack.width_px.max(1) as f32;
    let max_tw = (avail_w.saturating_sub(gap * (cols - 1))) / cols;
    let max_th = (avail_h.saturating_sub(gap * (rows - 1))) / rows;
    let tile_w = max_tw.min(((max_th as f32) / aspect).floor() as u32).clamp(180, 540);

    let mut tiles_html = String::new();
    for slide in pack.slides.iter().take(show_n) {
        let (s_html, _, _) = render_slide_html(pack, slide, tile_w, false);
        tiles_html.push_str(&s_html);
    }

    let fonts = google_fonts_link(pack);
    let html = format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8">{fonts}<style>
body{{margin:0;padding:0;width:{w}px;height:{h}px;background:{bg_base};position:relative;overflow:hidden;display:flex;flex-direction:column;align-items:center;box-sizing:border-box;padding-top:52px;}}
.orb1{{position:absolute;left:-14%;top:-18%;width:54%;height:64%;border-radius:50%;background:{orb1};}}
.orb2{{position:absolute;right:-10%;bottom:-14%;width:48%;height:56%;border-radius:50%;background:{orb2};}}
.hero{{position:relative;z-index:2;text-align:center;display:flex;flex-direction:column;align-items:center;gap:14px;margin-bottom:34px;max-width:86%;}}
.badge{{background:{acc};color:{pill_ink};padding:10px 28px;border-radius:999px;font-family:{bf};font-size:18px;font-weight:700;letter-spacing:1.4px;text-transform:uppercase;}}
.title{{font-family:{hf};font-size:56px;font-weight:700;color:{ink};line-height:1.08;}}
.sub{{font-family:{bf};font-size:22px;color:{muted};}}
.grid{{position:relative;z-index:2;display:grid;grid-template-columns:repeat({cols},{tile_w}px);gap:{gap}px;align-items:center;justify-content:center;}}
</style></head><body>
<div class="orb1"></div><div class="orb2"></div>
<div class="hero">
  <div class="badge">{}</div>
  <div class="title">{}</div>
  <div class="sub">{}</div>
</div>
<div class="grid">{tiles_html}</div>
</body></html>"#,
        html_escape(&opts.badge),
        html_escape(&opts.headline),
        html_escape(&opts.subtitle),
        orb1 = rgba_css(&pack.brand.palette.accent_secondary, 0.35),
        orb2 = rgba_css(&pack.brand.palette.accent, 0.18),
        hf = font_css_stack(&pack.brand.fonts.heading),
        bf = font_css_stack(&pack.brand.fonts.body),
    );

    if capture_html_with_headless_browser(&html, w, h, out_path).is_ok() {
        return Ok((out_path.to_path_buf(), "chrome_headless"));
    }
    render_sales_mockup_rust(pack, out_path, opts).map(|p| (p, "rust_fallback"))
}
