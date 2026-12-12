//! Importador `.pptx` OpenXML (ECMA-376) 100% Rust puro (`$0`, multiplataforma Win/Mac/Linux).
//!
//! Convierte cualquier `.pptx` exportado desde Canva, PowerPoint, Google Slides o Cockpit
//! en un `DesignPack` editable (`design_spec.json`), extrayendo todas sus imágenes y logos
//! (`ppt/media/*`) intactos, resolviendo `<p:grpSp>` agrupados, colores de tema (`theme1.xml`)
//! y ejecutando auditoría WCAG / safe-zones / fuentes Canva automáticamente.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::audit::{AuditReport, audit_pack};
use super::palette::{blend_hex, ensure_contrast_ink, normalize_hex, parse_rgb};
use super::types::{
    BrandFonts, BrandKit, BrandPalette, CanvaPlan, CopyMode, DesignPack, ElementKind, ElementSpec,
    FormatPreset, SlideSpec, TextAlign, VerticalAlign, is_font_allowed,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedPptxReport {
    pub source_pptx: String,
    pub detected_format: String,
    pub width_px: u32,
    pub height_px: u32,
    pub slide_count: usize,
    pub element_count: usize,
    pub extracted_assets: Vec<String>,
    pub detected_fonts: Vec<String>,
    pub non_canva_fonts: Vec<String>,
    pub audit: AuditReport,
}

#[derive(Debug, Clone, Copy)]
struct GroupTransform {
    tx: f64,
    ty: f64,
    sx: f64,
    sy: f64,
}

impl Default for GroupTransform {
    fn default() -> Self {
        Self {
            tx: 0.0,
            ty: 0.0,
            sx: 1.0,
            sy: 1.0,
        }
    }
}

impl GroupTransform {
    fn compose(self, child_off_x: f64, child_off_y: f64, grp_x: f64, grp_y: f64, grp_w: f64, grp_h: f64, ch_w: f64, ch_h: f64) -> Self {
        let local_sx = if ch_w.abs() > 1.0 { grp_w / ch_w } else { 1.0 };
        let local_sy = if ch_h.abs() > 1.0 { grp_h / ch_h } else { 1.0 };
        let local_tx = grp_x - child_off_x * local_sx;
        let local_ty = grp_y - child_off_y * local_sy;
        Self {
            tx: self.tx + local_tx * self.sx,
            ty: self.ty + local_ty * self.sy,
            sx: self.sx * local_sx,
            sy: self.sy * local_sy,
        }
    }

    fn apply_rect(self, x: f64, y: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
        (
            self.tx + x * self.sx,
            self.ty + y * self.sy,
            (w * self.sx).abs(),
            (h * self.sy).abs(),
        )
    }
}

fn xml_unescape(s: &str) -> String {
    let mut out = s
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");
    // Decode numeric character entities like &#10; or &#xA;
    while let Some(start) = out.find("&#") {
        let rest = &out[start + 2..];
        let Some(end_rel) = rest.find(';') else {
            break;
        };
        if end_rel > 8 {
            break;
        }
        let code_str = &rest[..end_rel];
        let ch = if let Some(hex) = code_str.strip_prefix('x').or_else(|| code_str.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
        } else {
            code_str.parse::<u32>().ok().and_then(char::from_u32)
        };
        if let Some(c) = ch {
            let mut buf = [0u8; 4];
            out.replace_range(start..start + 2 + end_rel + 1, c.encode_utf8(&mut buf));
        } else {
            break;
        }
    }
    out.replace("&amp;", "&")
}

/// Extracts attribute value `attr="..."` from a single opening tag slice (up to `>`).
fn attr_in_tag(tag_head: &str, attr: &str) -> Option<String> {
    let mut idx = 0usize;
    let bytes = tag_head.as_bytes();
    while idx < tag_head.len() {
        let Some(pos) = tag_head[idx..].find(attr) else {
            return None;
        };
        let abs = idx + pos;
        let prev_ok = abs == 0
            || matches!(
                bytes[abs - 1],
                b' ' | b'\t' | b'\r' | b'\n' | b'<'
            );
        let after = abs + attr.len();
        if prev_ok && tag_head[after..].starts_with("=\"") {
            let val_start = after + 2;
            if let Some(end_q) = tag_head[val_start..].find('"') {
                return Some(xml_unescape(&tag_head[val_start..val_start + end_q]));
            }
        }
        idx = abs + attr.len();
    }
    None
}

/// Finds the first occurrence of `<tag ...>` and returns the attribute slice before `>`.
fn first_tag_head<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let needle = format!("<{tag}");
    let mut off = 0usize;
    while let Some(pos) = xml[off..].find(&needle) {
        let abs = off + pos;
        let after = abs + needle.len();
        if xml.as_bytes()
            .get(after)
            .is_some_and(|b| matches!(b, b' ' | b'>' | b'/' | b'\t' | b'\n' | b'\r'))
        {
            let rest = &xml[abs..];
            let end = rest.find('>')?;
            return Some(&rest[..end]);
        }
        off = after;
    }
    None
}

