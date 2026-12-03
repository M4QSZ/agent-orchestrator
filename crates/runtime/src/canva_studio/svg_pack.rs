//! Generador y validador de stickers/elementos `.svg` recoloreables en Canva (`<=5` colores planos).
//!
//! Regla Canva: un `.svg` con `<=5` colores hex planos, sin gradientes, sin filtros y sin `<text>`
//! activa automáticamente los selectores de color nativos en la barra superior de Canva.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::palette::normalize_hex;
use super::types::BrandKit;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SvgValidation {
    pub file: String,
    pub valid: bool,
    pub color_count: usize,
    pub colors: Vec<String>,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SvgPackReport {
    pub output_dir: String,
    pub generated_count: usize,
    pub all_canva_recolorable: bool,
    pub items: Vec<SvgValidation>,
}

/// Valida si un SVG cumple las reglas de Canva para ser 100% recoloreable (`<=5` colores planos).
pub fn validate_canva_svg(name: &str, svg: &str) -> SvgValidation {
    let low = svg.to_ascii_lowercase();
    let mut issues = Vec::new();
    if !low.contains("<svg") || !low.contains("viewbox=") {
        issues.push("Falta etiqueta `<svg>` o atributo `viewBox` explícito.".into());
    }
    if low.contains("<lineargradient") || low.contains("<radialgradient") {
        issues.push("Contiene gradientes: Canva bloquea los selectores de color nativos.".into());
    }
    if low.contains("<text") {
        issues.push("Contiene `<text>`: Canva no convierte texto SVG en cajas editables (usa `.pptx` para texto).".into());
    }
    if low.contains("<filter") || low.contains("<script") {
        issues.push("Contiene `<filter>` o `<script>` no compatibles con Canva SVG.".into());
    }

    // Extrae colores hex `#RGB` o `#RRGGBB` presentes en atributos
    let mut colors = BTreeSet::new();
    let bytes = svg.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_hexdigit() && end - start < 6 {
                end += 1;
            }
            let len = end - start;
            if len == 6 || len == 3 {
                colors.insert(normalize_hex(&svg[i..end]));
            }
            i = end;
        } else {
            i += 1;
        }
    }
    if colors.len() > 5 {
        issues.push(format!(
            "Usa {} colores (>5 límite de Canva para mostrar los selectores de color editables).",
            colors.len()
        ));
    }

    SvgValidation {
        file: name.to_string(),
        valid: issues.is_empty(),
        color_count: colors.len(),
        colors: colors.into_iter().collect(),
        issues,
    }
}

