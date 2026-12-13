//! Telemetría y reporte de fallos 100% transparentes, opcionales (opt-in estricto) y ultracompactos.
//!
//! Principios de diseño (v2 · Rollup Diario + Solo Deltas):
//! - **Apagados por defecto** (`share_crash_reports = false`, `share_usage_metrics = false`).
//! - **Desvinculados de la cuenta:** los envíos a Supabase usan únicamente la Publishable Key
//!   anónima (`apikey`), **nunca** el JWT de sesión del usuario, y un `install_hash` SHA-256
//!   truncado a 16 hex (8 bytes binarios en BD) derivado de un UUID local aleatorio.
//! - **Whitelist estricta estructural:** resulta imposible filtrar prompts, respuestas, código,
//!   diffs, rutas de disco, nombres de repositorios, correos o claves API.
//! - **Mínimo almacenamiento (~300× menos en BD):**
//!   - Envía **solo deltas nuevos** desde `last_sent_at` / `last_sent_usage` (nunca reenvía historial).
//!   - Codifica funciones en bitmask `fm` (4 bytes), claves cortas, tuplas posicionales y omite ceros/vacíos.
//!   - Una tabla 0-filas `telemetry_ingest` (trigger privado `BEFORE INSERT -> NULL`) agrega atómicamente en rollups diarios.
//! - **WYSIWYG:** `preview_json()` serializa exactamente el mismo payload que sube `upload_if_due()`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use chrono::TimeZone;
use orchestrator_core::AgentId;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::accounts::{self, PersistedModelUsage};
use crate::cloud_session;
use crate::diagnostics::{self, FailureKind};
use crate::http_client::{HttpRequest, send as http_send};
use crate::resource_guard;
use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

use super::types::TelemetryEvent;

const PRIVACY_FILE: &str = "telemetry_privacy.json";
const UPLOAD_INTERVAL_SECS: i64 = 24 * 3600;
const CRASH_UPLOAD_INTERVAL_SECS: i64 = 15 * 60;
const SCHEMA_VERSION: u8 = 2;

/// Instantánea compacta de totales ya enviados por modelo para calcular solo el delta nuevo.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsageWatermark {
    #[serde(rename = "i", default)]
    pub input: u64,
    #[serde(rename = "o", default)]
    pub output: u64,
    #[serde(rename = "c", default)]
    pub cache: u64,
    #[serde(rename = "n", default)]
    pub turns: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TelemetryPrivacyConfig {
    #[serde(default)]
    pub consent_reviewed: bool,
    #[serde(default)]
    pub share_crash_reports: bool,
    #[serde(default)]
    pub suite_crash_since: i64,
    #[serde(default)]
    pub share_usage_metrics: bool,
    #[serde(default = "new_install_id")]
    pub install_id: String,
    #[serde(default)]
    pub last_sent_at: i64,
    /// Totales de tokens/turnos por modelo ya reportados para enviar solo deltas nuevos.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub last_sent_usage: HashMap<String, UsageWatermark>,
}

impl Default for TelemetryPrivacyConfig {
    fn default() -> Self {
        Self {
            consent_reviewed: false,
            share_crash_reports: false,
            suite_crash_since: 0,
            share_usage_metrics: false,
            install_id: new_install_id(),
            last_sent_at: 0,
            last_sent_usage: HashMap::new(),
        }
    }
}

fn new_install_id() -> String {
    AgentId::new().to_string()
}

fn privacy_path_in(base: &Path) -> PathBuf {
    base.join(PRIVACY_FILE)
}

pub fn load_privacy_config() -> TelemetryPrivacyConfig {
    load_privacy_config_in(&app_data_dir())
}

pub fn load_privacy_config_in(base: &Path) -> TelemetryPrivacyConfig {
    let path = privacy_path_in(base);
    if let Ok(raw) = std::fs::read_to_string(&path)
        && let Ok(mut cfg) = serde_json::from_str::<TelemetryPrivacyConfig>(&raw)
    {
        if cfg.install_id.trim().len() < 8 {
            cfg.install_id = new_install_id();
        }
        return cfg;
    }
    let fresh = TelemetryPrivacyConfig::default();
    let _ = save_privacy_config_in(base, &fresh);
    fresh
}

pub fn save_privacy_config(cfg: &TelemetryPrivacyConfig) -> Result<(), String> {
    save_privacy_config_in(&app_data_dir(), cfg)
}

pub fn save_privacy_config_in(base: &Path, cfg: &TelemetryPrivacyConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    atomic_write_bytes(&privacy_path_in(base), &bytes)?;
    if !cfg.share_crash_reports || !cfg.consent_reviewed {
        crate::incident_inbox::revoke(base);
    }
    Ok(())
}