/// Extracts the full slice `<tag ...>...</tag>` (or self-closing `<tag .../>`) handling nested same-name tags.
fn next_balanced_element<'a>(xml: &'a str, tag: &str, start_from: usize) -> Option<(usize, usize, &'a str)> {
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut search = start_from;
    while let Some(rel) = xml[search..].find(&open_pat) {
        let start = search + rel;
        let after_name = start + open_pat.len();
        let next_b = xml.as_bytes().get(after_name).copied().unwrap_or(0);
        if !matches!(next_b, b' ' | b'>' | b'/' | b'\t' | b'\n' | b'\r') {
            search = after_name;
            continue;
        }
        let open_end_rel = xml[start..].find('>')?;
        let open_end = start + open_end_rel + 1;
        // Self-closing tag `<tag .../>`
        if xml.as_bytes().get(open_end.saturating_sub(2)) == Some(&b'/') {
            return Some((start, open_end, &xml[start..open_end]));
        }
        let mut depth = 1usize;
        let mut cursor = open_end;
        while cursor < xml.len() && depth > 0 {
            let next_open = xml[cursor..].find(&open_pat).map(|p| cursor + p);
            let next_close = xml[cursor..].find(&close_pat).map(|p| cursor + p);
            match (next_open, next_close) {
                (Some(o), Some(c)) if o < c => {
                    let an = o + open_pat.len();
                    let nb = xml.as_bytes().get(an).copied().unwrap_or(0);
                    if matches!(nb, b' ' | b'>' | b'/' | b'\t' | b'\n' | b'\r') {
                        if let Some(oe_rel) = xml[o..].find('>') {
                            let oe = o + oe_rel + 1;
                            if xml.as_bytes().get(oe.saturating_sub(2)) != Some(&b'/') {
                                depth += 1;
                            }
                            cursor = oe;
                        } else {
                            return None;
                        }
                    } else {
                        cursor = an;
                    }
                }
                (_, Some(c)) => {
                    depth -= 1;
                    cursor = c + close_pat.len();
                    if depth == 0 {
                        return Some((start, cursor, &xml[start..cursor]));
                    }
                }
                _ => return None,
            }
        }
        return None;
    }
    None
}

fn find_all_balanced<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some((_, end, slice)) = next_balanced_element(xml, tag, pos) {
        out.push(slice);
        pos = end;
    }
    out
}

