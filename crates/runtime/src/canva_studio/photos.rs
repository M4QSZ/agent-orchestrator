//! Descarga de fotos reales libres (CC0 / Pexels / Unsplash / Wikimedia Commons) para modo propio/cliente.
//!
//! 100% Rust nativo (`ureq` + `image`), multiplataforma (Windows/macOS/Linux), sin API key obligatoria:
//! - Si existe `PEXELS_API_KEY` en entorno -> busca fotos editoriales en Pexels API.
//! - Si existe `UNSPLASH_ACCESS_KEY` en entorno -> busca en Unsplash API.
//! - Fallback universal $0 sin key -> Wikimedia Commons (solo imágenes JPG/PNG reales >= 600px con licencia libre).

use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FetchedPhoto {
    pub query: String,
    pub source: String,
    pub license: String,
    pub attribution: String,
    pub local_path: String,
    pub width_px: u32,
    pub height_px: u32,
}

fn http_agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(18))
            .user_agent("CockpitCanvaStudio/1.0 (https://cockpit.local; desktop-template-tool)")
            .build()
    })
}

fn url_encode_query(q: &str) -> String {
    let mut out = String::with_capacity(q.len() * 2);
    for b in q.trim().bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn slug(raw: &str) -> String {
    let s: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let t = s.trim_matches('_');
    if t.is_empty() {
        "photo".into()
    } else {
        t.chars().take(40).collect()
    }
}

fn download_and_validate_image(
    agent: &ureq::Agent,
    url: &str,
    out_path: &Path,
) -> Result<(u32, u32), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("URL de imagen inválida.".into());
    }
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("Error descargando imagen: {e}"))?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(12 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Error leyendo bytes de imagen: {e}"))?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("Imagen descargada no válida: {e}"))?;
    let (w, h) = (img.width(), img.height());
    if w < 300 || h < 300 {
        return Err(format!("Imagen demasiado pequeña ({w}x{h})."));
    }
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // Re-codifica a JPEG/PNG limpio (elimina EXIF/metadatos y garantiza compatibilidad PPTX/Canva)
    img.to_rgb8()
        .save(out_path)
        .map_err(|e| format!("Error guardando `{}`: {e}", out_path.display()))?;
    Ok((w, h))
}

