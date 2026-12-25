//! Workspace Trust por proyecto para controlar la ejecución de hooks locales (`.cockpit/hooks.json`).
//!
//! Bloquea la ejecución de comandos/webhooks de repositorios clonados hasta que el usuario
//! confirme confianza explícita (verificando además el hash SHA-256 de `.cockpit/hooks.json`
//! para detectar modificaciones tras un `git pull`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::lifecycle::load_hooks;
use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

const TRUST_FILE: &str = "trusted_workspaces.json";

/// Entrada persistida de un repositorio en el que el usuario confía explícitamente.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrustedWorkspaceEntry {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks_sha256: Option<String>,
    pub trusted_at_utc: i64,
}

/// Estado de confianza de un espacio de trabajo frente a hooks ejecutables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustStatus {
    /// El proyecto no define hooks ejecutables (ni comandos ni webhooks).
    NoExecutableHooks,
    /// El proyecto fue aprobado por el usuario y `.cockpit/hooks.json` coincide con el hash guardado.
    Trusted,
    /// El proyecto define hooks ejecutables pero todavía no ha sido aprobado.
    Untrusted,
    /// El proyecto era confiable, pero `.cockpit/hooks.json` cambió desde la última aprobación.
    HooksModified,
}

impl TrustStatus {
    pub fn allows_execution(&self) -> bool {
        matches!(self, Self::Trusted | Self::NoExecutableHooks)
    }

    pub fn needs_user_approval(&self) -> bool {
        matches!(self, Self::Untrusted | Self::HooksModified)
    }
}

pub fn default_trust_store_path() -> PathBuf {
    app_data_dir().join(TRUST_FILE)
}

/// Normaliza una ruta de proyecto para indexación estable entre Windows, macOS y Linux.
pub fn normalize_workspace_key(root: &Path) -> String {
    let canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let s = canon
        .to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .trim_end_matches('/')
        .to_string();
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}

