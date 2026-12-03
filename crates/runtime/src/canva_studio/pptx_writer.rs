//! Generador `.pptx` OpenXML (ECMA-376) 100% en Rust puro optimizado para importación nativa en Canva.
//!
//! Cada texto, forma, píldora, línea, fondo e imagen incrustada se convierte en capas 100% editables
//! al abrir/subir el `.pptx` en Canva (Free o Pro). Sin sombras complejas ni efectos que Canva rompa.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use super::palette::{blend_hex, normalize_hex};
use super::types::{DesignPack, ElementKind, ElementSpec, TextAlign, VerticalAlign};

/// Tabla de calibración empírica `.pptx -> Canva`.
/// Ajusta estos multiplicadores tras verificar `canva_calibration.pptx` dentro de Canva real.
pub const CANVA_FONT_SIZE_SCALE: f64 = 1.00;
pub const CANVA_LINE_HEIGHT_SCALE: f64 = 1.00;
pub const CANVA_LETTER_SPACING_SCALE: f64 = 1.00;
pub const CANVA_CORNER_RADIUS_SCALE: f64 = 1.00;

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn hex_bare(hex: &str) -> String {
    normalize_hex(hex).trim_start_matches('#').to_string()
}

/// Convierte coordenadas de píxeles del canvas a EMUs (914400 EMU = 1 pulgada).
/// Respeta el máximo de 56 pulgadas de PowerPoint escalando DPI limpiamente.
struct EmuScale {
    emu_per_px: f64,
    pt_scale: f64,
    slide_cx: i64,
    slide_cy: i64,
}

impl EmuScale {
    fn for_pack(pack: &DesignPack) -> Self {
        let info = pack.format_info();
        let w = pack.width_px.max(1) as f64;
        let h = pack.height_px.max(1) as f64;
        let mut dpi = info.dpi.max(72.0) as f64;
        // Asegura que la diapositiva esté en un rango ergonómico para Canva/PowerPoint (<= 20 in)
        let max_in = (w / dpi).max(h / dpi);
        if max_in > 20.0 {
            dpi = w.max(h) / 14.0;
        }
        let emu_per_px = 914_400.0 / dpi;
        // Escala de punto tipográfico consistente con el DPI real de la diapositiva
        let pt_scale = (info.dpi as f64 / dpi).clamp(0.5, 2.0);
        Self {
            emu_per_px,
            pt_scale,
            slide_cx: (w * emu_per_px).round() as i64,
            slide_cy: (h * emu_per_px).round() as i64,
        }
    }

    fn px(&self, v: f32) -> i64 {
        (v as f64 * self.emu_per_px).round() as i64
    }

    fn font_sz_hundredths(&self, pt: f32) -> i64 {
        ((pt.max(6.0) as f64 * self.pt_scale * CANVA_FONT_SIZE_SCALE) * 100.0).round() as i64
    }
}

struct EmbeddedMedia {
    zip_path: String,
    rel_target: String,
    ext: String,
    bytes: Vec<u8>,
}

fn load_media_bytes(path_str: &str, base_dir: Option<&Path>) -> Option<(String, Vec<u8>)> {
    let raw = PathBuf::from(path_str);
    let resolved = if raw.is_absolute() {
        raw
    } else if let Some(base) = base_dir {
        base.join(&raw)
    } else {
        raw
    };
    let bytes = fs::read(&resolved).ok()?;
    let ext = resolved
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "svg"))
        .unwrap_or_else(|| "png".into());
    Some((ext, bytes))
}

