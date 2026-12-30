//! Stages pasted/dropped/uploaded images and arbitrary files for any AI backend
//! (`Claude Code`, `Codex CLI`, `Antigravity`, `OpenCode`).
// cockpit-size: Attachment staging, favorites, URI normalization, code quotes, and media deduplication share one store contract.

use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use image::ImageEncoder as _;

use crate::skills::app_data_dir;

/// Retención automática por defecto para imágenes en `attachments/` que no estén marcadas como favoritas (48 horas).
pub const DEFAULT_IMAGE_RETENTION_SECS: u64 = 48 * 3600;

static COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AttachmentItem {
    pub path: PathBuf,
    pub name: String,
    pub is_image: bool,
    pub size_bytes: u64,
    pub compressed: bool,
}

pub fn attachments_dir() -> PathBuf {
    app_data_dir().join("attachments")
}

/// Normaliza una ruta de imagen a clave estable multiplataforma (sin prefijo `//?/`, con `/`).
pub fn normalize_media_key(path: &Path) -> String {
    let norm = path
        .to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_string();
    if cfg!(windows) {
        norm.to_ascii_lowercase()
    } else {
        norm
    }
}

pub fn favorite_images_path_in(app_dir: &Path) -> PathBuf {
    app_dir.join("favorite_images.json")
}

pub fn load_favorite_images_in(app_dir: &Path) -> HashSet<String> {
    let path = favorite_images_path_in(app_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return HashSet::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .map(|list| list.into_iter().collect())
        .unwrap_or_default()
}

pub fn load_favorite_images() -> HashSet<String> {
    load_favorite_images_in(&app_data_dir())
}

pub fn save_favorite_images_in(
    app_dir: &Path,
    favorites: &HashSet<String>,
) -> Result<(), String> {
    std::fs::create_dir_all(app_dir).map_err(|e| e.to_string())?;
    let mut sorted: Vec<&String> = favorites.iter().collect();
    sorted.sort();
    let data = serde_json::to_vec_pretty(&sorted).map_err(|e| e.to_string())?;
    let target = favorite_images_path_in(app_dir);
    let tmp = app_dir.join(format!(
        ".tmp-fav-imgs-{}-{}.json",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&tmp, &data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).or_else(|_| {
        let _ = std::fs::remove_file(&target);
        std::fs::rename(&tmp, &target)
    })
    .map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

pub fn save_favorite_images(favorites: &HashSet<String>) -> Result<(), String> {
    save_favorite_images_in(&app_data_dir(), favorites)
}

/// Comprueba si `path` está marcado como imagen favorita (protegida contra limpieza automática de 48h).
pub fn is_favorite_image(favorites: &HashSet<String>, path: &Path) -> bool {
    if favorites.is_empty() {
        return false;
    }
    let key = normalize_media_key(path);
    if favorites.contains(&key) {
        return true;
    }
    if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
        let low_name = format!("name:{}", fname.to_ascii_lowercase());
        if favorites.contains(&low_name) {
            return true;
        }
    }
    false
}

/// Alterna el estado favorito de `path`, persiste en disco y devuelve el nuevo estado (`true` = favorita).
pub fn toggle_favorite_image_in(
    app_dir: &Path,
    favorites: &mut HashSet<String>,
    path: &Path,
) -> bool {
    let key = normalize_media_key(path);
    let name_key = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| format!("name:{}", n.to_ascii_lowercase()));
    let now_fav = if is_favorite_image(favorites, path) {
        favorites.remove(&key);
        if let Some(ref nk) = name_key {
            favorites.remove(nk);
        }
        false
    } else {
        favorites.insert(key);
        // Solo guardamos fallback por nombre para archivos staged en `attachments/` (nombres únicos con timestamp+seq)
        if path.starts_with(app_dir.join("attachments"))
            && let Some(nk) = name_key
        {
            favorites.insert(nk);
        }
        true
    };
    let _ = save_favorite_images_in(app_dir, favorites);
    now_fav
}

pub fn toggle_favorite_image(favorites: &mut HashSet<String>, path: &Path) -> bool {
    toggle_favorite_image_in(&app_data_dir(), favorites, path)
}

pub fn is_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tiff"
    )
}