/// Walks direct child elements of a container (`<p:spTree>` or `<p:grpSp>`) in paint order.
fn direct_shape_children(container_xml: &str) -> Vec<(&'static str, &str)> {
    // Strip the outer opening tag `<...>` and closing tag `</...>`
    let Some(first_gt) = container_xml.find('>') else {
        return Vec::new();
    };
    let Some(last_lt) = container_xml.rfind("</") else {
        return Vec::new();
    };
    if first_gt + 1 >= last_lt {
        return Vec::new();
    }
    let body = &container_xml[first_gt + 1..last_lt];
    let tags: [&'static str; 4] = ["p:sp", "p:pic", "p:cxnSp", "p:grpSp"];
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while cursor < body.len() {
        let mut best: Option<(usize, usize, &'static str, &str)> = None;
        for &tag in &tags {
            if let Some((s, e, slice)) = next_balanced_element(body, tag, cursor) {
                if best.is_none_or(|(bs, _, _, _)| s < bs) {
                    best = Some((s, e, tag, slice));
                }
            }
        }
        let Some((_, end, tag, slice)) = best else {
            break;
        };
        out.push((tag, slice));
        cursor = end;
    }
    out
}

fn parse_theme_colors(theme_xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::from([
        ("dk1".to_string(), "#111111".to_string()),
        ("lt1".to_string(), "#FFFFFF".to_string()),
        ("dk2".to_string(), "#2B2B2B".to_string()),
        ("lt2".to_string(), "#F5F5F5".to_string()),
        ("tx1".to_string(), "#111111".to_string()),
        ("tx2".to_string(), "#555555".to_string()),
        ("bg1".to_string(), "#FFFFFF".to_string()),
        ("bg2".to_string(), "#F5F5F5".to_string()),
        ("accent1".to_string(), "#4A6FA5".to_string()),
        ("accent2".to_string(), "#B87A5A".to_string()),
        ("accent3".to_string(), "#7A9A7E".to_string()),
        ("accent4".to_string(), "#8A7A9A".to_string()),
        ("accent5".to_string(), "#5B8E9B".to_string()),
        ("accent6".to_string(), "#D49B54".to_string()),
    ]);
    let keys = [
        "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6",
    ];
    for k in keys {
        if let Some((_, _, block)) = next_balanced_element(theme_xml, &format!("a:{k}"), 0) {
            let hex = first_tag_head(block, "a:srgbClr")
                .and_then(|h| attr_in_tag(h, "val"))
                .or_else(|| {
                    first_tag_head(block, "a:sysClr").and_then(|h| attr_in_tag(h, "lastClr"))
                });
            if let Some(h) = hex {
                map.insert(k.to_string(), normalize_hex(&h));
            }
        }
    }
    if let Some(v) = map.get("dk1").cloned() {
        map.insert("tx1".into(), v);
    }
    if let Some(v) = map.get("lt1").cloned() {
        map.insert("bg1".into(), v);
    }
    if let Some(v) = map.get("dk2").cloned() {
        map.insert("tx2".into(), v);
    }
    if let Some(v) = map.get("lt2").cloned() {
        map.insert("bg2".into(), v);
    }
    map
}

fn parse_solid_fill(xml: &str, theme: &HashMap<String, String>) -> Option<(String, f32)> {
    let (_, _, block) = next_balanced_element(xml, "a:solidFill", 0)?;
    let color = if let Some(h) = first_tag_head(block, "a:srgbClr").and_then(|t| attr_in_tag(t, "val")) {
        normalize_hex(&h)
    } else if let Some(scheme) = first_tag_head(block, "a:schemeClr").and_then(|t| attr_in_tag(t, "val")) {
        theme
            .get(&scheme)
            .cloned()
            .unwrap_or_else(|| "#231F1E".into())
    } else {
        return None;
    };
    let alpha = first_tag_head(block, "a:alpha")
        .and_then(|t| attr_in_tag(t, "val"))
        .and_then(|v| v.parse::<f32>().ok())
        .map(|v| (v / 100_000.0).clamp(0.0, 1.0))
        .unwrap_or(1.0);
    Some((color, alpha))
}

fn parse_xfrm(sp_pr: &str) -> Option<(f64, f64, f64, f64)> {
    let (_, _, xfrm) = next_balanced_element(sp_pr, "a:xfrm", 0)?;
    let off = first_tag_head(xfrm, "a:off")?;
    let ext = first_tag_head(xfrm, "a:ext")?;
    let x = attr_in_tag(off, "x")?.parse::<f64>().ok()?;
    let y = attr_in_tag(off, "y")?.parse::<f64>().ok()?;
    let cx = attr_in_tag(ext, "cx")?.parse::<f64>().ok()?;
    let cy = attr_in_tag(ext, "cy")?.parse::<f64>().ok()?;
    Some((x, y, cx, cy))
}

fn parse_grp_xfrm(grp_xml: &str) -> Option<(f64, f64, f64, f64, f64, f64, f64, f64)> {
    let (_, _, pr) = next_balanced_element(grp_xml, "p:grpSpPr", 0)?;
    let (_, _, xfrm) = next_balanced_element(pr, "a:xfrm", 0)?;
    let off = first_tag_head(xfrm, "a:off")?;
    let ext = first_tag_head(xfrm, "a:ext")?;
    let ch_off = first_tag_head(xfrm, "a:chOff")?;
    let ch_ext = first_tag_head(xfrm, "a:chExt")?;
    Some((
        attr_in_tag(off, "x")?.parse::<f64>().ok()?,
        attr_in_tag(off, "y")?.parse::<f64>().ok()?,
        attr_in_tag(ext, "cx")?.parse::<f64>().ok()?,
        attr_in_tag(ext, "cy")?.parse::<f64>().ok()?,
        attr_in_tag(ch_off, "x")?.parse::<f64>().ok()?,
        attr_in_tag(ch_off, "y")?.parse::<f64>().ok()?,
        attr_in_tag(ch_ext, "cx")?.parse::<f64>().ok()?,
        attr_in_tag(ch_ext, "cy")?.parse::<f64>().ok()?,
    ))
}

fn detect_format_and_size(cx_emu: i64, cy_emu: i64, slide_count: usize) -> (FormatPreset, u32, u32) {
    let w_in = (cx_emu.max(1) as f64) / 914_400.0;
    let h_in = (cy_emu.max(1) as f64) / 914_400.0;
    let ar = w_in / h_in.max(0.001);

    let candidates: &[(FormatPreset, f64)] = &[
        (FormatPreset::IgPost, 1080.0 / 1350.0),
        (FormatPreset::IgSquare, 1.0),
        (FormatPreset::IgStory, 1080.0 / 1920.0),
        (FormatPreset::Pinterest, 1000.0 / 1500.0),
        (FormatPreset::PitchDeck, 16.0 / 9.0),
        (FormatPreset::A4Portrait, 2480.0 / 3508.0),
        (FormatPreset::LetterPortrait, 2550.0 / 3300.0),
        (FormatPreset::FbCover, 820.0 / 312.0),
    ];

    let mut best: Option<(FormatPreset, f64)> = None;
    for &(preset, target_ar) in candidates {
        let diff = (ar - target_ar).abs() / target_ar;
        if diff <= 0.035 && best.is_none_or(|(_, bd)| diff < bd) {
            best = Some((preset, diff));
        }
    }

    if let Some((mut preset, _)) = best {
        if preset == FormatPreset::PitchDeck && slide_count == 1 && w_in < 14.0 {
            // Single-slide 16:9 under 14 inches could be YouTube Thumbnail or 1-slide deck; keep PitchDeck unless exact 1280x720 ratio at 96dpi
            if (w_in - 1280.0 / 96.0).abs() < 0.25 {
                preset = FormatPreset::YtThumb;
            }
        }
        let info = preset.info();
        return (preset, info.width_px, info.height_px);
    }

    // Custom dimensions derived cleanly from EMUs at 96 DPI (clamped into ergonomic canvas range)
    let raw_w = (w_in * 96.0).round().max(320.0);
    let raw_h = (h_in * 96.0).round().max(320.0);
    let scale = if raw_w.max(raw_h) > 2400.0 {
        2400.0 / raw_w.max(raw_h)
    } else if raw_w.max(raw_h) < 800.0 {
        1080.0 / raw_w.max(raw_h)
    } else {
        1.0
    };
    (
        FormatPreset::Custom,
        (raw_w * scale).round() as u32,
        (raw_h * scale).round() as u32,
    )
}

fn parse_slide_rels(rels_xml: &str, media_map: &HashMap<String, String>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut pos = 0usize;
    while let Some(rel) = rels_xml[pos..].find("<Relationship") {
        let start = pos + rel;
        let Some(gt) = rels_xml[start..].find('>') else {
            break;
        };
        let head = &rels_xml[start..start + gt];
        if let (Some(id), Some(target)) = (attr_in_tag(head, "Id"), attr_in_tag(head, "Target")) {
            let clean = target
                .trim_start_matches("../")
                .trim_start_matches('/')
                .replace('\\', "/");
            let key = if clean.starts_with("ppt/") {
                clean
            } else {
                format!("ppt/{clean}")
            };
            if let Some(local_path) = media_map.get(&key) {
                out.insert(id, local_path.clone());
            }
        }
        pos = start + gt + 1;
    }
    out
}

fn sanitize_media_filename(zip_entry: &str, fallback_ix: usize) -> String {
    let base = zip_entry.rsplit('/').next().unwrap_or("asset.png");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() || clean.starts_with('.') {
        format!("asset_{fallback_ix}.png")
    } else {
        clean
    }
}

struct ParseCtx<'a> {
    theme: &'a HashMap<String, String>,
    rels: &'a HashMap<String, String>,
    scale_x: f64,
    scale_y: f64,
    pt_scale: f64,
    canvas_w: f32,
    canvas_h: f32,
    slide_idx: usize,
}

#[allow(clippy::too_many_arguments)]
fn parse_shape_tree(
    container_xml: &str,
    xfrm: GroupTransform,
    ctx: &ParseCtx<'_>,
    elements: &mut Vec<ElementSpec>,
    background_image: &mut Option<String>,
) {
    for (tag, node_xml) in direct_shape_children(container_xml) {
        match tag {
            "p:grpSp" => {
                let next_xfrm = if let Some((gx, gy, gw, gh, cx, cy, cw, ch)) = parse_grp_xfrm(node_xml) {
                    xfrm.compose(cx, cy, gx, gy, gw, gh, cw, ch)
                } else {
                    xfrm
                };
                parse_shape_tree(node_xml, next_xfrm, ctx, elements, background_image);
            }
            "p:pic" => {
                let Some((_, _, sp_pr)) = next_balanced_element(node_xml, "p:spPr", 0) else {
                    continue;
                };
                let Some((rx, ry, rw, rh)) = parse_xfrm(sp_pr) else {
                    continue;
                };
                let (wx, wy, ww, wh) = xfrm.apply_rect(rx, ry, rw, rh);
                let x = (wx * ctx.scale_x) as f32;
                let y = (wy * ctx.scale_y) as f32;
                let w = (ww * ctx.scale_x).max(4.0) as f32;
                let h = (wh * ctx.scale_y).max(4.0) as f32;

                let r_id = first_tag_head(node_xml, "a:blip")
                    .and_then(|t| attr_in_tag(t, "r:embed").or_else(|| attr_in_tag(t, "r:link")));
                let image_path = r_id.and_then(|id| ctx.rels.get(&id).cloned());
                let Some(img_p) = image_path else {
                    continue;
                };

                // Detect full-bleed background image when it is the very first layer covering the slide
                if elements.is_empty()
                    && background_image.is_none()
                    && x <= 24.0
                    && y <= 24.0
                    && w >= ctx.canvas_w * 0.92
                    && h >= ctx.canvas_h * 0.92
                {
                    *background_image = Some(img_p);
                    continue;
                }

                let name = first_tag_head(node_xml, "p:cNvPr")
                    .and_then(|t| attr_in_tag(t, "name"))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("s{}_img_{}", ctx.slide_idx + 1, elements.len() + 1));

                elements.push(ElementSpec {
                    id: name,
                    kind: ElementKind::Image,
                    x,
                    y,
                    w,
                    h,
                    role: "photo".into(),
                    fill: None,
                    fill_alpha: 1.0,
                    stroke: None,
                    stroke_width: 0.0,
                    corner_radius_pct: 0.0,
                    text: None,
                    font_family: None,
                    font_size_pt: 16.0,
                    bold: false,
                    italic: false,
                    uppercase: false,
                    align: TextAlign::Left,
                    valign: VerticalAlign::Top,
                    line_height: 1.2,
                    letter_spacing: 0.0,
                    text_color: None,
                    padding: 0.0,
                    image_path: Some(img_p),
                    aspect_label: None,
                });
            }
            "p:cxnSp" => {
                let Some((_, _, sp_pr)) = next_balanced_element(node_xml, "p:spPr", 0) else {
                    continue;
                };
                let Some((rx, ry, rw, rh)) = parse_xfrm(sp_pr) else {
                    continue;
                };
                let (wx, wy, ww, wh) = xfrm.apply_rect(rx, ry, rw, rh);
                let x = (wx * ctx.scale_x) as f32;
                let y = (wy * ctx.scale_y) as f32;
                let w = (ww * ctx.scale_x).max(2.0) as f32;
                let h = (wh * ctx.scale_y).max(2.0) as f32;

                let (stroke, stroke_w) = if let Some((_, _, ln_block)) = next_balanced_element(sp_pr, "a:ln", 0) {
                    let sw = first_tag_head(ln_block, "a:ln")
                        .and_then(|h| attr_in_tag(h, "w"))
                        .and_then(|v| v.parse::<f64>().ok())
                        .map(|emu| (emu * ctx.scale_x).max(1.0) as f32)
                        .unwrap_or(2.0);
                    let col = parse_solid_fill(ln_block, ctx.theme).map(|(c, _)| c);
                    (col, sw)
                } else {
                    (Some("#231F1E".into()), 2.0)
                };
                let name = first_tag_head(node_xml, "p:cNvPr")
                    .and_then(|t| attr_in_tag(t, "name"))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("s{}_line_{}", ctx.slide_idx + 1, elements.len() + 1));
                elements.push(ElementSpec {
                    id: name,
                    kind: ElementKind::Line,
                    x,
                    y,
                    w,
                    h,
                    role: "divider".into(),
                    fill: None,
                    fill_alpha: 1.0,
                    stroke,
                    stroke_width: stroke_w,
                    corner_radius_pct: 0.0,
                    text: None,
                    font_family: None,
                    font_size_pt: 12.0,
                    bold: false,
                    italic: false,
                    uppercase: false,
                    align: TextAlign::Left,
                    valign: VerticalAlign::Top,
                    line_height: 1.2,
                    letter_spacing: 0.0,
                    text_color: None,
                    padding: 0.0,
                    image_path: None,
                    aspect_label: None,
                });
            }
            "p:sp" => {
                let Some((_, _, sp_pr)) = next_balanced_element(node_xml, "p:spPr", 0) else {
                    continue;
                };
                let Some((rx, ry, rw, rh)) = parse_xfrm(sp_pr) else {
                    continue;
                };
                let (wx, wy, ww, wh) = xfrm.apply_rect(rx, ry, rw, rh);
                let x = (wx * ctx.scale_x) as f32;
                let y = (wy * ctx.scale_y) as f32;
                let w = (ww * ctx.scale_x).max(4.0) as f32;
                let h = (wh * ctx.scale_y).max(4.0) as f32;

                let name = first_tag_head(node_xml, "p:cNvPr")
                    .and_then(|t| attr_in_tag(t, "name"))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("s{}_el_{}", ctx.slide_idx + 1, elements.len() + 1));

                let is_tx_box = first_tag_head(node_xml, "p:cNvSpPr")
                    .and_then(|h| attr_in_tag(h, "txBox"))
                    .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));

                // Extract geometry
                let prst = first_tag_head(sp_pr, "a:prstGeom")
                    .and_then(|h| attr_in_tag(h, "prst"))
                    .unwrap_or_else(|| "rect".into());
                let adj_pct = if prst == "roundRect" {
                    first_tag_head(sp_pr, "a:gd")
                        .and_then(|h| attr_in_tag(h, "fmla"))
                        .and_then(|f| f.trim().strip_prefix("val ").map(|s| s.trim().to_string()))
                        .and_then(|v| v.parse::<f32>().ok())
                        .map(|v| (v / 100_000.0 * 100.0).clamp(1.0, 50.0))
                        .unwrap_or(14.0)
                } else {
                    0.0
                };

                // Extract shape fill (from spPr WITHOUT <a:ln> so line color isn't mistaken for fill)
                let sp_pr_no_ln = if let Some((ls, le, _)) = next_balanced_element(sp_pr, "a:ln", 0) {
                    format!("{}{}", &sp_pr[..ls], &sp_pr[le..])
                } else {
                    sp_pr.to_string()
                };
                let (fill, fill_alpha) = if sp_pr_no_ln.contains("<a:noFill") {
                    (None, 1.0)
                } else if let Some((c, a)) = parse_solid_fill(&sp_pr_no_ln, ctx.theme) {
                    (Some(c), a)
                } else {
                    (None, 1.0)
                };

                let (stroke, stroke_width, is_dashed) =
                    if let Some((_, _, ln_block)) = next_balanced_element(sp_pr, "a:ln", 0) {
                        if ln_block.contains("<a:noFill") {
                            (None, 0.0, false)
                        } else {
                            let sw = first_tag_head(ln_block, "a:ln")
                                .and_then(|h| attr_in_tag(h, "w"))
                                .and_then(|v| v.parse::<f64>().ok())
                                .map(|emu| (emu * ctx.scale_x).max(1.0) as f32)
                                .unwrap_or(1.5);
                            let col = parse_solid_fill(ln_block, ctx.theme).map(|(c, _)| c);
                            let has_col = col.is_some();
                            let dashed = ln_block.contains("prstDash");
                            (col, if has_col { sw } else { 0.0 }, dashed)
                        }
                    } else {
                        (None, 0.0, false)
                    };

                // Extract text body
                let mut text_lines: Vec<String> = Vec::new();
                let mut font_family: Option<String> = None;
                let mut font_size_pt: Option<f32> = None;
                let mut bold = false;
                let mut italic = false;
                let mut text_color: Option<String> = None;
                let mut align = TextAlign::Left;
                let mut valign = VerticalAlign::Top;
                let mut line_height = 1.22f32;
                let mut letter_spacing = 0.0f32;
                let mut padding = 8.0f32;

                if let Some((_, _, tx_body)) = next_balanced_element(node_xml, "p:txBody", 0) {
                    if let Some(body_pr) = first_tag_head(tx_body, "a:bodyPr") {
                        if let Some(anc) = attr_in_tag(body_pr, "anchor") {
                            valign = match anc.as_str() {
                                "ctr" => VerticalAlign::Middle,
                                "b" => VerticalAlign::Bottom,
                                _ => VerticalAlign::Top,
                            };
                        }
                        if let Some(lins) = attr_in_tag(body_pr, "lIns").and_then(|v| v.parse::<f64>().ok()) {
                            padding = (lins * ctx.scale_x).clamp(0.0, 48.0) as f32;
                        }
                    }

                    let mut align_set = false;
                    for para in find_all_balanced(tx_body, "a:p") {
                        if !align_set
                            && let Some(ppr) = first_tag_head(para, "a:pPr")
                            && let Some(al) = attr_in_tag(ppr, "algn")
                        {
                            align = match al.as_str() {
                                "ctr" => TextAlign::Center,
                                "r" => TextAlign::Right,
                                _ => TextAlign::Left,
                            };
                            align_set = true;
                        }
                        if let Some(spc) = first_tag_head(para, "a:spcPct")
                            .and_then(|h| attr_in_tag(h, "val"))
                            .and_then(|v| v.parse::<f32>().ok())
                        {
                            line_height = (spc / 100_000.0).clamp(0.95, 2.2);
                        }
                        let mut line_buf = String::new();
                        for run in find_all_balanced(para, "a:r") {
                            if let Some((_, _, rpr)) = next_balanced_element(run, "a:rPr", 0) {
                                if let Some(rpr_head) = first_tag_head(rpr, "a:rPr") {
                                    if font_size_pt.is_none()
                                        && let Some(sz) = attr_in_tag(rpr_head, "sz").and_then(|v| v.parse::<f64>().ok())
                                    {
                                        font_size_pt = Some(((sz / 100.0) * ctx.pt_scale).clamp(8.0, 128.0) as f32);
                                    }
                                    if attr_in_tag(rpr_head, "b").as_deref() == Some("1") {
                                        bold = true;
                                    }
                                    if attr_in_tag(rpr_head, "i").as_deref() == Some("1") {
                                        italic = true;
                                    }
                                    if let Some(spc) = attr_in_tag(rpr_head, "spc").and_then(|v| v.parse::<f32>().ok()) {
                                        letter_spacing = (spc / 100.0).clamp(-4.0, 24.0);
                                    }
                                }
                                if font_family.is_none()
                                    && let Some(tf) = first_tag_head(rpr, "a:latin")
                                        .and_then(|h| attr_in_tag(h, "typeface"))
                                        .filter(|f| !f.trim().is_empty() && !f.starts_with('+'))
                                {
                                    font_family = Some(tf);
                                }
                                if text_color.is_none()
                                    && let Some((c, _)) = parse_solid_fill(rpr, ctx.theme)
                                {
                                    text_color = Some(c);
                                }
                            }
                            if let Some((_, _, t_el)) = next_balanced_element(run, "a:t", 0)
                                && let Some(gt) = t_el.find('>')
                                && let Some(lt) = t_el.rfind("</a:t>")
                            {
                                line_buf.push_str(&xml_unescape(&t_el[gt + 1..lt]));
                            }
                        }
                        if !line_buf.is_empty() || !text_lines.is_empty() {
                            text_lines.push(line_buf);
                        }
                    }
                    // Trim trailing blank lines
                    while text_lines.last().is_some_and(|l| l.trim().is_empty()) {
                        text_lines.pop();
                    }
                }

                let joined_text = if text_lines.is_empty() {
                    None
                } else {
                    Some(text_lines.join("\n"))
                };

                // Skip empty invisible shapes with no text, no fill, and no stroke
                if joined_text.is_none() && fill.is_none() && stroke.is_none() {
                    continue;
                }

                let is_photo_placeholder = is_dashed
                    && joined_text
                        .as_deref()
                        .is_some_and(|t| t.contains("[FOTO") || t.to_ascii_uppercase().contains("PHOTO"));

                let kind = if is_photo_placeholder {
                    ElementKind::PhotoPlaceholder
                } else if prst == "ellipse" {
                    ElementKind::Ellipse
                } else if prst == "roundRect" && adj_pct >= 42.0 && joined_text.is_some() && h <= 110.0 {
                    ElementKind::Pill
                } else if prst == "roundRect" {
                    ElementKind::RoundRect
                } else if is_tx_box || (joined_text.is_some() && fill.is_none() && stroke.is_none()) {
                    ElementKind::Text
                } else {
                    ElementKind::Rect
                };

                let pt = font_size_pt.unwrap_or(18.0);
                let area_ratio = (w * h) / (ctx.canvas_w * ctx.canvas_h).max(1.0);
                let role = if kind == ElementKind::PhotoPlaceholder {
                    "photo"
                } else if kind == ElementKind::Pill {
                    if y > ctx.canvas_h * 0.65 { "cta" } else { "badge" }
                } else if joined_text.is_some() {
                    if pt >= 32.0 {
                        "heading"
                    } else if pt >= 22.0 {
                        "subhead"
                    } else if y > ctx.canvas_h * 0.84 && pt <= 18.0 {
                        "footer"
                    } else {
                        "body"
                    }
                } else if area_ratio >= 0.45 {
                    "bg_decor"
                } else if h <= 8.0 || w <= 8.0 {
                    "divider"
                } else {
                    "card"
                };

                let aspect_label = if kind == ElementKind::PhotoPlaceholder {
                    joined_text.clone()
                } else {
                    None
                };

                elements.push(ElementSpec {
                    id: name,
                    kind,
                    x,
                    y,
                    w,
                    h,
                    role: role.into(),
                    fill,
                    fill_alpha,
                    stroke,
                    stroke_width,
                    corner_radius_pct: adj_pct,
                    text: if kind == ElementKind::PhotoPlaceholder {
                        None
                    } else {
                        joined_text
                    },
                    font_family,
                    font_size_pt: pt,
                    bold,
                    italic,
                    uppercase: false,
                    align,
                    valign,
                    line_height,
                    letter_spacing,
                    text_color,
                    padding,
                    image_path: None,
                    aspect_label,
                });
            }
            _ => {}
        }
    }
}

