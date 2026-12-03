//! Renderizador PNG nativo en Rust (`contact_sheet`, fondos/texturas procedurales y mockup portada Etsy/IG).
//!
//! 0 dependencias externas (sin LibreOffice ni Python): genera vistas previas en milisegundos
//! para QA visual automático y aprobación instantánea del usuario.

use std::fs;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

use super::palette::{blend_hex, ensure_contrast_ink, parse_rgb};
use super::types::{BrandKit, DesignPack, ElementKind, SlideSpec, TextAlign, VerticalAlign};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundStyle {
    #[default]
    PaperGrain,
    SoftGradient,
    ArchMinimal,
    OrganicBlobs,
    GridEditorial,
    Linen,
}

impl BackgroundStyle {
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "gradient" | "soft_gradient" | "degradado" => Self::SoftGradient,
            "arch" | "arch_minimal" | "arco" => Self::ArchMinimal,
            "blobs" | "organic_blobs" | "organico" => Self::OrganicBlobs,
            "grid" | "grid_editorial" | "cuadricula" => Self::GridEditorial,
            "linen" | "lino" | "tela" => Self::Linen,
            _ => Self::PaperGrain,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ContactSheetOptions {
    pub cols: usize,
    pub tile_width: u32,
    pub show_safe_zones: bool,
    pub max_slides: usize,
}

impl Default for ContactSheetOptions {
    fn default() -> Self {
        Self {
            cols: 3,
            tile_width: 380,
            show_safe_zones: true,
            max_slides: 12,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MockupOptions {
    pub headline: String,
    pub badge: String,
    pub subtitle: String,
    pub width_px: u32,
    pub height_px: u32,
}

fn rgba_from_hex(hex: &str, alpha: f32) -> Rgba<u8> {
    let (r, g, b) = parse_rgb(hex);
    Rgba([r, g, b, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8])
}

fn blend_pixel(img: &mut RgbaImage, x: i32, y: i32, src: Rgba<u8>) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let a = src[3] as f32 / 255.0;
    if a <= 0.001 {
        return;
    }
    let dst = img.get_pixel_mut(x as u32, y as u32);
    if a >= 0.996 {
        *dst = Rgba([src[0], src[1], src[2], 255]);
        return;
    }
    let inv = 1.0 - a;
    dst[0] = (src[0] as f32 * a + dst[0] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    dst[1] = (src[1] as f32 * a + dst[1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    dst[2] = (src[2] as f32 * a + dst[2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    dst[3] = 255;
}

fn fill_rect(img: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, col: Rgba<u8>) {
    let x0 = x.floor().max(0.0) as i32;
    let y0 = y.floor().max(0.0) as i32;
    let x1 = (x + w).ceil().min(img.width() as f32) as i32;
    let y1 = (y + h).ceil().min(img.height() as f32) as i32;
    for py in y0..y1 {
        for px in x0..x1 {
            blend_pixel(img, px, py, col);
        }
    }
}

fn fill_round_rect(img: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, radius: f32, col: Rgba<u8>) {
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.5 {
        fill_rect(img, x, y, w, h, col);
        return;
    }
    let x0 = x.floor().max(0.0) as i32;
    let y0 = y.floor().max(0.0) as i32;
    let x1 = (x + w).ceil().min(img.width() as f32) as i32;
    let y1 = (y + h).ceil().min(img.height() as f32) as i32;
    let r2 = r * r;
    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let dx = if fx < x + r {
                (x + r) - fx
            } else if fx > x + w - r {
                fx - (x + w - r)
            } else {
                0.0
            };
            let dy = if fy < y + r {
                (y + r) - fy
            } else if fy > y + h - r {
                fy - (y + h - r)
            } else {
                0.0
            };
            if dx * dx + dy * dy <= r2 {
                blend_pixel(img, px, py, col);
            }
        }
    }
}

fn stroke_rect(img: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, t: f32, col: Rgba<u8>, dashed: bool) {
    let thick = t.max(1.0).round() as i32;
    let x0 = x.round() as i32;
    let y0 = y.round() as i32;
    let x1 = (x + w).round() as i32;
    let y1 = (y + h).round() as i32;
    for k in 0..thick {
        for px in x0..x1 {
            if !dashed || ((px / 6) % 2 == 0) {
                blend_pixel(img, px, y0 + k, col);
                blend_pixel(img, px, y1 - 1 - k, col);
            }
        }
        for py in y0..y1 {
            if !dashed || ((py / 6) % 2 == 0) {
                blend_pixel(img, x0 + k, py, col);
                blend_pixel(img, x1 - 1 - k, py, col);
            }
        }
    }
}

fn fill_ellipse(img: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, col: Rgba<u8>) {
    let rx = (w * 0.5).max(0.5);
    let ry = (h * 0.5).max(0.5);
    let cx = x + rx;
    let cy = y + ry;
    let x0 = x.floor().max(0.0) as i32;
    let y0 = y.floor().max(0.0) as i32;
    let x1 = (x + w).ceil().min(img.width() as f32) as i32;
    let y1 = (y + h).ceil().min(img.height() as f32) as i32;
    for py in y0..y1 {
        let dy = (py as f32 + 0.5 - cy) / ry;
        for px in x0..x1 {
            let dx = (px as f32 + 0.5 - cx) / rx;
            if dx * dx + dy * dy <= 1.0 {
                blend_pixel(img, px, py, col);
            }
        }
    }
}

fn draw_line_seg(img: &mut RgbaImage, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, col: Rgba<u8>) {
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).ceil().max(1.0) as i32;
    let half = (thick * 0.5).max(0.5);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let px = x0 + (x1 - x0) * t;
        let py = y0 + (y1 - y0) * t;
        fill_rect(img, px - half, py - half, thick.max(1.0), thick.max(1.0), col);
    }
}

/// Mapa compacto 5x7 ASCII + acentos latinos básicos para rasterizar tipografía nítida sin fuentes del SO.
fn glyph_5x7(ch: char) -> [u8; 7] {
    let c = match ch {
        'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => 'A',
        'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'E',
        'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'I',
        'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => 'O',
        'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'U',
        'ñ' | 'Ñ' => 'N',
        '¡' => '!',
        '¿' => '?',
        other => other.to_ascii_uppercase(),
    };
    match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '-' | '—' | '–' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '?' => [0x0E, 0x11, 0x01, 0x06, 0x04, 0x00, 0x04],
        '%' => [0x19, 0x1A, 0x02, 0x04, 0x08, 0x0B, 0x13],
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        '#' => [0x0A, 0x1F, 0x0A, 0x0A, 0x1F, 0x0A, 0x00],
        '[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
        ']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '·' | '•' => [0x00, 0x00, 0x0C, 0x0C, 0x00, 0x00, 0x00],
        ' ' => [0x00; 7],
        _ => [0x00, 0x00, 0x04, 0x0E, 0x04, 0x00, 0x00],
    }
}

fn draw_text_line(img: &mut RgbaImage, text: &str, x: f32, y: f32, scale: f32, col: Rgba<u8>) {
    let s = scale.max(1.0);
    let step = 6.0 * s;
    let mut cx = x;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits & (1 << (4 - rx))) != 0 {
                    fill_rect(img, cx + rx as f32 * s, y + ry as f32 * s, s.ceil(), s.ceil(), col);
                }
            }
        }
        cx += step;
    }
}