pub fn fmt_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{} KB", (bytes + 512) / 1024)
    } else {
        format!("{bytes} B")
    }
}

fn percent_decode_uri_path(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Convierte una URI `file://` (Windows, macOS o Linux) en ruta local válida,
/// preservando el `/` inicial en Unix (`/Users/...`, `/home/...`) y quitándolo solo
/// delante de letras de unidad Windows (`C:/...`).
pub fn strip_file_uri(raw: &str) -> String {
    let trimmed = raw.trim();
    let rest = match trimmed.get(..7) {
        Some(prefix) if prefix.eq_ignore_ascii_case("file://") => &trimmed[7..],
        _ => return trimmed.to_string(),
    };
    let rest = match rest.get(..10) {
        Some(prefix) if prefix.eq_ignore_ascii_case("localhost/") => format!("/{}", &rest[10..]),
        _ => rest.to_string(),
    };
    let decoded = percent_decode_uri_path(&rest);
    let b = decoded.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        return decoded[1..].to_string();
    }
    decoded
}

/// Construye una URI `file://` RFC 8089 válida en Windows (`file:///C:/...`), macOS y Linux (`file:///Users/...`).
pub fn path_to_file_uri(path: &Path) -> String {
    let norm = path.to_string_lossy().replace('\\', "/");
    let clean = norm.strip_prefix("//?/").unwrap_or(&norm);
    let prefix = if clean.starts_with('/') {
        "file://"
    } else {
        "file:///"
    };
    let mut out = String::with_capacity(prefix.len() + clean.len() + 8);
    out.push_str(prefix);
    for b in clean.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~' | b':') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Stores clipboard images without losing screenshot detail.
pub fn stage_image_bytes(raw: &[u8], hint_name: &str) -> Result<AttachmentItem, String> {
    stage_image_bytes_in(raw, hint_name, &attachments_dir())
}

fn stage_image_bytes_in(raw: &[u8], hint_name: &str, dir: &Path) -> Result<AttachmentItem, String> {
    let img = image::ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .map_err(|e| format!("Imagen no reconocida: {e}"))?
        .decode()
        .map_err(|e| format!("No se pudo decodificar la imagen: {e}"))?;

    let (bytes, extension) = match image::guess_format(raw) {
        Ok(image::ImageFormat::Png) => (raw.to_vec(), "png"),
        Ok(image::ImageFormat::Jpeg) => (raw.to_vec(), "jpg"),
        _ => {
            let rgba = img.to_rgba8();
            let mut png = Vec::new();
            image::codecs::png::PngEncoder::new(&mut png)
                .write_image(rgba.as_raw(), rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8)
                .map_err(|e| format!("Error al guardar PNG: {e}"))?;
            (png, "png")
        }
    };

    write_image(&bytes, hint_name, extension, dir)
}

fn find_existing_identical_image(dir: &Path, extension: &str, bytes: &[u8]) -> Option<PathBuf> {
    let want_len = bytes.len() as u64;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if !p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(extension))
        {
            continue;
        }
        if entry.metadata().ok().is_some_and(|m| m.is_file() && m.len() == want_len)
            && std::fs::read(&p).is_ok_and(|existing| existing == bytes)
        {
            return Some(p);
        }
    }
    None
}

fn write_image(bytes: &[u8], hint_name: &str, extension: &str, dir: &Path) -> Result<AttachmentItem, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if let Some(existing) = find_existing_identical_image(dir, extension, bytes) {
        let file_name = existing
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("foto.png")
            .to_string();
        return Ok(AttachmentItem {
            path: existing,
            name: file_name,
            is_image: true,
            size_bytes: bytes.len() as u64,
            compressed: false,
        });
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let stem: String = hint_name
        .trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(24)
        .collect();
    let base = if stem.is_empty() { "foto".to_string() } else { stem };
    let file_name = format!("{base}-{ts}-{seq}.{extension}");
    let out_path = dir.join(&file_name);
    std::fs::write(&out_path, bytes).map_err(|e| e.to_string())?;

    Ok(AttachmentItem {
        path: out_path,
        name: file_name,
        is_image: true,
        size_bytes: bytes.len() as u64,
        compressed: false,
    })
}

