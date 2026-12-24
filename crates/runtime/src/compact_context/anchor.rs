//! Ancla incremental semántica (`CompactionAnchor`, Nivel B) precomputada en background (`$0`).
//!
//! En vez de bloquear el envío de un mensaje al compactar o re-resumir resúmenes desde cero
//! (evitando *drift*), actualiza en segundo plano **solo 3 campos semánticos** que el determinismo
//! no puede inferir bien: `decisions`, `dead_ends` y `open_tasks`.
//!
//! Al compactar, se combina en `0ms` con las secciones 100% deterministas (`FILES`, `DIFF`,
//! `ERROR`, `CONSTRAINT`, `VERIFIED`, `TRANSCRIPT`). Si el micro-LLM falla o no hay proveedor
//! gratis disponible, el handoff cae silenciosamente al Nivel A determinista.

use std::collections::HashSet;
use std::path::PathBuf;

use orchestrator_core::{AgentKind, AgentLaunchSpec, PermissionProfile};
use serde::{Deserialize, Serialize};

use super::text::{excerpt, is_transient_provider_error};

/// Documento anclado persistido por hilo con las piezas semánticas incrementales.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactionAnchor {
    /// Cantidad de turnos del hilo cubiertos por esta síntesis (`turns.len()`).
    #[serde(default)]
    pub synced_turns: usize,
    /// Decisiones arquitectónicas o de diseño tomadas + motivo breve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decisions: Vec<String>,
    /// Enfoques ya intentados que fallaron o se descartaron (evita regresión).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dead_ends: Vec<String>,
    /// Checklist vivo de pendientes abiertos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_tasks: Vec<String>,
    /// Modelo `$0` / ligero usado en la última actualización (solo diagnóstico).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_label: Option<String>,
}

