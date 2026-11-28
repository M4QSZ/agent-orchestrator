//! Buscador y descargador nativo en Rust de texturas PBR CC0 de Poly Haven (0 Python).
//!
//! Cachea mapas (`albedo`, `normal_gl`, `roughness`, `ao`) en `<project_root>/.cockpit/pbr_cache/<id>_<res>/`
//! con el mismo `manifest.json` que espera Blender `bpy` (`scripts/blender/pbr_fetch.py`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

const API_BASE: &str = "https://api.polyhaven.com";
const USER_AGENT: &str = "cockpit-blender-pbr/1.0";

fn fetch_json(url: &str) -> Result<Value, String> {
    let raw = crate::http_client::get_text(
        url,
        &[("User-Agent", USER_AGENT), ("Accept", "application/json")],
        20,
        8 * 1024 * 1024,
        false,
        None,
    )?;
    serde_json::from_str(&raw).map_err(|e| format!("JSON inválido de Poly Haven: {e}"))
}

fn download_cached_file(url: &str, dest: &Path) -> Result<PathBuf, String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("No se pudo crear `{}`: {e}", parent.display()))?;
    }
    if dest.is_file() && dest.metadata().map(|m| m.len() > 256).unwrap_or(false) {
        return Ok(dest.canonicalize().unwrap_or_else(|_| dest.to_path_buf()));
    }
    let bytes = crate::http_client::get_bytes(
        url,
        &[("User-Agent", USER_AGENT)],
        45,
        32 * 1024 * 1024,
    )?;
    let tmp = dest.with_extension("tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("Error escribiendo `{}`: {e}", tmp.display()))?;
    fs::rename(&tmp, dest).map_err(|e| format!("Error moviendo textura a `{}`: {e}", dest.display()))?;
    Ok(dest.canonicalize().unwrap_or_else(|_| dest.to_path_buf()))
}

fn pick_map_url<'a>(
    files_json: &'a Value,
    candidates: &[&str],
    resolution: &str,
) -> Option<(String, &'static str)> {
    for key in candidates {
        let Some(block) = files_json.get(*key).and_then(Value::as_object) else {
            continue;
        };
        let Some(res_block) = block
            .get(resolution)
            .or_else(|| block.get("1k"))
            .or_else(|| block.get("2k"))
            .and_then(Value::as_object)
        else {
            continue;
        };
        for fmt in ["png", "jpg"] {
            if let Some(url) = res_block
                .get(fmt)
                .and_then(|e| e.get("url"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                return Some((url.to_string(), fmt));
            }
        }
    }
    None
}

pub fn search_polyhaven_pbr(query: &str, limit: usize) -> Result<String, String> {
    let assets = fetch_json(&format!("{API_BASE}/assets?t=textures"))?;
    let Some(map) = assets.as_object() else {
        return Err("Respuesta inesperada del catálogo Poly Haven.".into());
    };
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    let mut scored: Vec<(i64, u64, String, Value)> = Vec::new();
    for (aid, meta) in map {
        let aid_low = aid.to_ascii_lowercase();
        let name = meta.get("name").and_then(Value::as_str).unwrap_or("");
        let cats: Vec<String> = meta
            .get("categories")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        let tags: Vec<String> = meta
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        let hay = format!(
            "{} {} {} {}",
            aid_low,
            name.to_ascii_lowercase(),
            cats.join(" ").to_ascii_lowercase(),
            tags.join(" ").to_ascii_lowercase()
        );
        let score: i64 = if terms.is_empty() {
            1
        } else {
            terms
                .iter()
                .map(|t| {
                    if aid_low.contains(t) {
                        3
                    } else if hay.contains(t) {
                        1
                    } else {
                        0
                    }
                })
                .sum()
        };
        if score > 0 {
            let dl = meta.get("download_count").and_then(Value::as_u64).unwrap_or(0);
            scored.push((
                score,
                dl,
                aid.clone(),
                json!({
                    "id": aid,
                    "name": if name.is_empty() { aid.as_str() } else { name },
                    "categories": cats,
                    "downloads": dl,
                }),
            ));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)).then_with(|| a.2.cmp(&b.2)));
    let items: Vec<Value> = scored
        .into_iter()
        .take(limit.clamp(1, 25))
        .map(|(_, _, _, v)| v)
        .collect();
    serde_json::to_string_pretty(&items).map_err(|e| e.to_string())
}

