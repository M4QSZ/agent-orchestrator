//! Verificador de paridad `.pptx` OpenXML vs `DesignPack` + render opcional vía LibreOffice (`soffice`).
//!
//! Elimina el riesgo de divergencia entre el `contact_sheet.png` (HTML) y el `.pptx` real:
//! 1. `verify_pptx_parity` (100% Rust puro, 0 deps, Win/Mac/Linux): inspecciona el archivo `.pptx`
//!    real generado, verifica slide count, dimensiones EMU (`sldSz`), presencia de todas las fuentes
//!    y de todos los textos esperados dentro de cada `ppt/slides/slideN.xml`.
//! 2. `find_soffice_executable` + `render_pptx_via_soffice` (opcional, Win/Mac/Linux): si el usuario
//!    tiene LibreOffice + `pdftoppm` instalados, permite renderizar el `.pptx` directo a PNG para QA 1:1.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use super::types::DesignPack;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PptxParityReport {
    pub pptx_path: String,
    pub ok: bool,
    pub expected_slides: usize,
    pub actual_slides: usize,
    pub slide_size_emu: Option<(i64, i64)>,
    pub aspect_ratio_delta: f64,
    pub missing_texts: Vec<String>,
    pub missing_fonts: Vec<String>,
    pub soffice_available: bool,
    pub issues: Vec<String>,
}

fn extract_attr_i64(xml: &str, tag: &str, attr: &str) -> Option<i64> {
    let start = xml.find(tag)?;
    let slice = &xml[start..];
    let end = slice.find('>')?;
    let head = &slice[..end];
    let pat = format!("{attr}=\"");
    let a = head.find(&pat)? + pat.len();
    let rest = &head[a..];
    let b = rest.find('"')?;
    rest[..b].parse::<i64>().ok()
}

fn xml_unescape_basic(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// Verifica paridad estructural/geométrica/textual entre un `.pptx` real y su `DesignPack` origen.
pub fn verify_pptx_parity(pack: &DesignPack, pptx_path: &Path) -> Result<PptxParityReport, String> {
    let file = File::open(pptx_path)
        .map_err(|e| format!("No se pudo abrir `{}` para verificar paridad: {e}", pptx_path.display()))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| format!("Archivo `.pptx` ZIP inválido `{}`: {e}", pptx_path.display()))?;

    let mut issues = Vec::new();
    let mut missing_texts = Vec::new();
    let mut missing_fonts = Vec::new();

    // 1. Verificar presentación y aspect ratio EMU exacto
    let mut pres_xml = String::new();
    zip.by_name("ppt/presentation.xml")
        .map_err(|e| format!("Falta ppt/presentation.xml: {e}"))?
        .read_to_string(&mut pres_xml)
        .map_err(|e| e.to_string())?;

    let cx = extract_attr_i64(&pres_xml, "<p:sldSz", "cx");
    let cy = extract_attr_i64(&pres_xml, "<p:sldSz", "cy");
    let slide_size_emu = cx.zip(cy);
    let mut aspect_ratio_delta = 0.0;
    if let Some((w_emu, h_emu)) = slide_size_emu {
        let expected_ar = pack.width_px.max(1) as f64 / pack.height_px.max(1) as f64;
        let actual_ar = w_emu.max(1) as f64 / h_emu.max(1) as f64;
        aspect_ratio_delta = (expected_ar - actual_ar).abs();
        if aspect_ratio_delta > 0.01 {
            issues.push(format!(
                "Relación de aspecto diverge: esperado {expected_ar:.4} vs PPTX {actual_ar:.4}"
            ));
        }
        // PowerPoint/Canva límite máximo 56 pulgadas = 51,206,400 EMU
        if w_emu > 51_206_400 || h_emu > 51_206_400 || w_emu <= 0 || h_emu <= 0 {
            issues.push(format!("Dimensiones EMU fuera de rango seguro Canva/PowerPoint: {w_emu}x{h_emu}"));
        }
    } else {
        issues.push("No se encontró `<p:sldSz cx cy/>` en `ppt/presentation.xml`.".into());
    }

    // 2. Contar slides reales y verificar textos + fuentes por slide
    let mut actual_slides = 0usize;
    for i in 1..=pack.slides.len() {
        let entry_name = format!("ppt/slides/slide{i}.xml");
        let Ok(mut entry) = zip.by_name(&entry_name) else {
            issues.push(format!("Falta `{entry_name}` en el `.pptx`."));
            continue;
        };
        actual_slides += 1;
        let mut sxml = String::new();
        let _ = entry.read_to_string(&mut sxml);
        let decoded = xml_unescape_basic(&sxml);

        let slide = &pack.slides[i - 1];
        for el in &slide.elements {
            if let Some(txt) = el.effective_text() {
                for line in txt.lines().map(str::trim).filter(|l| !l.is_empty()) {
                    if !decoded.contains(line) {
                        missing_texts.push(format!("slide {i} ({}): `{line}`", el.id));
                    }
                }
                let font = el
                    .font_family
                    .as_deref()
                    .unwrap_or(&pack.brand.fonts.body);
                if !decoded.contains(&format!("typeface=\"{font}\"")) {
                    missing_fonts.push(format!("slide {i}: `{font}`"));
                }
            }
        }
    }

    if actual_slides != pack.slides.len() {
        issues.push(format!(
            "Número de slides distinto: esperado {} vs actual {actual_slides}.",
            pack.slides.len()
        ));
    }
    if !missing_texts.is_empty() {
        issues.push(format!("Faltan {} texto(s) en el XML del `.pptx`.", missing_texts.len()));
    }
    if !missing_fonts.is_empty() {
        issues.push(format!("Faltan {} declaración(es) de fuente en el `.pptx`.", missing_fonts.len()));
    }

    Ok(PptxParityReport {
        pptx_path: pptx_path.display().to_string(),
        ok: issues.is_empty(),
        expected_slides: pack.slides.len(),
        actual_slides,
        slide_size_emu,
        aspect_ratio_delta: (aspect_ratio_delta * 10_000.0).round() / 10_000.0,
        missing_texts,
        missing_fonts,
        soffice_available: find_soffice_executable().is_some(),
        issues,
    })
}