/// Calcula el SHA-256 hexadecimal de `.cockpit/hooks.json` si existe.
pub fn hooks_file_sha256(project_root: &Path) -> Option<String> {
    let path = project_root.join(".cockpit").join("hooks.json");
    let bytes = std::fs::read(path).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest = hasher.finalize();
    Some(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// Devuelve `true` si `.cockpit/hooks.json` contiene comandos de shell o webhooks HTTP.
pub fn workspace_has_executable_hooks(project_root: &Path) -> bool {
    let cfg = load_hooks(project_root);
    cfg.has_executable_hooks()
}

fn load_entries(store_path: &Path) -> Vec<TrustedWorkspaceEntry> {
    let Ok(raw) = std::fs::read_to_string(store_path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_entries(store_path: &Path, entries: &[TrustedWorkspaceEntry]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(entries).map_err(|e| e.to_string())?;
    atomic_write_bytes(store_path, &bytes)
}

/// Evalúa el estado de confianza del workspace usando un archivo de registro concreto.
pub fn check_workspace_trust_in(store_path: &Path, project_root: &Path) -> TrustStatus {
    if !workspace_has_executable_hooks(project_root) {
        return TrustStatus::NoExecutableHooks;
    }
    let key = normalize_workspace_key(project_root);
    let current_hash = hooks_file_sha256(project_root);
    let entries = load_entries(store_path);
    match entries.into_iter().find(|e| e.path == key) {
        None => TrustStatus::Untrusted,
        Some(entry) => {
            if entry.hooks_sha256 == current_hash {
                TrustStatus::Trusted
            } else {
                TrustStatus::HooksModified
            }
        }
    }
}

const TRUST_CACHE_TTL: Duration = Duration::from_secs(30);

fn trust_cache() -> &'static Mutex<HashMap<PathBuf, (Instant, TrustStatus)>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (Instant, TrustStatus)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn invalidate_trust_cache() {
    if let Ok(mut map) = trust_cache().lock() {
        map.clear();
    }
}

/// Evalúa el estado de confianza del workspace usando el registro por defecto de Cockpit.
pub fn check_workspace_trust(project_root: &Path) -> TrustStatus {
    check_workspace_trust_in(&default_trust_store_path(), project_root)
}

/// Versión con caché TTL (30 s) segura para rutas calientes de render UI (evita I/O de disco por frame).
/// Tras la primera evaluación, las renovaciones de TTL se ejecutan en segundo plano sin bloquear el hilo UI.
/// Se invalida de inmediato al aprobar o revocar confianza con `trust_workspace` / `untrust_workspace`.
pub fn check_workspace_trust_cached(project_root: &Path) -> TrustStatus {
    let now = Instant::now();
    let mut refresh_in_bg = false;
    if let Ok(mut map) = trust_cache().lock()
        && let Some((ts, status)) = map.get_mut(project_root)
    {
        let cached = status.clone();
        if now.saturating_duration_since(*ts) >= TRUST_CACHE_TTL {
            // Bump timestamp immediately so concurrent frames do not spawn duplicate refresh threads.
            *ts = now;
            refresh_in_bg = true;
        }
        drop(map);
        if refresh_in_bg {
            let root = project_root.to_path_buf();
            let _ = std::thread::Builder::new()
                .name("cockpit-trust-probe".into())
                .spawn(move || {
                    let fresh = check_workspace_trust(&root);
                    if let Ok(mut m) = trust_cache().lock() {
                        m.insert(root, (Instant::now(), fresh));
                    }
                });
        }
        return cached;
    }
    let status = check_workspace_trust(project_root);
    if let Ok(mut map) = trust_cache().lock() {
        if map.len() >= 64 && !map.contains_key(project_root) {
            map.clear();
        }
        map.insert(project_root.to_path_buf(), (now, status.clone()));
    }
    status
}

/// Comprueba si un proyecto tiene permiso para ejecutar comandos/webhooks de `.cockpit/hooks.json`.
pub fn is_workspace_trusted_for_execution(project_root: &Path) -> bool {
    if std::env::var("COCKPIT_TRUST_ALL").ok().as_deref() == Some("1") {
        return true;
    }
    check_workspace_trust(project_root).allows_execution()
}

/// Aprueba explícitamente el workspace actual y registra el SHA-256 actual de `.cockpit/hooks.json`.
pub fn trust_workspace_in(
    store_path: &Path,
    project_root: &Path,
) -> Result<TrustedWorkspaceEntry, String> {
    let key = normalize_workspace_key(project_root);
    let entry = TrustedWorkspaceEntry {
        path: key.clone(),
        hooks_sha256: hooks_file_sha256(project_root),
        trusted_at_utc: chrono::Utc::now().timestamp(),
    };
    let mut entries = load_entries(store_path);
    entries.retain(|e| e.path != key);
    entries.push(entry.clone());
    save_entries(store_path, &entries)?;
    invalidate_trust_cache();
    Ok(entry)
}

pub fn trust_workspace(project_root: &Path) -> Result<TrustedWorkspaceEntry, String> {
    trust_workspace_in(&default_trust_store_path(), project_root)
}

/// Revoca la confianza de un workspace.
pub fn untrust_workspace_in(store_path: &Path, project_root: &Path) -> Result<bool, String> {
    let key = normalize_workspace_key(project_root);
    let mut entries = load_entries(store_path);
    let before = entries.len();
    entries.retain(|e| e.path != key);
    if entries.len() != before {
        save_entries(store_path, &entries)?;
        invalidate_trust_cache();
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn untrust_workspace(project_root: &Path) -> Result<bool, String> {
    untrust_workspace_in(&default_trust_store_path(), project_root)
}

pub fn list_trusted_workspaces() -> Vec<TrustedWorkspaceEntry> {
    load_entries(&default_trust_store_path())
}