/// Hash unidireccional compacto de 16 caracteres hex (8 bytes binarios en Postgres, nunca reversible).
pub fn install_hash(install_id: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"cockpit-install-v2:");
    h.update(install_id.as_bytes());
    let digest = h.finalize();
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

fn compact_os_tag() -> &'static str {
    match std::env::consts::OS {
        "windows" => "win",
        "linux" => "lin",
        "macos" => "mac",
        "android" => "and",
        "ios" => "ios",
        _ => "oth",
    }
}

fn compact_arch_tag() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "x86",
        "arm" => "arm",
        _ => "oth",
    }
}

fn ram_bucket_gb() -> u16 {
    let (_, ram) = resource_guard::current_ram_gb();
    match ram {
        r if r <= 5.0 => 4,
        r if r <= 10.0 => 8,
        r if r <= 18.0 => 16,
        r if r <= 26.0 => 24,
        r if r <= 40.0 => 32,
        r if r <= 80.0 => 64,
        _ => 128,
    }
}

/// Codifica banderas de uso en un bitmask de 4 bytes (vs ~150 bytes en `text[]`).
/// Debe coincidir con `public.ingest_cockpit_telemetry` en la migración v2.
pub fn encode_feature_mask(features_used: &[String]) -> u32 {
    let mut mask: u32 = 0;
    for tag in features_used {
        match tag.as_str() {
            "modo_simple" => mask |= 1 << 0,
            "modo_programador" => mask |= 1 << 1,
            "modo_auto" => mask |= 1 << 2,
            "relay_4g" => mask |= 1 << 3,
            "acceso_remoto" => mask |= 1 << 4,
            "multi_equipo" => mask |= 1 << 5,
            "sesion_cockpit" => mask |= 1 << 6,
            "roblox_explorer" => mask |= 1 << 7,
            "worktrees" => mask |= 1 << 8,
            _ => {}
        }
    }
    mask
}

fn safe_short_tag(raw: &str, max_len: usize) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | ':' | ' '))
        .take(max_len)
        .collect::<String>()
        .trim()
        .to_string()
}

fn failure_kind_tag(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::Quota => "quota",
        FailureKind::Credits => "credits",
        FailureKind::Context => "context",
        FailureKind::Region => "region",
        FailureKind::Access => "access",
        FailureKind::Interrupted => "interrupted",
        FailureKind::Other => "other",
    }
}

fn category_tag(cat: diagnostics::Category) -> &'static str {
    match cat {
        diagnostics::Category::Delegation => "delegation",
        diagnostics::Category::Supabase => "supabase",
        diagnostics::Category::Permission => "permission",
        diagnostics::Category::Agent => "agent",
    }
}

/// Parsea `diagnostics::Entry.timestamp` (`"%Y-%m-%d %H:%M:%S"` local o RFC3339) a Unix UTC.
fn parse_diag_timestamp_utc(ts: &str) -> Option<i64> {
    let trimmed = ts.trim();
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.timestamp());
    }
    let naive = chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S").ok()?;
    match chrono::Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(dt) => Some(dt.timestamp()),
        chrono::LocalResult::Ambiguous(dt, _) => Some(dt.timestamp()),
        chrono::LocalResult::None => Some(naive.and_utc().timestamp()),
    }
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

/// Tupla posicional compacta para deltas de tokens por modelo:
/// `(engine, model_id, delta_in, delta_out, delta_cache, delta_turns, avg_ttft_ms, avg_cache_hit_pct)`.
pub type ModelDeltaTuple = (String, String, u64, u64, u64, u32, u64, u8);

/// Tupla posicional compacta para salud de herramientas MCP:
/// `(tool, ok, fail, avg_ms)`.
pub type ToolDeltaTuple = (String, u32, u32, u64);

/// Tupla posicional compacta para ahorro de tokens:
/// `(source, est_tokens_saved, events)`.
pub type SavingDeltaTuple = (String, u64, u32);

/// Tupla posicional compacta para fallos/crashes nuevos:
/// `(engine, category, failure_kind, exit_code, occurrences)`.
pub type CrashDeltaTuple = (String, String, String, Option<i32>, u32);

/// Paquete v2 ultracompacto (solo deltas nuevos desde `last_sent_at`, ~200–500 bytes).
/// Se serializa idénticamente para «Ver JSON exacto» y para `POST /rest/v1/rpc/ingest_cockpit_telemetry`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CompactTelemetryPayload {
    pub v: u8,
    pub ih: String,
    pub av: String,
    pub os: String,
    pub ar: String,
    pub ram: u16,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub fm: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub jk: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mt: Vec<ModelDeltaTuple>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub th: Vec<ToolDeltaTuple>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ts: Vec<SavingDeltaTuple>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cr: Vec<CrashDeltaTuple>,
}

