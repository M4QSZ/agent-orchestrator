//! Bitácora evolutiva MAP-Elites (`.cockpit/lab_log.jsonl`), extracción de `SCORE=` y detección de SoundFonts.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Entrada persistida de un experimento en `.cockpit/lab_log.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LabEntry {
    pub id: String,
    pub timestamp: i64,
    pub domain: String,
    pub hypothesis: String,
    pub score: f64,
    pub parent_id: Option<String>,
    pub artifact_path: Option<String>,
    pub notes: String,
    #[serde(default)]
    pub niche: Option<String>,
    #[serde(default)]
    pub island: Option<String>,
}

/// Opciones de motores matemáticos adicionales para `run_math_solver_with_opts`.
#[derive(Debug, Clone, Default)]
pub struct MathSolverOpts {
    pub use_pysr: bool,
    pub use_ortools: bool,
    pub use_flint: bool,
    pub use_cvxpy: bool,
    pub extra_packages: Vec<String>,
    pub timeout_secs: Option<u64>,
}

fn lab_log_path(root: &Path) -> PathBuf {
    root.join(".cockpit").join("lab_log.jsonl")
}

/// Añade un experimento a la bitácora `.cockpit/lab_log.jsonl`.
pub fn append_lab_entry(root: &Path, entry: &LabEntry) -> Result<PathBuf, String> {
    let path = lab_log_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Error creando .cockpit: {e}"))?;
    }
    let line = serde_json::to_string(entry).map_err(|e| e.to_string())?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("Error abriendo lab_log.jsonl: {e}"))?;
    writeln!(f, "{line}").map_err(|e| e.to_string())?;
    Ok(path)
}

/// Lee todos los experimentos ordenados de mayor a menor puntuación, con filtro opcional por dominio.
pub fn read_lab_entries(root: &Path, domain_filter: Option<&str>) -> Vec<LabEntry> {
    let Ok(raw) = fs::read_to_string(lab_log_path(root)) else {
        return Vec::new();
    };
    let mut out: Vec<LabEntry> = raw
        .lines()
        .filter_map(|l| serde_json::from_str::<LabEntry>(l).ok())
        .filter(|e| domain_filter.is_none_or(|d| e.domain.eq_ignore_ascii_case(d)))
        .collect();
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Archivo de diversidad MAP-Elites: conserva el mejor campeón por celda `(island::niche)`.
pub fn read_map_elites(root: &Path, domain_filter: Option<&str>) -> Value {
    let entries = read_lab_entries(root, domain_filter);
    let mut cells: BTreeMap<String, LabEntry> = BTreeMap::new();
    for entry in &entries {
        let island = entry.island.as_deref().unwrap_or("main").trim();
        let niche = entry.niche.as_deref().unwrap_or("default").trim();
        let key = format!("{island}::{niche}");
        let replace = cells.get(&key).is_none_or(|prev| entry.score > prev.score);
        if replace {
            cells.insert(key, entry.clone());
        }
    }
    let mut elites: Vec<LabEntry> = cells.into_values().collect();
    elites.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    serde_json::json!({
        "total_experiments": entries.len(),
        "diverse_cells": elites.len(),
        "global_best": entries.first(),
        "map_elites": elites,
    })
}

/// Extrae la última línea `SCORE=<float>` o `SCORE:<float>` emitida por un script del laboratorio.
pub fn extract_score_from_output(stdout: &str) -> Option<f64> {
    for line in stdout.lines().rev() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("SCORE=").or_else(|| t.strip_prefix("SCORE:"))
            && let Ok(v) = rest.trim().split_whitespace().next().unwrap_or("").parse::<f64>()
            && v.is_finite()
        {
            return Some(v);
        }
    }
    None
}

/// Auto-detecta un archivo SoundFont `.sf2`/`.sf3` local en Windows, macOS o Linux.
pub fn detect_local_soundfont(root: &Path) -> Option<PathBuf> {
    if let Ok(env_sf) = std::env::var("COCKPIT_SOUNDFONT") {
        let p = PathBuf::from(env_sf.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let mut dirs = vec![root.to_path_buf(), root.join(".cockpit"), root.join("soundfonts")];
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let h = PathBuf::from(home);
        dirs.push(h.join("SoundFonts"));
        dirs.push(h.join(".fluidsynth"));
        dirs.push(h.join("Documents").join("SoundFonts"));
        #[cfg(target_os = "macos")]
        dirs.push(h.join("Library").join("Audio").join("Sounds").join("Banks"));
    }
    if cfg!(windows) {
        dirs.push(PathBuf::from(r"C:\soundfonts"));
        dirs.push(PathBuf::from(r"C:\Program Files\MuseScore 4\sound"));
        dirs.push(PathBuf::from(r"C:\Program Files\MuseScore 3\sound"));
    } else if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/Library/Audio/Sounds/Banks"));
        dirs.push(PathBuf::from("/opt/homebrew/share/soundfonts"));
        dirs.push(PathBuf::from("/usr/local/share/soundfonts"));
    } else {
        dirs.push(PathBuf::from("/usr/share/sounds/sf2"));
        dirs.push(PathBuf::from("/usr/share/soundfonts"));
    }
    for d in dirs {
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_ascii_lowercase())
                        .unwrap_or_default();
                    if name.ends_with(".sf2") || name.ends_with(".sf3") {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}
