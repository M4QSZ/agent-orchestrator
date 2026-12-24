//! Resolución de alias de modelos, perfiles de permiso, reportes y comandos de verificación.

use super::*;

const LIVE_TELEMETRY_TTL_SECS: u64 = 45;

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistedLiveTelemetry {
    captured_at_utc: i64,
    proxy: Option<String>,
    telemetry: [Option<accounts::AccountTelemetry>; 4],
}

fn live_telemetry_cache_path() -> std::path::PathBuf {
    crate::skills::app_data_dir().join("live_telemetry_cache.json")
}

fn read_disk_telemetry_cache(proxy: Option<&str>) -> Option<[Option<accounts::AccountTelemetry>; 4]> {
    if cfg!(test) {
        return None;
    }
    let raw = std::fs::read_to_string(live_telemetry_cache_path()).ok()?;
    let cached: PersistedLiveTelemetry = serde_json::from_str(&raw).ok()?;
    let now = chrono::Utc::now().timestamp();
    if now.saturating_sub(cached.captured_at_utc) >= LIVE_TELEMETRY_TTL_SECS as i64 {
        return None;
    }
    if cached.proxy.as_deref() != proxy {
        return None;
    }
    Some(cached.telemetry)
}

fn write_disk_telemetry_cache(
    proxy: Option<&str>,
    telemetry: &[Option<accounts::AccountTelemetry>; 4],
) {
    if cfg!(test) {
        return;
    }
    let path = live_telemetry_cache_path();
    let Some(parent) = path.parent() else {
        return;
    };
    let _ = std::fs::create_dir_all(parent);
    let payload = PersistedLiveTelemetry {
        captured_at_utc: chrono::Utc::now().timestamp(),
        proxy: proxy.map(str::to_string),
        telemetry: telemetry.clone(),
    };
    let Ok(encoded) = serde_json::to_string(&payload) else {
        return;
    };
    let tmp = parent.join(format!("live_telemetry_cache.tmp.{}", std::process::id()));
    if std::fs::write(&tmp, encoded).is_ok() {
        let _ = std::fs::rename(&tmp, &path).or_else(|_| {
            let _ = std::fs::remove_file(&path);
            std::fs::rename(&tmp, &path)
        });
    }
}

/// Consulta los 4 motores en paralelo (`std::thread::scope`) en vez de en serie (~4× más rápido).
pub(super) fn collect_live_telemetry_array(proxy: Option<&str>) -> [Option<accounts::AccountTelemetry>; 4] {
    use orchestrator_core::AgentKind;
    std::thread::scope(|s| {
        let h_claude = s.spawn(|| {
            Some(accounts::inspect_account_and_plan(
                AgentKind::ClaudeCode,
                None,
                accounts::effective_proxy_for(AgentKind::ClaudeCode, proxy),
            ))
        });
        let h_codex = s.spawn(|| {
            Some(accounts::inspect_account_and_plan(
                AgentKind::CodexCli,
                None,
                accounts::effective_proxy_for(AgentKind::CodexCli, proxy),
            ))
        });
        let h_agy = s.spawn(|| {
            Some(accounts::inspect_account_and_plan(
                AgentKind::Antigravity,
                None,
                accounts::effective_proxy_for(AgentKind::Antigravity, proxy),
            ))
        });
        let h_oc = s.spawn(|| {
            Some(accounts::inspect_account_and_plan(
                AgentKind::OpenCode,
                None,
                accounts::effective_proxy_for(AgentKind::OpenCode, proxy),
            ))
        });
        [
            h_claude.join().ok().flatten(),
            h_codex.join().ok().flatten(),
            h_agy.join().ok().flatten(),
            h_oc.join().ok().flatten(),
        ]
    })
}

/// Singleflight TTL (45s) in-memory + cross-process disk telemetry cache so `cockpit_app_status`,
/// parallel subagents, and oracle calls avoid redundant multi-second CLI quota probes.
pub(super) fn collect_live_telemetry_array_cached(
    proxy: Option<&str>,
) -> [Option<accounts::AccountTelemetry>; 4] {
    collect_live_telemetry_array_cached_opt(proxy, false)
}