fn draw_wrapped_text(
    img: &mut RgbaImage,
    text: &str,
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    font_px: f32,
    align: TextAlign,
    valign: VerticalAlign,
    col: Rgba<u8>,
) {
    let scale = (font_px / 9.0).clamp(1.0, 10.0);
    let char_w = 6.0 * scale;
    let line_h = 9.5 * scale;
    let max_chars = ((bw / char_w).floor() as usize).max(1);

    let mut lines: Vec<String> = Vec::new();
    for para in text.split('\n') {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            if cur.is_empty() {
                cur.push_str(word);
            } else if cur.chars().count() + 1 + word.chars().count() <= max_chars {
                cur.push(' ');
                cur.push_str(word);
            } else {
                lines.push(cur);
                cur = word.to_string();
            }
        }
        lines.push(cur);
    }

    let total_h = lines.len() as f32 * line_h;
    let start_y = match valign {
        VerticalAlign::Top => by,
        VerticalAlign::Middle => by + ((bh - total_h) * 0.5).max(0.0),
        VerticalAlign::Bottom => by + (bh - total_h).max(0.0),
    };

    for (idx, line) in lines.iter().enumerate() {
        let ly = start_y + idx as f32 * line_h;
        if ly + line_h * 0.6 > by + bh + 4.0 {
            break;
        }
        let lw = line.chars().count() as f32 * char_w;
        let lx = match align {
            TextAlign::Left => bx,
            TextAlign::Center => bx + ((bw - lw) * 0.5).max(0.0),
            TextAlign::Right => bx + (bw - lw).max(0.0),
        };
        draw_text_line(img, line, lx, ly, scale, col);
    }
}