pub fn fetch_polyhaven_pbr(
    project_root: &Path,
    asset_id: &str,
    resolution: &str,
) -> Result<String, String> {
    let aid = asset_id.trim();
    if aid.is_empty() || aid.contains(['/', '\\', '.']) {
        return Err("`asset_id` inválido para Poly Haven.".into());
    }
    let res = match resolution.trim().to_ascii_lowercase().as_str() {
        "2k" => "2k",
        "4k" => "4k",
        _ => "1k",
    };
    let base = project_root
        .join(".cockpit")
        .join("pbr_cache")
        .join(format!("{aid}_{res}"));
    fs::create_dir_all(&base).map_err(|e| format!("Error creando caché PBR: {e}"))?;

    let meta_path = base.join("manifest.json");
    if meta_path.is_file()
        && let Ok(raw) = fs::read_to_string(&meta_path)
        && let Ok(mut cached) = serde_json::from_str::<Value>(&raw)
        && let Some(maps) = cached.get("maps").and_then(Value::as_object)
        && !maps.is_empty()
        && maps.values().all(|v| v.as_str().is_some_and(|p| Path::new(p).is_file()))
    {
        cached["cached"] = json!(true);
        return serde_json::to_string_pretty(&cached).map_err(|e| e.to_string());
    }

    let files_json = fetch_json(&format!("{API_BASE}/files/{aid}"))?;
    let specs: &[(&str, &[&str])] = &[
        ("albedo", &["Diffuse", "diff", "col", "albedo"]),
        ("normal_gl", &["nor_gl", "Normal"]),
        ("roughness", &["Rough", "roughness", "arm"]),
        ("ao", &["AO", "ao"]),
    ];
    let mut maps = BTreeMap::<String, String>::new();
    for (slot, keys) in specs {
        if let Some((url, fmt)) = pick_map_url(&files_json, keys, res) {
            let dest = download_cached_file(&url, &base.join(format!("{aid}_{slot}.{fmt}")))?;
            maps.insert((*slot).to_string(), dest.to_string_lossy().into_owned());
        }
    }
    if maps.is_empty() {
        return Err(format!(
            "No se encontraron mapas PBR descargables para `{aid}` en Poly Haven."
        ));
    }

    let result = json!({
        "asset_id": aid,
        "resolution": res,
        "dir": base.canonicalize().unwrap_or(base).to_string_lossy().into_owned(),
        "maps": maps,
        "cached": false,
        "license": "CC0 (Poly Haven)",
    });
    let pretty = serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?;
    let _ = fs::write(&meta_path, &pretty);
    Ok(pretty)
}

pub fn run_pbr_fetch_native(
    project_root: &Path,
    asset_id: Option<&str>,
    search_query: Option<&str>,
    resolution: &str,
) -> Result<String, String> {
    if let Some(q) = search_query.map(str::trim).filter(|s| !s.is_empty()) {
        search_polyhaven_pbr(q, 10)
    } else if let Some(aid) = asset_id.map(str::trim).filter(|s| !s.is_empty()) {
        fetch_polyhaven_pbr(project_root, aid, resolution)
    } else {
        Err("Pasa `asset_id` (ej. `asphalt_04`) o `search_query` (ej. `asphalt sidewalk`) para `mode:'pbr_fetch'`.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_preferred_map_url_with_fallback() {
        let sample = json!({
            "Diffuse": { "1k": { "jpg": { "url": "https://cdn.example/a.jpg" } } },
            "nor_gl": { "2k": { "png": { "url": "https://cdn.example/n.png" } } }
        });
        let a = pick_map_url(&sample, &["Diffuse", "diff"], "4k").unwrap();
        assert_eq!(a.0, "https://cdn.example/a.jpg");
        assert_eq!(a.1, "jpg");
        let n = pick_map_url(&sample, &["nor_gl"], "2k").unwrap();
        assert_eq!(n.1, "png");
    }
}