impl CompactTelemetryPayload {
    /// Indica si hay al menos una señal nueva útil que enviar.
    pub fn has_signal(&self) -> bool {
        self.fm > 0
            || self.jk > 0
            || !self.mt.is_empty()
            || !self.th.is_empty()
            || !self.ts.is_empty()
            || !self.cr.is_empty()
    }

    /// Indica si contiene deltas de actividad/fallos (más allá de solo banderas de modo).
    pub fn has_activity_delta(&self) -> bool {
        self.jk > 0
            || !self.mt.is_empty()
            || !self.th.is_empty()
            || !self.ts.is_empty()
            || !self.cr.is_empty()
    }

    pub fn compact_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryUploadResult {
    pub crashes_sent: usize,
    pub usage_sent: bool,
    pub bytes_sent: usize,
    pub skipped_empty: bool,
}

fn delta_u64(cur: u64, prev: u64) -> u64 {
    if cur >= prev { cur - prev } else { cur }
}

fn delta_u32(cur: u32, prev: u32) -> u32 {
    if cur >= prev { cur - prev } else { cur }
}

/// Construye el paquete v2 estrictamente sanitizado y **solo con deltas nuevos** desde `cfg.last_sent_at`.
pub fn build_payload_from_data(
    cfg: &TelemetryPrivacyConfig,
    diag_entries: &[diagnostics::Entry],
    tel_events: &[TelemetryEvent],
    usage_stats: &HashMap<String, PersistedModelUsage>,
    features_used: &[String],
) -> Option<CompactTelemetryPayload> {
    if !cfg.share_crash_reports && !cfg.share_usage_metrics {
        return None;
    }

    let since_ts = cfg.last_sent_at;
    let ihash = install_hash(&cfg.install_id);
    let app_version = env!("CARGO_PKG_VERSION").chars().take(24).collect::<String>();
    let os = compact_os_tag().to_string();
    let ar = compact_arch_tag().to_string();
    let ram = ram_bucket_gb();

    // Filtrar solo eventos posteriores al último envío (evita duplicados y bloat en BD)
    let fresh_events: Vec<&TelemetryEvent> = tel_events
        .iter()
        .filter(|ev| since_ts <= 0 || ev.ts_utc() > since_ts)
        .collect();

    let cr: Vec<CrashDeltaTuple> = if cfg.share_crash_reports {
        let mut grouped: HashMap<(String, String, String, Option<i32>), u32> = HashMap::new();
        for entry in diag_entries {
            if since_ts > 0
                && let Some(entry_ts) = parse_diag_timestamp_utc(&entry.timestamp)
                && entry_ts <= since_ts
            {
                continue;
            }
            let low = entry.message.to_ascii_lowercase();
            let fk = if low.contains("watchdog") {
                "watchdog".to_string()
            } else if low.contains("timeout") || low.contains("timed out") {
                "timeout".to_string()
            } else if low.contains("mcp") {
                "mcp_error".to_string()
            } else {
                failure_kind_tag(diagnostics::classify_failure(&entry.message)).to_string()
            };
            let eng = safe_short_tag(&entry.engine, 24);
            let key = (
                if eng.is_empty() { "unknown".into() } else { eng },
                category_tag(entry.category).to_string(),
                if fk.is_empty() { "other".into() } else { fk },
                entry.exit_code,
            );
            *grouped.entry(key).or_insert(0) += 1;
        }
        for ev in &fresh_events {
            match ev {
                TelemetryEvent::SessionCrash {
                    component,
                    exit_code,
                    ..
                } => {
                    let comp = safe_short_tag(component, 32);
                    let key = (
                        "cockpit".to_string(),
                        "crash".to_string(),
                        if comp.is_empty() { "session".into() } else { comp },
                        Some(*exit_code),
                    );
                    *grouped.entry(key).or_insert(0) += 1;
                }
                TelemetryEvent::SilentFailure {
                    component, engine, ..
                } => {
                    let eng = safe_short_tag(engine, 24);
                    let comp = safe_short_tag(component, 32);
                    let key = (
                        if eng.is_empty() { "unknown".into() } else { eng },
                        "silent_failure".to_string(),
                        if comp.is_empty() { "internal".into() } else { comp },
                        None,
                    );
                    *grouped.entry(key).or_insert(0) += 1;
                }
                TelemetryEvent::LongRun {
                    action, ok: false, ..
                } if action == "watchdog" || action == "abort" => {
                    let key = (
                        "cockpit".to_string(),
                        "long_run".to_string(),
                        safe_short_tag(action, 32),
                        None,
                    );
                    *grouped.entry(key).or_insert(0) += 1;
                }
                _ => {}
            }
        }
        let mut rows: Vec<CrashDeltaTuple> = grouped
            .into_iter()
            .map(|((eng, cat, fk, ec), occ)| (eng, cat, fk, ec, occ.min(10_000)))
            .collect();
        rows.sort_by(|a, b| b.4.cmp(&a.4).then_with(|| a.2.cmp(&b.2)));
        rows.truncate(10);
        rows
    } else {
        Vec::new()
    };

    let (fm, jk, th, ts, mt) = if cfg.share_usage_metrics {
        let mut tools_acc: HashMap<String, (u32, u32, u64, u32)> = HashMap::new();
        let mut savings_acc: HashMap<String, (u64, u32)> = HashMap::new();
        let mut ttft_acc: HashMap<String, (u64, f32, u32)> = HashMap::new();
        let mut ui_jank_slow_frames: u32 = 0;

        for ev in &fresh_events {
            match ev {
                TelemetryEvent::ToolRun {
                    tool,
                    ok,
                    latency_ms,
                    ..
                } => {
                    let name = safe_short_tag(tool, 48);
                    if !name.is_empty() {
                        let e = tools_acc.entry(name).or_default();
                        if *ok { e.0 += 1; } else { e.1 += 1; }
                        e.2 = e.2.saturating_add(*latency_ms);
                        e.3 += 1;
                    }
                }
                TelemetryEvent::TokenSaving {
                    source,
                    est_tokens_saved,
                    ..
                } => {
                    let src = safe_short_tag(source, 32);
                    if !src.is_empty() {
                        let e = savings_acc.entry(src).or_default();
                        e.0 = e.0.saturating_add(*est_tokens_saved);
                        e.1 += 1;
                    }
                }
                TelemetryEvent::TurnTiming {
                    model_key,
                    ttft_ms,
                    cache_hit_ratio_pct,
                    ..
                } => {
                    let mk = safe_short_tag(model_key, 64);
                    if !mk.is_empty() {
                        let e = ttft_acc.entry(mk).or_default();
                        e.0 = e.0.saturating_add(*ttft_ms);
                        e.1 += *cache_hit_ratio_pct;
                        e.2 += 1;
                    }
                }
                TelemetryEvent::UiJank { slow_frames, .. } => {
                    ui_jank_slow_frames = ui_jank_slow_frames.saturating_add(*slow_frames);
                }
                _ => {}
            }
        }

        let mut tools_health: Vec<ToolDeltaTuple> = tools_acc
            .into_iter()
            .map(|(tool, (ok, fail, sum_ms, n))| {
                (tool, ok, fail, if n > 0 { sum_ms / n as u64 } else { 0 })
            })
            .collect();
        tools_health.sort_by(|a, b| (b.1 + b.2).cmp(&(a.1 + a.2)));
        tools_health.truncate(10);

        let mut tokens_saved: Vec<SavingDeltaTuple> = savings_acc
            .into_iter()
            .map(|(source, (est, events))| (source, est, events))
            .collect();
        tokens_saved.sort_by(|a, b| b.1.cmp(&a.1));
        tokens_saved.truncate(8);

        let mut model_tokens: Vec<ModelDeltaTuple> = usage_stats
            .iter()
            .filter_map(|(raw_key, stat)| {
                let prev = cfg.last_sent_usage.get(raw_key);
                let (d_in, d_out, d_cache, d_turns) = match prev {
                    Some(p) => (
                        delta_u64(stat.input, p.input),
                        delta_u64(stat.output, p.output),
                        delta_u64(stat.cache, p.cache),
                        delta_u32(stat.turns, p.turns),
                    ),
                    None => (stat.input, stat.output, stat.cache, stat.turns),
                };
                if d_in == 0 && d_out == 0 && d_turns == 0 {
                    return None;
                }
                let (engine, model_id) = raw_key
                    .split_once('·')
                    .or_else(|| raw_key.split_once(':'))
                    .map(|(e, m)| (safe_short_tag(e, 24), safe_short_tag(m, 64)))
                    .unwrap_or_else(|| ("unknown".into(), safe_short_tag(raw_key, 64)));
                let timing = ttft_acc.get(&safe_short_tag(raw_key, 64));
                let (avg_ttft_ms, avg_cache_hit_pct) = match timing {
                    Some((sum_t, sum_c, n)) if *n > 0 => (
                        *sum_t / *n as u64,
                        (sum_c / *n as f32).round().clamp(0.0, 100.0) as u8,
                    ),
                    _ => {
                        let denom = d_in.saturating_add(d_cache);
                        let pct = if denom > 0 {
                            ((d_cache as f64 / denom as f64) * 100.0)
                                .round()
                                .clamp(0.0, 100.0) as u8
                        } else {
                            0
                        };
                        (0, pct)
                    }
                };
                Some((
                    if engine.is_empty() { "unknown".into() } else { engine },
                    if model_id.is_empty() { "unknown".into() } else { model_id },
                    d_in,
                    d_out,
                    d_cache,
                    d_turns,
                    avg_ttft_ms,
                    avg_cache_hit_pct,
                ))
            })
            .collect();
        model_tokens.sort_by(|a, b| (b.2 + b.3).cmp(&(a.2 + a.3)));
        model_tokens.truncate(10);

        (
            encode_feature_mask(features_used),
            ui_jank_slow_frames,
            tools_health,
            tokens_saved,
            model_tokens,
        )
    } else {
        (0, 0, Vec::new(), Vec::new(), Vec::new())
    };

    let payload = CompactTelemetryPayload {
        v: SCHEMA_VERSION,
        ih: ihash,
        av: app_version,
        os,
        ar,
        ram,
        fm,
        jk,
        mt,
        th,
        ts,
        cr,
    };
    if payload.has_signal() {
        Some(payload)
    } else {
        None
    }
}

fn load_inputs_and_build(
    cfg: &TelemetryPrivacyConfig,
    features_used: &[String],
) -> (Option<CompactTelemetryPayload>, HashMap<String, PersistedModelUsage>) {
    let diags = if cfg.share_crash_reports {
        diagnostics::load_recent(200)
    } else {
        Vec::new()
    };
    let events = if cfg.share_crash_reports || cfg.share_usage_metrics {
        super::load_events()
    } else {
        Vec::new()
    };
    let usage_stats = if cfg.share_usage_metrics {
        accounts::load_usage_stats()
    } else {
        HashMap::new()
    };
    let payload = build_payload_from_data(cfg, &diags, &events, &usage_stats, features_used);
    (payload, usage_stats)
}

pub fn build_preview(
    cfg: &TelemetryPrivacyConfig,
    features_used: &[String],
) -> Option<CompactTelemetryPayload> {
    load_inputs_and_build(cfg, features_used).0
}

/// Preview both independent requests. The background sender can drain the queue at any time.
pub fn preview_json(cfg: &TelemetryPrivacyConfig, features_used: &[String]) -> String {
    let compact = build_preview(cfg, features_used);
    if cfg.share_crash_reports && cfg.consent_reviewed {
        return serde_json::to_string_pretty(&serde_json::json!({
            "ingest_cockpit_telemetry": compact,
            "cockpit_inbox_pending": crate::incident_inbox::preview(&app_data_dir()),
        })).unwrap_or_else(|_| "{}".into());
    }
    compact.and_then(|p| serde_json::to_string_pretty(&p).ok()).unwrap_or_else(|| "{}".into())
}

/// Tamaño exacto en bytes del payload compacto minificado (0 si está apagado o sin cambios nuevos).
pub fn payload_size_bytes(cfg: &TelemetryPrivacyConfig, features_used: &[String]) -> usize {
    build_preview(cfg, features_used)
        .map(|p| p.compact_json().len())
        .unwrap_or(0)
}

fn snapshot_usage_watermarks(
    usage_stats: &HashMap<String, PersistedModelUsage>,
) -> HashMap<String, UsageWatermark> {
    usage_stats
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                UsageWatermark {
                    input: v.input,
                    output: v.output,
                    cache: v.cache,
                    turns: v.turns,
                },
            )
        })
        .collect()
}

