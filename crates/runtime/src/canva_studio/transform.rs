//! Generador de packs (`scaffold_pack` sobre los 20 arquetipos), Magic Resize `$0` y Rebrand 1-clic.

use serde::{Deserialize, Serialize};

use super::archetypes::{ComposeOptions, SlideBlueprint, SlideSlots, compose_pack};
use super::audit::{AuditReport, audit_pack, estimate_text_height_px};
use super::palette::{blend_hex, contrast_ratio, ensure_contrast_ink, normalize_hex};
use super::types::{
    BrandKit, CanvaPlan, CopyMode, DesignPack, ElementKind, FormatPreset, is_font_allowed,
    suggest_canva_font,
};

#[derive(Debug, Clone)]
pub struct ScaffoldOptions {
    pub pack_name: String,
    pub topic: String,
    pub format: FormatPreset,
    pub slide_count: usize,
    pub copy_mode: CopyMode,
    pub language: String,
    pub canva_plan: CanvaPlan,
    pub brand: BrandKit,
    pub background_image: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResizeReport {
    pub from_format: String,
    pub to_format: String,
    pub width_px: u32,
    pub height_px: u32,
    pub slides_resized: usize,
    pub audit: AuditReport,
}

#[derive(Debug, Clone)]
pub struct RebrandOptions {
    pub new_brand: BrandKit,
    pub auto_fix_contrast: bool,
    pub update_handle: bool,
    pub target_plan: Option<CanvaPlan>,
}

#[derive(Debug, Clone)]
pub struct PolishOptions {
    pub target_plan: Option<CanvaPlan>,
    pub unify_fonts: bool,
    pub fix_contrast: bool,
    pub fix_safe_zones: bool,
    pub fix_overflow: bool,
    pub snap_alignment: bool,
}

impl Default for PolishOptions {
    fn default() -> Self {
        Self {
            target_plan: None,
            unify_fonts: true,
            fix_contrast: true,
            fix_safe_zones: true,
            fix_overflow: true,
            snap_alignment: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolishReport {
    pub before_score: u32,
    pub after_score: u32,
    pub before_errors: usize,
    pub after_errors: usize,
    pub before_warns: usize,
    pub after_warns: usize,
    pub fixes_applied: Vec<String>,
    pub audit: AuditReport,
}

/// Construye un pack completo y variado (1..=30 slides) recorriendo la biblioteca de 20 arquetipos paramétricos.
pub fn scaffold_pack(opts: &ScaffoldOptions) -> DesignPack {
    let n_slides = opts.slide_count.clamp(1, 30);
    let middle_cycle = [
        "hook_card",
        "photo_feature",
        "checklist_cards",
        "stats_spotlight",
        "moodboard_3photo",
        "myth_vs_fact",
        "timeline_steps",
        "quote_editorial",
        "comparison_two_col",
        "testimonial_stars",
        "editorial_split",
        "multi_stats",
        "polaroid_frame",
        "faq_list",
        "pricing_tiers",
        "promo_offer",
        "cover_minimal",
        "cv_two_col",
    ];

    let mut blueprints = Vec::with_capacity(n_slides);
    for i in 0..n_slides {
        let arch = if i == 0 {
            if matches!(opts.format, FormatPreset::A4Portrait | FormatPreset::LetterPortrait) && n_slides == 1 {
                "cv_two_col"
            } else {
                "cover_editorial"
            }
        } else if n_slides > 1 && i + 1 == n_slides {
            "cta_card"
        } else {
            middle_cycle[(i - 1) % middle_cycle.len()]
        };
        blueprints.push(SlideBlueprint {
            archetype: arch.into(),
            slots: SlideSlots::default(),
            background_hex: None,
            background_image: opts.background_image.clone(),
        });
    }

    compose_pack(&ComposeOptions {
        pack_name: opts.pack_name.clone(),
        topic: opts.topic.clone(),
        format: opts.format,
        copy_mode: opts.copy_mode,
        language: opts.language.clone(),
        canva_plan: opts.canva_plan,
        brand: opts.brand.clone(),
        default_background_image: opts.background_image.clone(),
        blueprints,
    })
}

/// Magic Resize `$0`: convierte un pack entero a cualquier formato destino remapeando a su safe-zone.
pub fn resize_pack(pack: &DesignPack, target_format: FormatPreset) -> (DesignPack, ResizeReport) {
    let src_info = pack.format_info();
    let dst_info = target_format.info();

    let src_sz = &src_info.safe_zone;
    let dst_sz = &dst_info.safe_zone;

    let src_inner_w = (src_info.width_px as f32 - src_sz.left - src_sz.right).max(100.0);
    let src_inner_h = (src_info.height_px as f32 - src_sz.top - src_sz.bottom).max(100.0);
    let dst_inner_w = (dst_info.width_px as f32 - dst_sz.left - dst_sz.right).max(100.0);
    let dst_inner_h = (dst_info.height_px as f32 - dst_sz.top - dst_sz.bottom).max(100.0);

    let sx = dst_inner_w / src_inner_w;
    let sy = dst_inner_h / src_inner_h;
    let dpi_ratio = src_info.dpi.max(72.0) / dst_info.dpi.max(72.0);
    let font_scale = (sx.min(sy) * dpi_ratio).clamp(0.45, 1.45);

    let mut out = pack.clone();
    out.format = target_format;
    out.width_px = dst_info.width_px;
    out.height_px = dst_info.height_px;

    for slide in &mut out.slides {
        for el in &mut slide.elements {
            if el.role == "bg_decor" {
                let rx = dst_info.width_px as f32 / src_info.width_px.max(1) as f32;
                let ry = dst_info.height_px as f32 / src_info.height_px.max(1) as f32;
                el.x *= rx;
                el.y *= ry;
                el.w *= rx;
                el.h *= ry;
                continue;
            }
            let nx = (el.x - src_sz.left) / src_inner_w;
            let ny = (el.y - src_sz.top) / src_inner_h;
            let nw = el.w / src_inner_w;
            let nh = el.h / src_inner_h;

            el.x = (dst_sz.left + nx * dst_inner_w).clamp(dst_sz.left, dst_info.width_px as f32 - dst_sz.right - 20.0);
            el.y = (dst_sz.top + ny * dst_inner_h).clamp(dst_sz.top, dst_info.height_px as f32 - dst_sz.bottom - 20.0);
            el.w = (nw * dst_inner_w).min(dst_info.width_px as f32 - dst_sz.right - el.x).max(20.0);
            el.h = (nh * dst_inner_h).min(dst_info.height_px as f32 - dst_sz.bottom - el.y).max(16.0);

            if el.effective_text().is_some() {
                el.font_size_pt = (el.font_size_pt * font_scale).clamp(11.0, 68.0);
            }

            for b in &dst_sz.blocked_rects {
                let overlaps = el.x < b.x + b.w
                    && el.x + el.w > b.x
                    && el.y < b.y + b.h
                    && el.y + el.h > b.y;
                if overlaps && el.effective_text().is_some() {
                    if el.role == "footer" && b.x > dst_info.width_px as f32 * 0.5 {
                        el.x = (b.x - el.w - 16.0).max(dst_sz.left);
                    } else {
                        el.y = (b.y - el.h - 14.0).max(dst_sz.top);
                    }
                }
            }
        }
    }

    let audit = audit_pack(&out);
    let report = ResizeReport {
        from_format: pack.format.id().into(),
        to_format: target_format.id().into(),
        width_px: dst_info.width_px,
        height_px: dst_info.height_px,
        slides_resized: out.slides.len(),
        audit,
    };
    (out, report)
}

/// Rebrand en 1 clic (`$0`): cambia paleta, fuentes y handle de todo el pack y revalida contraste WCAG.
pub fn rebrand_pack(pack: &DesignPack, opts: &RebrandOptions) -> (DesignPack, AuditReport) {
    let old_pal = &pack.brand.palette;
    let old_bg = normalize_hex(&old_pal.bg);
    let old_surf = normalize_hex(&old_pal.surface);
    let old_ink = normalize_hex(&old_pal.ink);
    let old_muted = normalize_hex(&old_pal.ink_muted);
    let old_acc = normalize_hex(&old_pal.accent);
    let old_acc2 = normalize_hex(&old_pal.accent_secondary);
    let old_head_font = pack.brand.fonts.heading.clone();
    let old_handle = pack.brand.handle.clone();

    let target_plan = opts.target_plan.unwrap_or(opts.new_brand.plan);
    let mut new_brand = opts.new_brand.clone();
    new_brand.plan = target_plan;
    new_brand.fonts.heading = suggest_canva_font(&new_brand.fonts.heading, target_plan).into();
    new_brand.fonts.body = suggest_canva_font(&new_brand.fonts.body, target_plan).into();

    let new_bg = normalize_hex(&new_brand.palette.bg);
    let new_surf = normalize_hex(&new_brand.palette.surface);
    let new_ink = normalize_hex(&new_brand.palette.ink);
    let new_muted = normalize_hex(&new_brand.palette.ink_muted);
    let new_acc = normalize_hex(&new_brand.palette.accent);
    let new_acc2 = normalize_hex(&new_brand.palette.accent_secondary);

    let map_color = |raw: &str| -> String {
        let c = normalize_hex(raw);
        if c == old_bg {
            new_bg.clone()
        } else if c == old_surf {
            new_surf.clone()
        } else if c == old_ink {
            new_ink.clone()
        } else if c == old_muted {
            new_muted.clone()
        } else if c == old_acc {
            new_acc.clone()
        } else if c == old_acc2 {
            new_acc2.clone()
        } else {
            c
        }
    };

    let mut out = pack.clone();
    out.canva_plan = target_plan;
    out.brand = new_brand.clone();

    for slide in &mut out.slides {
        slide.background_hex = map_color(&slide.background_hex);
        for el in &mut slide.elements {
            if let Some(ref f) = el.fill {
                el.fill = Some(map_color(f));
            }
            if let Some(ref s) = el.stroke {
                el.stroke = Some(map_color(s));
            }
            if let Some(ref tc) = el.text_color {
                el.text_color = Some(map_color(tc));
            }
            if let Some(ref ff) = el.font_family {
                if ff.eq_ignore_ascii_case(&old_head_font) || el.role == "heading" {
                    el.font_family = Some(new_brand.fonts.heading.clone());
                } else {
                    el.font_family = Some(new_brand.fonts.body.clone());
                }
            }
            if opts.update_handle
                && el.role == "footer"
                && !old_handle.trim().is_empty()
                && !new_brand.handle.trim().is_empty()
                && let Some(ref mut t) = el.text
                && t.contains(&old_handle)
            {
                *t = t.replace(&old_handle, &new_brand.handle);
            }
        }

        if opts.auto_fix_contrast {
            let bg_hex = slide.background_hex.clone();
            let fills_snapshot: Vec<(f32, f32, f32, f32, Option<String>, f32)> = slide
                .elements
                .iter()
                .map(|e| (e.x, e.y, e.w, e.h, e.fill.clone(), e.fill_alpha))
                .collect();

            for (idx, el) in slide.elements.iter_mut().enumerate() {
                if el.effective_text().is_none() {
                    continue;
                }
                let mut local_bg = bg_hex.clone();
                let cx = el.x + el.w * 0.5;
                let cy = el.y + el.h * 0.5;
                for (px, py, pw, ph, pfill, palpha) in &fills_snapshot[..idx] {
                    if let Some(col) = pfill
                        && *palpha > 0.1
                        && cx >= *px
                        && cx <= *px + *pw
                        && cy >= *py
                        && cy <= *py + *ph
                    {
                        local_bg = if *palpha >= 0.98 {
                            col.clone()
                        } else {
                            blend_hex(&local_bg, col, *palpha)
                        };
                    }
                }
                if let Some(ref own) = el.fill
                    && el.fill_alpha > 0.1
                    && matches!(el.kind, ElementKind::Pill | ElementKind::Rect | ElementKind::RoundRect)
                {
                    local_bg = own.clone();
                }
                let pref = el
                    .text_color
                    .clone()
                    .unwrap_or_else(|| new_ink.clone());
                let min_c = if el.font_size_pt >= 30.0 || (el.bold && el.font_size_pt >= 24.0) {
                    3.2
                } else {
                    4.7
                };
                el.text_color = Some(ensure_contrast_ink(&local_bg, &pref, min_c));
            }
        }
    }

    let audit = audit_pack(&out);
    (out, audit)
}

/// Auto-pulidor determinista `$0`: mejora diseños importados o borradores respetando fotos/estructura.
/// Corrige fuentes no-Canva, contraste WCAG, safe-zones, overflow (+15% Canva) y micro-desalineaciones.
pub fn polish_pack(pack: &DesignPack, opts: &PolishOptions) -> (DesignPack, PolishReport) {
    let before = audit_pack(pack);
    let mut out = pack.clone();
    let plan = opts.target_plan.unwrap_or(out.canva_plan);
    out.canva_plan = plan;
    out.brand.plan = plan;

    let info = out.format_info();
    let sz = &info.safe_zone;
    let max_x = info.width_px as f32 - sz.right;
    let max_y = info.height_px as f32 - sz.bottom;
    let inner_w = (max_x - sz.left).max(120.0);
    let inner_h = (max_y - sz.top).max(120.0);

    let mut fixed_fonts = 0usize;
    let mut fixed_contrast = 0usize;
    let mut fixed_safe_zones = 0usize;
    let mut fixed_overflow = 0usize;
    let mut fixed_align = 0usize;

    // 1. Normalizar fuentes del BrandKit a whitelist Canva Free/Pro
    if opts.unify_fonts {
        let safe_head = suggest_canva_font(&out.brand.fonts.heading, plan).to_string();
        let safe_body = suggest_canva_font(&out.brand.fonts.body, plan).to_string();
        if !out.brand.fonts.heading.eq_ignore_ascii_case(&safe_head) {
            out.brand.fonts.heading = safe_head;
            fixed_fonts += 1;
        }
        if !out.brand.fonts.body.eq_ignore_ascii_case(&safe_body) {
            out.brand.fonts.body = safe_body;
            fixed_fonts += 1;
        }
    }

    let head_font = out.brand.fonts.heading.clone();
    let body_font = out.brand.fonts.body.clone();
    let fallback_ink = normalize_hex(&out.brand.palette.ink);

    for slide in &mut out.slides {
        // 2. Unificar fuentes Canva + corregir safe zones y canvas bounds
        for el in &mut slide.elements {
            let has_text = el.effective_text().is_some();

            if opts.unify_fonts && has_text {
                let target_font = match el.font_family.as_deref() {
                    Some(cur) if is_font_allowed(cur, plan) => cur.to_string(),
                    Some(cur) => suggest_canva_font(cur, plan).to_string(),
                    None => {
                        if el.role == "heading" || el.font_size_pt >= 28.0 {
                            head_font.clone()
                        } else {
                            body_font.clone()
                        }
                    }
                };
                let changed = el
                    .font_family
                    .as_deref()
                    .is_none_or(|c| !c.eq_ignore_ascii_case(&target_font));
                if changed {
                    el.font_family = Some(target_font);
                    fixed_fonts += 1;
                }
            }

            if opts.fix_safe_zones && !el.is_background_or_decor() {
                let is_critical_text = has_text || matches!(el.kind, ElementKind::Pill | ElementKind::Text);
                let orig = (el.x, el.y, el.w, el.h);

                if is_critical_text {
                    if el.w > inner_w {
                        el.w = inner_w;
                    }
                    if el.h > inner_h {
                        el.h = inner_h;
                    }
                    el.x = el.x.clamp(sz.left, (max_x - el.w).max(sz.left));
                    el.y = el.y.clamp(sz.top, (max_y - el.h).max(sz.top));

                    for b in &sz.blocked_rects {
                        let overlaps = el.x < b.x + b.w
                            && el.x + el.w > b.x
                            && el.y < b.y + b.h
                            && el.y + el.h > b.y;
                        if overlaps {
                            if b.y + b.h <= info.height_px as f32 * 0.35 {
                                el.y = (b.y + b.h + 16.0).min((max_y - el.h).max(sz.top));
                            } else if b.x >= info.width_px as f32 * 0.65 && b.w < info.width_px as f32 * 0.4 {
                                let avail_w = (b.x - 16.0 - el.x).max(160.0);
                                if el.x + el.w > b.x - 12.0 {
                                    el.w = el.w.min(avail_w);
                                    el.x = (b.x - 16.0 - el.w).max(sz.left);
                                }
                            } else {
                                el.y = (b.y - el.h - 16.0).max(sz.top);
                            }
                        }
                    }
                } else {
                    // Fotos/elementos no decorativos: mantener dentro del lienzo
                    el.w = el.w.min(info.width_px as f32).max(20.0);
                    el.h = el.h.min(info.height_px as f32).max(20.0);
                    el.x = el.x.clamp(0.0, (info.width_px as f32 - el.w).max(0.0));
                    el.y = el.y.clamp(0.0, (info.height_px as f32 - el.h).max(0.0));
                }

                if (el.x - orig.0).abs() > 1.0
                    || (el.y - orig.1).abs() > 1.0
                    || (el.w - orig.2).abs() > 1.0
                    || (el.h - orig.3).abs() > 1.0
                {
                    fixed_safe_zones += 1;
                }
            }
        }

        // 3. Snap de alineación editorial: elimina temblores de 2..14px en ejes X y centros
        if opts.snap_alignment {
            let canvas_cx = info.width_px as f32 * 0.5;
            // Detecta margen izquierdo dominante entre textos alineados a izquierda
            let mut left_xs: Vec<f32> = slide
                .elements
                .iter()
                .filter(|e| !e.is_background_or_decor() && e.effective_text().is_some())
                .map(|e| e.x)
                .collect();
            left_xs.sort_by(|a, b| a.total_cmp(b));
            let anchor_left = left_xs.first().copied().map(|v| (v / 4.0).round() * 4.0);

            for el in &mut slide.elements {
                if el.is_background_or_decor() || el.effective_text().is_none() {
                    continue;
                }
                let old_x = el.x;
                let el_cx = el.x + el.w * 0.5;
                if (el_cx - canvas_cx).abs() <= 14.0 && el.w < info.width_px as f32 * 0.94 {
                    el.x = (canvas_cx - el.w * 0.5).clamp(sz.left, (max_x - el.w).max(sz.left));
                } else if let Some(al) = anchor_left
                    && (el.x - al).abs() <= 14.0
                {
                    el.x = al.clamp(sz.left, (max_x - el.w).max(sz.left));
                }
                if (el.x - old_x).abs() > 0.5 {
                    fixed_align += 1;
                }
            }
        }

        // 4. Corregir overflow de texto (+15% margen Canva) ampliando caja o reduciendo pt suavemente
        if opts.fix_overflow {
            for el in &mut slide.elements {
                let Some(txt) = el.effective_text() else {
                    continue;
                };
                let (_, req_h) = estimate_text_height_px(el, &txt, info.dpi);
                if req_h <= el.h + 4.0 {
                    continue;
                }
                let avail_h = (max_y - el.y).max(el.h);
                if req_h <= avail_h {
                    el.h = (req_h + 6.0).min(avail_h);
                    fixed_overflow += 1;
                } else {
                    // Expandir lo posible y ajustar ligeramente font_size_pt hasta caber (>= 11pt)
                    el.h = avail_h;
                    let mut attempts = 0usize;
                    while attempts < 14 && el.font_size_pt > 11.5 {
                        let (_, cur_req) = estimate_text_height_px(el, &txt, info.dpi);
                        if cur_req <= el.h + 4.0 {
                            break;
                        }
                        el.font_size_pt = (el.font_size_pt * 0.92).max(11.0);
                        attempts += 1;
                    }
                    fixed_overflow += 1;
                }
            }
        }

        // 5. Corregir contraste WCAG 2.1 contra la capa real debajo de cada texto
        if opts.fix_contrast {
            let bg_hex = normalize_hex(&slide.background_hex);
            let fills_snapshot: Vec<(f32, f32, f32, f32, Option<String>, f32)> = slide
                .elements
                .iter()
                .map(|e| (e.x, e.y, e.w, e.h, e.fill.clone(), e.fill_alpha))
                .collect();

            for (idx, el) in slide.elements.iter_mut().enumerate() {
                if el.effective_text().is_none() {
                    continue;
                }
                let mut local_bg = bg_hex.clone();
                let cx = el.x + el.w * 0.5;
                let cy = el.y + el.h * 0.5;
                for (px, py, pw, ph, pfill, palpha) in &fills_snapshot[..idx] {
                    if let Some(col) = pfill
                        && *palpha > 0.08
                        && cx >= *px
                        && cx <= *px + *pw
                        && cy >= *py
                        && cy <= *py + *ph
                    {
                        let fh = normalize_hex(col);
                        local_bg = if *palpha >= 0.98 {
                            fh
                        } else {
                            blend_hex(&local_bg, &fh, *palpha)
                        };
                    }
                }
                if let Some(ref own) = el.fill
                    && el.fill_alpha > 0.08
                    && matches!(
                        el.kind,
                        ElementKind::Pill | ElementKind::Rect | ElementKind::RoundRect | ElementKind::Ellipse
                    )
                {
                    let oh = normalize_hex(own);
                    local_bg = if el.fill_alpha >= 0.98 {
                        oh
                    } else {
                        blend_hex(&local_bg, &oh, el.fill_alpha)
                    };
                }

                let pref = el
                    .text_color
                    .clone()
                    .unwrap_or_else(|| fallback_ink.clone());
                let min_c = if el.font_size_pt >= 30.0 || (el.bold && el.font_size_pt >= 24.0) {
                    3.2
                } else {
                    4.7
                };
                if contrast_ratio(&local_bg, &pref) < min_c {
                    el.text_color = Some(ensure_contrast_ink(&local_bg, &pref, min_c));
                    fixed_contrast += 1;
                }
            }
        }
    }

    let mut fixes_applied = Vec::new();
    if fixed_fonts > 0 {
        fixes_applied.push(format!(
            "Normalizadas {fixed_fonts} tipografía(s) a fuentes 100% nativas de Canva ({}).",
            if plan == CanvaPlan::Pro { "Free/Pro" } else { "Free" }
        ));
    }
    if fixed_contrast > 0 {
        fixes_applied.push(format!(
            "Mejorado el contraste WCAG 2.1 en {fixed_contrast} bloque(s) de texto para lectura nítida."
        ));
    }
    if fixed_safe_zones > 0 {
        fixes_applied.push(format!(
            "Ajustados {fixed_safe_zones} elemento(s) dentro de las zonas seguras ({}).",
            info.label
        ));
    }
    if fixed_overflow > 0 {
        fixes_applied.push(format!(
            "Corregido desborde tipográfico (+15% margen Canva) en {fixed_overflow} caja(s) de texto."
        ));
    }
    if fixed_align > 0 {
        fixes_applied.push(format!(
            "Alineados {fixed_align} bloque(s) de texto a ejes limpios (margen / centro)."
        ));
    }
    if fixes_applied.is_empty() {
        fixes_applied.push("El diseño ya cumplía reglas base de contraste, safe-zones y fuentes Canva.".into());
    }

    let after = audit_pack(&out);
    let report = PolishReport {
        before_score: before.score,
        after_score: after.score,
        before_errors: before.error_count,
        after_errors: after.error_count,
        before_warns: before.warn_count,
        after_warns: after.warn_count,
        fixes_applied,
        audit: after,
    };
    (out, report)
}