fn fill_xml(hex: &str, alpha: f32) -> String {
    let bare = hex_bare(hex);
    if alpha < 0.995 {
        let a = (alpha.clamp(0.0, 1.0) * 100_000.0).round() as i64;
        format!(r#"<a:solidFill><a:srgbClr val="{bare}"><a:alpha val="{a}"/></a:srgbClr></a:solidFill>"#)
    } else {
        format!(r#"<a:solidFill><a:srgbClr val="{bare}"/></a:solidFill>"#)
    }
}

fn line_xml(stroke: Option<&str>, width_px: f32, scale: &EmuScale, dashed: bool) -> String {
    let Some(color) = stroke else {
        return "<a:ln><a:noFill/></a:ln>".into();
    };
    let w_emu = scale.px(width_px.max(1.0)).max(9525);
    let dash = if dashed {
        r#"<a:prstDash val="dash"/>"#
    } else {
        ""
    };
    format!(
        r#"<a:ln w="{w_emu}"><a:solidFill><a:srgbClr val="{}"/></a:solidFill>{dash}</a:ln>"#,
        hex_bare(color)
    )
}

fn text_body_xml(el: &ElementSpec, text: &str, pack: &DesignPack, scale: &EmuScale) -> String {
    let pad = scale.px(el.padding.max(0.0));
    let anchor = match el.valign {
        VerticalAlign::Top => "t",
        VerticalAlign::Middle => "ctr",
        VerticalAlign::Bottom => "b",
    };
    let algn = match el.align {
        TextAlign::Left => "l",
        TextAlign::Center => "ctr",
        TextAlign::Right => "r",
    };
    let font = xml_escape(el.font_family.as_deref().unwrap_or(&pack.brand.fonts.body));
    let color = hex_bare(el.text_color.as_deref().unwrap_or(&pack.brand.palette.ink));
    let sz = scale.font_sz_hundredths(el.font_size_pt);
    let b_attr = if el.bold { r#" b="1""# } else { "" };
    let i_attr = if el.italic { r#" i="1""# } else { "" };
    let spc_attr = if el.letter_spacing.abs() > 0.05 {
        format!(
            r#" spc="{}""#,
            (el.letter_spacing as f64 * CANVA_LETTER_SPACING_SCALE * 100.0).round() as i64
        )
    } else {
        String::new()
    };
    let ln_pct = ((el.line_height.clamp(0.95, 2.4) as f64 * CANVA_LINE_HEIGHT_SCALE) * 100_000.0).round() as i64;
    let lang = if pack.language.eq_ignore_ascii_case("en") {
        "en-US"
    } else {
        "es-ES"
    };

    let mut paras = String::new();
    for para in text.split('\n') {
        let escaped = xml_escape(para);
        paras.push_str(&format!(
            r#"<a:p><a:pPr algn="{algn}"><a:lnSpc><a:spcPct val="{ln_pct}"/></a:lnSpc></a:pPr><a:r><a:rPr lang="{lang}" sz="{sz}"{b_attr}{i_attr}{spc_attr} dirty="0"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:latin typeface="{font}"/><a:ea typeface="{font}"/><a:cs typeface="{font}"/></a:rPr><a:t>{escaped}</a:t></a:r><a:endParaRPr lang="{lang}" sz="{sz}"/></a:p>"#
        ));
    }

    format!(
        r#"<p:txBody><a:bodyPr wrap="square" lIns="{pad}" tIns="{pad}" rIns="{pad}" bIns="{pad}" anchor="{anchor}"><a:noAutofit/></a:bodyPr><a:lstStyle/>{paras}</p:txBody>"#
    )
}

fn shape_xml(
    shape_id: usize,
    el: &ElementSpec,
    pack: &DesignPack,
    scale: &EmuScale,
) -> String {
    let name = xml_escape(if el.id.trim().is_empty() {
        "Elemento"
    } else {
        &el.id
    });
    let x = scale.px(el.x);
    let y = scale.px(el.y);
    let cx = scale.px(el.w.max(2.0)).max(12_700);
    let cy = scale.px(el.h.max(2.0)).max(12_700);

    if el.kind == ElementKind::Line {
        let stroke = el
            .stroke
            .as_deref()
            .or(el.fill.as_deref())
            .unwrap_or(&pack.brand.palette.accent);
        let ln = line_xml(Some(stroke), el.stroke_width.max(2.0), scale, false);
        return format!(
            r#"<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="{shape_id}" name="{name}"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="line"><a:avLst/></a:prstGeom>{ln}</p:spPr></p:cxnSp>"#
        );
    }

    let (geom_xml, fill_str, ln_str, tx_xml) = match el.kind {
        ElementKind::Text => {
            let f = el
                .fill
                .as_deref()
                .map(|c| fill_xml(c, el.fill_alpha))
                .unwrap_or_else(|| "<a:noFill/>".into());
            let ln = line_xml(el.stroke.as_deref(), el.stroke_width, scale, false);
            let txt = el.effective_text().unwrap_or_default();
            (
                r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string(),
                f,
                ln,
                text_body_xml(el, &txt, pack, scale),
            )
        }
        ElementKind::PhotoPlaceholder => {
            let prst = if el.corner_radius_pct >= 45.0 {
                r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#.to_string()
            } else if el.corner_radius_pct > 0.5 {
                let adj = ((el.corner_radius_pct.clamp(0.0, 50.0) / 100.0) * 100_000.0).round() as i64;
                format!(r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val {adj}"/></a:avLst></a:prstGeom>"#)
            } else {
                r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string()
            };
            let placeholder_bg = el
                .fill
                .clone()
                .unwrap_or_else(|| blend_hex(&pack.brand.palette.accent_secondary, &pack.brand.palette.surface, 0.45));
            let border = el
                .stroke
                .as_deref()
                .unwrap_or(&pack.brand.palette.accent);
            let label = el
                .aspect_label
                .clone()
                .unwrap_or_else(|| format!("[FOTO · {:.0}x{:.0} — Arrastrar Canva Frame]", el.w, el.h));
            let mut label_el = el.clone();
            label_el.align = TextAlign::Center;
            label_el.valign = VerticalAlign::Middle;
            label_el.font_size_pt = 16.0;
            label_el.bold = true;
            label_el.text_color = Some(pack.brand.palette.ink_muted.clone());
            label_el.font_family = Some(pack.brand.fonts.body.clone());
            (
                prst,
                fill_xml(&placeholder_bg, el.fill_alpha.min(0.85)),
                line_xml(Some(border), el.stroke_width.max(2.0), scale, true),
                text_body_xml(&label_el, &label, pack, scale),
            )
        }
        ElementKind::Ellipse => {
            let f = el
                .fill
                .as_deref()
                .map(|c| fill_xml(c, el.fill_alpha))
                .unwrap_or_else(|| "<a:noFill/>".into());
            let ln = line_xml(el.stroke.as_deref(), el.stroke_width, scale, false);
            let tx = el
                .effective_text()
                .map(|t| text_body_xml(el, &t, pack, scale))
                .unwrap_or_default();
            (
                r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#.to_string(),
                f,
                ln,
                tx,
            )
        }
        ElementKind::Pill => {
            let f = el
                .fill
                .as_deref()
                .map(|c| fill_xml(c, el.fill_alpha))
                .unwrap_or_else(|| fill_xml(&pack.brand.palette.accent, 1.0));
            let ln = line_xml(el.stroke.as_deref(), el.stroke_width, scale, false);
            let mut pill_el = el.clone();
            pill_el.align = TextAlign::Center;
            pill_el.valign = VerticalAlign::Middle;
            let tx = pill_el
                .effective_text()
                .map(|t| text_body_xml(&pill_el, &t, pack, scale))
                .unwrap_or_default();
            (
                r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val 50000"/></a:avLst></a:prstGeom>"#.to_string(),
                f,
                ln,
                tx,
            )
        }
        ElementKind::RoundRect => {
            let adj = (((el.corner_radius_pct.clamp(1.0, 50.0) as f64 * CANVA_CORNER_RADIUS_SCALE) / 100.0) * 100_000.0)
                .clamp(1_000.0, 50_000.0)
                .round() as i64;
            let f = el
                .fill
                .as_deref()
                .map(|c| fill_xml(c, el.fill_alpha))
                .unwrap_or_else(|| "<a:noFill/>".into());
            let ln = line_xml(el.stroke.as_deref(), el.stroke_width, scale, false);
            let tx = el
                .effective_text()
                .map(|t| text_body_xml(el, &t, pack, scale))
                .unwrap_or_default();
            (
                format!(r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val {adj}"/></a:avLst></a:prstGeom>"#),
                f,
                ln,
                tx,
            )
        }
        ElementKind::Rect | ElementKind::Image | ElementKind::Line => {
            let f = el
                .fill
                .as_deref()
                .map(|c| fill_xml(c, el.fill_alpha))
                .unwrap_or_else(|| "<a:noFill/>".into());
            let ln = line_xml(el.stroke.as_deref(), el.stroke_width, scale, false);
            let tx = el
                .effective_text()
                .map(|t| text_body_xml(el, &t, pack, scale))
                .unwrap_or_default();
            (
                r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string(),
                f,
                ln,
                tx,
            )
        }
    };

    let tx_box_attr = if el.kind == ElementKind::Text {
        r#" txBox="1""#
    } else {
        ""
    };
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{shape_id}" name="{name}"/><p:cNvSpPr{tx_box_attr}/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>{geom_xml}{fill_str}{ln_str}</p:spPr>{tx_xml}</p:sp>"#
    )
}

fn pic_xml(shape_id: usize, name: &str, r_id: &str, x: i64, y: i64, cx: i64, cy: i64) -> String {
    let esc = xml_escape(name);
    format!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="{shape_id}" name="{esc}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="{r_id}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#
    )
}

/// Genera un `.pptx` OpenXML completo y listo para importar en Canva con todas las capas editables.
pub fn write_pptx(pack: &DesignPack, out_path: &Path, asset_base_dir: Option<&Path>) -> Result<PathBuf, String> {
    if pack.slides.is_empty() {
        return Err("El pack no tiene slides para exportar a .pptx.".into());
    }
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear carpeta `{}`: {e}", parent.display()))?;
    }

    let scale = EmuScale::for_pack(pack);
    let mut media_list: Vec<EmbeddedMedia> = Vec::new();
    let mut slide_xmls: Vec<(String, Vec<(String, String)>)> = Vec::new();

    for slide in &pack.slides {
        let mut shapes = String::new();
        let mut slide_rels: Vec<(String, String)> = Vec::new();
        let mut next_shape_id = 2usize;

        // Fondo de imagen opcional (p. ej. textura generada sin marcas de agua)
        if let Some(bg_img) = slide.background_image.as_deref()
            && let Some((ext, bytes)) = load_media_bytes(bg_img, asset_base_dir)
        {
            let media_idx = media_list.len() + 1;
            let fname = format!("image{media_idx}.{ext}");
            let r_id = format!("rId{}", slide_rels.len() + 2);
            media_list.push(EmbeddedMedia {
                zip_path: format!("ppt/media/{fname}"),
                rel_target: format!("../media/{fname}"),
                ext,
                bytes,
            });
            slide_rels.push((r_id.clone(), format!("../media/{fname}")));
            shapes.push_str(&pic_xml(
                next_shape_id,
                "FondoTextura",
                &r_id,
                0,
                0,
                scale.slide_cx,
                scale.slide_cy,
            ));
            next_shape_id += 1;
        }

        for el in &slide.elements {
            if el.kind == ElementKind::Image
                && let Some(img_path) = el.image_path.as_deref()
                && let Some((ext, bytes)) = load_media_bytes(img_path, asset_base_dir)
            {
                let media_idx = media_list.len() + 1;
                let fname = format!("image{media_idx}.{ext}");
                let r_id = format!("rId{}", slide_rels.len() + 2);
                media_list.push(EmbeddedMedia {
                    zip_path: format!("ppt/media/{fname}"),
                    rel_target: format!("../media/{fname}"),
                    ext,
                    bytes,
                });
                slide_rels.push((r_id.clone(), format!("../media/{fname}")));
                shapes.push_str(&pic_xml(
                    next_shape_id,
                    if el.id.is_empty() { "Imagen" } else { &el.id },
                    &r_id,
                    scale.px(el.x),
                    scale.px(el.y),
                    scale.px(el.w.max(2.0)).max(12_700),
                    scale.px(el.h.max(2.0)).max(12_700),
                ));
                next_shape_id += 1;
                continue;
            }
            shapes.push_str(&shape_xml(next_shape_id, el, pack, &scale));
            next_shape_id += 1;
        }

        let bg_hex = hex_bare(&slide.background_hex);
        let slide_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:bg><p:bgPr><a:solidFill><a:srgbClr val="{bg_hex}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
      {shapes}
    </p:spTree>
  </p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sld>"#
        );
        slide_xmls.push((slide_xml, slide_rels));
    }

    let file = File::create(out_path)
        .map_err(|e| format!("No se pudo crear `{}`: {e}", out_path.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    // [Content_Types].xml
    let mut overrides = String::new();
    for i in 1..=slide_xmls.len() {
        overrides.push_str(&format!(
            r#"<Override PartName="/ppt/slides/slide{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#
        ));
    }
    let mut media_defaults = String::new();
    let mut seen_exts = std::collections::BTreeSet::new();
    for m in &media_list {
        if seen_exts.insert(m.ext.clone()) {
            let ct = match m.ext.as_str() {
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "svg" => "image/svg+xml",
                _ => "image/png",
            };
            media_defaults.push_str(&format!(
                r#"<Default Extension="{}" ContentType="{ct}"/>"#,
                m.ext
            ));
        }
    }
    let content_types = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  {media_defaults}
  <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
  <Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>
  <Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
  {overrides}
</Types>"#
    );
    zip.start_file("[Content_Types].xml", opts).map_err(|e| e.to_string())?;
    zip.write_all(content_types.as_bytes()).map_err(|e| e.to_string())?;

    // _rels/.rels
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
</Relationships>"#;
    zip.start_file("_rels/.rels", opts).map_err(|e| e.to_string())?;
    zip.write_all(root_rels.as_bytes()).map_err(|e| e.to_string())?;

    // ppt/presentation.xml + ppt/_rels/presentation.xml.rels
    let mut sld_id_lst = String::new();
    let mut pres_rels_entries = String::from(
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
    );
    for i in 1..=slide_xmls.len() {
        let rid = format!("rId{}", i + 1);
        let sid = 255 + i;
        sld_id_lst.push_str(&format!(r#"<p:sldId id="{sid}" r:id="{rid}"/>"#));
        pres_rels_entries.push_str(&format!(
            r#"<Relationship Id="{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{i}.xml"/>"#
        ));
    }
    let presentation_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>
  <p:sldIdLst>{sld_id_lst}</p:sldIdLst>
  <p:sldSz cx="{}" cy="{}" type="custom"/>
  <p:notesSz cx="{}" cy="{}"/>
</p:presentation>"#,
        scale.slide_cx, scale.slide_cy, scale.slide_cy, scale.slide_cx
    );
    zip.start_file("ppt/presentation.xml", opts).map_err(|e| e.to_string())?;
    zip.write_all(presentation_xml.as_bytes()).map_err(|e| e.to_string())?;

    let pres_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{pres_rels_entries}</Relationships>"#
    );
    zip.start_file("ppt/_rels/presentation.xml.rels", opts).map_err(|e| e.to_string())?;
    zip.write_all(pres_rels.as_bytes()).map_err(|e| e.to_string())?;

    // Theme con paleta y fuentes del BrandKit (Canva importa los colores de tema)
    let p = &pack.brand.palette;
    let head_font = xml_escape(&pack.brand.fonts.heading);
    let body_font = xml_escape(&pack.brand.fonts.body);
    let theme_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="CockpitCanvaBrand">
  <a:themeElements>
    <a:clrScheme name="BrandKit">
      <a:dk1><a:srgbClr val="{}"/></a:dk1>
      <a:lt1><a:srgbClr val="{}"/></a:lt1>
      <a:dk2><a:srgbClr val="{}"/></a:dk2>
      <a:lt2><a:srgbClr val="{}"/></a:lt2>
      <a:accent1><a:srgbClr val="{}"/></a:accent1>
      <a:accent2><a:srgbClr val="{}"/></a:accent2>
      <a:accent3><a:srgbClr val="{}"/></a:accent3>
      <a:accent4><a:srgbClr val="{}"/></a:accent4>
      <a:accent5><a:srgbClr val="{}"/></a:accent5>
      <a:accent6><a:srgbClr val="{}"/></a:accent6>
      <a:hlink><a:srgbClr val="{}"/></a:hlink>
      <a:folHlink><a:srgbClr val="{}"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="BrandFonts">
      <a:majorFont><a:latin typeface="{head_font}"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="{body_font}"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="Clean">
      <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
      <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="19050"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="28575"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
      <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
      <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
</a:theme>"#,
        hex_bare(&p.ink),
        hex_bare(&p.bg),
        hex_bare(&p.ink_muted),
        hex_bare(&p.surface),
        hex_bare(&p.accent),
        hex_bare(&p.accent_secondary),
        hex_bare(&p.ink_muted),
        hex_bare(&p.accent),
        hex_bare(&p.accent_secondary),
        hex_bare(&p.surface),
        hex_bare(&p.accent),
        hex_bare(&p.ink_muted),
    );
    zip.start_file("ppt/theme/theme1.xml", opts).map_err(|e| e.to_string())?;
    zip.write_all(theme_xml.as_bytes()).map_err(|e| e.to_string())?;

    // Slide Master + Slide Layout (minimal blank layout so Canva imports cleanly)
    let master_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
</p:sldMaster>"#;
    zip.start_file("ppt/slideMasters/slideMaster1.xml", opts).map_err(|e| e.to_string())?;
    zip.write_all(master_xml.as_bytes()).map_err(|e| e.to_string())?;

    let master_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"#;
    zip.start_file("ppt/slideMasters/_rels/slideMaster1.xml.rels", opts).map_err(|e| e.to_string())?;
    zip.write_all(master_rels.as_bytes()).map_err(|e| e.to_string())?;

    let layout_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank">
  <p:cSld name="Blank"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sldLayout>"#;
    zip.start_file("ppt/slideLayouts/slideLayout1.xml", opts).map_err(|e| e.to_string())?;
    zip.write_all(layout_xml.as_bytes()).map_err(|e| e.to_string())?;

    let layout_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"#;
    zip.start_file("ppt/slideLayouts/_rels/slideLayout1.xml.rels", opts).map_err(|e| e.to_string())?;
    zip.write_all(layout_rels.as_bytes()).map_err(|e| e.to_string())?;

    // Slides + relaciones por slide
    for (idx, (sxml, rels)) in slide_xmls.iter().enumerate() {
        let num = idx + 1;
        zip.start_file(format!("ppt/slides/slide{num}.xml"), opts)
            .map_err(|e| e.to_string())?;
        zip.write_all(sxml.as_bytes()).map_err(|e| e.to_string())?;

        let mut rel_body = String::from(
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#,
        );
        for (rid, target) in rels {
            rel_body.push_str(&format!(
                r#"<Relationship Id="{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="{target}"/>"#
            ));
        }
        let srels = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rel_body}</Relationships>"#
        );
        zip.start_file(format!("ppt/slides/_rels/slide{num}.xml.rels"), opts)
            .map_err(|e| e.to_string())?;
        zip.write_all(srels.as_bytes()).map_err(|e| e.to_string())?;
    }

    // Media incrustada
    for m in &media_list {
        let _ = &m.rel_target;
        zip.start_file(&m.zip_path, opts).map_err(|e| e.to_string())?;
        zip.write_all(&m.bytes).map_err(|e| e.to_string())?;
    }

    zip.finish().map_err(|e| e.to_string())?;
    Ok(out_path.to_path_buf())
}
