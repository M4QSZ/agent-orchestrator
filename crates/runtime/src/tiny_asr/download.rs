//! Descarga atómica y descubrimiento de packs oficiales `TelegramMessenger/TinyASR` (ES + EN + VAD + LID).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use flate2::read::GzDecoder;
use serde_json::Value;

const HF_REPO_API_ROOT: &str = "https://huggingface.co/api/models/TelegramMessenger/TinyASR/tree/main";
const HF_RESOLVE_BASE: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main";

static DOWNLOAD_LOCK: Mutex<()> = Mutex::new(());

/// Rutas locales descomprimidas listas para `tinyasr::Models::load_file` y `tinyasr::lid::Model`.
#[derive(Debug, Clone)]
pub struct ModelPaths {
    pub vad_path: PathBuf,
    pub lid_path: Option<PathBuf>,
    pub es_asr_path: PathBuf,
    pub en_asr_path: PathBuf,
}

/// Carpeta persistente donde Cockpit guarda los modelos descomprimidos de TinyASR.
pub fn model_dir() -> PathBuf {
    crate::skills::app_data_dir().join("models").join("tinyasr")
}

/// Comprueba si ya existen en disco los modelos locales (ES + EN + Silero VAD).
pub fn find_existing_paths(dir: &Path) -> Option<ModelPaths> {
    let vad_path = dir.join("silero_vad.onnx");
    if !is_nonempty_file(&vad_path, 32_768) {
        return None;
    }
    let lid_path = {
        let p = dir.join("tinylid.bin");
        is_nonempty_file(&p, 100_000).then_some(p)
    };
    let tzf_files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("tzf") && is_nonempty_file(p, 1_000_000))
        .collect();

    let pick_for = |lang: &str| -> Option<PathBuf> {
        tzf_files
            .iter()
            .find(|p| {
                let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                pack_name_has_lang(name, lang)
            })
            .cloned()
    };

    let es_asr_path = pick_for("es")?;
    let en_asr_path = pick_for("en")?;
    Some(ModelPaths { vad_path, lid_path, es_asr_path, en_asr_path })
}

pub(crate) fn pack_name_has_lang(stem: &str, lang: &str) -> bool {
    stem.split(['-', '_', '.']).any(|tok| tok.eq_ignore_ascii_case(lang))
}

fn is_nonempty_file(path: &Path, min_bytes: u64) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() >= min_bytes)
}

/// Garantiza que Silero VAD, TinyLID y los packs ASR para `es` + `en` existan en `dir`.
/// Si ya están en caché local, retorna de inmediato sin red (`0 ms`).
pub fn ensure_models_in(
    dir: &Path,
    mut on_progress: impl FnMut(&str, u8),
) -> Result<ModelPaths, String> {
    if let Some(paths) = find_existing_paths(dir) {
        return Ok(paths);
    }
    let _guard = DOWNLOAD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(paths) = find_existing_paths(dir) {
        return Ok(paths);
    }
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("No se pudo crear carpeta de modelos TinyASR ({}): {e}", dir.display()))?;

    let remote_files = discover_remote_files();

    // 1. Silero VAD (required)
    let vad_path = dir.join("silero_vad.onnx");
    if !is_nonempty_file(&vad_path, 32_768) {
        let vad_candidates = pick_remote_candidates(
            &remote_files,
            |p| p.ends_with("silero_vad.onnx") || p.ends_with("silero_vad.onnx.gz"),
            &["models/silero_vad.onnx.gz", "models/silero_vad.onnx", "silero_vad.onnx.gz", "silero_vad.onnx"],
        );
        download_first_candidate(&vad_candidates, &vad_path, "silero_vad.onnx", &mut on_progress)?;
    }

    // 2. TinyLID (~4.4 MiB, automatic ES/EN spoken language detection)
    let lid_target = dir.join("tinylid.bin");
    let lid_path = if is_nonempty_file(&lid_target, 100_000) {
        Some(lid_target)
    } else {
        let lid_candidates = pick_remote_candidates(
            &remote_files,
            |p| p.contains("tinylid") && (p.ends_with(".bin") || p.ends_with(".bin.gz")),
            &["models/tinylid.bin.gz", "models/tinylid.bin", "tinylid.bin.gz", "tinylid.bin"],
        );
        match download_first_candidate(&lid_candidates, &lid_target, "tinylid.bin", &mut on_progress) {
            Ok(()) => Some(lid_target),
            Err(err) => {
                tracing::warn!(target: "tiny_asr", "TinyLID optional download skipped: {err}");
                None
            }
        }
    };

    // 3. ASR packs covering Spanish (`es`) and English (`en`).
    // Prefer a single combined `en-es-*` bundle if available; otherwise fetch both regional packs.
    let combined_candidates = pick_remote_candidates(
        &remote_files,
        |p| {
            let stem = tzf_stem(p);
            !stem.is_empty() && pack_name_has_lang(stem, "es") && pack_name_has_lang(stem, "en")
        },
        &["models/en-es-it-pt.tzf.gz"],
    );

    if let Some(combined_rel) = combined_candidates.first() {
        let stem = tzf_stem(combined_rel);
        let dest = dir.join(format!("{stem}.tzf"));
        if is_nonempty_file(&dest, 1_000_000)
            || download_first_candidate(&combined_candidates, &dest, &format!("{stem}.tzf"), &mut on_progress).is_ok()
        {
            return Ok(ModelPaths {
                vad_path,
                lid_path,
                es_asr_path: dest.clone(),
                en_asr_path: dest,
            });
        }
    }

    let es_candidates = pick_remote_candidates(
        &remote_files,
        |p| pack_name_has_lang(tzf_stem(p), "es"),
        &["models/es-pt-it.tzf.gz", "models/es-it-pt.tzf.gz", "models/es.tzf.gz"],
    );
    let en_candidates = pick_remote_candidates(
        &remote_files,
        |p| pack_name_has_lang(tzf_stem(p), "en"),
        &["models/en-ru-uk.tzf.gz", "models/en.tzf.gz"],
    );

    let es_asr_path = download_pack_group(dir, &es_candidates, "es-pt-it.tzf", &mut on_progress)?;
    let en_asr_path = download_pack_group(dir, &en_candidates, "en-ru-uk.tzf", &mut on_progress)?;

    Ok(ModelPaths { vad_path, lid_path, es_asr_path, en_asr_path })
}