/// Genera un pack de 12 elementos/stickers `.svg` coherentes con el `BrandKit`, todos validados `<=5` colores.
pub fn generate_svg_pack(brand: &BrandKit, out_dir: &Path) -> Result<SvgPackReport, String> {
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("No se pudo crear carpeta SVG `{}`: {e}", out_dir.display()))?;

    let acc = normalize_hex(&brand.palette.accent);
    let acc2 = normalize_hex(&brand.palette.accent_secondary);
    let ink = normalize_hex(&brand.palette.ink);
    let surf = normalize_hex(&brand.palette.surface);

    let elements: Vec<(&str, String)> = vec![
        (
            "01_arch_frame.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 500" fill="none">
  <path d="M40 460V200C40 111.63 111.63 40 200 40C288.37 40 360 111.63 360 200V460H40Z" fill="{acc2}" fill-opacity="0.35" stroke="{acc}" stroke-width="8"/>
  <path d="M64 440V204C64 128.89 124.89 68 200 68C275.11 68 336 128.89 336 204V440H64Z" stroke="{ink}" stroke-width="3"/>
</svg>"##
            ),
        ),
        (
            "02_organic_blob_soft.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 400" fill="none">
  <path d="M311 88C354 134 373 206 347 268C321 330 250 379 180 370C110 361 42 294 34 220C26 146 78 65 147 45C216 25 268 42 311 88Z" fill="{acc2}"/>
  <path d="M276 125C308 159 322 213 302 259C282 305 229 341 177 334C125 327 74 277 68 222C62 167 101 106 153 91C205 76 244 91 276 125Z" fill="{acc}" fill-opacity="0.32"/>
</svg>"##
            ),
        ),
        (
            "03_starburst_badge.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 300" fill="none">
  <polygon points="150,16 174,56 218,34 218,81 266,84 244,126 284,150 244,174 266,216 218,219 218,266 174,244 150,284 126,244 82,266 82,219 34,216 56,174 16,150 56,126 34,84 82,81 82,34 126,56" fill="{acc}"/>
  <circle cx="150" cy="150" r="88" fill="{surf}" stroke="{ink}" stroke-width="4"/>
</svg>"##
            ),
        ),
        (
            "04_sparkle_cluster.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 240" fill="none">
  <path d="M104 24C109 78 126 95 180 100C126 105 109 122 104 176C99 122 82 105 28 100C82 95 99 78 104 24Z" fill="{acc}"/>
  <path d="M188 132C191 156 199 164 222 167C199 170 191 178 188 202C185 178 177 170 154 167C177 164 185 156 188 132Z" fill="{ink}"/>
  <circle cx="176" cy="54" r="10" fill="{acc2}"/>
</svg>"##
            ),
        ),
        (
            "05_wavy_divider.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 60" fill="none">
  <path d="M12 30C42 8 72 8 102 30C132 52 162 52 192 30C222 8 252 8 282 30C312 52 342 52 372 30C402 8 432 8 462 30C492 52 522 52 552 30C567 19 578 15 588 18" stroke="{acc}" stroke-width="8" stroke-linecap="round"/>
</svg>"##
            ),
        ),
        (
            "06_curved_arrow.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 280 180" fill="none">
  <path d="M24 34C64 116 146 144 238 118" stroke="{ink}" stroke-width="9" stroke-linecap="round"/>
  <path d="M206 90L248 116L216 154" stroke="{acc}" stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##
            ),
        ),
        (
            "07_botanical_leaf.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 260 340" fill="none">
  <path d="M130 320C132 225 138 128 156 32" stroke="{ink}" stroke-width="6" stroke-linecap="round"/>
  <path d="M135 248C84 242 46 212 36 168C84 166 122 196 135 248Z" fill="{acc2}"/>
  <path d="M140 198C190 192 226 162 234 120C188 118 152 148 140 198Z" fill="{acc}"/>
  <path d="M146 136C100 126 68 96 62 56C106 58 138 88 146 136Z" fill="{acc}"/>
  <path d="M154 78C188 64 210 38 214 14C178 18 158 44 154 78Z" fill="{acc2}"/>
</svg>"##
            ),
        ),
        (
            "08_editorial_corners.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 400" fill="none">
  <path d="M24 110V24H110" stroke="{acc}" stroke-width="8" stroke-linecap="square"/>
  <path d="M290 24H376V110" stroke="{acc}" stroke-width="8" stroke-linecap="square"/>
  <path d="M376 290V376H290" stroke="{acc}" stroke-width="8" stroke-linecap="square"/>
  <path d="M110 376H24V290" stroke="{acc}" stroke-width="8" stroke-linecap="square"/>
</svg>"##
            ),
        ),
        (
            "09_dot_grid_accent.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200" fill="none">
  <circle cx="28" cy="28" r="8" fill="{acc}"/><circle cx="76" cy="28" r="8" fill="{acc}"/><circle cx="124" cy="28" r="8" fill="{acc}"/><circle cx="172" cy="28" r="8" fill="{acc}"/>
  <circle cx="28" cy="76" r="8" fill="{acc2}"/><circle cx="76" cy="76" r="8" fill="{acc2}"/><circle cx="124" cy="76" r="8" fill="{acc2}"/><circle cx="172" cy="76" r="8" fill="{acc2}"/>
  <circle cx="28" cy="124" r="8" fill="{acc}"/><circle cx="76" cy="124" r="8" fill="{acc}"/><circle cx="124" cy="124" r="8" fill="{acc}"/><circle cx="172" cy="124" r="8" fill="{acc}"/>
  <circle cx="28" cy="172" r="8" fill="{acc2}"/><circle cx="76" cy="172" r="8" fill="{acc2}"/><circle cx="124" cy="172" r="8" fill="{acc2}"/><circle cx="172" cy="172" r="8" fill="{acc2}"/>
</svg>"##
            ),
        ),
        (
            "10_check_badge.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 160" fill="none">
  <circle cx="80" cy="80" r="68" fill="{acc}"/>
  <path d="M48 82L70 104L114 58" stroke="{surf}" stroke-width="14" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##
            ),
        ),
        (
            "11_quote_marks.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 220 160" fill="none">
  <path d="M22 92C22 50 48 24 92 20V46C68 50 56 64 56 84H92V140H22V92Z" fill="{acc}"/>
  <path d="M124 92C124 50 150 24 194 20V46C170 50 158 64 158 84H194V140H124V92Z" fill="{acc2}"/>
</svg>"##
            ),
        ),
        (
            "12_tape_strip.svg",
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 90" fill="none">
  <polygon points="14,16 306,10 296,36 312,56 300,78 10,82 22,58 8,38" fill="{acc2}" fill-opacity="0.82"/>
  <line x1="28" y1="46" x2="290" y2="44" stroke="{surf}" stroke-width="3" stroke-dasharray="10 10"/>
</svg>"##
            ),
        ),
    ];

    let mut items = Vec::with_capacity(elements.len());
    for (fname, content) in elements {
        let full = out_dir.join(fname);
        fs::write(&full, content.as_bytes())
            .map_err(|e| format!("Error escribiendo `{}`: {e}", full.display()))?;
        items.push(validate_canva_svg(&full.display().to_string(), &content));
    }

    let all_ok = items.iter().all(|v| v.valid);
    Ok(SvgPackReport {
        output_dir: out_dir.display().to_string(),
        generated_count: items.len(),
        all_canva_recolorable: all_ok,
        items,
    })
}
