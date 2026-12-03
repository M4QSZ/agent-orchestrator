//! Auditor determinista `$0` para plantillas Canva antes de exportar o subir.
//!
//! Verifica:
//! 1. Overflow de texto con `+15%` de holgura por variación de métricas tipográficas en Canva.
//! 2. Solapamientos entre elementos de primer plano (texto/foto/CTA).
//! 3. Contraste WCAG 2.1 (`>=4.5:1` texto normal, `>=3.0:1` texto grande) contra la capa real debajo.
//! 4. Safe zones de plataforma (Reels/TikTok/Shorts, YouTube timestamp, impresión 3mm bleed).
//! 5. Whitelist de fuentes Canva Free / Pro.
//! 6. Densidad de texto y legibilidad mínima.
//! 7. Checklist de zonas `[FOTO]` para arrastrar Canva Frames nativos en 1 minuto.

use serde::{Deserialize, Serialize};

use super::palette::{blend_hex, contrast_ratio, normalize_hex};
use super::types::{
    DesignPack, ElementKind, ElementSpec, SlideSpec, font_width_factor, is_font_allowed,
    suggest_canva_font,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditIssue {
    pub slide_index: usize,
    pub slide_id: String,
    pub element_id: String,
    /// `"error" | "warn" | "info"`
    pub severity: String,
    /// `"overflow" | "overlap" | "contrast" | "safe_zone" | "font" | "readability" | "bounds"`
    pub category: String,
    pub message: String,
    pub suggestion: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameGuideItem {
    pub slide_index: usize,
    pub slide_id: String,
    pub element_id: String,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub shape_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditReport {
    pub pass: bool,
    pub score: u32,
    pub slide_count: usize,
    pub error_count: usize,
    pub warn_count: usize,
    pub canva_plan: String,
    pub format_label: String,
    pub safe_zone_note: String,
    pub issues: Vec<AuditIssue>,
    pub frame_checklist: Vec<FrameGuideItem>,
}

fn rect_intersection_area(a: &ElementSpec, b: &ElementSpec) -> f32 {
    let x1 = a.x.max(b.x);
    let y1 = a.y.max(b.y);
    let x2 = (a.x + a.w).min(b.x + b.w);
    let y2 = (a.y + a.h).min(b.y + b.h);
    let iw = (x2 - x1).max(0.0);
    let ih = (y2 - y1).max(0.0);
    iw * ih
}

fn rect_contains_center(outer: &ElementSpec, inner: &ElementSpec) -> bool {
    let cx = inner.x + inner.w * 0.5;
    let cy = inner.y + inner.h * 0.5;
    cx >= outer.x && cx <= outer.x + outer.w && cy >= outer.y && cy <= outer.y + outer.h
}

/// Resuelve el color de fondo real debajo del elemento `idx` (considerando tarjetas/pills debajo).
fn resolve_underlying_bg(slide: &SlideSpec, idx: usize) -> String {
    let el = &slide.elements[idx];
    let mut bg = normalize_hex(&slide.background_hex);
    for prev in &slide.elements[..idx] {
        if let Some(fill) = prev.fill.as_deref()
            && prev.fill_alpha > 0.08
            && rect_contains_center(prev, el)
        {
            let fill_hex = normalize_hex(fill);
            bg = if prev.fill_alpha >= 0.98 {
                fill_hex
            } else {
                blend_hex(&bg, &fill_hex, prev.fill_alpha)
            };
        }
    }
    if matches!(el.kind, ElementKind::Pill | ElementKind::Rect | ElementKind::RoundRect | ElementKind::Ellipse)
        && let Some(own_fill) = el.fill.as_deref()
        && el.fill_alpha > 0.08
    {
        let own_hex = normalize_hex(own_fill);
        bg = if el.fill_alpha >= 0.98 {
            own_hex
        } else {
            blend_hex(&bg, &own_hex, el.fill_alpha)
        };
    }
    bg
}

/// Estima cuántas líneas ocupará el texto dentro del recuadro con +15% de holgura para Canva.
pub fn estimate_text_height_px(el: &ElementSpec, text: &str, dpi: f32) -> (usize, f32) {
    // 1 pt = dpi / 72 px
    let px_per_pt = (dpi / 72.0).max(1.0);
    let font_px = el.font_size_pt.max(6.0) * px_per_pt;
    let font_name = el.font_family.as_deref().unwrap_or("DM Sans");
    let bold_bump = if el.bold { 1.06 } else { 1.0 };
    let upper_bump = if el.uppercase { 1.12 } else { 1.0 };
    let canva_safety = 1.15; // +15% holgura por diferencias de kerning/line-height en Canva
    let avg_char_w = (font_px * font_width_factor(font_name) * bold_bump * upper_bump * canva_safety)
        + el.letter_spacing.max(0.0);

    let inner_w = (el.w - el.padding * 2.0).max(font_px * 1.5);
    let chars_per_line = (inner_w / avg_char_w.max(2.0)).floor().max(1.0) as usize;

    let mut total_lines = 0usize;
    for raw_para in text.split('\n') {
        let trimmed = raw_para.trim();
        if trimmed.is_empty() {
            total_lines += 1;
            continue;
        }
        let mut line_len = 0usize;
        let mut para_lines = 1usize;
        for word in trimmed.split_whitespace() {
            let wlen = word.chars().count();
            if line_len == 0 {
                if wlen > chars_per_line {
                    para_lines += (wlen - 1) / chars_per_line;
                    line_len = wlen % chars_per_line;
                    if line_len == 0 {
                        line_len = chars_per_line;
                    }
                } else {
                    line_len = wlen;
                }
            } else if line_len + 1 + wlen <= chars_per_line {
                line_len += 1 + wlen;
            } else {
                para_lines += 1;
                if wlen > chars_per_line {
                    para_lines += (wlen - 1) / chars_per_line;
                    line_len = wlen % chars_per_line;
                    if line_len == 0 {
                        line_len = chars_per_line;
                    }
                } else {
                    line_len = wlen;
                }
            }
        }
        total_lines += para_lines;
    }

    let line_px = font_px * el.line_height.clamp(1.0, 2.2) * 1.06;
    let total_h = total_lines as f32 * line_px + el.padding * 2.0;
    (total_lines, total_h)
}

pub fn audit_pack(pack: &DesignPack) -> AuditReport {
    let info = pack.format_info();
    let mut issues = Vec::new();
    let mut frame_checklist = Vec::new();

    for (s_idx, slide) in pack.slides.iter().enumerate() {
        let slide_num = s_idx + 1;
        let mut slide_words = 0usize;

        for (e_idx, el) in slide.elements.iter().enumerate() {
            let el_id = if el.id.trim().is_empty() {
                format!("el_{}", e_idx + 1)
            } else {
                el.id.clone()
            };

            // Checklist de Canva Frames para placeholders de foto.
            if el.kind == ElementKind::PhotoPlaceholder {
                let shape_hint = if el.corner_radius_pct >= 45.0 {
                    "Marco circular/ovalado (Canva Frame)"
                } else if el.corner_radius_pct >= 18.0 {
                    "Marco arco o rectángulo muy redondeado (Canva Frame)"
                } else if el.corner_radius_pct >= 4.0 {
                    "Marco rectangular con esquinas suaves (Canva Frame)"
                } else {
                    "Marco rectangular recto (Canva Frame)"
                };
                frame_checklist.push(FrameGuideItem {
                    slide_index: slide_num,
                    slide_id: slide.id.clone(),
                    element_id: el_id.clone(),
                    label: el
                        .aspect_label
                        .clone()
                        .unwrap_or_else(|| format!("FOTO {:.0}x{:.0}", el.w, el.h)),
                    x: el.x,
                    y: el.y,
                    w: el.w,
                    h: el.h,
                    shape_hint: shape_hint.into(),
                });
            }

            // 1. Fuera de canvas (elementos no decorativos).
            if !el.is_background_or_decor() {
                let out_left = el.x < -2.0;
                let out_top = el.y < -2.0;
                let out_right = el.x + el.w > info.width_px as f32 + 2.0;
                let out_bottom = el.y + el.h > info.height_px as f32 + 2.0;
                if out_left || out_top || out_right || out_bottom {
                    issues.push(AuditIssue {
                        slide_index: slide_num,
                        slide_id: slide.id.clone(),
                        element_id: el_id.clone(),
                        severity: "error".into(),
                        category: "bounds".into(),
                        message: format!(
                            "Elemento se sale del lienzo ({}x{}): x={:.0}, y={:.0}, w={:.0}, h={:.0}",
                            info.width_px, info.height_px, el.x, el.y, el.w, el.h
                        ),
                        suggestion: format!(
                            "Ajusta dentro de x=[{:.0}..{:.0}], y=[{:.0}..{:.0}].",
                            info.safe_zone.left,
                            info.width_px as f32 - info.safe_zone.right,
                            info.safe_zone.top,
                            info.height_px as f32 - info.safe_zone.bottom
                        ),
                    });
                }

                // 2. Safe zones de plataforma (solo para texto/CTA/pill/badges importantes).
                let is_critical_text = el.effective_text().is_some()
                    || matches!(el.kind, ElementKind::Pill | ElementKind::Text);
                if is_critical_text && el.role != "bg_decor" {
                    let sz = &info.safe_zone;
                    if el.x < sz.left - 2.0
                        || el.y < sz.top - 2.0
                        || el.x + el.w > info.width_px as f32 - sz.right + 2.0
                        || el.y + el.h > info.height_px as f32 - sz.bottom + 2.0
                    {
                        issues.push(AuditIssue {
                            slide_index: slide_num,
                            slide_id: slide.id.clone(),
                            element_id: el_id.clone(),
                            severity: "warn".into(),
                            category: "safe_zone".into(),
                            message: format!(
                                "Texto/elemento invade margen seguro ({:.0},{:.0},{:.0},{:.0}): y={:.0}..{:.0}, x={:.0}..{:.0}",
                                sz.top, sz.right, sz.bottom, sz.left, el.y, el.y + el.h, el.x, el.x + el.w
                            ),
                            suggestion: format!("Mantén texto dentro de safe-zone: {}", sz.note),
                        });
                    }
                    for blocked in &sz.blocked_rects {
                        let b_el = ElementSpec {
                            id: String::new(),
                            kind: ElementKind::Rect,
                            x: blocked.x,
                            y: blocked.y,
                            w: blocked.w,
                            h: blocked.h,
                            role: String::new(),
                            fill: None,
                            fill_alpha: 1.0,
                            stroke: None,
                            stroke_width: 0.0,
                            corner_radius_pct: 0.0,
                            text: None,
                            font_family: None,
                            font_size_pt: 12.0,
                            bold: false,
                            italic: false,
                            uppercase: false,
                            align: Default::default(),
                            valign: Default::default(),
                            line_height: 1.2,
                            letter_spacing: 0.0,
                            text_color: None,
                            padding: 0.0,
                            image_path: None,
                            aspect_label: None,
                        };
                        if rect_intersection_area(el, &b_el) > 100.0 {
                            issues.push(AuditIssue {
                                slide_index: slide_num,
                                slide_id: slide.id.clone(),
                                element_id: el_id.clone(),
                                severity: "error".into(),
                                category: "safe_zone".into(),
                                message: format!("Elemento tapado por UI de plataforma: {}", blocked.label),
                                suggestion: format!("Mueve `{el_id}` fuera de ({:.0},{:.0},{:.0}x{:.0}).", blocked.x, blocked.y, blocked.w, blocked.h),
                            });
                        }
                    }
                }
            }

            // 3. Checks específicos de texto (fuente, overflow +15%, WCAG, tamaño mínimo).
            if let Some(txt) = el.effective_text() {
                slide_words += txt.split_whitespace().count();

                // Whitelist Canva Free / Pro
                let font_name = el
                    .font_family
                    .as_deref()
                    .unwrap_or(&pack.brand.fonts.body);
                if !is_font_allowed(font_name, pack.canva_plan) {
                    let alt = suggest_canva_font(font_name, pack.canva_plan);
                    issues.push(AuditIssue {
                        slide_index: slide_num,
                        slide_id: slide.id.clone(),
                        element_id: el_id.clone(),
                        severity: "error".into(),
                        category: "font".into(),
                        message: format!(
                            "Fuente `{font_name}` no está en whitelist Canva {:?} (Canva la sustituirá).",
                            pack.canva_plan
                        ),
                        suggestion: format!("Cambia `font_family` a `{alt}`."),
                    });
                }

                // Overflow (+15% margen Canva)
                let (est_lines, est_h) = estimate_text_height_px(el, &txt, info.dpi);
                let fill_ratio = est_h / el.h.max(1.0);
                if fill_ratio > 1.06 {
                    issues.push(AuditIssue {
                        slide_index: slide_num,
                        slide_id: slide.id.clone(),
                        element_id: el_id.clone(),
                        severity: "error".into(),
                        category: "overflow".into(),
                        message: format!(
                            "Posible desborde de texto en Canva ({est_lines} líneas, req ~{est_h:.0}px vs caja {:.0}px con +15% margen).",
                            el.h
                        ),
                        suggestion: format!(
                            "Sube `h` a {:.0}px o reduce `font_size_pt` a {:.0}pt / acorta el texto.",
                            (est_h * 1.08).ceil(),
                            (el.font_size_pt / fill_ratio).floor().max(12.0)
                        ),
                    });
                } else if fill_ratio > 0.94 {
                    issues.push(AuditIssue {
                        slide_index: slide_num,
                        slide_id: slide.id.clone(),
                        element_id: el_id.clone(),
                        severity: "warn".into(),
                        category: "overflow".into(),
                        message: format!(
                            "Caja justa ({:.0}% ocupada con +15% margen Canva).",
                            fill_ratio * 100.0
                        ),
                        suggestion: format!("Aumenta `h` a {:.0}px para respirar mejor al importar.", (est_h * 1.12).ceil()),
                    });
                }

                // Contraste WCAG 2.1
                let ink = el
                    .text_color
                    .as_deref()
                    .unwrap_or(&pack.brand.palette.ink);
                let bg_under = resolve_underlying_bg(slide, e_idx);
                let ratio = contrast_ratio(&bg_under, ink);
                let is_large = el.font_size_pt >= 30.0 || (el.bold && el.font_size_pt >= 24.0);
                let min_req = if is_large { 3.0 } else { 4.5 };
                if ratio < min_req {
                    let severity = if ratio < min_req * 0.75 { "error" } else { "warn" };
                    issues.push(AuditIssue {
                        slide_index: slide_num,
                        slide_id: slide.id.clone(),
                        element_id: el_id.clone(),
                        severity: severity.into(),
                        category: "contrast".into(),
                        message: format!(
                            "Contraste WCAG bajo ({ratio:.2}:1 < {min_req:.1}:1) entre texto `{}` y fondo `{bg_under}`.",
                            normalize_hex(ink)
                        ),
                        suggestion: "Usa `rebrand(auto_fix_contrast:true)` o elige un texto más oscuro/claro.".into(),
                    });
                }

                // Tamaño mínimo legible
                let min_pt = if info.is_print { 9.5 } else { 14.0 };
                if el.font_size_pt < min_pt && el.role != "footer" && el.role != "badge" {
                    issues.push(AuditIssue {
                        slide_index: slide_num,
                        slide_id: slide.id.clone(),
                        element_id: el_id.clone(),
                        severity: "warn".into(),
                        category: "readability".into(),
                        message: format!(
                            "Texto pequeño ({:.1}pt < {min_pt:.1}pt) para lectura en móvil/impresión.",
                            el.font_size_pt
                        ),
                        suggestion: format!("Sube `font_size_pt` al menos a {min_pt:.0}pt."),
                    });
                }
            }
        }

        // 4. Solapes entre elementos de primer plano en el mismo slide.
        for i in 0..slide.elements.len() {
            let a = &slide.elements[i];
            if a.is_background_or_decor() {
                continue;
            }
            for j in (i + 1)..slide.elements.len() {
                let b = &slide.elements[j];
                if b.is_background_or_decor() {
                    continue;
                }
                // Permitir badge/pill intencionalmente superpuesto a una foto si es pequeño
                if (a.kind == ElementKind::PhotoPlaceholder && b.role == "badge")
                    || (b.kind == ElementKind::PhotoPlaceholder && a.role == "badge")
                {
                    continue;
                }
                let inter = rect_intersection_area(a, b);
                let min_area = (a.w * a.h).min(b.w * b.h).max(1.0);
                if inter / min_area > 0.08 && inter > 180.0 {
                    issues.push(AuditIssue {
                        slide_index: slide_num,
                        slide_id: slide.id.clone(),
                        element_id: format!("{} <-> {}", a.id, b.id),
                        severity: "error".into(),
                        category: "overlap".into(),
                        message: format!(
                            "Solapamiento ({:.0}% del menor) entre `{}` y `{}`.",
                            (inter / min_area) * 100.0,
                            a.id,
                            b.id
                        ),
                        suggestion: format!(
                            "Separa verticalmente `{}` (actual y={:.0}) por debajo de y={:.0}.",
                            b.id,
                            b.y,
                            a.y + a.h + 18.0
                        ),
                    });
                }
            }
        }

        // 5. Densidad excesiva de texto en redes sociales
        if !info.is_print && slide_words > 75 {
            issues.push(AuditIssue {
                slide_index: slide_num,
                slide_id: slide.id.clone(),
                element_id: slide.id.clone(),
                severity: "warn".into(),
                category: "readability".into(),
                message: format!("Slide cargado con {slide_words} palabras (ideal <=60 en redes)."),
                suggestion: "Divide el contenido en 2 slides para mantener diseño editorial limpio.".into(),
            });
        }
    }

    let error_count = issues.iter().filter(|i| i.severity == "error").count();
    let warn_count = issues.iter().filter(|i| i.severity == "warn").count();
    let penalty = (error_count * 14 + warn_count * 4).min(100) as u32;
    let score = 100u32.saturating_sub(penalty);

    AuditReport {
        pass: error_count == 0,
        score,
        slide_count: pack.slides.len(),
        error_count,
        warn_count,
        canva_plan: format!("{:?}", pack.canva_plan).to_ascii_lowercase(),
        format_label: info.label.into(),
        safe_zone_note: info.safe_zone.note.into(),
        issues,
        frame_checklist,
    }
}