fn post_compact_ingest(
    cfg: &cloud_session::SupabaseConfig,
    payload: &CompactTelemetryPayload,
) -> Result<usize, String> {
    let url = format!("{}/rest/v1/telemetry_ingest", cfg.normalized_url());
    let body = serde_json::to_string(&serde_json::json!({ "payload": payload }))
        .map_err(|e| e.to_string())?;
    let bytes = body.len();
    // Intencionalmente SIN Authorization Bearer de usuario: desvinculado de cualquier cuenta.
    let headers = [
        ("apikey", cfg.publishable_key.as_str()),
        ("Prefer", "return=minimal"),
    ];
    let req = HttpRequest {
        method: "POST",
        url: &url,
        headers: &headers,
        body: Some(body.as_bytes()),
        content_type: Some("application/json"),
        timeout_secs: 10,
        connect_timeout_secs: 4,
        max_bytes: 8 * 1024,
        allow_http: url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:"),
        proxy: None,
    };
    let resp = http_send(&req)?;
    if !(200..300).contains(&resp.status) {
        return Err(format!(
            "Supabase telemetry_ingest HTTP {}: {}",
            resp.status,
            resp.text_lossy()
        ));
    }
    Ok(bytes)
}

/// Sube deltas compactos anónimos a Supabase únicamente si el usuario activó los toggles
/// y existen señales nuevas desde el último envío (0 filas crudas; rollup diario en Postgres).
pub fn upload_if_due(features_used: &[String], force: bool) -> Result<TelemetryUploadResult, String> {
    let mut priv_cfg = load_privacy_config();
    if !priv_cfg.share_crash_reports && !priv_cfg.share_usage_metrics {
        return Ok(TelemetryUploadResult {
            crashes_sent: 0,
            usage_sent: false,
            bytes_sent: 0,
            skipped_empty: true,
        });
    }
    let now = chrono::Utc::now().timestamp();
    let elapsed = now.saturating_sub(priv_cfg.last_sent_at);
    let min_interval = if priv_cfg.share_crash_reports {
        CRASH_UPLOAD_INTERVAL_SECS
    } else {
        UPLOAD_INTERVAL_SECS
    };
    if !force && elapsed < min_interval {
        return Ok(TelemetryUploadResult {
            crashes_sent: 0,
            usage_sent: false,
            bytes_sent: 0,
            skipped_empty: true,
        });
    }
    let sb = cloud_session::load_supabase_config();
    if !sb.is_configured() {
        if force {
            return Err("Configura tu proyecto Supabase (URL + Publishable Key) antes de enviar.".into());
        }
        return Ok(TelemetryUploadResult {
            crashes_sent: 0,
            usage_sent: false,
            bytes_sent: 0,
            skipped_empty: true,
        });
    }

    let (maybe_payload, usage_stats) = load_inputs_and_build(&priv_cfg, features_used);
    let Some(payload) = maybe_payload else {
        return Ok(TelemetryUploadResult {
            crashes_sent: 0,
            usage_sent: false,
            bytes_sent: 0,
            skipped_empty: true,
        });
    };

    // Si todavía no pasan 24h desde el último envío y no hay crashes nuevos, omitimos el envío
    // para que las métricas de uso sigan saliendo 1 vez/día mientras los crashes llegan en ~15 min.
    if !force && elapsed < UPLOAD_INTERVAL_SECS && payload.cr.is_empty() {
        return Ok(TelemetryUploadResult {
            crashes_sent: 0,
            usage_sent: false,
            bytes_sent: 0,
            skipped_empty: true,
        });
    }

    // Si solo crashes está activado y no hay crashes nuevos, o si ya enviamos antes y no hay
    // ningún delta de actividad en modo automático, evitamos gasto innecesario de red/BD.
    if !force && priv_cfg.last_sent_at > 0 && !payload.has_activity_delta() && !priv_cfg.share_usage_metrics {
        return Ok(TelemetryUploadResult {
            crashes_sent: 0,
            usage_sent: false,
            bytes_sent: 0,
            skipped_empty: true,
        });
    }

    let crashes_sent = payload.cr.len();
    let usage_sent = priv_cfg.share_usage_metrics && (payload.fm > 0 || payload.jk > 0 || !payload.mt.is_empty() || !payload.th.is_empty() || !payload.ts.is_empty());
    let bytes_sent = post_compact_ingest(&sb, &payload)?;

    priv_cfg.last_sent_at = now;
    if priv_cfg.share_usage_metrics {
        priv_cfg.last_sent_usage = snapshot_usage_watermarks(&usage_stats);
    }
    let _ = save_privacy_config(&priv_cfg);
    Ok(TelemetryUploadResult {
        crashes_sent,
        usage_sent,
        bytes_sent,
        skipped_empty: false,
    })
}