/// Renderiza un slide individual a una imagen `RgbaImage` de tamaño `target_w x target_h`.
pub fn render_slide_image(
    pack: &DesignPack,
    slide: &SlideSpec,
    target_w: u32,
    show_safe_zones: bool,
) -> RgbaImage {
    let info = pack.format_info();
    let scale = target_w as f32 / info.width_px.max(1) as f32;
    let target_h = ((info.height_px as f32 * scale).round() as u32).max(64);
    let mut img = RgbaImage::from_pixel(target_w, target_h, rgba_from_hex(&slide.background_hex, 1.0));

    // Fondo de imagen opcional si existe en disco
    if let Some(bg_path) = slide.background_image.as_deref()
        && let Ok(bg_img) = image::open(bg_path)
    {
        let resized = bg_img
            .resize_exact(target_w, target_h, image::imageops::FilterType::Triangle)
            .to_rgba8();
        img = resized;
    }

    let px_per_pt = (info.dpi / 72.0).max(1.0);
    for el in &slide.elements {
        let x = el.x * scale;
        let y = el.y * scale;
        let w = (el.w * scale).max(1.0);
        let h = (el.h * scale).max(1.0);

        match el.kind {
            ElementKind::Line => {
                let col = rgba_from_hex(
                    el.stroke
                        .as_deref()
                        .or(el.fill.as_deref())
                        .unwrap_or(&pack.brand.palette.accent),
                    el.fill_alpha,
                );
                draw_line_seg(&mut img, x, y + h * 0.5, x + w, y + h * 0.5, (el.stroke_width * scale).max(1.0), col);
            }
            ElementKind::Ellipse => {
                if let Some(fill) = el.fill.as_deref() {
                    fill_ellipse(&mut img, x, y, w, h, rgba_from_hex(fill, el.fill_alpha));
                }
            }
            ElementKind::Pill => {
                let fill = el.fill.as_deref().unwrap_or(&pack.brand.palette.accent);
                fill_round_rect(&mut img, x, y, w, h, h * 0.5, rgba_from_hex(fill, el.fill_alpha));
            }
            ElementKind::PhotoPlaceholder => {
                let bg = el
                    .fill
                    .clone()
                    .unwrap_or_else(|| blend_hex(&pack.brand.palette.accent_secondary, &pack.brand.palette.surface, 0.45));
                let r = (el.corner_radius_pct / 100.0) * w.min(h);
                if el.corner_radius_pct >= 45.0 {
                    fill_ellipse(&mut img, x, y, w, h, rgba_from_hex(&bg, 0.85));
                } else {
                    fill_round_rect(&mut img, x, y, w, h, r, rgba_from_hex(&bg, 0.85));
                }
                let border_col = rgba_from_hex(el.stroke.as_deref().unwrap_or(&pack.brand.palette.accent), 0.75);
                stroke_rect(&mut img, x, y, w, h, 1.5, border_col, true);
                draw_line_seg(&mut img, x + 6.0, y + 6.0, x + w - 6.0, y + h - 6.0, 1.0, Rgba([border_col[0], border_col[1], border_col[2], 70]));
                draw_line_seg(&mut img, x + w - 6.0, y + 6.0, x + 6.0, y + h - 6.0, 1.0, Rgba([border_col[0], border_col[1], border_col[2], 70]));
                let lbl = el.aspect_label.as_deref().unwrap_or("FOTO FRAME");
                draw_wrapped_text(
                    &mut img,
                    lbl,
                    x + 6.0,
                    y + 6.0,
                    (w - 12.0).max(8.0),
                    (h - 12.0).max(8.0),
                    (11.0 * (target_w as f32 / 380.0)).max(9.0),
                    TextAlign::Center,
                    VerticalAlign::Middle,
                    rgba_from_hex(&pack.brand.palette.ink_muted, 0.95),
                );
            }
            ElementKind::Image => {
                if let Some(path) = el.image_path.as_deref()
                    && let Ok(sub) = image::open(path)
                {
                    let rw = (w.round() as u32).max(1);
                    let rh = (h.round() as u32).max(1);
                    let res = sub.resize_exact(rw, rh, image::imageops::FilterType::Triangle).to_rgba8();
                    for (sx, sy, px) in res.enumerate_pixels() {
                        blend_pixel(&mut img, x.round() as i32 + sx as i32, y.round() as i32 + sy as i32, *px);
                    }
                }
            }
            ElementKind::RoundRect | ElementKind::Rect | ElementKind::Text => {
                if let Some(fill) = el.fill.as_deref() {
                    let r = if el.kind == ElementKind::RoundRect {
                        (el.corner_radius_pct / 100.0) * w.min(h)
                    } else {
                        0.0
                    };
                    fill_round_rect(&mut img, x, y, w, h, r, rgba_from_hex(fill, el.fill_alpha));
                }
                if let Some(stroke) = el.stroke.as_deref()
                    && el.stroke_width > 0.0
                {
                    stroke_rect(&mut img, x, y, w, h, (el.stroke_width * scale).max(1.0), rgba_from_hex(stroke, 1.0), false);
                }
            }
        }

        if let Some(txt) = el.effective_text() {
            let pad = el.padding * scale;
            let ink = rgba_from_hex(
                el.text_color.as_deref().unwrap_or(&pack.brand.palette.ink),
                1.0,
            );
            let font_px = el.font_size_pt * px_per_pt * scale;
            draw_wrapped_text(
                &mut img,
                &txt,
                x + pad,
                y + pad,
                (w - pad * 2.0).max(8.0),
                (h - pad * 2.0).max(8.0),
                font_px,
                if el.kind == ElementKind::Pill {
                    TextAlign::Center
                } else {
                    el.align
                },
                if el.kind == ElementKind::Pill {
                    VerticalAlign::Middle
                } else {
                    el.valign
                },
                ink,
            );
        }
    }

    if show_safe_zones {
        let sz = &info.safe_zone;
        stroke_rect(
            &mut img,
            sz.left * scale,
            sz.top * scale,
            (info.width_px as f32 - sz.left - sz.right) * scale,
            (info.height_px as f32 - sz.top - sz.bottom) * scale,
            1.0,
            Rgba([220, 72, 72, 110]),
            true,
        );
        for b in &sz.blocked_rects {
            fill_rect(
                &mut img,
                b.x * scale,
                b.y * scale,
                b.w * scale,
                b.h * scale,
                Rgba([220, 56, 56, 38]),
            );
        }
    }

    img
}