pub(super) fn collect_live_telemetry_array_cached_opt(
    proxy: Option<&str>,
    force_refresh: bool,
) -> [Option<accounts::AccountTelemetry>; 4] {
    type Cache = Option<(std::time::Instant, Option<String>, [Option<accounts::AccountTelemetry>; 4])>;
    static CACHE: std::sync::Mutex<Cache> = std::sync::Mutex::new(None);
    static FETCH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    let proxy_key = proxy.map(str::to_string);
    if !force_refresh {
        if let Ok(guard) = CACHE.lock()
            && let Some((at, cached_proxy, tel)) = guard.as_ref()
            && at.elapsed() < std::time::Duration::from_secs(LIVE_TELEMETRY_TTL_SECS)
            && *cached_proxy == proxy_key
        {
            return tel.clone();
        }
        if let Some(disk) = read_disk_telemetry_cache(proxy) {
            if let Ok(mut guard) = CACHE.lock() {
                *guard = Some((std::time::Instant::now(), proxy_key, disk.clone()));
            }
            return disk;
        }
    }

    let _singleflight = FETCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !force_refresh {
        if let Ok(guard) = CACHE.lock()
            && let Some((at, cached_proxy, tel)) = guard.as_ref()
            && at.elapsed() < std::time::Duration::from_secs(LIVE_TELEMETRY_TTL_SECS)
            && *cached_proxy == proxy_key
        {
            return tel.clone();
        }
        if let Some(disk) = read_disk_telemetry_cache(proxy) {
            if let Ok(mut guard) = CACHE.lock() {
                *guard = Some((std::time::Instant::now(), proxy_key, disk.clone()));
            }
            return disk;
        }
    }

    let fresh = collect_live_telemetry_array(proxy);
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some((std::time::Instant::now(), proxy_key, fresh.clone()));
    }
    write_disk_telemetry_cache(proxy, &fresh);
    fresh
}

pub(super) fn parse_delegate_target(
    engine: &str,
    model_opt: Option<&str>,
) -> Result<(orchestrator_core::AgentKind, String), String> {
    use orchestrator_core::AgentKind;
    let (kind, default_model) = match engine.trim().to_ascii_lowercase().as_str() {
        "claude" | "claude-code" => (AgentKind::ClaudeCode, "claude-haiku-5-5"),
        "codex" | "codex-cli" | "gpt" | "openai" => (AgentKind::CodexCli, "gpt-6-luna"),
        "antigravity" | "agy" | "gemini" | "google" => (AgentKind::Antigravity, "gemini-4-hydrogen-medium"),
        "opencode" => (AgentKind::OpenCode, "opencode/deepseek-v4.1-flash-free"),
        other => return Err(format!("Unknown engine `{other}` (use auto, claude, codex, antigravity, opencode)")),
    };
    let model = model_opt
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_model)
        .to_string();
    Ok((kind, model))
}

