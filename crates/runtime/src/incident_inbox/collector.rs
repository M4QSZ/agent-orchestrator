//! Each occurrence gets a random, single-use id. Only the enumerated fields
//! below cross the network, even if a local diagnostic contains arbitrary text.
mod suite;
use super::{ENDPOINT, client, random_hex};
use crate::diagnostics::{Category, Entry, humanize_entry};
use crate::skills::app_data_dir;
use crate::telemetry::{TelemetryEvent, sharing::TelemetryPrivacyConfig};
use crate::workspace_state::atomic_write_bytes;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Event {
    id: String,
    app: String,
    platform: String,
    version: String,
    code: String,
    area: String,
    line: u32,
    exit: Option<i32>,
    at: i64,
}

fn settings(base: &Path) -> Option<TelemetryPrivacyConfig> {
    fs::read(base.join("telemetry_privacy.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<TelemetryPrivacyConfig>(&b).ok())
}
fn consent(base: &Path) -> bool {
    settings(base).is_some_and(|c| c.consent_reviewed && c.share_crash_reports)
}

fn outbox(base: &Path) -> PathBuf {
    base.join("incident-outbox-v1")
}

fn write(
    base: &Path,
    area: &'static str,
    code: &'static str,
    line: u32,
    exit: Option<i32>,
) -> bool {
    if !consent(base) {
        return false;
    }
    let Ok(id) = random_hex::<16>() else {
        return false;
    };
    let file = outbox(base).join(format!("{id}.json"));
    let event = Event {
        id,
        app: "Cockpit".into(),
        platform: std::env::consts::OS.into(),
        version: env!("CARGO_PKG_VERSION").into(),
        code: code.into(),
        area: area.into(),
        line,
        exit,
        at: chrono::Utc::now().timestamp(),
    };
    let Ok(data) = serde_json::to_vec(&event) else {
        return false;
    };
    atomic_write_bytes(&file, &data).is_ok()
}

fn incident_io_tx() -> &'static std::sync::mpsc::SyncSender<(&'static str, &'static str, Option<i32>)> {
    static TX: std::sync::OnceLock<
        std::sync::mpsc::SyncSender<(&'static str, &'static str, Option<i32>)>,
    > = std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) =
            std::sync::mpsc::sync_channel::<(&'static str, &'static str, Option<i32>)>(256);
        let _ = std::thread::Builder::new()
            .name("cockpit-incident-io".into())
            .spawn(move || {
                let base = app_data_dir();
                while let Ok((area, code, exit)) = rx.recv() {
                    let _ = write(&base, area, code, 0, exit);
                }
            });
        tx
    })
}

pub(crate) fn capture(area: &'static str, code: &'static str, exit: Option<i32>) {
    if !cfg!(test) {
        // Non-blocking enqueue so UI/telemetry hot paths never block on NTFS disk I/O.
        let _ = incident_io_tx().try_send((area, code, exit));
    }
}

fn classify(e: &Entry) -> (&'static str, &'static str) {
    match e.category {
        Category::Permission => return ("agent", "permission"),
        Category::Delegation => return ("agent", "delegation"),
        Category::Supabase => return ("cloud", "supabase"),
        Category::Agent => {}
    }
    match humanize_entry(e).tag {
        "GitHub · Versiones" => ("github", "github_releases_404"),
        "GitHub · Permisos" => ("github", "github_auth"),
        "Computer Use · Ventana" => ("computer_use", "cua_window_id"),
        "Computer Use · Canal nativo" => ("computer_use", "cua_native_pipe"),
        "Computer Use · Conexión" => ("computer_use", "cua_disconnected"),
        "Computer Use · Captura" => ("computer_use", "cua_capture"),
        "Computer Use · Restricción" => ("computer_use", "cua_blocked"),
        "Computer Use · Sesión" => ("computer_use", "cua_session"),
        "Computer Use · API" => ("computer_use", "cua_api"),
        tag if tag.starts_with("Computer Use") => ("computer_use", "cua_other"),
        "Red / Conexión" | "Navegador · Conexión" => ("runtime", "network"),
        "Región / VPN" => ("agent", "region"),
        "Límite / Cuota" => ("agent", "quota"),
        "Sin créditos" => ("agent", "credits"),
        "Contexto lleno" => ("agent", "context"),
        "Sesión / Auth" | "403 / Bloqueo" => ("agent", "auth"),
        "Interrumpido" => ("agent", "interrupted"),
        "Sin respuesta" => ("agent", "no_response"),
        "Fallo CLI" => ("agent", "cli"),
        "Codex · Modelo" => ("agent", "model"),
        _ if e.tool.is_some() => ("mcp", "tool"),
        _ => ("agent", "agent"),
    }
}

pub(crate) fn diagnostic(e: &Entry) {
    let (area, code) = classify(e);
    capture(area, code, e.exit_code);
}