fn try_pexels(
    agent: &ureq::Agent,
    query: &str,
    orientation: Option<&str>,
    out_path: &Path,
) -> Result<FetchedPhoto, String> {
    let key = std::env::var("PEXELS_API_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| "no PEXELS_API_KEY".to_string())?;
    let mut url = format!(
        "https://api.pexels.com/v1/search?query={}&per_page=4",
        url_encode_query(query)
    );
    if let Some(ori) = orientation.filter(|o| matches!(*o, "portrait" | "landscape" | "square")) {
        url.push_str(&format!("&orientation={ori}"));
    }
    let resp = agent
        .get(&url)
        .set("Authorization", &key)
        .call()
        .map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_reader(resp.into_reader()).map_err(|e| e.to_string())?;
    let photos = val["photos"].as_array().ok_or("sin resultados Pexels")?;
    for p in photos {
        let Some(src) = p["src"]["large2x"]
            .as_str()
            .or_else(|| p["src"]["large"].as_str())
        else {
            continue;
        };
        if let Ok((w, h)) = download_and_validate_image(agent, src, out_path) {
            let photographer = p["photographer"].as_str().unwrap_or("Pexels");
            return Ok(FetchedPhoto {
                query: query.into(),
                source: "pexels".into(),
                license: "Pexels Free License (commercial ok, no attribution required)".into(),
                attribution: format!("Photo by {photographer} on Pexels"),
                local_path: out_path.display().to_string(),
                width_px: w,
                height_px: h,
            });
        }
    }
    Err("Pexels no devolvió fotos descargables.".into())
}

fn try_unsplash(
    agent: &ureq::Agent,
    query: &str,
    orientation: Option<&str>,
    out_path: &Path,
) -> Result<FetchedPhoto, String> {
    let key = std::env::var("UNSPLASH_ACCESS_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| "no UNSPLASH_ACCESS_KEY".to_string())?;
    let mut url = format!(
        "https://api.unsplash.com/search/photos?query={}&per_page=4",
        url_encode_query(query)
    );
    if let Some(ori) = orientation.filter(|o| matches!(*o, "portrait" | "landscape" | "squarish")) {
        url.push_str(&format!("&orientation={ori}"));
    }
    let resp = agent
        .get(&url)
        .set("Authorization", &format!("Client-ID {key}"))
        .call()
        .map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_reader(resp.into_reader()).map_err(|e| e.to_string())?;
    let photos = val["results"].as_array().ok_or("sin resultados Unsplash")?;
    for p in photos {
        let Some(src) = p["urls"]["regular"].as_str() else {
            continue;
        };
        if let Ok((w, h)) = download_and_validate_image(agent, src, out_path) {
            let author = p["user"]["name"].as_str().unwrap_or("Unsplash");
            return Ok(FetchedPhoto {
                query: query.into(),
                source: "unsplash".into(),
                license: "Unsplash License (free commercial use)".into(),
                attribution: format!("Photo by {author} on Unsplash"),
                local_path: out_path.display().to_string(),
                width_px: w,
                height_px: h,
            });
        }
    }
    Err("Unsplash no devolvió fotos descargables.".into())
}

fn try_wikimedia_cc(
    agent: &ureq::Agent,
    query: &str,
    out_path: &Path,
) -> Result<FetchedPhoto, String> {
    let url = format!(
        "https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrsearch={}&gsrnamespace=6&gsrlimit=8&prop=imageinfo&iiprop=url|size|mime|extmetadata&iiurlwidth=1280&format=json",
        url_encode_query(query)
    );
    let resp = agent.get(&url).call().map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_reader(resp.into_reader()).map_err(|e| e.to_string())?;
    let Some(pages) = val["query"]["pages"].as_object() else {
        return Err(format!("Wikimedia Commons no encontró fotos para `{query}`."));
    };

    let mut candidates: Vec<(i32, String, String, String)> = Vec::new();
    for page in pages.values() {
        let Some(ii) = page["imageinfo"].as_array().and_then(|a| a.first()) else {
            continue;
        };
        let mime = ii["mime"].as_str().unwrap_or("");
        if !matches!(mime, "image/jpeg" | "image/png" | "image/webp") {
            continue;
        }
        let w = ii["width"].as_u64().unwrap_or(0);
        let h = ii["height"].as_u64().unwrap_or(0);
        if w < 600 || h < 600 {
            continue;
        }
        let lic = ii["extmetadata"]["LicenseShortName"]["value"]
            .as_str()
            .unwrap_or("CC");
        let lic_low = lic.to_ascii_lowercase();
        let is_free = lic_low.contains("cc0")
            || lic_low.contains("public domain")
            || lic_low.contains("pd")
            || lic_low.contains("cc by");
        if !is_free {
            continue;
        }
        let score = if lic_low.contains("cc0") || lic_low.contains("public domain") {
            20
        } else {
            10
        };
        let Some(dl_url) = ii["thumburl"].as_str().or_else(|| ii["url"].as_str()) else {
            continue;
        };
        let artist = ii["extmetadata"]["Artist"]["value"]
            .as_str()
            .unwrap_or("Wikimedia Commons");
        candidates.push((score, dl_url.to_string(), lic.to_string(), artist.to_string()));
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));

    for (_, dl_url, lic, artist) in candidates {
        if let Ok((w, h)) = download_and_validate_image(agent, &dl_url, out_path) {
            return Ok(FetchedPhoto {
                query: query.into(),
                source: "wikimedia_commons".into(),
                license: lic,
                attribution: artist.chars().take(120).collect(),
                local_path: out_path.display().to_string(),
                width_px: w,
                height_px: h,
            });
        }
    }
    Err(format!("No se pudo descargar ninguna foto libre para `{query}`."))
}

/// Busca y descarga una foto libre real (Pexels -> Unsplash -> Wikimedia CC0/CC) lista para incrustar en `.pptx`.
pub fn fetch_stock_photo(
    query: &str,
    orientation: Option<&str>,
    out_dir: &Path,
) -> Result<FetchedPhoto, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Falta `query` para buscar foto libre.".into());
    }
    if cfg!(test) {
        return Err("network disabled in unit tests".into());
    }
    let out_path = out_dir.join(format!("photo_{}.jpg", slug(q)));
    let agent = http_agent();

    if let Ok(p) = try_pexels(&agent, q, orientation, &out_path) {
        return Ok(p);
    }
    if let Ok(p) = try_unsplash(&agent, q, orientation, &out_path) {
        return Ok(p);
    }
    try_wikimedia_cc(&agent, q, &out_path)
}