fn download_pack_group(
    dir: &Path,
    candidates: &[String],
    fallback_name: &str,
    on_progress: &mut impl FnMut(&str, u8),
) -> Result<PathBuf, String> {
    let mut last_err = String::new();
    for rel in candidates {
        let stem = tzf_stem(rel);
        let filename = if stem.is_empty() { fallback_name.to_string() } else { format!("{stem}.tzf") };
        let dest = dir.join(&filename);
        if is_nonempty_file(&dest, 1_000_000) {
            return Ok(dest);
        }
        match download_and_unpack(rel, &dest, &filename, on_progress) {
            Ok(()) => return Ok(dest),
            Err(e) => last_err = e,
        }
    }
    Err(if last_err.is_empty() {
        format!("No se encontró paquete TinyASR para {fallback_name}")
    } else {
        last_err
    })
}

fn tzf_stem(rel_path: &str) -> &str {
    let file = rel_path.rsplit('/').next().unwrap_or(rel_path);
    file.strip_suffix(".tzf.gz")
        .or_else(|| file.strip_suffix(".tzf"))
        .unwrap_or("")
}

fn discover_remote_files() -> Vec<String> {
    let mut out = Vec::new();
    for url in [HF_REPO_API_ROOT, &format!("{HF_REPO_API_ROOT}/models")] {
        let Ok(resp) = ureq::get(url)
            .timeout(std::time::Duration::from_secs(12))
            .set("User-Agent", "Cockpit-TinyASR/1.0")
            .call()
        else {
            continue;
        };
        let Ok(text) = resp.into_string() else {
            continue;
        };
        let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        for item in items {
            if item["type"].as_str() == Some("file")
                && let Some(p) = item["path"].as_str()
            {
                out.push(p.to_string());
            }
        }
    }
    out
}

fn pick_remote_candidates(
    discovered: &[String],
    pred: impl Fn(&str) -> bool,
    fallbacks: &[&str],
) -> Vec<String> {
    let mut list: Vec<String> = discovered.iter().filter(|p| pred(p)).cloned().collect();
    for &fb in fallbacks {
        if !list.iter().any(|x| x == fb) {
            list.push(fb.to_string());
        }
    }
    list
}

fn download_first_candidate(
    candidates: &[String],
    dest: &Path,
    label: &str,
    on_progress: &mut impl FnMut(&str, u8),
) -> Result<(), String> {
    let mut last_err = String::new();
    for rel in candidates {
        match download_and_unpack(rel, dest, label, on_progress) {
            Ok(()) => return Ok(()),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

fn download_and_unpack(
    rel_path: &str,
    dest: &Path,
    label: &str,
    on_progress: &mut impl FnMut(&str, u8),
) -> Result<(), String> {
    let url = format!("{HF_RESOLVE_BASE}/{rel_path}");
    on_progress(label, 0);
    let resp = ureq::get(&url)
        .timeout(std::time::Duration::from_secs(180))
        .set("User-Agent", "Cockpit-TinyASR/1.0")
        .call()
        .map_err(|e| format!("Descarga TinyASR falló ({rel_path}): {e}"))?;
    let total: u64 = resp
        .header("content-length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut reader = resp.into_reader();
    let mut raw = Vec::with_capacity(if total > 0 && total < 128 * 1024 * 1024 { total as usize } else { 1024 * 1024 });
    let mut buf = [0u8; 64 * 1024];
    let mut last_pct = 0u8;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Error leyendo {rel_path}: {e}"))?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if total > 0 {
            let pct = ((raw.len() as u64 * 95) / total).min(95) as u8;
            if pct >= last_pct.saturating_add(5) {
                last_pct = pct;
                on_progress(label, pct);
            }
        }
    }
    let bytes = if rel_path.ends_with(".gz") {
        let mut dec = GzDecoder::new(&raw[..]);
        let mut unpacked = Vec::with_capacity(raw.len().saturating_mul(2));
        dec.read_to_end(&mut unpacked)
            .map_err(|e| format!("Error descomprimiendo {rel_path}: {e}"))?;
        unpacked
    } else {
        raw
    };
    if bytes.len() < 16_384 {
        return Err(format!("Archivo TinyASR inválido o truncado ({rel_path})"));
    }
    let tmp = dest.with_extension("tmp");
    std::fs::write(&tmp, &bytes)
        .map_err(|e| format!("Error guardando {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, dest)
        .map_err(|e| format!("Error finalizando {}: {e}", dest.display()))?;
    on_progress(label, 100);
    Ok(())
}