/// Busca LibreOffice (`soffice`) en Windows, macOS o Linux sin exigir su instalación.
pub fn find_soffice_executable() -> Option<PathBuf> {
    if let Ok(paths) = std::env::var("PATH") {
        let names: &[&str] = if cfg!(windows) {
            &["soffice.exe", "soffice.com"]
        } else {
            &["soffice", "libreoffice"]
        };
        for dir in std::env::split_paths(&paths) {
            for n in names {
                let cand = dir.join(n);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(base) = std::env::var(var) {
                let p = PathBuf::from(&base)
                    .join("LibreOffice")
                    .join("program")
                    .join("soffice.exe");
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let p = PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice");
        if p.is_file() {
            return Some(p);
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for p in ["/usr/bin/soffice", "/usr/bin/libreoffice", "/snap/bin/libreoffice"] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
    }
    None
}

/// Renderiza opcionalmente el `.pptx` real vía LibreOffice -> PDF -> PNG si `soffice` + `pdftoppm` están instalados.
pub fn render_pptx_slides_via_soffice(pptx_path: &Path, out_dir: &Path) -> Result<Vec<PathBuf>, String> {
    if cfg!(test) {
        return Err("soffice skipped in unit tests".into());
    }
    let Some(soffice) = find_soffice_executable() else {
        return Err("LibreOffice (`soffice`) no instalado.".into());
    };
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(&soffice);
    cmd.args([
        "--headless",
        "--norestore",
        "--convert-to",
        "pdf",
        "--outdir",
        &out_dir.to_string_lossy(),
        &pptx_path.to_string_lossy(),
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let st = cmd.status().map_err(|e| e.to_string())?;
    if !st.success() {
        return Err(format!("soffice salió con {st:?}"));
    }
    let stem = pptx_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pack");
    let pdf_path = out_dir.join(format!("{stem}.pdf"));
    if !pdf_path.is_file() {
        return Err("soffice no generó PDF intermedio.".into());
    }
    let prefix = out_dir.join("pptx_slide");
    let mut ppm = Command::new(if cfg!(windows) { "pdftoppm.exe" } else { "pdftoppm" });
    ppm.args([
        "-png",
        "-r",
        "120",
        &pdf_path.to_string_lossy(),
        &prefix.to_string_lossy(),
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        ppm.creation_flags(CREATE_NO_WINDOW);
    }
    let st2 = ppm.status().map_err(|e| format!("pdftoppm no disponible: {e}"))?;
    if !st2.success() {
        return Err(format!("pdftoppm falló: {st2:?}"));
    }
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(out_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if let Some(n) = p.file_name().and_then(|s| s.to_str())
                && n.starts_with("pptx_slide-")
                && n.ends_with(".png")
            {
                out.push(p);
            }
        }
    }
    out.sort();
    if out.is_empty() {
        Err("pdftoppm no produjo PNGs.".into())
    } else {
        Ok(out)
    }
}