impl CompactionAnchor {
    /// Manual chats must not call another provider when clearing history.
    /// Retain explicit preferences, decisions and next steps, never a transcript.
    pub fn remember_before_clear<'a>(&mut self, messages: impl Iterator<Item = (bool, &'a str)>) {
        const LIMIT: usize = 5;
        for (user, text) in messages.take(64) {
            if self.decisions.len() >= LIMIT && self.open_tasks.len() >= LIMIT { break; }
            let mut fenced = false;
            for line in text.lines().take(32) {
                let line = line.trim();
                if line.starts_with("```") { fenced = !fenced; continue; }
                if fenced || line.is_empty() || line.len() > 640 { continue; }
                let lower = line.to_lowercase();
                if ["password", "passwd", "contraseña", "clave", "secret", "token", "api_key",
                    "api key", "https://", "http://", "data:", "bearer "]
                    .iter().any(|key| lower.contains(key))
                    || lower.as_bytes().windows(3).any(|w| w == [b's', b'k', b'-'])
                    || lower.as_bytes().windows(4).any(|w| w == [b'g', b'h', b'p', b'_']) { continue; }
                let target = if ["- [ ] ", "* [ ] ", "todo:", "pendiente:", "siguiente:", "next:"]
                    .iter().any(|prefix| lower.starts_with(prefix)) {
                    &mut self.open_tasks
                } else if ["decisión:", "decision:", "acordamos ", "we agreed "]
                    .iter().any(|prefix| lower.starts_with(prefix))
                    || user && (super::handoff::is_real_constraint(line)
                        || ["recuerda ", "prefiero ", "mi nombre es ", "me llamo ", "remember ", "i prefer ", "my name is "]
                            .iter().any(|prefix| lower.starts_with(prefix))) {
                    &mut self.decisions
                } else { continue };
                if target.len() >= LIMIT || crate::diagnostics::redact_secrets(line) != line { continue; }
                if let Some(note) = sanitize_anchor_list(vec![line.to_owned()], 1, 130).pop()
                    && !target.iter().any(|s| s.eq_ignore_ascii_case(&note)) {
                    target.push(note);
                }
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.decisions.is_empty() && self.dead_ends.is_empty() && self.open_tasks.is_empty()
    }
}

/// Snapshot owned de un turno del delta para enviar al worker en segundo plano.
#[derive(Debug, Clone)]
pub struct AnchorTurnInput {
    pub is_user: bool,
    pub text: String,
    pub error: Option<String>,
    pub edited_files: Vec<String>,
    pub tools: Vec<(String, String)>,
}

/// Decide si conviene refrescar el `CompactionAnchor` en background tras completar un turno.
/// Evita spawns innecesarios en hilos triviales o recién sincronizados (gatillado por presión
/// real de turnos + bytes en lugar de un contador fijo).
pub fn should_refresh_anchor(
    prev: Option<&CompactionAnchor>,
    total_turns: usize,
    total_bytes: usize,
) -> bool {
    if total_turns < 4 || total_bytes < 1_400 {
        return false;
    }
    let prev_synced = prev.map_or(0, |a| a.synced_turns);
    let delta = total_turns.saturating_sub(prev_synced);
    if prev.is_none() {
        delta >= 4
    } else {
        // Tras el primer ancla: refrescar cada 4 turnos si ya hay masa real de contexto (>= 4 KB)
        // o como máximo cada 8 turnos en hilos ligeros para evitar llamadas de fondo redundantes.
        delta >= 8 || (delta >= 4 && total_bytes >= 4_000)
    }
}

/// Construye el prompt compacto e incremental `(anchor_previo + delta)` en JSON estricto.
pub fn build_anchor_update_prompt(
    prev: Option<&CompactionAnchor>,
    delta: &[AnchorTurnInput],
) -> String {
    let mut out = String::with_capacity(2048);
    out.push_str(
        "Update the anchored session memory incrementally from PREVIOUS_ANCHOR + NEW_TURNS.\n\
         Output ONLY valid JSON matching this exact schema (no markdown fences, no commentary, no tools):\n\
         {\"decisions\":[\"...\"],\"dead_ends\":[\"...\"],\"open_tasks\":[\"...\"]}\n\
         Rules:\n\
         - Keep the same language as the conversation.\n\
         - Preserve exact file paths, symbols, commands, and errors verbatim.\n\
         - `decisions`: architectural/design choices agreed and WHY (max 5 items, <=115 chars each).\n\
         - `dead_ends`: approaches/fixes already tried that failed or were rejected (max 5 items, <=115 chars each).\n\
         - `open_tasks`: remaining uncompleted tasks; REMOVE tasks that NEW_TURNS clearly completed (max 5 items, <=115 chars each).\n\
         - Merge with PREVIOUS_ANCHOR without losing still-valid decisions or dead_ends.\n\
         - Return empty arrays [] when a category has no verified items. Do NOT invent.\n\n",
    );

    out.push_str("<PREVIOUS_ANCHOR>\n");
    if let Some(anchor) = prev.filter(|a| !a.is_empty()) {
        if let Ok(json) = serde_json::to_string(&serde_json::json!({
            "decisions": anchor.decisions,
            "dead_ends": anchor.dead_ends,
            "open_tasks": anchor.open_tasks,
        })) {
            out.push_str(&json);
            out.push('\n');
        }
    } else {
        out.push_str("{\"decisions\":[],\"dead_ends\":[],\"open_tasks\":[]}\n");
    }
    out.push_str("</PREVIOUS_ANCHOR>\n\n<NEW_TURNS>\n");

    let mut budget_left = 4_800usize;
    for (idx, turn) in delta.iter().enumerate() {
        if budget_left < 80 {
            break;
        }
        let role = if turn.is_user { "USER" } else { "ASSISTANT" };
        let body_cap = if turn.is_user { 420 } else { 620 }.min(budget_left);
        let body = excerpt(&turn.text, body_cap);
        let mut entry = format!("[{} {}] {}\n", idx + 1, role, body);
        if !turn.edited_files.is_empty() {
            let files: Vec<&str> = turn.edited_files.iter().take(4).map(String::as_str).collect();
            entry.push_str(&format!("  files: {}\n", files.join(", ")));
        }
        if let Some(err) = turn
            .error
            .as_deref()
            .map(str::trim)
            .filter(|e| !e.is_empty() && !is_transient_provider_error(e))
        {
            entry.push_str(&format!("  error: {}\n", excerpt(err, 180)));
        }
        if !turn.tools.is_empty() {
            let cmds: Vec<String> = turn
                .tools
                .iter()
                .filter(|(name, detail)| {
                    let n = name.to_ascii_lowercase();
                    (n.contains("command") || n.contains("bash") || n.contains("shell") || n.contains("exec"))
                        && !detail.trim().is_empty()
                })
                .take(2)
                .map(|(_, detail)| excerpt(detail, 90))
                .collect();
            if !cmds.is_empty() {
                entry.push_str(&format!("  cmds: {}\n", cmds.join(" ; ")));
            }
        }
        budget_left = budget_left.saturating_sub(entry.len());
        out.push_str(&entry);
    }
    out.push_str("</NEW_TURNS>");
    out
}

#[derive(Deserialize)]
struct RawAnchorPayload {
    #[serde(default)]
    decisions: Vec<String>,
    #[serde(default)]
    dead_ends: Vec<String>,
    #[serde(default)]
    open_tasks: Vec<String>,
}

fn sanitize_anchor_list(items: Vec<String>, max_items: usize, max_chars: usize) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for raw in items {
        let single_line: String = raw
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let trimmed = single_line
            .trim()
            .trim_start_matches(['-', '*', '•'])
            .trim();
        if trimmed.len() < 4 {
            continue;
        }
        let clipped: String = if trimmed.chars().count() > max_chars {
            let mut s: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
            s.push('…');
            s
        } else {
            trimmed.to_owned()
        };
        let key = clipped.to_lowercase();
        if seen.insert(key) {
            out.push(clipped);
            if out.len() >= max_items {
                break;
            }
        }
    }
    out
}

