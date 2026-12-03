//! Generador PDF 1.4 nativo en Rust de hoja de entrega para venta de plantillas Canva
//! (Etsy / Gumroad / Hotmart / Instagram), con botón clicable `/Subtype /Link`.

use std::fs;
use std::path::{Path, PathBuf};

use super::palette::parse_rgb;
use super::types::BrandKit;

#[derive(Debug, Clone)]
pub struct DeliveryPdfOptions {
    pub pack_name: String,
    pub format_summary: String,
    pub slide_count: usize,
    pub canva_template_url: String,
    pub language: String,
    pub bonus_svg_count: usize,
}

fn pdf_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let mapped = match ch {
            'á' => 'a', 'é' => 'e', 'í' => 'i', 'ó' => 'o', 'ú' => 'u',
            'Á' => 'A', 'É' => 'E', 'Í' => 'I', 'Ó' => 'O', 'Ú' => 'U',
            'ñ' => 'n', 'Ñ' => 'N', '¡' => '!', '¿' => '?', '·' => '-', '—' => '-', '–' => '-',
            '\\' => {
                out.push_str(r"\\");
                continue;
            }
            '(' => {
                out.push_str(r"\(");
                continue;
            }
            ')' => {
                out.push_str(r"\)");
                continue;
            }
            c if c.is_ascii() => c,
            _ => ' ',
        };
        out.push(mapped);
    }
    out
}