/// Genera la hoja de contacto (`contact_sheet.png`) 2x2 / 3x2 / 3x3 de todos los slides del pack.
pub fn render_contact_sheet(
    pack: &DesignPack,
    out_path: &Path,
    opts: &ContactSheetOptions,
) -> Result<PathBuf, String> {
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

    let tiles: Vec<RgbaImage> = pack
        .slides
        .iter()
        .take(count)
        .map(|s| render_slide_image(pack, s, opts.tile_width.clamp(180, 640), opts.show_safe_zones))
        .collect();

    let tw = tiles[0].width();
    let th = tiles[0].height();
    let gap = 24u32;
    let header_h = 56u32;
    let label_h = 26u32;

    let canvas_w = gap + cols as u32 * (tw + gap);
    let canvas_h = header_h + gap + rows as u32 * (th + label_h + gap);
    let mut sheet = RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([22, 22, 26, 255]));

    // Header de la hoja de contacto
    let title = format!(
        "CANVA STUDIO · {} ({} SLIDES · {}X{})",
        pack.pack_name.to_uppercase(),
        pack.slides.len(),
        pack.width_px,
        pack.height_px
    );
    draw_text_line(&mut sheet, &title, gap as f32, 20.0, 2.0, Rgba([242, 240, 236, 255]));

    for (idx, tile) in tiles.iter().enumerate() {
        let col = (idx % cols) as u32;
        let row = (idx / cols) as u32;
        let ox = gap + col * (tw + gap);
        let oy = header_h + gap + row * (th + label_h + gap);

        // Sombra suave detrás de cada tarjeta
        fill_rect(&mut sheet, ox as f32 + 4.0, oy as f32 + 4.0, tw as f32, th as f32, Rgba([0, 0, 0, 95]));
        for (px, py, c) in tile.enumerate_pixels() {
            sheet.put_pixel(ox + px, oy + py, *c);
        }
        stroke_rect(&mut sheet, ox as f32, oy as f32, tw as f32, th as f32, 1.0, Rgba([255, 255, 255, 42]), false);

        let slide = &pack.slides[idx];
        let cap = format!(
            "{:02} · {}",
            idx + 1,
            if slide.role.is_empty() { &slide.id } else { &slide.role }
        );
        draw_text_line(
            &mut sheet,
            &cap,
            ox as f32 + 2.0,
            (oy + th + 8) as f32,
            1.5,
            Rgba([196, 192, 186, 255]),
        );
    }

    sheet
        .save(out_path)
        .map_err(|e| format!("No se pudo guardar contact_sheet `{}`: {e}", out_path.display()))?;
    Ok(out_path.to_path_buf())
}