/// Resolves ergonomic short model aliases (e.g. `hydrogen`, `hydrogen-low`, `neon`, `opus`,
/// `sol`, `flash`) into `(inferred_engine, canonical_model_id)`. Respects an explicit engine
/// when provided (e.g. `engine="antigravity"` + `model="opus"` -> `claude-opus-5-5-medium`).
pub(super) fn resolve_delegate_model_alias(engine_raw: &str, req_model: &str) -> (String, String) {
    let trimmed = req_model.trim();
    let lower = trimmed.to_ascii_lowercase();
    let explicit_agy = matches!(
        engine_raw.trim().to_ascii_lowercase().as_str(),
        "antigravity" | "agy" | "gemini" | "google"
    );
    let is_auto = engine_raw.trim().eq_ignore_ascii_case("auto");

    let split_effort = |prefix: &str| -> Option<Option<&'static str>> {
        if lower == prefix {
            return Some(None);
        }
        let rest = lower.strip_prefix(prefix)?.strip_prefix('-')?;
        match rest {
            "low" => Some(Some("low")),
            "medium" | "med" => Some(Some("medium")),
            "high" => Some(Some("high")),
            "xhigh" | "max" => Some(Some("xhigh")),
            _ => None,
        }
    };

    if let Some(eff) = split_effort("hydrogen") {
        let model = format!("gemini-4-hydrogen-{}", eff.unwrap_or("medium"));
        let eng = if is_auto { "antigravity" } else { engine_raw };
        return (eng.to_string(), model);
    }
    if let Some(eff) = split_effort("neon") {
        let model = format!("gemini-4-neon-{}", eff.unwrap_or("medium"));
        let eng = if is_auto { "antigravity" } else { engine_raw };
        return (eng.to_string(), model);
    }
    if let Some(eff) = split_effort("argon") {
        let model = format!("gemini-4-argon-{}", eff.unwrap_or("medium"));
        let eng = if is_auto { "antigravity" } else { engine_raw };
        return (eng.to_string(), model);
    }
    if let Some(eff) = split_effort("carbon") {
        let model = format!("gemini-4-carbon-{}", eff.unwrap_or("medium"));
        let eng = if is_auto { "antigravity" } else { engine_raw };
        return (eng.to_string(), model);
    }
    if let Some(eff) = split_effort("helium") {
        let model = format!("gemini-helium-{}", eff.unwrap_or("medium"));
        let eng = if is_auto { "antigravity" } else { engine_raw };
        return (eng.to_string(), model);
    }
    if let Some(eff) = split_effort("flash") {
        let model = format!("gemini-3.8-flash-{}", eff.unwrap_or("medium"));
        let eng = if is_auto { "antigravity" } else { engine_raw };
        return (eng.to_string(), model);
    }
    if let Some(eff) = split_effort("opus") {
        if explicit_agy || eff.is_some() {
            let model = format!("claude-opus-5-5-{}", eff.unwrap_or("medium"));
            let eng = if is_auto { "antigravity" } else { engine_raw };
            return (eng.to_string(), model);
        }
        let eng = if is_auto { "claude" } else { engine_raw };
        return (eng.to_string(), "claude-opus-5-5".to_string());
    }
    if let Some(eff) = split_effort("sonnet") {
        if explicit_agy || eff.is_some() {
            let model = format!("claude-sonnet-5-5-{}", eff.unwrap_or("medium"));
            let eng = if is_auto { "antigravity" } else { engine_raw };
            return (eng.to_string(), model);
        }
        let eng = if is_auto { "claude" } else { engine_raw };
        return (eng.to_string(), "claude-sonnet-5-5".to_string());
    }
    match lower.as_str() {
        "haiku" => {
            let eng = if is_auto { "claude" } else { engine_raw };
            return (eng.to_string(), "claude-haiku-5-5".to_string());
        }
        "sol" => {
            let eng = if is_auto { "codex" } else { engine_raw };
            return (eng.to_string(), "gpt-6.2-sol".to_string());
        }
        "astra" => {
            let eng = if is_auto { "codex" } else { engine_raw };
            return (eng.to_string(), "gpt-6.2-astra".to_string());
        }
        "luna" => {
            let eng = if is_auto { "codex" } else { engine_raw };
            return (eng.to_string(), "gpt-6-luna".to_string());
        }
        "terra" => {
            let eng = if is_auto { "codex" } else { engine_raw };
            return (eng.to_string(), "gpt-6.1-terra".to_string());
        }
        "deepseek" | "deepseek-free" => {
            let eng = if is_auto { "opencode" } else { engine_raw };
            return (eng.to_string(), "opencode/deepseek-v4.1-flash-free".to_string());
        }
        "pickle" | "big-pickle" => {
            let eng = if is_auto { "opencode" } else { engine_raw };
            return (eng.to_string(), "opencode/big-pickle".to_string());
        }
        _ => {}
    }

    let inferred_engine = if is_auto {
        if lower.contains('/') {
            "opencode"
        } else if lower.starts_with("claude-") {
            if ["-low", "-medium", "-high", "-xhigh"].iter().any(|s| lower.ends_with(s)) {
                "antigravity"
            } else {
                "claude"
            }
        } else if lower.starts_with("gpt-") {
            "codex"
        } else {
            "antigravity"
        }
    } else {
        engine_raw
    };
    (inferred_engine.to_string(), trimmed.to_string())
}

pub(super) fn normalize_antigravity_delegate_model(model: &str, discovered: &[models::DiscoveredModel]) -> String {
    let trimmed = model.trim();
    if trimmed.is_empty() {
        return models::resolve_live_engine_model(
            orchestrator_core::AgentKind::Antigravity,
            discovered,
            true,
        )
        .unwrap_or_else(|| "gemini-4-hydrogen-medium".to_string());
    }
    // Antigravity advertises `gemini-helium-{low|medium|high|xhigh}` without the `4-` prefix;
    // rewrite accidental `gemini-4-helium*` requests so `agy --model` never rejects them.
    let canonical = if let Some(rest) = trimmed
        .to_ascii_lowercase()
        .strip_prefix("gemini-4-helium")
    {
        format!("gemini-helium{rest}")
    } else {
        trimmed.to_string()
    };
    let lower = canonical.to_ascii_lowercase();
    if ["-low", "-medium", "-high", "-xhigh", "-max", "-ultra"]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
    {
        return canonical;
    }
    if let Some(dm) = discovered.iter().find(|dm| {
        dm.kind == orchestrator_core::AgentKind::Antigravity
            && dm.id.eq_ignore_ascii_case(&canonical)
            && !dm.efforts.is_empty()
    }) {
        let suffix = dm
            .efforts
            .iter()
            .find(|e| *e == "medium")
            .or_else(|| dm.efforts.first())
            .map(String::as_str)
            .unwrap_or("medium");
        return format!("{canonical}-{suffix}");
    }
    if matches!(
        lower.as_str(),
        "gemini-4-neon"
            | "gemini-4-hydrogen"
            | "gemini-4-argon"
            | "gemini-4-carbon"
            | "gemini-helium"
            | "gemini-3.8-flash"
            | "claude-opus-5-5"
            | "claude-sonnet-5-5"
            | "gpt-oss-120b"
    ) {
        return format!("{canonical}-medium");
    }
    canonical
}