/// Parsea de forma estricta y tolerante a fences el JSON devuelto por el micro-LLM.
pub fn parse_anchor_json(
    raw: &str,
    synced_turns: usize,
    model_label: Option<String>,
) -> Option<CompactionAnchor> {
    let mut text = raw.trim();
    if let Some(start_fence) = text.find("```") {
        let after = &text[start_fence + 3..];
        let after_lang = after.find('\n').map_or(after, |nl| &after[nl + 1..]);
        if let Some(end_fence) = after_lang.rfind("```") {
            text = after_lang[..end_fence].trim();
        }
    }
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end <= start {
        return None;
    }
    let slice = &text[start..=end];
    let parsed: RawAnchorPayload = serde_json::from_str(slice).ok()?;
    Some(CompactionAnchor {
        synced_turns,
        decisions: sanitize_anchor_list(parsed.decisions, 5, 130),
        dead_ends: sanitize_anchor_list(parsed.dead_ends, 5, 130),
        open_tasks: sanitize_anchor_list(parsed.open_tasks, 5, 130),
        model_label,
    })
}

/// Actualiza `CompactionAnchor` en segundo plano usando solo modelos `$0` o ultra-rápidos
/// (timeout corto, `SafeReadOnly`, `lean_mcp = true`, sin bloquear jamás el envío del turno).
pub fn update_compaction_anchor_bg(
    prev: Option<CompactionAnchor>,
    delta: Vec<AnchorTurnInput>,
    total_turns: usize,
    cwd: PathBuf,
    proxy_url: Option<String>,
) -> Result<CompactionAnchor, String> {
    if delta.is_empty() {
        return Err("Delta vacío para anchor".into());
    }
    let prompt = build_anchor_update_prompt(prev.as_ref(), &delta);
    let proxy = proxy_url.or_else(crate::router::detect_live_proxy_url);
    let disc = crate::models::load_discovered_models();

    let live_or = |kind: AgentKind, fallback: &str| -> String {
        crate::models::resolve_live_engine_model(kind, &disc, true)
            .unwrap_or_else(|| fallback.to_string())
    };
    let oc_fast = live_or(AgentKind::OpenCode, "opencode/deepseek-v4.1-flash-free");
    let mut candidates: Vec<(AgentKind, String, String)> = Vec::new();
    // Prioridad estricta a modelos gratis ($0) para no gastar cuota de pago en mantenimiento de contexto.
    if !oc_fast.starts_with("opencode-go/") && !oc_fast.contains("qwen3.8-27b") {
        candidates.push((
            AgentKind::OpenCode,
            oc_fast.clone(),
            format!("{oc_fast} ($0)"),
        ));
    }
    if oc_fast != "opencode/big-pickle"
        && (!crate::models::has_authoritative_discovery(AgentKind::OpenCode, &disc)
            || disc
                .iter()
                .any(|m| m.kind == AgentKind::OpenCode && m.id == "opencode/big-pickle"))
    {
        candidates.push((
            AgentKind::OpenCode,
            "opencode/big-pickle".to_string(),
            "opencode/big-pickle ($0)".to_string(),
        ));
    }
    let agy_flash = if disc
        .iter()
        .any(|m| m.kind == AgentKind::Antigravity && m.id.contains("3.8-flash"))
    {
        disc.iter()
            .find(|m| m.kind == AgentKind::Antigravity && m.id.contains("3.8-flash"))
            .map(|m| m.id.clone())
            .unwrap_or_else(|| "gemini-3.8-flash".to_string())
    } else {
        live_or(AgentKind::Antigravity, "gemini-3.8-flash")
    };
    candidates.push((AgentKind::Antigravity, agy_flash.clone(), agy_flash));

    let mut attempts = 0usize;
    let mut last_err = String::from("Sin modelo ligero disponible para compaction anchor");
    for (kind, model_id, label) in candidates {
        if attempts >= 2 {
            break;
        }
        if crate::router::is_engine_circuit_open(kind) {
            continue;
        }
        let mut spec = AgentLaunchSpec::new(kind, prompt.clone(), cwd.clone());
        spec.model = Some(model_id);
        spec.effort = Some("low".to_string());
        spec.permission_profile = PermissionProfile::SafeReadOnly;
        spec.lean_mcp = true;
        spec.pc_control = false;
        spec.proxy_url = proxy.clone();
        attempts += 1;

        match crate::agent_runner::run_delegated_subagent(spec, 18) {
            Ok(res) if res.exit_code == Some(0) => {
                if let Some(anchor) =
                    parse_anchor_json(&res.output, total_turns, Some(label.clone()))
                {
                    return Ok(anchor);
                }
                last_err = format!("{label} devolvió JSON inválido para compaction anchor");
            }
            Ok(res) => {
                last_err = format!("{label} falló (exit {:?})", res.exit_code);
            }
            Err(err) => {
                last_err = format!("{label}: {err}");
            }
        }
    }
    Err(last_err)
}
