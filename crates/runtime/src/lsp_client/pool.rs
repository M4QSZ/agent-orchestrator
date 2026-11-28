//! Pool global de sesiones LSP con recolector automático por inactividad.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};

use super::language::{LspLanguage, resolve_server_command};
use super::session::LspSession;

const DEFAULT_IDLE_KILL_SECS: u64 = 180;

pub(super) type PoolKey = (LspLanguage, PathBuf);

pub(super) struct LspPool {
    pub(super) sessions: HashMap<PoolKey, LspSession>,
    reaper_started: bool,
}

pub(super) fn pool() -> &'static Arc<Mutex<LspPool>> {
    static POOL: OnceLock<Arc<Mutex<LspPool>>> = OnceLock::new();
    POOL.get_or_init(|| {
        Arc::new(Mutex::new(LspPool {
            sessions: HashMap::new(),
            reaper_started: false,
        }))
    })
}

pub(super) fn idle_kill_duration() -> Duration {
    let secs = std::env::var("COCKPIT_LSP_IDLE_SECS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(DEFAULT_IDLE_KILL_SECS)
        .clamp(30, 1800);
    Duration::from_secs(secs)
}

pub(super) fn ensure_reaper_started(guard: &mut LspPool) {
    if guard.reaper_started {
        return;
    }
    guard.reaper_started = true;
    let pool_bg = Arc::clone(pool());
    let _ = std::thread::Builder::new()
        .name("cockpit-lsp-reaper".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            let ttl = idle_kill_duration();
            let expired: Vec<LspSession> = {
                let mut p = pool_bg.lock().unwrap();
                let keys: Vec<PoolKey> = p
                    .sessions
                    .iter()
                    .filter(|(_, s)| s.last_used.elapsed() >= ttl)
                    .map(|(k, _)| k.clone())
                    .collect();
                keys.into_iter()
                    .filter_map(|k| p.sessions.remove(&k))
                    .collect()
            };
            for s in expired {
                s.shutdown();
            }
        });
}

/// Devuelve un informe JSON con sesiones activas, tiempo de expiración y servidores instalados.
pub fn status_report() -> Value {
    let p = pool().lock().unwrap();
    let active: Vec<Value> = p
        .sessions
        .values()
        .map(|s| {
            json!({
                "language": s.lang.name(),
                "server": s.server_bin,
                "root": s.root.display().to_string(),
                "idle_secs": s.last_used.elapsed().as_secs(),
                "open_files": s.opened.len(),
            })
        })
        .collect();
    let available = json!({
        "luau": resolve_server_command(LspLanguage::Luau).map(|(p, _)| p.display().to_string()),
        "python": resolve_server_command(LspLanguage::Python).map(|(p, _)| p.display().to_string()),
        "typescript": resolve_server_command(LspLanguage::TypeScript).map(|(p, _)| p.display().to_string()),
        "rust": resolve_server_command(LspLanguage::Rust).map(|(p, _)| p.display().to_string()),
        "swift": resolve_server_command(LspLanguage::Swift).map(|(p, _)| p.display().to_string()),
        "kotlin": resolve_server_command(LspLanguage::Kotlin).map(|(p, _)| p.display().to_string()),
        "go": resolve_server_command(LspLanguage::Go).map(|(p, _)| p.display().to_string()),
        "cpp": resolve_server_command(LspLanguage::Cpp).map(|(p, _)| p.display().to_string()),
        "csharp": resolve_server_command(LspLanguage::CSharp).map(|(p, _)| p.display().to_string()),
    });
    json!({
        "idle_kill_secs": idle_kill_duration().as_secs(),
        "active_sessions": active,
        "available_servers": available,
    })
}

/// Detiene todas las sesiones LSP abiertas y devuelve cuántas se cerraron.
pub fn shutdown_all() -> usize {
    let sessions: Vec<LspSession> = {
        let mut p = pool().lock().unwrap();
        p.sessions.drain().map(|(_, s)| s).collect()
    };
    let count = sessions.len();
    for s in sessions {
        s.shutdown();
    }
    count
}