fn hash_noise(x: u32, y: u32, seed: u32) -> f32 {
    let mut n = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    let v = (n ^ (n >> 16)) & 0xFFFF;
    (v as f32 / 65535.0) * 2.0 - 1.0
}

/// Genera un fondo/textura PNG sin marcas de agua coherente con el `BrandKit`.
pub fn generate_background_png(
    brand: &BrandKit,
    style: BackgroundStyle,
    width_px: u32,
    height_px: u32,
    seed: u32,
    out_path: &Path,
) -> Result<PathBuf, String> {
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let w = width_px.clamp(320, 2600);
    let h = height_px.clamp(320, 3600);
    let bg = parse_rgb(&brand.palette.bg);
    let surf = parse_rgb(&brand.palette.surface);
    let acc = parse_rgb(&brand.palette.accent);
    let acc2 = parse_rgb(&brand.palette.accent_secondary);

    let mut img = RgbaImage::new(w, h);
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;

    for y in 0..h {
        let ny = y as f32 / hf;
        for x in 0..w {
            let nx = x as f32 / wf;
            let (mut r, mut g, mut b) = (bg.0 as f32, bg.1 as f32, bg.2 as f32);

            match style {
                BackgroundStyle::PaperGrain => {
                    let g1 = hash_noise(x, y, seed) * 5.5;
                    let g2 = hash_noise(x / 3, y / 3, seed.wrapping_add(17)) * 3.5;
                    let warmth = (ny - 0.5) * 6.0;
                    r += g1 + g2 + warmth;
                    g += g1 + g2 + warmth * 0.7;
                    b += g1 + g2;
                }
                BackgroundStyle::SoftGradient => {
                    let t = (nx * 0.55 + ny * 0.65).clamp(0.0, 1.0);
                    r = r * (1.0 - t * 0.35) + acc2.0 as f32 * (t * 0.35);
                    g = g * (1.0 - t * 0.35) + acc2.1 as f32 * (t * 0.35);
                    b = b * (1.0 - t * 0.35) + acc2.2 as f32 * (t * 0.35);
                    let grain = hash_noise(x, y, seed) * 2.5;
                    r += grain;
                    g += grain;
                    b += grain;
                }
                BackgroundStyle::OrganicBlobs => {
                    let d1 = ((nx - 0.18).powi(2) + (ny - 0.16).powi(2)).sqrt();
                    let d2 = ((nx - 0.85).powi(2) + (ny - 0.82).powi(2)).sqrt();
                    let w1 = (1.0 - (d1 / 0.55).clamp(0.0, 1.0)).powi(2) * 0.32;
                    let w2 = (1.0 - (d2 / 0.58).clamp(0.0, 1.0)).powi(2) * 0.24;
                    r = r * (1.0 - w1 - w2) + acc2.0 as f32 * w1 + acc.0 as f32 * w2;
                    g = g * (1.0 - w1 - w2) + acc2.1 as f32 * w1 + acc.1 as f32 * w2;
                    b = b * (1.0 - w1 - w2) + acc2.2 as f32 * w1 + acc.2 as f32 * w2;
                    let grain = hash_noise(x, y, seed) * 3.0;
                    r += grain;
                    g += grain;
                    b += grain;
                }
                BackgroundStyle::ArchMinimal => {
                    let in_arch = nx > 0.12
                        && nx < 0.88
                        && ny > 0.12
                        && ny < 0.92
                        && (ny > 0.42
                            || ((nx - 0.5) / 0.38).powi(2) + ((ny - 0.42) / 0.30).powi(2) <= 1.0);
                    if in_arch {
                        r = r * 0.55 + surf.0 as f32 * 0.45;
                        g = g * 0.55 + surf.1 as f32 * 0.45;
                        b = b * 0.55 + surf.2 as f32 * 0.45;
                    }
                    let grain = hash_noise(x, y, seed) * 2.5;
                    r += grain;
                    g += grain;
                    b += grain;
                }
                BackgroundStyle::GridEditorial => {
                    let step = (w / 18).max(24);
                    if x % step == 0 || y % step == 0 {
                        r = r * 0.92 + acc.0 as f32 * 0.08;
                        g = g * 0.92 + acc.1 as f32 * 0.08;
                        b = b * 0.92 + acc.2 as f32 * 0.08;
                    }
                }
                BackgroundStyle::Linen => {
                    let warp = if x % 4 == 0 { 4.0 } else { -1.5 };
                    let weft = if y % 4 == 0 { 4.0 } else { -1.5 };
                    let n = hash_noise(x, y, seed) * 2.5;
                    r += warp + weft + n;
                    g += warp + weft + n;
                    b += warp + weft + n;
                }
            }

            img.put_pixel(
                x,
                y,
                Rgba([
                    r.round().clamp(0.0, 255.0) as u8,
                    g.round().clamp(0.0, 255.0) as u8,
                    b.round().clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }

    img.save(out_path)
        .map_err(|e| format!("No se pudo guardar fondo `{}`: {e}", out_path.display()))?;
    Ok(out_path.to_path_buf())
}

/// Genera una portada mockup (2000x1500) lista para Etsy / Gumroad / Instagram con los slides reales del pack.
pub fn render_sales_mockup(
    pack: &DesignPack,
    out_path: &Path,
    opts: &MockupOptions,
) -> Result<PathBuf, String> {
    if pack.slides.is_empty() {
        return Err("Pack vacío: no se puede generar mockup de venta.".into());
    }
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let w = opts.width_px.clamp(1200, 2400);
    let h = opts.height_px.clamp(900, 1800);
    let backdrop_hex = blend_hex(&pack.brand.palette.bg, &pack.brand.palette.accent_secondary, 0.25);
    let mut img = RgbaImage::from_pixel(w, h, rgba_from_hex(&backdrop_hex, 1.0));

    // Acentos suaves de fondo
    fill_ellipse(
        &mut img,
        -(w as f32 * 0.14),
        -(h as f32 * 0.18),
        w as f32 * 0.55,
        h as f32 * 0.65,
        rgba_from_hex(&pack.brand.palette.accent_secondary, 0.35),
    );
    fill_ellipse(
        &mut img,
        w as f32 * 0.62,
        h as f32 * 0.56,
        w as f32 * 0.50,
        h as f32 * 0.55,
        rgba_from_hex(&pack.brand.palette.accent, 0.18),
    );

    // Banda superior de título y badge
    let ink_hex = ensure_contrast_ink(&backdrop_hex, &pack.brand.palette.ink, 7.0);
    let pill_ink = ensure_contrast_ink(&pack.brand.palette.accent, "#FFFFFF", 4.5);

    let badge_w = (opts.badge.chars().count() as f32 * 16.0 + 64.0).clamp(260.0, w as f32 * 0.65);
    let badge_x = (w as f32 - badge_w) * 0.5;
    fill_round_rect(
        &mut img,
        badge_x,
        54.0,
        badge_w,
        48.0,
        24.0,
        rgba_from_hex(&pack.brand.palette.accent, 1.0),
    );
    draw_wrapped_text(
        &mut img,
        &opts.badge,
        badge_x + 12.0,
        54.0,
        badge_w - 24.0,
        48.0,
        21.0,
        TextAlign::Center,
        VerticalAlign::Middle,
        rgba_from_hex(&pill_ink, 1.0),
    );

    draw_wrapped_text(
        &mut img,
        &opts.headline,
        80.0,
        118.0,
        w as f32 - 160.0,
        96.0,
        48.0,
        TextAlign::Center,
        VerticalAlign::Middle,
        rgba_from_hex(&ink_hex, 1.0),
    );
    draw_wrapped_text(
        &mut img,
        &opts.subtitle,
        120.0,
        218.0,
        w as f32 - 240.0,
        48.0,
        22.0,
        TextAlign::Center,
        VerticalAlign::Middle,
        rgba_from_hex(&pack.brand.palette.ink_muted, 1.0),
    );

    // Grilla escaparate de hasta 6 slides reales (3x2) con sombra editorial
    let show_n = pack.slides.len().min(6);
    let cols = show_n.min(3) as u32;
    let rows = (show_n as u32).div_ceil(cols);
    let grid_top = 290u32;
    let avail_h = h.saturating_sub(grid_top + 64);
    let avail_w = w.saturating_sub(140);
    let gap = 32u32;

    let max_tile_w = (avail_w.saturating_sub(gap * (cols - 1))) / cols;
    let aspect = pack.height_px.max(1) as f32 / pack.width_px.max(1) as f32;
    let max_tile_h = (avail_h.saturating_sub(gap * (rows - 1))) / rows;
    let tile_w = max_tile_w.min(((max_tile_h as f32) / aspect).floor() as u32).max(160);

    let rendered: Vec<RgbaImage> = pack
        .slides
        .iter()
        .take(show_n)
        .map(|s| render_slide_image(pack, s, tile_w, false))
        .collect();
    let tw = rendered[0].width();
    let th = rendered[0].height();
    let total_grid_w = cols * tw + (cols - 1) * gap;
    let start_x = (w.saturating_sub(total_grid_w)) / 2;

    for (idx, tile) in rendered.iter().enumerate() {
        let c = (idx as u32) % cols;
        let r = (idx as u32) / cols;
        let ox = start_x + c * (tw + gap);
        let oy = grid_top + r * (th + gap);

        fill_round_rect(
            &mut img,
            ox as f32 + 10.0,
            oy as f32 + 12.0,
            tw as f32,
            th as f32,
            10.0,
            Rgba([20, 18, 16, 48]),
        );
        for (px, py, pix) in tile.enumerate_pixels() {
            if ox + px < w && oy + py < h {
                img.put_pixel(ox + px, oy + py, *pix);
            }
        }
        stroke_rect(
            &mut img,
            ox as f32,
            oy as f32,
            tw as f32,
            th as f32,
            2.0,
            rgba_from_hex(&pack.brand.palette.surface, 0.85),
            false,
        );
    }

    img.save(out_path)
        .map_err(|e| format!("No se pudo guardar mockup `{}`: {e}", out_path.display()))?;
    Ok(out_path.to_path_buf())
}