fn color_saturation(hex: &str) -> f32 {
    let (r, g, b) = parse_rgb(hex);
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    if max < 1e-4 { 0.0 } else { (max - min) / max }
}

fn infer_brand_kit(slides: &[SlideSpec], plan: CanvaPlan, pack_name: &str) -> (BrandKit, Vec<String>) {
    let mut bg_counts: HashMap<String, usize> = HashMap::new();
    let mut card_counts: HashMap<String, usize> = HashMap::new();
    let mut ink_counts: HashMap<String, usize> = HashMap::new();
    let mut accent_counts: HashMap<String, usize> = HashMap::new();
    let mut head_fonts: HashMap<String, usize> = HashMap::new();
    let mut body_fonts: HashMap<String, usize> = HashMap::new();
    let mut all_fonts: BTreeMap<String, usize> = BTreeMap::new();

    for s in slides {
        *bg_counts.entry(normalize_hex(&s.background_hex)).or_default() += 1;
        for el in &s.elements {
            if let Some(ref f) = el.fill {
                let hex = normalize_hex(f);
                if color_saturation(&hex) >= 0.22 {
                    *accent_counts.entry(hex).or_default() += 1;
                } else {
                    *card_counts.entry(hex).or_default() += 1;
                }
            }
            if let Some(ref tc) = el.text_color {
                *ink_counts.entry(normalize_hex(tc)).or_default() += 1;
            }
            if let Some(ref ff) = el.font_family {
                let clean = ff.trim().to_string();
                if !clean.is_empty() {
                    *all_fonts.entry(clean.clone()).or_default() += 1;
                    if el.font_size_pt >= 26.0 || el.role == "heading" {
                        *head_fonts.entry(clean).or_default() += 1;
                    } else {
                        *body_fonts.entry(clean).or_default() += 1;
                    }
                }
            }
        }
    }

    let top_key = |m: &HashMap<String, usize>| -> Option<String> {
        m.iter()
            .max_by_key(|&(_, count)| *count)
            .map(|(k, _)| k.clone())
    };

    let bg = top_key(&bg_counts).unwrap_or_else(|| "#F7F3EE".into());
    let surface = top_key(&card_counts)
        .filter(|c| c != &bg)
        .unwrap_or_else(|| blend_hex(&bg, "#FFFFFF", 0.6));
    let raw_ink = top_key(&ink_counts).unwrap_or_else(|| "#231F1E".into());
    let ink = ensure_contrast_ink(&bg, &raw_ink, 7.0);
    let ink_muted = ensure_contrast_ink(&bg, &blend_hex(&ink, &bg, 0.35), 4.6);

    let mut accents: Vec<(String, usize)> = accent_counts.into_iter().collect();
    accents.sort_by(|a, b| b.1.cmp(&a.1));
    let accent = accents
        .first()
        .map(|(c, _)| c.clone())
        .unwrap_or_else(|| "#B87A5A".into());
    let accent_secondary = accents
        .get(1)
        .map(|(c, _)| c.clone())
        .unwrap_or_else(|| blend_hex(&accent, &bg, 0.55));

    let heading = top_key(&head_fonts)
        .or_else(|| top_key(&body_fonts))
        .unwrap_or_else(|| "Playfair Display".into());
    let body = top_key(&body_fonts)
        .or_else(|| top_key(&head_fonts))
        .unwrap_or_else(|| "DM Sans".into());

    let kit = BrandKit {
        name: pack_name.to_string(),
        tagline: String::new(),
        handle: String::new(),
        plan,
        style_mood: "imported-design".into(),
        palette: BrandPalette {
            bg,
            surface,
            ink,
            ink_muted,
            accent,
            accent_secondary,
        },
        fonts: BrandFonts {
            heading,
            body,
            accent: None,
        },
        logo_path: None,
    };
    (kit, all_fonts.into_keys().collect())
}