pub fn can_reduce_image(item: &AttachmentItem) -> bool {
    item.is_image && !item.compressed && item.path.extension().and_then(|ext| ext.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "bmp"))
}

/// Creates a smaller copy for vision. PNG keeps resized text and edges sharp.
pub fn reduce_image(item: &AttachmentItem) -> Result<Option<AttachmentItem>, String> {
    reduce_image_in(item, &attachments_dir())
}

fn reduce_image_in(item: &AttachmentItem, dir: &Path) -> Result<Option<AttachmentItem>, String> {
    use image::ImageDecoder as _;

    const MAX_EDGE: u32 = 1600;
    if !can_reduce_image(item) {
        return Ok(None);
    }
    let reader = image::ImageReader::open(&item.path).map_err(|e| e.to_string())?;
    let mut decoder = reader.with_guessed_format().map_err(|e| e.to_string())?
        .into_decoder().map_err(|e| e.to_string())?;
    let (width, height) = decoder.dimensions();
    if width.max(height) <= MAX_EDGE {
        return Ok(None);
    }
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut image = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(orientation);
    let resized = image.resize(MAX_EDGE, MAX_EDGE, image::imageops::FilterType::CatmullRom);
    let mut bytes = Vec::new();
    let rgb = resized.to_rgb8();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85)
        .encode(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    let extension = "jpg";

    let mut copy = write_image(&bytes, "reducida", extension, dir)?;
    copy.name = item.name.clone();
    copy.compressed = true;
    Ok(Some(copy))
}

/// Stores large pasted text as a `.txt` attachment so the UI textarea never stalls on giant pastes.
pub fn stage_text_bytes(text: &str, hint_name: &str) -> Result<AttachmentItem, String> {
    let dir = attachments_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe_hint: String = hint_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .take(32)
        .collect();
    let stem = if safe_hint.is_empty() { "texto".to_string() } else { safe_hint };
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let filename = format!("{stem}-{ts}-{seq}.txt");
    let path = dir.join(&filename);
    let bytes = text.as_bytes();
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(AttachmentItem {
        path,
        name: filename,
        is_image: false,
        size_bytes: bytes.len() as u64,
        compressed: false,
    })
}

/// Copies selected images to the attachment store and keeps other files by path.
pub fn stage_file_path(src: &Path) -> Result<AttachmentItem, String> {
    if !src.is_file() {
        return Err(format!("No es un archivo válido: {}", src.display()));
    }
    let orig_name = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "archivo".into());
    if is_image_path(src)
        && let Ok(bytes) = std::fs::read(src)
    {
        let stem = src
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("foto");
        if let Ok(mut item) = stage_image_bytes(&bytes, stem) {
            item.name = orig_name;
            return Ok(item);
        }
    }
    let size_bytes = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
    Ok(AttachmentItem {
        path: src.to_path_buf(),
        name: orig_name,
        is_image: is_image_path(src),
        size_bytes,
        compressed: false,
    })
}

pub fn split_attachment_summary(text: &str) -> Option<(&str, &str)> {
    let (message, summary) = text.rsplit_once("\n\n[Adjuntos: ")?;
    Some((message, summary.strip_suffix(']')?))
}

/// Resolves the generated screenshot names recorded by earlier Cockpit versions.
pub fn recover_legacy_screenshots(text: &str) -> Vec<AttachmentItem> {
    let Some((_, summary)) = split_attachment_summary(text) else {
        return Vec::new();
    };
    recover_legacy_screenshots_in(summary, &attachments_dir())
}