/// Solicitud sanitizada de reporte directo de bug desde el modal `Ctrl+Shift+E` -> `public.bug_reports`.
#[derive(Debug, Clone, Default)]
pub struct UserBugReportRequest {
    pub reporter_note: String,
    pub summary: String,
    pub report_text: String,
    pub crash_log: Option<String>,
    pub engine: String,
    pub model: String,
    pub category: String,
}

fn clip_str(raw: &str, max_chars: usize) -> String {
    raw.trim().chars().take(max_chars).collect()
}

/// Construye el JSON redactado de secretos listo para `POST /rest/v1/bug_reports`.
pub fn build_bug_report_body(
    req: &UserBugReportRequest,
    install_id: &str,
) -> Result<serde_json::Value, String> {
    let note = clip_str(&diagnostics::redact_secrets(&req.reporter_note), 2_000);
    let summary = clip_str(&diagnostics::redact_secrets(&req.summary), 240);
    let report = clip_str(&diagnostics::redact_secrets(&req.report_text), 24_000);
    let crash = req
        .crash_log
        .as_deref()
        .map(|s| clip_str(&diagnostics::redact_secrets(s), 8_000))
        .unwrap_or_default();
    if note.is_empty() && report.is_empty() && crash.is_empty() {
        return Err("Escribe una breve nota o selecciona un error antes de enviar.".into());
    }
    let effective_summary = if !summary.is_empty() {
        summary
    } else if !note.is_empty() {
        clip_str(&note, 180)
    } else {
        "Reporte de error desde Cockpit".into()
    };
    let cat = safe_short_tag(&req.category, 32);
    let category = if cat.is_empty() {
        "user".to_string()
    } else {
        cat
    };
    Ok(serde_json::json!({
        "install_hash": install_hash(install_id),
        "app_version": env!("CARGO_PKG_VERSION").chars().take(24).collect::<String>(),
        "os": compact_os_tag(),
        "arch": compact_arch_tag(),
        "engine": safe_short_tag(&req.engine, 32),
        "model": safe_short_tag(&req.model, 80),
        "category": category,
        "reporter_note": note,
        "summary": effective_summary,
        "report_text": report,
        "crash_log": crash,
        "status": "open",
    }))
}