/// Importa un `.pptx` existente a `DesignPack`, extrayendo imágenes embebidas y ejecutando auditoría `$0`.
pub fn import_pptx(
    pptx_path: &Path,
    assets_out_dir: &Path,
    plan: CanvaPlan,
    language: &str,
) -> Result<(DesignPack, ImportedPptxReport), String> {
    let file = File::open(pptx_path)
        .map_err(|e| format!("No se pudo abrir `{}`: {e}", pptx_path.display()))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| format!("`{}` no es un archivo `.pptx` (ZIP) válido: {e}", pptx_path.display()))?;

    // 1. Leer theme1.xml opcional
    let theme_colors = match zip.by_name("ppt/theme/theme1.xml") {
        Ok(mut f) => {
            let mut s = String::new();
            let _ = f.read_to_string(&mut s);
            parse_theme_colors(&s)
        }
        Err(_) => parse_theme_colors(""),
    };

    // 2. Listar slides numéricamente y media entries
    let mut slide_entries: Vec<(usize, String)> = Vec::new();
    let mut media_entries: Vec<String> = Vec::new();
    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index(i) else {
            continue;
        };
        let name = entry.name().map_err(|e| format!("Nombre inválido en la entrada PPTX #{i}: {e}"))?.into_owned();
        if let Some(rest) = name.strip_prefix("ppt/slides/slide")
            && let Some(num_s) = rest.strip_suffix(".xml")
            && let Ok(n) = num_s.parse::<usize>()
        {
            slide_entries.push((n, name));
        } else if name.starts_with("ppt/media/") && !name.ends_with('/') {
            media_entries.push(name);
        }
    }
    slide_entries.sort_by_key(|(n, _)| *n);
    if slide_entries.is_empty() {
        return Err(format!("`{}` no contiene diapositivas `ppt/slides/slide*.xml`.", pptx_path.display()));
    }

    // 3. Leer dimensiones de ppt/presentation.xml
    let mut pres_xml = String::new();
    zip.by_name("ppt/presentation.xml")
        .map_err(|e| format!("Falta `ppt/presentation.xml` en el `.pptx`: {e}"))?
        .read_to_string(&mut pres_xml)
        .map_err(|e| e.to_string())?;
    let sld_sz = first_tag_head(&pres_xml, "p:sldSz");
    let cx_emu = sld_sz
        .and_then(|h| attr_in_tag(h, "cx"))
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(10_287_000);
    let cy_emu = sld_sz
        .and_then(|h| attr_in_tag(h, "cy"))
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(12_858_750);

    let (format, width_px, height_px) = detect_format_and_size(cx_emu, cy_emu, slide_entries.len());
    let scale_x = width_px as f64 / cx_emu.max(1) as f64;
    let scale_y = height_px as f64 / cy_emu.max(1) as f64;
    let info = format.info();
    let slide_dpi = 914_400.0 * scale_x;
    let pt_scale = (slide_dpi / info.dpi.max(72.0) as f64).clamp(0.45, 2.2);

    // 4. Extraer todos los assets embebidos (`ppt/media/*`) preservando fotos y logos de la usuaria
    let mut media_map: HashMap<String, String> = HashMap::new();
    let mut extracted_assets: Vec<String> = Vec::new();
    if !media_entries.is_empty() {
        fs::create_dir_all(assets_out_dir)
            .map_err(|e| format!("No se pudo crear carpeta de assets `{}`: {e}", assets_out_dir.display()))?;
        for (ix, entry_name) in media_entries.iter().enumerate() {
            if let Ok(mut f) = zip.by_name(entry_name) {
                let mut buf = Vec::new();
                if f.read_to_end(&mut buf).is_ok() && !buf.is_empty() {
                    let fname = sanitize_media_filename(entry_name, ix + 1);
                    let dest = assets_out_dir.join(&fname);
                    if fs::write(&dest, &buf).is_ok() {
                        let p_str = dest.display().to_string();
                        media_map.insert(entry_name.clone(), p_str.clone());
                        extracted_assets.push(p_str);
                    }
                }
            }
        }
    }

    // 5. Parsear cada diapositiva
    let mut slides: Vec<SlideSpec> = Vec::with_capacity(slide_entries.len());
    let mut total_elements = 0usize;

    for (slide_idx, (num, entry_name)) in slide_entries.iter().enumerate() {
        let mut sxml = String::new();
        zip.by_name(entry_name)
            .map_err(|e| format!("No se pudo leer `{entry_name}`: {e}"))?
            .read_to_string(&mut sxml)
            .map_err(|e| e.to_string())?;

        let rels_name = format!("ppt/slides/_rels/slide{num}.xml.rels");
        let slide_rels = match zip.by_name(&rels_name) {
            Ok(mut rf) => {
                let mut rxml = String::new();
                let _ = rf.read_to_string(&mut rxml);
                parse_slide_rels(&rxml, &media_map)
            }
            Err(_) => HashMap::new(),
        };

        let mut background_hex = "#FFFFFF".to_string();
        let mut background_image: Option<String> = None;
        if let Some((_, _, bg_block)) = next_balanced_element(&sxml, "p:bg", 0) {
            if let Some((hex, _)) = parse_solid_fill(bg_block, &theme_colors) {
                background_hex = hex;
            }
            if let Some(r_id) = first_tag_head(bg_block, "a:blip")
                .and_then(|t| attr_in_tag(t, "r:embed").or_else(|| attr_in_tag(t, "r:link")))
                && let Some(p) = slide_rels.get(&r_id)
            {
                background_image = Some(p.clone());
            }
        }

        let mut elements = Vec::new();
        if let Some((_, _, sp_tree)) = next_balanced_element(&sxml, "p:spTree", 0) {
            let ctx = ParseCtx {
                theme: &theme_colors,
                rels: &slide_rels,
                scale_x,
                scale_y,
                pt_scale,
                canvas_w: width_px as f32,
                canvas_h: height_px as f32,
                slide_idx,
            };
            parse_shape_tree(
                sp_tree,
                GroupTransform::default(),
                &ctx,
                &mut elements,
                &mut background_image,
            );
        }

        total_elements += elements.len();
        let title = elements
            .iter()
            .find(|e| e.role == "heading" && e.effective_text().is_some())
            .and_then(|e| e.effective_text())
            .map(|t| t.lines().next().unwrap_or("").chars().take(48).collect::<String>())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| format!("Slide {num}"));

        slides.push(SlideSpec {
            id: format!("slide_{num:02}"),
            title,
            role: if slide_idx == 0 { "cover".into() } else { "content".into() },
            background_hex,
            background_image,
            elements,
        });
    }

    let pack_name = pptx_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Diseno Importado")
        .replace('_', " ");

    let (brand, detected_fonts) = infer_brand_kit(&slides, plan, &pack_name);
    let non_canva_fonts: Vec<String> = detected_fonts
        .iter()
        .filter(|f| !is_font_allowed(f, plan))
        .cloned()
        .collect();

    let pack = DesignPack {
        pack_name,
        format,
        width_px,
        height_px,
        copy_mode: CopyMode::OwnBrand,
        language: language.to_string(),
        canva_plan: plan,
        brand,
        slides,
    };

    let audit = audit_pack(&pack);
    let report = ImportedPptxReport {
        source_pptx: pptx_path.display().to_string(),
        detected_format: format.id().into(),
        width_px,
        height_px,
        slide_count: pack.slides.len(),
        element_count: total_elements,
        extracted_assets,
        detected_fonts,
        non_canva_fonts,
        audit,
    };

    Ok((pack, report))
}