fn pdf_rgb(hex: &str) -> String {
    let (r, g, b) = parse_rgb(hex);
    format!("{:.3} {:.3} {:.3}", r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

/// Genera un PDF 1.4 válido A4 (`595 x 842 pt`) listo para subir como archivo digital en Etsy/Gumroad.
pub fn write_delivery_pdf(
    brand: &BrandKit,
    opts: &DeliveryPdfOptions,
    out_path: &Path,
) -> Result<PathBuf, String> {
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let is_en = opts.language.eq_ignore_ascii_case("en");
    let bg = pdf_rgb(&brand.palette.bg);
    let surf = pdf_rgb(&brand.palette.surface);
    let acc = pdf_rgb(&brand.palette.accent);
    let ink = pdf_rgb(&brand.palette.ink);
    let muted = pdf_rgb(&brand.palette.ink_muted);

    let title = if is_en {
        "THANK YOU FOR YOUR PURCHASE"
    } else {
        "GRACIAS POR TU COMPRA"
    };
    let subtitle = format!("{} - {} {}", opts.pack_name, opts.slide_count, if is_en { "Editable Templates" } else { "Plantillas Editables" });
    let btn_label = if is_en {
        "OPEN YOUR CANVA TEMPLATES ->"
    } else {
        "ABRIR MIS PLANTILLAS EN CANVA ->"
    };
    let steps_title = if is_en {
        "HOW TO USE YOUR TEMPLATES (CANVA FREE & PRO)"
    } else {
        "COMO USAR TUS PLANTILLAS (CANVA FREE Y PRO)"
    };
    let steps: Vec<&str> = if is_en {
        vec![
            "1. Click the button above (or copy the link below) to open your Canva template.",
            "2. Click 'Use template for new design' so your own editable copy is saved.",
            "3. Customize texts, brand colors, fonts, and drag your photos into the frames.",
            "4. Export as PNG, JPG, or PDF ready to post on Instagram, Pinterest, or print.",
            "Tip: Works smoothly on both Canva Free and Canva Pro accounts.",
        ]
    } else {
        vec![
            "1. Haz clic en el boton de arriba (o copia el enlace) para abrir tu plantilla.",
            "2. Pulsa 'Usar plantilla para un diseno nuevo' para guardar tu copia editable.",
            "3. Edita textos, colores de tu marca, fuentes y arrastra tus fotos a los marcos.",
            "4. Descarga en PNG, JPG o PDF listo para publicar o imprimir.",
            "Tip: Compatible con Canva Free y Canva Pro.",
        ]
    };

    let url = if opts.canva_template_url.trim().is_empty() {
        "https://www.canva.com/design/PEGA-AQUI-TU-LINK-DE-PLANTILLA/view"
    } else {
        opts.canva_template_url.trim()
    };

    let mut stream = String::new();
    // Fondo de página A4 (595 x 842 pt)
    stream.push_str(&format!("{bg} rg 0 0 595 842 re f\n"));
    // Banda superior de marca
    stream.push_str(&format!("{acc} rg 0 700 595 142 re f\n"));
    // Tarjeta blanca central
    stream.push_str(&format!("{surf} rg 48 150 499 510 re f\n"));
    // Botón CTA (coincide con el Rect del Link annotation: [110 490 485 544])
    stream.push_str(&format!("{acc} rg 110 490 375 54 re f\n"));

    // Textos de cabecera
    stream.push_str("BT\n");
    stream.push_str("1 1 1 rg /F2 22 Tf 56 778 Td ");
    stream.push_str(&format!("({}) Tj\n", pdf_escape(title)));
    stream.push_str("/F1 12 Tf 0 -28 Td ");
    stream.push_str(&format!("({}) Tj\n", pdf_escape(&brand.name)));
    stream.push_str("ET\n");

    // Título del pack dentro de la tarjeta
    stream.push_str("BT\n");
    stream.push_str(&format!("{ink} rg /F2 17 Tf 72 612 Td "));
    stream.push_str(&format!("({}) Tj\n", pdf_escape(&subtitle)));
    stream.push_str(&format!("{muted} rg /F1 11 Tf 0 -24 Td "));
    let meta = if opts.bonus_svg_count > 0 {
        format!("{} | +{} SVG stickers", opts.format_summary, opts.bonus_svg_count)
    } else {
        opts.format_summary.clone()
    };
    stream.push_str(&format!("({}) Tj\n", pdf_escape(&meta)));
    stream.push_str("ET\n");

    // Etiqueta del botón clicable
    stream.push_str("BT\n");
    stream.push_str("1 1 1 rg /F2 13 Tf 168 512 Td ");
    stream.push_str(&format!("({}) Tj\n", pdf_escape(btn_label)));
    stream.push_str("ET\n");

    // Enlace legible debajo del botón
    stream.push_str("BT\n");
    stream.push_str(&format!("{muted} rg /F1 9 Tf 72 462 Td "));
    stream.push_str(&format!("(Link: {}) Tj\n", pdf_escape(url)));
    stream.push_str("ET\n");

    // Instrucciones paso a paso
    stream.push_str("BT\n");
    stream.push_str(&format!("{ink} rg /F2 12 Tf 72 414 Td "));
    stream.push_str(&format!("({}) Tj\n", pdf_escape(steps_title)));
    stream.push_str(&format!("{ink} rg /F1 10.5 Tf 0 -28 Td 22 TL\n"));
    for s in &steps {
        stream.push_str(&format!("({}) Tj T*\n", pdf_escape(s)));
    }
    stream.push_str("ET\n");

    // Pie de marca
    stream.push_str("BT\n");
    stream.push_str(&format!("{muted} rg /F1 10 Tf 72 92 Td "));
    stream.push_str(&format!(
        "({}  |  {}) Tj\n",
        pdf_escape(&brand.name),
        pdf_escape(&brand.handle)
    ));
    stream.push_str("ET\n");

    // Ensamblado PDF 1.4 con tabla xref exacta
    let mut pdf = Vec::<u8>::new();
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = vec![0usize];

    let push_obj = |buf: &mut Vec<u8>, offs: &mut Vec<usize>, num: usize, body: &str| {
        offs.push(buf.len());
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    };

    push_obj(&mut pdf, &mut offsets, 1, "<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(&mut pdf, &mut offsets, 2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    push_obj(
        &mut pdf,
        &mut offsets,
        3,
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents 6 0 R /Annots [7 0 R] >>",
    );
    push_obj(&mut pdf, &mut offsets, 4, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    push_obj(&mut pdf, &mut offsets, 5, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>");
    push_obj(
        &mut pdf,
        &mut offsets,
        6,
        &format!("<< /Length {} >>\nstream\n{}endstream", stream.len(), stream),
    );
    push_obj(
        &mut pdf,
        &mut offsets,
        7,
        &format!(
            "<< /Type /Annot /Subtype /Link /Rect [110 490 485 544] /Border [0 0 0] /A << /Type /Action /S /URI /URI ({}) >> >>",
            pdf_escape(url)
        ),
    );

    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for off in offsets.iter().skip(1) {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );

    fs::write(out_path, &pdf)
        .map_err(|e| format!("No se pudo guardar PDF `{}`: {e}", out_path.display()))?;
    Ok(out_path.to_path_buf())
}