/// Envía un reporte de bug redactado directamente a `public.bug_reports` en Supabase.
/// Permite disparar notificaciones instantáneas mediante Database Webhook en Supabase.
pub fn submit_bug_report(req: &UserBugReportRequest) -> Result<usize, String> {
    let sb = cloud_session::load_supabase_config();
    if !sb.is_configured() {
        return Err(
            "Supabase no está configurado en este equipo. Configúralo en Perfil › Sesión Cockpit o usa «Copiar compacto»."
                .into(),
        );
    }
    let priv_cfg = load_privacy_config();
    let body_val = build_bug_report_body(req, &priv_cfg.install_id)?;
    let body = serde_json::to_string(&body_val).map_err(|e| e.to_string())?;
    let bytes = body.len();
    let url = format!("{}/rest/v1/bug_reports", sb.normalized_url());
    let headers = [
        ("apikey", sb.publishable_key.as_str()),
        ("Prefer", "return=minimal"),
    ];
    let http_req = HttpRequest {
        method: "POST",
        url: &url,
        headers: &headers,
        body: Some(body.as_bytes()),
        content_type: Some("application/json"),
        timeout_secs: 12,
        connect_timeout_secs: 4,
        max_bytes: 8 * 1024,
        allow_http: url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:"),
        proxy: None,
    };
    let resp = http_send(&http_req)?;
    if !(200..300).contains(&resp.status) {
        return Err(format!(
            "Supabase bug_reports HTTP {}: {} (verifica haber aplicado la migración 20261207000001_user_bug_reports.sql)",
            resp.status,
            resp.text_lossy()
        ));
    }
    crate::incident_inbox::capture("ui", "report", None);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_strict_opt_in_off_and_compact_payload_never_leaks_pii() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = load_privacy_config_in(dir.path());
        assert!(!cfg.share_crash_reports);
        assert!(!cfg.share_usage_metrics);
        assert!(!cfg.consent_reviewed);

        let sensitive_diag = diagnostics::Entry {
            timestamp: "2026-11-27 11:00:00".into(),
            category: diagnostics::Category::Agent,
            engine: "AGY".into(),
            model: "Gemini 4 Neon".into(),
            mode: "Manual".into(),
            project: r"C:\Users\SecretUser\PrivateRepo".into(),
            tool: Some("run_command".into()),
            arguments: Some("sk-supersecretapikey1234567890".into()),
            message: "Watchdog: hang silencioso en /home/secret/repo".into(),
            turn_prompt: "Mi correo es private@secret.dev y mi prompt confidencial".into(),
            exit_code: Some(2),
            raw_tail: vec!["Authorization: Bearer topsecret".into()],
        };

        let mut stats = HashMap::new();
        stats.insert(
            "AGY · Gemini 4 Neon".into(),
            PersistedModelUsage {
                input: 12_000,
                output: 3_400,
                cache: 9_000,
                thinking: 500,
                turns: 5,
                cost: 0.42,
                has_cost: true,
            },
        );
        let events = vec![
            TelemetryEvent::ToolRun {
                ts_utc: 1_800_000_010,
                tool: "fs_patch".into(),
                model_key: "AGY · Gemini 4 Neon".into(),
                ok: true,
                latency_ms: 45,
            },
            TelemetryEvent::TokenSaving {
                ts_utc: 1_800_000_020,
                source: "cli_filter".into(),
                raw_bytes: 20_000,
                kept_bytes: 2_000,
                est_tokens_saved: 4_500,
                detail: r"C:\Users\SecretUser\file.rs".into(),
            },
        ];

        // With both OFF, nothing is built
        let off = build_payload_from_data(
            &cfg,
            &[sensitive_diag.clone()],
            &events,
            &stats,
            &["modo_simple".into()],
        );
        assert!(off.is_none());

        // With both ON, compact v2 payload is < 450 bytes and contains ZERO PII/paths/prompts/costs
        let mut on_cfg = cfg.clone();
        on_cfg.share_crash_reports = true;
        on_cfg.share_usage_metrics = true;
        let payload = build_payload_from_data(
            &on_cfg,
            &[sensitive_diag],
            &events,
            &stats,
            &["modo_simple".into(), "modo_auto".into()],
        )
        .expect("payload expected");
        let compact = payload.compact_json();
        assert_eq!(payload.v, 2);
        assert_eq!(payload.ih.len(), 16);
        assert_eq!(payload.fm, 0b101); // modo_simple (1) + modo_auto (4)
        assert_eq!(payload.cr.len(), 1);
        assert_eq!(payload.cr[0].2, "watchdog");
        assert!(compact.len() < 450, "compact payload too large: {} B ({compact})", compact.len());
        assert!(!compact.contains("SecretUser"));
        assert!(!compact.contains("PrivateRepo"));
        assert!(!compact.contains("sk-supersecret"));
        assert!(!compact.contains("private@secret.dev"));
        assert!(!compact.contains("confidencial"));
        assert!(!compact.contains("topsecret"));
        assert!(!compact.contains("0.42"));
        assert!(compact.contains("fs_patch"));
        assert!(compact.contains("cli_filter"));
        assert!(compact.contains("Gemini 4 Neon"));
    }

    #[test]
    fn delta_watermarks_prevent_resending_old_events_and_tokens() {
        let mut cfg = TelemetryPrivacyConfig {
            consent_reviewed: true,
            share_crash_reports: true,
            suite_crash_since: 0,
            share_usage_metrics: true,
            install_id: "install-test-12345".into(),
            last_sent_at: 0,
            last_sent_usage: HashMap::new(),
        };

        let mut stats = HashMap::new();
        stats.insert(
            "AGY · Gemini 4 Neon".into(),
            PersistedModelUsage {
                input: 10_000,
                output: 2_000,
                cache: 5_000,
                thinking: 0,
                turns: 4,
                cost: 0.0,
                has_cost: false,
            },
        );
        let events = vec![TelemetryEvent::ToolRun {
            ts_utc: 1_700_000_100,
            tool: "fs_read_range".into(),
            model_key: "AGY · Gemini 4 Neon".into(),
            ok: true,
            latency_ms: 12,
        }];

        // First send gets full initial stats & events
        let first = build_payload_from_data(&cfg, &[], &events, &stats, &["modo_auto".into()]).unwrap();
        assert_eq!(first.mt[0].2, 10_000);
        assert_eq!(first.mt[0].5, 4);
        assert_eq!(first.th.len(), 1);

        // Simulate successful upload watermark update
        cfg.last_sent_at = 1_700_000_200;
        cfg.last_sent_usage = snapshot_usage_watermarks(&stats);

        // Rebuilding with no new data omits already-sent models & tool events!
        let second = build_payload_from_data(&cfg, &[], &events, &stats, &["modo_auto".into()]).unwrap();
        assert!(second.mt.is_empty());
        assert!(second.th.is_empty());
        assert!(!second.has_activity_delta());

        // Add 1 new turn -> sends ONLY the positive delta!
        let entry = stats.get_mut("AGY · Gemini 4 Neon").unwrap();
        entry.input += 1_500;
        entry.output += 400;
        entry.cache += 800;
        entry.turns += 1;
        let third = build_payload_from_data(&cfg, &[], &events, &stats, &["modo_auto".into()]).unwrap();
        assert_eq!(third.mt.len(), 1);
        assert_eq!(third.mt[0].2, 1_500);
        assert_eq!(third.mt[0].3, 400);
        assert_eq!(third.mt[0].4, 800);
        assert_eq!(third.mt[0].5, 1);
    }

    #[test]
    fn bug_report_body_redacts_secrets_and_rejects_empty() {
        let empty = UserBugReportRequest::default();
        assert!(build_bug_report_body(&empty, "install-abc12345").is_err());

        let req = UserBugReportRequest {
            reporter_note: "Falló con clave sk-proj-supersecretkey123456789012".into(),
            summary: "Error de imagen".into(),
            report_text: "Authorization: Bearer my-secret-token-value-9999".into(),
            crash_log: Some("PANIC at main.rs".into()),
            engine: "AGY".into(),
            model: "Gemini 4 Neon".into(),
            category: "agent".into(),
        };
        let body = build_bug_report_body(&req, "install-abc12345").unwrap();
        let json = body.to_string();
        assert_eq!(body["status"], "open");
        assert_eq!(body["engine"], "AGY");
        assert!(!json.contains("supersecretkey"));
        assert!(!json.contains("my-secret-token-value"));
    }
}
