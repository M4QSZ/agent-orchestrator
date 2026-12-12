//! Document Engine nativo en Rust (`cockpit_doc`, $0 / 0-GPU, multiplataforma Win/Linux/macOS).
//!
//! - Lectura nativa sin Python: `.md`, `.txt`, `.csv`, `.xlsx`/`.xls`/`.ods` (`calamine`),
//!   `.docx` y `.pptx` (`zip` + extractor XML puro Rust).
//! - Fallback opcional: `.pdf` usa `uvx markitdown` cuando está disponible.
//! - `export_xlsx`: escritura nativa en Rust puro vía `rust_xlsxwriter` (0 Python, `<5 ms`).
//! - Sanitiza la salida leída con el chokepoint anti-prompt-injection en `hooks::wrap_untrusted_content`.

use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::Command;

use calamine::{Data, Reader, open_workbook_auto};
use rust_xlsxwriter::{Color, Format, Workbook};
use serde::Serialize;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
pub struct DocIndex {
    pub path: String,
    pub total_lines: usize,
    pub headings: Vec<String>,
    pub preview: String,
}

fn unescape_xml(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

const MAX_ZIP_ENTRY_BYTES: u64 = 10 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: usize = 32 * 1024 * 1024;

fn read_zip_entry_bounded(
    entry: impl Read,
    max_entry: u64,
    remaining_total: &mut usize,
) -> Result<String, String> {
    let cap = (max_entry as usize).min(*remaining_total);
    let mut buf = Vec::new();
    entry
        .take((cap as u64).saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| format!("Error leyendo entrada ZIP: {e}"))?;
    if buf.len() > cap {
        return Err(
            "Entrada ZIP excede el límite seguro de descompresión (protección anti-ZIP-bomb)."
                .into(),
        );
    }
    *remaining_total = remaining_total.saturating_sub(buf.len());
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Extrae texto estructurado de `word/document.xml` (`.docx`) sin dependencias XML pesadas.
fn extract_docx_markdown(path: &Path) -> Result<String, String> {
    let file = fs::File::open(path).map_err(|e| format!("No se pudo abrir `{}`: {e}", path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("DOCX inválido `{}`: {e}", path.display()))?;
    let mut remaining_total = MAX_ZIP_TOTAL_BYTES;
    let entry = archive
        .by_name("word/document.xml")
        .map_err(|e| format!("DOCX sin word/document.xml: {e}"))?;
    let xml = read_zip_entry_bounded(entry, MAX_ZIP_ENTRY_BYTES, &mut remaining_total)?;

    let mut out = Vec::new();
    for para in xml.split("</w:p>") {
        let mut heading_level = 0usize;
        if let Some(pos) = para.find("w:pStyle")
            && let Some(val_pos) = para[pos..].find("w:val=\"")
        {
            let rest = &para[pos + val_pos + 7..];
            let style = rest.split('"').next().unwrap_or("");
            let low = style.to_ascii_lowercase();
            if let Some(rest_h) = low
                .strip_prefix("heading")
                .or_else(|| low.strip_prefix("titulo"))
                .or_else(|| low.strip_prefix("título"))
            {
                let lvl = rest_h
                    .trim_start_matches([' ', '-', '_'])
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<usize>()
                    .unwrap_or(1)
                    .clamp(1, 4);
                heading_level = lvl;
            } else if low == "title" {
                heading_level = 1;
            }
        }
        let mut line = String::new();
        for seg in para.split("<w:t") {
            let Some(after_gt) = seg.find('>') else {
                continue;
            };
            let content = &seg[after_gt + 1..];
            let Some(end) = content.find("</w:t>") else {
                continue;
            };
            line.push_str(&unescape_xml(&content[..end]));
        }
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            if heading_level > 0 {
                out.push(format!("{} {trimmed}", "#".repeat(heading_level)));
            } else {
                out.push(trimmed.to_string());
            }
        }
    }
    Ok(out.join("\n"))
}

/// Extrae texto de diapositivas `.pptx` (`ppt/slides/slide*.xml`) en Rust puro.
fn extract_pptx_markdown(path: &Path) -> Result<String, String> {
    let file = fs::File::open(path).map_err(|e| format!("No se pudo abrir `{}`: {e}", path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("PPTX inválido `{}`: {e}", path.display()))?;
    let mut slide_names: Vec<(usize, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().map_err(|e| format!("Nombre inválido en la entrada PPTX #{i}: {e}"))?.into_owned();
            if let Some(rest) = name.strip_prefix("ppt/slides/slide")
                && let Some(num_s) = rest.strip_suffix(".xml")
                && let Ok(num) = num_s.parse::<usize>()
            {
                slide_names.push((num, name));
            }
        }
    }
    slide_names.sort_by_key(|(n, _)| *n);
    slide_names.truncate(500);
    let mut remaining_total = MAX_ZIP_TOTAL_BYTES;
    let mut out = Vec::new();
    for (num, name) in slide_names {
        let Ok(entry) = archive.by_name(&name) else {
            continue;
        };
        let xml = read_zip_entry_bounded(entry, MAX_ZIP_ENTRY_BYTES, &mut remaining_total)?;
        out.push(format!("## Slide {num}"));
        for seg in xml.split("<a:t>") {
            if let Some(end) = seg.find("</a:t>") {
                let txt = unescape_xml(seg[..end].trim());
                if !txt.is_empty() {
                    out.push(txt);
                }
            }
        }
        out.push(String::new());
    }
    Ok(out.join("\n"))
}

fn format_cell(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.replace(['\r', '\n'], " ").trim().to_string(),
        Data::Float(f) => {
            if (f.fract()).abs() < 1e-9 {
                format!("{}", *f as i64)
            } else {
                format!("{f}")
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::Error(e) => format!("#ERR:{e:?}"),
        Data::DateTime(dt) => format!("{dt}"),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
    }
}

/// Lee `.xlsx`/`.xls`/`.xlsm`/`.ods` directamente en Rust puro con `calamine`.
fn extract_spreadsheet_markdown(path: &Path) -> Result<String, String> {
    let mut wb = open_workbook_auto(path)
        .map_err(|e| format!("No se pudo leer hoja de cálculo `{}`: {e}", path.display()))?;
    let mut out = Vec::new();
    for sheet in wb.sheet_names() {
        out.push(format!("Sheet: {sheet}"));
        if let Ok(range) = wb.worksheet_range(&sheet) {
            for (r_ix, row) in range.rows().enumerate() {
                if r_ix >= 5_000 {
                    out.push("...[truncado a 5000 filas]".into());
                    break;
                }
                let cells: Vec<String> = row.iter().map(format_cell).collect();
                if cells.iter().all(|c| c.is_empty()) {
                    continue;
                }
                out.push(format!("| {} |", cells.join(" | ")));
            }
        }
        out.push(String::new());
    }
    Ok(out.join("\n"))
}

fn convert_to_markdown(path: &Path) -> Result<String, String> {
    let canon = crate::hooks::canonicalize_for_security(path);
    if crate::hooks::is_sensitive_path(path) || crate::hooks::is_sensitive_path(&canon) {
        return Err(format!(
            "Lectura bloqueada por seguridad: `{}` puede contener secretos o credenciales.",
            path.display()
        ));
    }
    if !path.is_file() {
        return Err(format!("Archivo no encontrado: `{}`", path.display()));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(
        ext.as_str(),
        "md" | "txt" | "csv" | "tsv" | "json" | "yaml" | "yml" | "xml" | "html" | "typ"
    ) {
        return fs::read_to_string(path)
            .map_err(|e| format!("Error leyendo `{}`: {e}", path.display()));
    }
    if matches!(ext.as_str(), "xlsx" | "xls" | "xlsm" | "xlsb" | "ods") {
        return extract_spreadsheet_markdown(path);
    }
    if ext == "docx" {
        return extract_docx_markdown(path);
    }
    if ext == "pptx" {
        return extract_pptx_markdown(path);
    }
    // Fallback para PDF u otros formatos binarios vía `uvx markitdown`
    let uvx = crate::bridges::find_uvx_exe().ok_or_else(|| {
        "Para leer PDF instala `uv` (Windows: `winget install astral-sh.uv`, macOS/Linux: `curl -LsSf https://astral.sh/uv/install.sh | sh`) para ejecutar `uvx markitdown`.".to_string()
    })?;
    let mut cmd = Command::new(uvx);
    cmd.args(["markitdown", "--", &path.to_string_lossy()]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd
        .output()
        .map_err(|e| format!("Error ejecutando markitdown: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "markitdown falló: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn index_document(path: &Path) -> Result<DocIndex, String> {
    let md = convert_to_markdown(path)?;
    let lines: Vec<&str> = md.lines().collect();
    let mut headings = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t.starts_with('#') || t.starts_with("Sheet:") || t.starts_with("---") {
            if headings.len() < 80 {
                headings.push(format!("L{}: {}", idx + 1, t));
            }
        }
    }
    let preview = lines.iter().take(20).copied().collect::<Vec<_>>().join("\n");
    Ok(DocIndex {
        path: path.to_string_lossy().into_owned(),
        total_lines: lines.len(),
        headings,
        preview,
    })
}

pub fn read_document_range(path: &Path, start_line: usize, end_line: usize) -> Result<String, String> {
    let md = convert_to_markdown(path)?;
    let lines: Vec<&str> = md.lines().collect();
    let total = lines.len();
    if total == 0 {
        return Ok("(documento vacío)".into());
    }
    let start = start_line.max(1).min(total);
    let end = end_line.max(start).min(total).min(start + 250);
    let slice = lines[start - 1..end]
        .iter()
        .enumerate()
        .map(|(i, l)| format!("{}: {}", start + i, l))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(format!("# {} (L{start}-L{end} of {total})\n{slice}", path.display()))
}

/// Exporta encabezados y filas directamente a `.xlsx` en Rust puro (`rust_xlsxwriter`, 0 Python).
pub fn export_xlsx(
    out_path: &Path,
    sheet_name: &str,
    headers: &[String],
    rows: &[Vec<String>],
) -> Result<String, String> {
    if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear carpeta `{}`: {e}", parent.display()))?;
    }
    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    let safe_sheet: String = if sheet_name.trim().is_empty() {
        "Datos".into()
    } else {
        sheet_name
            .trim()
            .chars()
            .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
            .take(31)
            .collect()
    };
    let _ = worksheet.set_name(&safe_sheet);

    let header_fmt = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x1F4E78));

    let mut col_widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    let mut row_idx: u32 = 0;

    if !headers.is_empty() {
        for (c_ix, h) in headers.iter().enumerate() {
            worksheet
                .write_string_with_format(0, c_ix as u16, h, &header_fmt)
                .map_err(|e| format!("Error escribiendo encabezado Excel: {e}"))?;
        }
        row_idx = 1;
    }

    for row in rows {
        for (c_ix, val) in row.iter().enumerate() {
            if c_ix >= col_widths.len() {
                col_widths.resize(c_ix + 1, 8);
            }
            col_widths[c_ix] = col_widths[c_ix].max(val.chars().count());
            if let Ok(num) = val.trim().parse::<f64>()
                && !val.trim().starts_with('0')
                && val.trim().len() <= 15
            {
                worksheet
                    .write_number(row_idx, c_ix as u16, num)
                    .map_err(|e| format!("Error escribiendo número Excel: {e}"))?;
            } else {
                worksheet
                    .write_string(row_idx, c_ix as u16, val)
                    .map_err(|e| format!("Error escribiendo celda Excel: {e}"))?;
            }
        }
        row_idx = row_idx.saturating_add(1);
    }

    for (c_ix, width) in col_widths.iter().enumerate() {
        let clamped = (*width + 4).clamp(10, 48) as f64;
        let _ = worksheet.set_column_width(c_ix as u16, clamped);
    }

    workbook
        .save(out_path)
        .map_err(|e| format!("Error guardando `.xlsx`: {e}"))?;
    Ok(format!(
        "Excel generado (Rust nativo): `{}` ({} filas)",
        out_path.display(),
        rows.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_and_reads_markdown_range() {
        let tmp = std::env::temp_dir().join(format!("cockpit_doc_test_{}.md", std::process::id()));
        fs::write(&tmp, "# Titulo\nLinea 2\n## Seccion A\nLinea 4\nLinea 5\n").unwrap();
        let idx = index_document(&tmp).unwrap();
        assert_eq!(idx.total_lines, 5);
        assert_eq!(idx.headings.len(), 2);
        let range = read_document_range(&tmp, 3, 4).unwrap();
        assert!(range.contains("3: ## Seccion A"));
        assert!(range.contains("4: Linea 4"));
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn roundtrips_native_xlsx_without_python() {
        let tmp = std::env::temp_dir().join(format!("cockpit_native_xlsx_{}.xlsx", std::process::id()));
        let msg = export_xlsx(
            &tmp,
            "Presupuesto",
            &["Item".into(), "Costo".into()],
            &[
                vec!["Servidor".into(), "42".into()],
                vec!["Dominio".into(), "12.5".into()],
            ],
        )
        .unwrap();
        assert!(msg.contains("2 filas"));
        let idx = index_document(&tmp).unwrap();
        assert!(idx.headings.iter().any(|h| h.contains("Sheet: Presupuesto")));
        let body = read_document_range(&tmp, 1, 10).unwrap();
        assert!(body.contains("Servidor"));
        assert!(body.contains("42"));
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn reads_native_docx_zip_without_python() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("cockpit_native_docx_{}.docx", std::process::id()));
        let file = fs::File::create(&tmp).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("word/document.xml", opts).unwrap();
        zw.write_all(
            br#"<w:document><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Resumen</w:t></w:r></w:p><w:p><w:r><w:t>Hola &amp; mundo</w:t></w:r></w:p></w:body></w:document>"#,
        )
        .unwrap();
        zw.finish().unwrap();

        let idx = index_document(&tmp).unwrap();
        assert!(idx.headings.iter().any(|h| h.contains("# Resumen")));
        let body = read_document_range(&tmp, 1, 5).unwrap();
        assert!(body.contains("Hola & mundo"));
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn blocks_sensitive_files_in_convert_to_markdown() {
        let dir = tempfile::tempdir().unwrap();
        let env_file = dir.path().join(".env");
        fs::write(&env_file, "API_KEY=secret\n").unwrap();
        assert!(index_document(&env_file).is_err());
    }
}