const MAX_DELEGATED_REPORT_BODY_CHARS: usize = 2_800;

pub(super) fn format_delegated_report(header: &str, read_only: bool, res: &agent_runner::DelegatedResult) -> String {
    let mut out = String::from(header);
    for warn in &res.runtime_warnings {
        out.push('\n');
        out.push_str(warn);
    }
    let body = res.output.trim();
    if !body.is_empty() {
        out.push('\n');
        let total_chars = body.chars().count();
        if total_chars > MAX_DELEGATED_REPORT_BODY_CHARS {
            let head_chars = 1_600;
            let tail_chars = 900;
            let head: String = body.chars().take(head_chars).collect();
            let tail: String = body
                .chars()
                .skip(total_chars.saturating_sub(tail_chars))
                .collect();
            let omitted = total_chars.saturating_sub(head_chars + tail_chars);
            let spill_hint = match crate::cli_filter::save_spill_ticket(body) {
                Some(id) => format!(
                    "completo en @spill:{id} · usa fs_read_range(path=\"@spill:{id}\")"
                ),
                None => "salida larga truncada".to_string(),
            };
            out.push_str(&format!(
                "{head}\n\n[... {omitted} chars omitidos ({total_chars} total); {spill_hint} ...]\n\n{tail}"
            ));
        } else {
            out.push_str(body);
        }
    } else if res.exit_code == Some(0) {
        out.push_str("\n(El subagente completó acciones sin texto final; revisa el reporte de cambios.)");
    }
    if !read_only
        || !res.modified_files.is_empty()
        || !res.analyzed_files.is_empty()
        || !res.tool_steps.is_empty()
    {
        out.push_str("\n\n[Reporte de cambios del subagente]");
        if !res.modified_files.is_empty() {
            out.push_str(&format!(
                "\n- Archivos modificados ({}): {}",
                res.modified_files.len(),
                res.modified_files.join(", ")
            ));
        } else if !read_only {
            out.push_str("\n- Archivos modificados (0): Ninguno");
        }
        if let Some(diff) = &res.diff_summary {
            out.push_str("\n- Resumen diff:\n");
            out.push_str(diff);
        }
        if !res.analyzed_files.is_empty() {
            // Always preserve capture/screenshot paths (`media_0.jpg`, `.png`, `.webp`) upfront
            // so the coordinator can visually verify them without re-capturing.
            let captures: Vec<&str> = res
                .analyzed_files
                .iter()
                .map(String::as_str)
                .filter(|p| agent_runner::is_capture_media_path(p))
                .collect();
            let others: Vec<&str> = res
                .analyzed_files
                .iter()
                .map(String::as_str)
                .filter(|p| !agent_runner::is_capture_media_path(p))
                .collect();
            let mut shown: Vec<&str> = Vec::with_capacity(captures.len() + others.len().min(8));
            shown.extend(captures.iter().copied());
            shown.extend(others.iter().take(8).copied());
            let extra = others.len().saturating_sub(8);
            out.push_str(&format!(
                "\n- Archivos revisados ({}): {}",
                res.analyzed_files.len(),
                shown.join(", ")
            ));
            if extra > 0 {
                out.push_str(&format!(" (+{extra})"));
            }
        }
        if !res.tool_steps.is_empty() {
            let shown: Vec<&str> = res.tool_steps.iter().take(6).map(String::as_str).collect();
            let extra = res.tool_steps.len().saturating_sub(shown.len());
            out.push_str(&format!(
                "\n- Acciones ({}): {}",
                res.tool_steps.len(),
                shown.join(" | ")
            ));
            if extra > 0 {
                out.push_str(&format!(" (+{extra})"));
            }
        }
    }
    out
}

fn strip_windows_verbatim_str(raw: &str) -> String {
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw.to_string()
    }
}