pub(crate) fn telemetry(ev: &TelemetryEvent) {
    match ev {
        TelemetryEvent::SessionCrash {
            component,
            exit_code,
            ..
        } if component != "ui_panic" => capture("runtime", "session_crash", Some(*exit_code)),
        TelemetryEvent::SilentFailure { .. } => capture("runtime", "silent", None),
        TelemetryEvent::VerticalWorkflow { ok: false, .. } => capture("runtime", "workflow", None),
        TelemetryEvent::LongRun { ok: false, .. } => capture("runtime", "long_run", None),
        TelemetryEvent::MobileTransport {
            failover_triggered: true,
            ..
        } => capture("remote", "mobile_transport", None),
        // The UI emits detailed diagnostics for failed external tools. Do not
        // count its parallel ToolRun performance sample as another occurrence.
        _ => {}
    }
}

pub fn pet_window_failed() {
    capture("pets", "pet_window", None);
}
pub fn update_failed() {
    capture("updater", "update", None);
}

pub fn panic_at(file: &str, line: u32) {
    if cfg!(test) {
        return;
    }
    let area = if file.contains("desktop_pet") {
        "pets"
    } else if file.contains("runtime") {
        "runtime"
    } else {
        "ui"
    };
    if write(&app_data_dir(), area, "panic", line, Some(101))
        && std::thread::current().name() == Some("main")
    {
        clean_shutdown();
    }
}

fn pending(base: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(outbox(base))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
}
pub(crate) fn revoke(base: &Path) {
    for p in pending(base) {
        let _ = fs::remove_file(p);
    }
    let _ = fs::remove_file(marker(base));
    let _ = fs::remove_file(base.join("suite-crash-cursor-v1"));
}

fn read_batch(base: &Path) -> (Vec<PathBuf>, Vec<Event>) {
    pending(base)
        .filter_map(|p| {
            let meta = p.symlink_metadata().ok()?;
            if !meta.is_file() || meta.len() > 1024 {
                return None;
            }
            let e: Event = serde_json::from_slice(&fs::read(&p).ok()?).ok()?;
            if !matches!(
                e.app.as_str(),
                "Cockpit" | "Cluster" | "Obliterate" | "Kepler" | "Tess"
            ) || p.file_stem()?.to_str()? != e.id
                || e.id.len() != 32
                || !e
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                || e.line > 10_000_000
                || !(0..=4_102_444_800).contains(&e.at)
                || !matches!(
                    e.area.as_str(),
                    "app"
                        | "runtime"
                        | "pets"
                        | "agent"
                        | "mcp"
                        | "github"
                        | "computer_use"
                        | "remote"
                        | "mobile"
                        | "updater"
                        | "ui"
                        | "cloud"
                        | "auth"
                        | "storage"
                        | "voice"
                        | "chat"
                )
                || !matches!(
                    e.code.as_str(),
                    "panic"
                        | "unexpected_exit"
                        | "session_crash"
                        | "pet_window"
                        | "agent"
                        | "permission"
                        | "delegation"
                        | "supabase"
                        | "github_releases_404"
                        | "github_auth"
                        | "cua_window_id"
                        | "cua_native_pipe"
                        | "cua_disconnected"
                        | "cua_capture"
                        | "cua_blocked"
                        | "cua_session"
                        | "cua_api"
                        | "cua_other"
                        | "context"
                        | "quota"
                        | "credits"
                        | "auth"
                        | "region"
                        | "interrupted"
                        | "tool"
                        | "network"
                        | "no_response"
                        | "cli"
                        | "silent"
                        | "mobile_transport"
                        | "workflow"
                        | "long_run"
                        | "report"
                        | "update"
                        | "pairing"
                        | "voice"
                        | "sync"
                        | "storage"
                        | "media"
                        | "webview"
                        | "ui"
                        | "transport"
                        | "database"
                        | "connection"
                        | "api"
                        | "model"
                        | "timeout"
                )
                || !matches!(
                    e.platform.as_str(),
                    "windows" | "macos" | "linux" | "ios" | "android" | "web" | "unknown"
                )
                || suite::version(&e.version).is_none()
            {
                return None;
            }
            Some((p, e))
        })
        .take(64)
        .unzip()
}

pub(crate) fn preview(base: &Path) -> serde_json::Value {
    let Some(cfg) = settings(base).filter(|c| c.share_crash_reports && c.consent_reviewed) else {
        return serde_json::json!([]);
    };
    let (_, mut batch) = read_batch(base);
    batch.retain(|e| {
        e.app == "Cockpit" || (cfg.suite_crash_since > 0 && e.at >= cfg.suite_crash_since)
    });
    serde_json::json!(batch)
}

fn flush(base: &Path, send: impl FnOnce(&[Event]) -> bool) -> usize {
    if !consent(base) {
        return 0;
    }
    let (paths, events) = read_batch(base);
    let Some(cfg) = settings(base) else { return 0 };
    if !cfg.share_crash_reports || !cfg.consent_reviewed {
        return 0;
    }
    if events
        .iter()
        .any(|e| e.app != "Cockpit" && (cfg.suite_crash_since <= 0 || e.at < cfg.suite_crash_since))
    {
        for (p, e) in paths.iter().zip(&events) {
            if e.app != "Cockpit" && (cfg.suite_crash_since <= 0 || e.at < cfg.suite_crash_since) {
                let _ = fs::remove_file(p);
            }
        }
        return 0;
    }
    if events.is_empty() || !send(&events) {
        return 0;
    }
    paths
        .into_iter()
        .filter(|p| fs::remove_file(p).is_ok())
        .count()
}