fn recover_legacy_screenshots_in(summary: &str, dir: &Path) -> Vec<AttachmentItem> {
    summary.split(", ").filter_map(|entry| {
        let (name, size) = entry.strip_suffix(')')?.rsplit_once(" (")?;
        let (timestamp, counter) = name.strip_prefix("captura-")?.strip_suffix(".jpg")?.split_once('-')?;
        timestamp.parse::<u64>().ok()?;
        counter.parse::<u64>().ok()?;
        let path = dir.join(name);
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || fmt_bytes(meta.len()) != size {
            return None;
        }
        Some(AttachmentItem {
            path,
            name: name.to_owned(),
            is_image: true,
            size_bytes: meta.len(),
            compressed: true,
        })
    }).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CodeQuote {
    pub path: PathBuf,
    pub display_path: String,
    pub start_line: usize,
    pub end_line: usize,
    // Drafts keep the source reference and fingerprint, never a second copy of the code.
    #[serde(skip)]
    pub content: String,
    pub hash: String,
    #[serde(skip)]
    pub stale: bool,
}

impl CodeQuote {
    pub fn label(&self) -> String {
        if self.start_line == self.end_line {
            format!("{}:L{}", self.display_path, self.start_line)
        } else {
            format!("{}:L{}-L{}", self.display_path, self.start_line, self.end_line)
        }
    }

    pub fn estimated_tokens(&self) -> usize {
        self.content.len().div_ceil(3)
    }
}

/// Fast, dependency-free 32-bit FNV-1a fingerprint (8 hex chars) for drift detection.
pub fn fnv1a_hex(text: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in text.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// Parses `path:L10-L25`, `path:10-25`, or `path:42` (Windows drive letters like `C:\foo:10-20` supported).
pub fn parse_quote_spec(spec: &str) -> Option<(String, usize, usize)> {
    let trimmed = spec.trim().trim_matches('"').trim_matches('\'');
    let (path_part, range_part) = trimmed.rsplit_once(':')?;
    if path_part.trim().is_empty() || range_part.trim().is_empty() {
        return None;
    }
    let clean_num = |s: &str| -> Option<usize> {
        let s = s.trim().trim_start_matches(['L', 'l']);
        let n = s.parse::<usize>().ok()?;
        (n >= 1).then_some(n)
    };
    let (start, end) = if let Some((a, b)) = range_part.split_once('-') {
        let s = clean_num(a)?;
        let e = clean_num(b)?;
        if s <= e { (s, e) } else { (e, s) }
    } else {
        let s = clean_num(range_part)?;
        (s, s)
    };
    Some((path_part.trim().to_string(), start, end))
}

/// Reads an exact 1-based inclusive line range from `rel_or_abs` (resolved against `root`)
/// and attaches its FNV-1a fingerprint so stale edits are caught before sending.
pub fn quote_file_range(
    root: &Path,
    rel_or_abs: &str,
    start_line: usize,
    end_line: usize,
) -> Result<CodeQuote, String> {
    let raw_path = PathBuf::from(rel_or_abs);
    let full_path = if raw_path.is_absolute() {
        raw_path
    } else {
        root.join(&raw_path)
    };
    if !full_path.is_file() {
        return Err(format!("Archivo no encontrado: {}", full_path.display()));
    }
    let text = std::fs::read_to_string(&full_path)
        .map_err(|e| format!("No se pudo leer {}: {e}", full_path.display()))?;
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return Err(format!("Archivo vacío: {}", full_path.display()));
    }
    let start = start_line.clamp(1, lines.len());
    let end = end_line.clamp(start, lines.len()).min(start + 199);
    let content = lines[start - 1..end].join("\n");
    let hash = fnv1a_hex(&content);
    let display_path = full_path
        .strip_prefix(root)
        .unwrap_or(&full_path)
        .to_string_lossy()
        .replace('\\', "/");
    Ok(CodeQuote {
        path: full_path,
        display_path,
        start_line: start,
        end_line: end,
        content,
        hash,
        stale: false,
    })
}

/// Returns `Ok(true)` if the exact quoted line range on disk still matches `quote.hash`,
/// or `Ok(false)` if the file changed since the quote was captured.
pub fn verify_quote_freshness(quote: &CodeQuote) -> Result<bool, String> {
    let text = std::fs::read_to_string(&quote.path)
        .map_err(|e| format!("No se pudo verificar {}: {e}", quote.display_path))?;
    let lines: Vec<&str> = text.lines().collect();
    if quote.start_line == 0 || quote.start_line > lines.len() || quote.end_line > lines.len() {
        return Ok(false);
    }
    let current = lines[quote.start_line - 1..quote.end_line].join("\n");
    Ok(fnv1a_hex(&current) == quote.hash)
}

pub fn format_quote_for_prompt(quote: &CodeQuote) -> String {
    let ext = quote
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    format!(
        "[Cita exacta: {} · hash:{}]\n```{ext}\n{}\n```",
        quote.label(),
        quote.hash,
        quote.content
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_png_bytes_and_full_resolution() {
        let dir = tempfile::tempdir().unwrap();
        let img = image::RgbaImage::from_pixel(1600, 900, image::Rgba([40, 120, 220, 255]));
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(img.as_raw(), 1600, 900, image::ExtendedColorType::Rgba8)
            .unwrap();
        let staged = stage_image_bytes_in(&png, "captura", dir.path()).unwrap();
        assert!(staged.is_image);
        assert_eq!(staged.path.extension().unwrap(), "png");
        assert_eq!(std::fs::read(staged.path).unwrap(), png);
    }

    #[test]
    fn reduces_only_the_copy_and_keeps_the_aspect_ratio() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("pantalla.png");
        image::RgbaImage::from_pixel(1920, 1080, image::Rgba([20, 30, 40, 255]))
            .save(&original).unwrap();
        let item = AttachmentItem {
            path: original.clone(),
            name: "pantalla.png".into(),
            is_image: true,
            size_bytes: std::fs::metadata(&original).unwrap().len(),
            compressed: false,
        };
        let copy = reduce_image_in(&item, dir.path()).unwrap().unwrap();
        assert_eq!(copy.name, item.name);
        assert!(copy.compressed);
        assert_eq!(image::image_dimensions(&copy.path).unwrap(), (1600, 900));
        assert_eq!(image::image_dimensions(&original).unwrap(), (1920, 1080));
        assert!(reduce_image_in(&copy, dir.path()).unwrap().is_none());
    }

    #[test]
    fn converts_clipboard_bitmap_to_png_without_resizing() {
        let dir = tempfile::tempdir().unwrap();
        let pixel = image::Rgb([17, 42, 97]);
        let screenshot = image::RgbImage::from_pixel(1600, 900, pixel);
        let mut bitmap = Vec::new();
        image::codecs::bmp::BmpEncoder::new(&mut bitmap)
            .encode(screenshot.as_raw(), 1600, 900, image::ExtendedColorType::Rgb8)
            .unwrap();
        let staged = stage_image_bytes_in(&bitmap, "captura", dir.path()).unwrap();
        assert_eq!(staged.path.extension().unwrap(), "png");
        let saved = image::open(staged.path).unwrap().to_rgb8();
        assert_eq!(saved.dimensions(), (1600, 900));
        assert_eq!(saved.get_pixel(1599, 899), &pixel);
    }

    #[test]
    fn recovers_only_matching_legacy_screenshots() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("captura-1795034548-1.jpg");
        std::fs::write(&path, [0; 1024]).unwrap();
        let recovered = recover_legacy_screenshots_in(
            "captura-1795034548-1.jpg (1 KB), captura-1795034548-1.jpg (2 KB), ../otra.jpg (1 KB)",
            dir.path(),
        );
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].path, path);
    }

    #[test]
    fn code_quote_parses_ranges_and_detects_file_drift() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("demo.rs");
        std::fs::write(&file, "line1\nline2\nline3\nline4\n").unwrap();

        assert_eq!(
            parse_quote_spec("demo.rs:L2-L3"),
            Some(("demo.rs".into(), 2, 3))
        );
        assert_eq!(parse_quote_spec("src/a.rs:42"), Some(("src/a.rs".into(), 42, 42)));
        assert_eq!(parse_quote_spec("bad"), None);

        let quote = quote_file_range(dir.path(), "demo.rs", 2, 3).unwrap();
        assert_eq!(quote.label(), "demo.rs:L2-L3");
        assert_eq!(quote.content, "line2\nline3");
        assert!(verify_quote_freshness(&quote).unwrap());
        assert!(format_quote_for_prompt(&quote).contains(&quote.hash));

        // Mutate line 3 on disk -> freshness check must detect drift.
        std::fs::write(&file, "line1\nline2\nline3_mod\nline4\n").unwrap();
        assert!(!verify_quote_freshness(&quote).unwrap());
    }

    #[test]
    fn file_uri_conversion_preserves_unix_root_and_strips_windows_drive_slash() {
        assert_eq!(
            strip_file_uri("file:///Users/alice/my%20shot.png"),
            "/Users/alice/my shot.png"
        );
        assert_eq!(
            strip_file_uri("file:///home/dev/img.webp"),
            "/home/dev/img.webp"
        );
        assert_eq!(
            strip_file_uri("file://localhost/Users/alice/a.png"),
            "/Users/alice/a.png"
        );
        assert_eq!(
            strip_file_uri("file:///C:/Users/alice/my%20shot.png"),
            "C:/Users/alice/my shot.png"
        );
        assert_eq!(
            strip_file_uri("file:///C%3A/repo/src/lib.rs"),
            "C:/repo/src/lib.rs"
        );
        assert_eq!(strip_file_uri("/Users/alice/plain.png"), "/Users/alice/plain.png");
        // Multi-byte UTF-8 tokens crossing byte indices 7 and 10 must never panic.
        assert_eq!(strip_file_uri("intentó"), "intentó");
        assert_eq!(strip_file_uri("🎉🎉🎉"), "🎉🎉🎉");
        assert_eq!(
            strip_file_uri("file://123456789ó.png"),
            "123456789ó.png"
        );
        assert_eq!(
            strip_file_uri("FILE://LOCALHOST/C:/Users/alice/ni%C3%B1o.png"),
            "C:/Users/alice/niño.png"
        );

        assert_eq!(
            path_to_file_uri(Path::new("/Users/alice/my app/index.html")),
            "file:///Users/alice/my%20app/index.html"
        );
        assert_eq!(
            path_to_file_uri(Path::new("C:\\Users\\alice\\my app\\index.html")),
            "file:///C:/Users/alice/my%20app/index.html"
        );
    }

    #[test]
    fn favorite_images_roundtrip_and_toggle() {
        let dir = tempfile::tempdir().unwrap();
        let attach_dir = dir.path().join("attachments");
        std::fs::create_dir_all(&attach_dir).unwrap();
        let img = attach_dir.join("170000-1-shot.png");
        let mut favs = load_favorite_images_in(dir.path());
        assert!(!is_favorite_image(&favs, &img));
        assert!(toggle_favorite_image_in(dir.path(), &mut favs, &img));
        assert!(is_favorite_image(&favs, &img));

        let reloaded = load_favorite_images_in(dir.path());
        assert!(is_favorite_image(&reloaded, &img));

        assert!(!toggle_favorite_image_in(dir.path(), &mut favs, &img));
        assert!(!is_favorite_image(&favs, &img));
    }

    #[test]
    fn deduplicates_identical_staged_screenshots() {
        let dir = tempfile::tempdir().unwrap();
        let img = image::RgbImage::from_pixel(32, 32, image::Rgb([10, 20, 30]));
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(img.as_raw(), 32, 32, image::ExtendedColorType::Rgb8)
            .unwrap();

        let first = stage_image_bytes_in(&png, "captura", dir.path()).unwrap();
        let second = stage_image_bytes_in(&png, "captura", dir.path()).unwrap();
        assert_eq!(first.path, second.path, "identical screenshot must reuse existing file");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().flatten().count(), 1);
    }
}