fn strip_windows_verbatim_prefix(path: std::path::PathBuf) -> std::path::PathBuf {
    let raw = path.to_string_lossy();
    let stripped = strip_windows_verbatim_str(&raw);
    if stripped != raw {
        std::path::PathBuf::from(stripped)
    } else {
        path
    }
}

fn normalize_path_for_scope(raw: &str, case_insensitive: bool) -> String {
    let stripped = strip_windows_verbatim_str(raw.trim()).replace('\\', "/");
    let trimmed = if stripped.len() > 1 && !(stripped.len() == 3 && stripped.as_bytes()[1] == b':') {
        stripped.trim_end_matches('/')
    } else {
        stripped.as_str()
    };
    if case_insensitive {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

fn path_within_scope(
    candidate: &std::path::Path,
    project: &std::path::Path,
    case_insensitive: bool,
) -> bool {
    let cand = normalize_path_for_scope(&candidate.to_string_lossy(), case_insensitive);
    let proj = normalize_path_for_scope(&project.to_string_lossy(), case_insensitive);
    if proj.is_empty() {
        return false;
    }
    if cand == proj {
        return true;
    }
    if proj.ends_with('/') {
        cand.starts_with(&proj)
    } else {
        cand.starts_with(&format!("{proj}/"))
    }
}

fn strip_scope_prefix_normalized(
    requested: &str,
    root: &std::path::Path,
    case_insensitive: bool,
) -> Option<String> {
    let req_slashed = strip_windows_verbatim_str(requested.trim()).replace('\\', "/");
    let req_clean = if req_slashed.len() > 1 && !(req_slashed.len() == 3 && req_slashed.as_bytes()[1] == b':') {
        req_slashed.trim_end_matches('/')
    } else {
        req_slashed.as_str()
    };
    let req_cmp = if case_insensitive {
        req_clean.to_ascii_lowercase()
    } else {
        req_clean.to_string()
    };
    let root_cmp = normalize_path_for_scope(&root.to_string_lossy(), case_insensitive);
    if root_cmp.is_empty() {
        return None;
    }
    if req_cmp == root_cmp {
        return Some(String::new());
    }
    let prefix = if root_cmp.ends_with('/') {
        root_cmp
    } else {
        format!("{root_cmp}/")
    };
    if req_cmp.starts_with(&prefix) {
        Some(req_clean[prefix.len()..].to_string())
    } else {
        None
    }
}

// A Drive folder can disappear during a turn. Only the folder explicitly
// assigned to this same chat in Cockpit may replace a missing launch root.
fn relocated_project(index: &Value, thread: &str, write: bool) -> Option<std::path::PathBuf> {
    if thread.is_empty() { return None; }
    let mut matches = index["threads"].as_array()?.iter()
        .filter(|t| t["id"].as_str() == Some(thread));
    let chat = matches.next()?;
    if matches.next().is_some() || (write && !matches!(
        chat["permission_profile"].as_str(), Some("AcceptEdits" | "FullAutoBypass")
    )) { return None; }
    let path = std::path::PathBuf::from(chat["working_dir"].as_str()?);
    if !path.is_absolute() || !path.is_dir() || !index["open_projects"].as_array()?.contains(&chat["working_dir"]) {
        return None;
    }
    Some(path)
}

pub(super) fn coordinator_root(scope: &std::path::Path) -> Result<std::path::PathBuf, String> {
    match std::fs::metadata(scope) {
        Ok(meta) if meta.is_dir() => return Ok(scope.to_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err(format!("No se puede abrir la carpeta del proyecto: {}", scope.display())),
    }
    let thread = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
    let write = std::env::var("COCKPIT_COORD_WRITE").as_deref() == Ok("1");
    std::fs::read(crate::workspace_state::workspace_index_path()).ok()
        .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok())
        .and_then(|index| relocated_project(&index, &thread, write))
        .ok_or_else(|| format!("La carpeta {} ya no está disponible. Selecciona la carpeta de este chat en Cockpit para continuar.", scope.display()))
}

pub(super) fn is_general_chats_scope(path: &std::path::Path) -> bool {
    let base = crate::skills::app_data_dir().join("general-chats");
    let case_insensitive = cfg!(windows);
    if path_within_scope(path, &base, case_insensitive) {
        return true;
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let parent_name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if name.eq_ignore_ascii_case("general-chats")
        && parent_name.to_ascii_lowercase().starts_with("agent-orchestrator")
    {
        return true;
    }
    if name.to_ascii_lowercase().starts_with("space-")
        && parent_name.eq_ignore_ascii_case("general-chats")
    {
        let grandparent_name = path
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if grandparent_name.to_ascii_lowercase().starts_with("agent-orchestrator") {
            return true;
        }
    }
    false
}

fn open_projects_from_index(index: &Value) -> Vec<std::path::PathBuf> {
    index["open_projects"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(std::path::PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir())
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn load_open_projects_from_index() -> Vec<std::path::PathBuf> {
    std::fs::read(crate::workspace_state::workspace_index_path())
        .ok()
        .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok())
        .map(|index| open_projects_from_index(&index))
        .unwrap_or_default()
}

#[cfg(test)]
pub(super) fn delegate_project(scope: &std::path::Path, requested: Option<&str>) -> Result<std::path::PathBuf, String> {
    delegate_project_in_scope(scope, requested, false, &[])
}

pub(super) fn delegate_project_in_scope(
    scope: &std::path::Path,
    requested: Option<&str>,
    read_only: bool,
    open_projects: &[std::path::PathBuf],
) -> Result<std::path::PathBuf, String> {
    let original = scope;
    let scope = coordinator_root(scope)?;
    let project = scope.canonicalize().map_err(|e| format!("{}: {e}", scope.display()))?;
    if !project.is_dir() { return Err("La carpeta activa del Coordinador no es un directorio.".into()); }
    let allowed_display = strip_windows_verbatim_prefix(project.clone());
    let is_general_scope = is_general_chats_scope(&scope) || is_general_chats_scope(&allowed_display);
    if let Some(raw_path) = requested.map(str::trim).filter(|s| !s.is_empty()) {
        if raw_path == "." {
            return Ok(scope.to_path_buf());
        }
        let case_insensitive = cfg!(windows);
        let stripped_rel = strip_scope_prefix_normalized(raw_path, original, case_insensitive)
            .or_else(|| strip_scope_prefix_normalized(raw_path, &scope, case_insensitive))
            .or_else(|| strip_scope_prefix_normalized(raw_path, &project, case_insensitive));
        let candidate_raw = match stripped_rel {
            Some(ref rel) if rel.is_empty() || rel == "." => return Ok(scope.to_path_buf()),
            Some(rel) => scope.join(rel),
            None => {
                let req_path = std::path::Path::new(raw_path);
                let relative = req_path.strip_prefix(original).unwrap_or(req_path);
                scope.join(relative)
            }
        };
        let candidate = match candidate_raw.canonicalize() {
            Ok(c) => c,
            Err(_) => {
                if read_only && is_general_scope {
                    return Ok(scope.to_path_buf());
                }
                return Err(format!(
                    "La carpeta solicitada para el subagente (`{raw_path}`) no existe. Carpeta permitida del Coordinador: `{}`.",
                    allowed_display.display()
                ));
            }
        };
        if !candidate.is_dir() {
            if read_only && is_general_scope {
                return Ok(scope.to_path_buf());
            }
            return Err("La carpeta solicitada para el subagente no es un directorio.".into());
        }
        if !path_within_scope(&candidate, &project, case_insensitive) {
            if read_only || is_general_scope {
                let in_open_project = open_projects.iter().any(|proj| {
                    proj.canonicalize()
                        .ok()
                        .filter(|p| p.is_dir())
                        .is_some_and(|p| path_within_scope(&candidate, &p, case_insensitive))
                });
                if in_open_project {
                    return Ok(strip_windows_verbatim_prefix(candidate));
                }
            }
            if read_only && is_general_scope {
                return Ok(scope.to_path_buf());
            }
            return Err(format!(
                "El subagente solo puede trabajar en la carpeta activa del Coordinador (`{}`). Omite `working_dir` o usa una subcarpeta dentro de `{}`.",
                allowed_display.display(),
                allowed_display.display()
            ));
        }
        let same_root = normalize_path_for_scope(&candidate.to_string_lossy(), case_insensitive)
            == normalize_path_for_scope(&project.to_string_lossy(), case_insensitive);
        return Ok(if same_root {
            scope.to_path_buf()
        } else {
            strip_windows_verbatim_prefix(candidate)
        });
    }
    Ok(scope.to_path_buf())
}

pub(super) fn resolve_subagent_permission_profile(
    parent_env: Option<&str>,
    read_only_flag: bool,
    requested: Option<&str>,
) -> orchestrator_core::PermissionProfile {
    use orchestrator_core::PermissionProfile;
    let parent_cap = match parent_env.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("read_only" | "readonly" | "lectura") => PermissionProfile::SafeReadOnly,
        Some("full" | "full_auto" | "full_access" | "turbo" | "bypass" | "total") => PermissionProfile::FullAutoBypass,
        _ => PermissionProfile::AcceptEdits,
    };
    if read_only_flag || parent_cap == PermissionProfile::SafeReadOnly {
        return PermissionProfile::SafeReadOnly;
    }
    let desired = match requested.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("read_only" | "readonly" | "lectura") => PermissionProfile::SafeReadOnly,
        Some("edit" | "accept_edits" | "escritura") => PermissionProfile::AcceptEdits,
        Some("full" | "full_auto" | "full_access" | "turbo" | "bypass" | "total") => PermissionProfile::FullAutoBypass,
        _ => parent_cap,
    };
    match (parent_cap, desired) {
        (PermissionProfile::SafeReadOnly, _) | (_, PermissionProfile::SafeReadOnly) => PermissionProfile::SafeReadOnly,
        (PermissionProfile::AcceptEdits, PermissionProfile::FullAutoBypass) => PermissionProfile::AcceptEdits,
        (_, other) => other,
    }
}

pub(super) fn resolve_uv_binary() -> String {
    if let Ok(p) = std::env::var("COCKPIT_UV_BIN")
        && !p.trim().is_empty()
    {
        return p;
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let krita_uv = std::path::PathBuf::from(appdata)
            .join("krita")
            .join("ai_diffusion")
            .join("server")
            .join("uv")
            .join("uv.exe");
        if krita_uv.is_file() {
            return krita_uv.to_string_lossy().into_owned();
        }
    }
    "uv".to_string()
}


pub(super) fn run_verify_cmd_quiet(cwd: &std::path::Path, cmd_str: &str) -> Result<(), String> {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", cmd_str]);
        c
    } else {
        let mut c = std::process::Command::new("sh");
        c.args(["-c", cmd_str]);
        c
    };
    cmd.current_dir(cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("No se pudo ejecutar verify_cmd: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let combined = format!("{}\n{}", stdout.trim(), stderr.trim());
        let clipped: String = combined.trim().chars().take(900).collect();
        Err(format!("exit {:?}: {}", out.status.code(), clipped))
    }
}

#[cfg(test)]
#[test]
fn turbo_inheritance_never_raises_a_restricted_parent() {
    use orchestrator_core::PermissionProfile::*;
    for full in ["turbo", "full_access", "full"] {
        assert_eq!(resolve_subagent_permission_profile(Some(full), false, None), FullAutoBypass);
        assert_eq!(resolve_subagent_permission_profile(Some(full), true, None), SafeReadOnly);
        assert_eq!(resolve_subagent_permission_profile(Some("edit"), false, Some(full)), AcceptEdits);
        assert_eq!(resolve_subagent_permission_profile(Some("read_only"), false, Some(full)), SafeReadOnly);
    }
}

#[cfg(test)]
mod relocation_tests {
    use super::*;

    #[test]
    fn only_the_same_open_thread_can_restore_a_missing_project() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Nueva carpeta de Drive");
        std::fs::create_dir(&path).unwrap();
        let mut index = json!({"threads":[{"id":"chat","working_dir":path,"permission_profile":"AcceptEdits"}],
            "active_thread_id":"other", "open_projects":[path]});
        assert_eq!(relocated_project(&index, "chat", true), Some(path.clone()));
        assert!(relocated_project(&index, "other", false).is_none());
        index["threads"][0]["permission_profile"] = json!("SafeReadOnly");
        assert!(relocated_project(&index, "chat", true).is_none());
        assert_eq!(relocated_project(&index, "chat", false), Some(path.clone()));
        index["open_projects"] = json!([]);
        assert!(relocated_project(&index, "chat", false).is_none());
        assert!(delegate_project(&path, Some("..")).is_err());
        #[cfg(unix)] {
            std::os::unix::fs::symlink(dir.path(), path.join("outside")).unwrap();
            let err = delegate_project(&path, Some("outside")).unwrap_err();
            assert!(err.contains("El subagente solo puede trabajar en la carpeta activa del Coordinador"));
            assert!(err.contains("Nueva carpeta de Drive"), "err={err}");
        }
    }

    #[test]
    fn delegate_project_handles_windows_prefixes_casing_slashes_and_includes_allowed_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Caribe Jewels");
        let sub = root.join("src");
        std::fs::create_dir_all(&sub).unwrap();

        // Cross-platform Windows verbatim + casing + slash normalization helpers.
        let win_root = std::path::Path::new(r"\\?\C:\Users\Miguel\Documents\Caribe Jewels\");
        let win_sub_mixed = std::path::Path::new("c:/users/miguel/documents/caribe jewels/src");
        assert!(path_within_scope(win_sub_mixed, win_root, true));
        assert!(!path_within_scope(
            std::path::Path::new("c:/users/miguel/documents/caribe jewels-other"),
            win_root,
            true
        ));
        assert_eq!(
            strip_scope_prefix_normalized(
                "c:/users/miguel/documents/caribe jewels/",
                win_root,
                true
            )
            .as_deref(),
            Some("")
        );
        assert_eq!(
            strip_scope_prefix_normalized(
                "c:/users/miguel/documents/caribe jewels/src/ui",
                win_root,
                true
            )
            .as_deref(),
            Some("src/ui")
        );

        // Trailing slash, ".", empty string, and valid subfolder resolve cleanly.
        let with_trailing = format!("{}/", root.display());
        assert_eq!(delegate_project(&root, Some(&with_trailing)).unwrap(), root);
        assert_eq!(delegate_project(&root, Some(".")).unwrap(), root);
        assert_eq!(delegate_project(&root, Some("   ")).unwrap(), root);
        assert_eq!(
            delegate_project(&root, Some("src")).unwrap(),
            strip_windows_verbatim_prefix(sub.canonicalize().unwrap())
        );

        // Out-of-bounds path fails and names the allowed coordinator directory.
        let err = delegate_project(&root, Some("..")).unwrap_err();
        assert!(err.contains("El subagente solo puede trabajar en la carpeta activa del Coordinador"));
        assert!(err.contains("Caribe Jewels"), "err={err}");
    }

    #[test]
    fn general_chats_scope_and_read_only_allow_open_projects_without_write_escape() {
        let dir = tempfile::tempdir().unwrap();
        let general = dir.path().join("agent-orchestrator").join("general-chats");
        let general_space = general.join("space-2");
        let open_proj = dir.path().join("Agenda-Equipo");
        let open_sub = open_proj.join("inertia");
        let other_proj = dir.path().join("Juego");
        let unlisted = dir.path().join("unlisted");
        std::fs::create_dir_all(&general_space).unwrap();
        std::fs::create_dir_all(&open_sub).unwrap();
        std::fs::create_dir_all(&other_proj).unwrap();
        std::fs::create_dir_all(&unlisted).unwrap();

        assert!(is_general_chats_scope(&general));
        assert!(is_general_chats_scope(&general_space));
        assert!(!is_general_chats_scope(&open_proj));

        let open_projects = vec![open_proj.clone()];
        let open_sub_str = open_sub.to_string_lossy().to_string();
        let unlisted_str = unlisted.to_string_lossy().to_string();
        let missing_str = dir.path().join("does-not-exist").to_string_lossy().to_string();

        // From general-chats: open projects (and subfolders) are allowed for both read-only and write.
        assert_eq!(
            delegate_project_in_scope(&general, Some(&open_sub_str), true, &open_projects).unwrap(),
            strip_windows_verbatim_prefix(open_sub.canonicalize().unwrap())
        );
        assert_eq!(
            delegate_project_in_scope(&general, Some(&open_sub_str), false, &open_projects).unwrap(),
            strip_windows_verbatim_prefix(open_sub.canonicalize().unwrap())
        );

        // From general-chats in read_only mode: unlisted or missing requested dir falls back to general-chats.
        assert_eq!(
            delegate_project_in_scope(&general, Some(&unlisted_str), true, &open_projects).unwrap(),
            general
        );
        assert_eq!(
            delegate_project_in_scope(&general, Some(&missing_str), true, &open_projects).unwrap(),
            general
        );
        // From general-chats in write mode: unlisted dir is still blocked.
        assert!(delegate_project_in_scope(&general, Some(&unlisted_str), false, &open_projects).is_err());

        // From a real project: read_only can inspect another open project, write stays strictly scoped.
        assert_eq!(
            delegate_project_in_scope(&other_proj, Some(&open_sub_str), true, &open_projects).unwrap(),
            strip_windows_verbatim_prefix(open_sub.canonicalize().unwrap())
        );
        assert!(delegate_project_in_scope(&other_proj, Some(&open_sub_str), false, &open_projects).is_err());
        // From a real project: read_only still blocks arbitrary non-open dirs.
        assert!(delegate_project_in_scope(&other_proj, Some(&unlisted_str), true, &open_projects).is_err());
    }
}