fn upload(events: &[Event]) -> bool {
    let Ok(bytes) = serde_json::to_vec(events) else {
        return false;
    };
    let Ok(reply) = client()
        .post(&format!("{ENDPOINT}/events"))
        .set("Content-Type", "application/json")
        .send_bytes(&bytes)
    else {
        return false;
    };
    reply.status() == 200
        && reply
            .into_string()
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v["accepted"].as_u64())
            == Some(events.len() as u64)
}

fn marker(base: &Path) -> PathBuf {
    base.join("cockpit-session-v1.running")
}
pub fn clean_shutdown() {
    let _ = fs::remove_file(marker(&app_data_dir()));
}

pub struct Session;
impl Drop for Session {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            clean_shutdown();
        }
    }
}

/// Only the primary UI process owns the marker. A missing clean shutdown can
/// also be power loss or a forced quit, so it is never labelled a proven panic.
pub fn start() -> Session {
    let base = app_data_dir();
    if consent(&base) {
        if marker(&base).is_file() {
            write(&base, "app", "unexpected_exit", 0, None);
        }
        let _ = atomic_write_bytes(&marker(&base), b"1");
    } else if !base.join("telemetry_privacy.json").exists() {
        clean_shutdown();
    }
    let _ = std::thread::Builder::new()
        .name("cockpit-inbox".into())
        .spawn(move || {
            let mut last_scan = None;
            loop {
                if last_scan
                    .is_none_or(|t: std::time::Instant| t.elapsed() >= Duration::from_secs(60))
                {
                    suite::collect(&base);
                    last_scan = Some(std::time::Instant::now());
                }
                let sent = flush(&base, upload);
                std::thread::sleep(Duration::from_secs(if sent == 64 { 1 } else { 15 }));
            }
        });
    Session
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_duplicates_retries_and_revocation() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        assert!(!write(dir, "runtime", "panic", 123, None));
        let cfg = TelemetryPrivacyConfig {
            consent_reviewed: true,
            share_crash_reports: true,
            ..Default::default()
        };
        crate::telemetry::sharing::save_privacy_config_in(dir, &cfg).unwrap();
        for _ in 0..70 {
            assert!(write(dir, "runtime", "panic", 123, None));
        }
        let mut invalid = preview(dir)[0].clone();
        invalid["code"] = serde_json::json!("private");
        let id = "a".repeat(32);
        invalid["id"] = serde_json::json!(id);
        let invalid_file = outbox(dir).join(format!("{id}.json"));
        fs::write(&invalid_file, invalid.to_string()).unwrap();
        assert_eq!(preview(dir).as_array().unwrap().len(), 64);
        assert!(!preview(dir).to_string().contains("private"));
        fs::remove_file(invalid_file).unwrap();
        assert_eq!(flush(dir, |_| false), 0);
        assert_eq!(pending(dir).count(), 70);
        assert_eq!(
            flush(dir, |batch| {
                assert_ne!(batch[0].id, batch[1].id);
                true
            }),
            64
        );
        assert_eq!(pending(dir).count(), 6);
        let off = TelemetryPrivacyConfig {
            share_crash_reports: false,
            ..cfg
        };
        crate::telemetry::sharing::save_privacy_config_in(dir, &off).unwrap();
        assert_eq!(flush(dir, |_| panic!("opted out")), 0);
        assert_eq!(pending(dir).count(), 0);
    }
    #[test]
    fn no_text_is_ever_copied_from_diagnostics() {
        let e = Entry {
            category: Category::Agent,
            tool: Some("cua_repl/js".into()),
            message: "Computer Use native pipe is unavailable: private".into(),
            timestamp: "".into(),
            engine: "secret".into(),
            model: "private".into(),
            mode: "private".into(),
            project: "/private".into(),
            arguments: Some("private".into()),
            turn_prompt: "private".into(),
            exit_code: None,
            raw_tail: vec!["private".into()],
        };
        let (area, code) = classify(&e);
        assert_eq!((area, code), ("computer_use", "cua_native_pipe"));
        let temp = tempfile::tempdir().unwrap();
        let cfg = TelemetryPrivacyConfig {
            consent_reviewed: true,
            share_crash_reports: true,
            ..Default::default()
        };
        crate::telemetry::sharing::save_privacy_config_in(temp.path(), &cfg).unwrap();
        assert!(write(temp.path(), area, code, 0, e.exit_code));
        assert_eq!(
            flush(temp.path(), |events| {
                let payload = serde_json::to_string(events).unwrap();
                assert!(!payload.contains("private") && !payload.contains("secret"));
                true
            }),
            1
        );
    }
}
