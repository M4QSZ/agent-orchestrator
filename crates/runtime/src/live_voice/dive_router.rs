//! Enrutador de comandos de Modo Dive In hacia el agente inteligente activo de Cockpit.
//!
//! Patrón Skydive real (2 capas):
//! 1. Oído en vivo (Gemini Live / OpenAI Realtime / Whisper local) captura voz en tiempo real
//!    en silencio (sin chatbot hablándote encima) y ejecuta reflejos deterministas `<10ms`.
//! 2. Órdenes reales/multi-paso se enrutan al agente inteligente del chat activo (Claude / Codex /
//!    Gemini Pro) con snapshot ligero de ventanas + controles UIA `#id` para operar con UIA3
//!    background (0 robo de cursor) y navegador DOM/CDP.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::pc_control;

use super::voice_reflex::{fold_latin_diacritics, is_emergency_stop_utterance};
use super::{LiveVoiceContext, LiveVoiceEvent};

const REFLEX_REPEAT_COOLDOWN: Duration = Duration::from_millis(2_000);
const UTTERANCE_DEDUP_WINDOW: Duration = Duration::from_millis(2_200);

fn recent_utterance_slot() -> &'static Mutex<Option<(String, Instant)>> {
    static SLOT: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn is_duplicate_recent_utterance(raw: &str) -> bool {
    let norm: String = fold_latin_diacritics(raw)
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if norm.is_empty() {
        return true;
    }
    let Ok(mut g) = recent_utterance_slot().lock() else {
        return false;
    };
    if let Some((ref prev, at)) = *g
        && prev == &norm
        && at.elapsed() <= UTTERANCE_DEDUP_WINDOW
    {
        return true;
    }
    *g = Some((norm, Instant::now()));
    false
}

/// Determina si una transcripción de voz en Dive In contiene una orden accionable para el agente.
pub fn should_route_to_agent(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.len() < 2 {
        return false;
    }
    if is_emergency_stop_utterance(trimmed) {
        return false;
    }
    trimmed.chars().any(char::is_alphanumeric)
}

/// Construye un prompt compacto y ejecutable `[Dive In]` con contexto real de escritorio
/// (ventana activa, ventanas visibles y controles `#id` UIA) para el agente de Cockpit.
pub fn build_dive_in_agent_prompt(
    utterance: &str,
    active_window: Option<&str>,
    windows: &[String],
    controls: &[String],
    guide_only: bool,
    dry_run: bool,
) -> String {
    let mode_rule = if guide_only {
        "MODO GUÍA (SOLO LECTURA): NO hagas clics ni escribas. Usa `pc_ui_tree` / `pc_annotate` para señalar dónde mirar."
    } else if dry_run {
        "MODO DRY-RUN (SIMULACIÓN): Previsualiza objetivos sin mutar ni hacer clic real."
    } else {
        "EJECUCIÓN SILENCIOSA DIVE IN: Actúa directamente usando `pc_act` (`#id` o nombre; usa UIA3 background sin robar el cursor del usuario), navegador DOM/CDP para web, o `pc_launch_app`/`pc_focus_window`/`pc_keyboard`. Usa `pc_screenshot` solo si faltan controles UIA. Verifica tras actuar y responde en <=2 líneas."
    };

    let visual_hint = if super::dive_agent::needs_visual_perception(utterance, controls.len(), false) {
        "\nPETICIÓN VISUAL DETECTADA: llama INMEDIATAMENTE a `pc_screenshot` para inspeccionar la pantalla real (miniaturas, imágenes, texto visual, diseño) antes de responder o hacer clic."
    } else {
        ""
    };

    let mut out = format!("[Dive In · Voz] {}\n{mode_rule}{visual_hint}", utterance.trim());
    if let Some(win) = active_window.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!("\nVentana activa: {win}"));
    }
    if !windows.is_empty() {
        out.push_str(&format!("\nVentanas abiertas: {}", windows.join(" | ")));
    }
    if !controls.is_empty() {
        out.push_str("\nControles UIA visibles:\n");
        for c in controls.iter().take(24) {
            out.push_str("  ");
            out.push_str(c);
            out.push('\n');
        }
    }
    out
}

/// Captura un snapshot ligero del escritorio (sin disparar overlay) y despacha la orden de voz
/// al agente inteligente del hilo activo de Cockpit (respetando el modelo elegido por el usuario).
pub fn dispatch_dive_in_command(
    utterance: &str,
    ctx: &Arc<Mutex<LiveVoiceContext>>,
    guide_only: bool,
    dry_run: bool,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> Result<String, String> {
    let clean = utterance.trim();
    if !should_route_to_agent(clean) || is_duplicate_recent_utterance(clean) {
        return Ok(String::new());
    }
    crate::pc_overlay::check_not_aborted()?;

    let snapshot = ctx.lock().ok().map(|g| g.clone());
    if snapshot.as_ref().is_some_and(|c| !c.pc_control_enabled) {
        return Err("Dive In Mode is disabled.".into());
    }

    // 1. Try fast in-process PRA worker first (<1s, 0 chat bubbles, barge-in).
    //    Only escalate to the heavy coding chat CLI if explicitly requested or no direct API is configured.
    match super::dive_agent::run_in_process_pra(clean, ctx, guide_only, dry_run, ev_tx) {
        Ok(Some(summary)) => {
            if !summary.is_empty() {
                let _ = ev_tx.send(LiveVoiceEvent::Notice(summary.clone()));
            }
            return Ok(summary);
        }
        Ok(None) => {}
        Err(err) => {
            let _ = ev_tx.send(LiveVoiceEvent::Notice(format!("Dive Worker: {err}")));
        }
    }

    let windows: Vec<String> = pc_control::list_windows()
        .into_iter()
        .take(6)
        .map(|w| {
            let t: String = w.title.chars().take(42).collect();
            if w.active { format!("*{t}") } else { t }
        })
        .collect();

    let ui_snap = pc_control::cached_ui_tree()
        .or_else(|| pc_control::inspect_ui_tree_quiet(None, 28).ok());
    let active_window = ui_snap.as_ref().map(|s| s.window_title.as_str());
    let controls: Vec<String> = ui_snap
        .as_ref()
        .map(|s| {
            s.nodes
                .iter()
                .take(24)
                .map(|n| format!("#{} [{}] {} ({},{})", n.id, n.control_type, n.name, n.cx, n.cy))
                .collect()
        })
        .unwrap_or_default();

    let prompt = build_dive_in_agent_prompt(
        clean,
        active_window,
        &windows,
        &controls,
        guide_only,
        dry_run,
    );

    let project = snapshot
        .as_ref()
        .map(|c| c.working_dir.to_string_lossy().to_string())
        .filter(|s| !s.is_empty());
    let thread_id = snapshot.as_ref().and_then(|c| c.thread_id.as_deref());

    crate::offload::dispatch_local_dive_in(
        &prompt,
        project.as_deref(),
        thread_id,
        false,
    )?;

    let preview: String = clean.chars().take(72).collect();
    let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
        tool: "dive_in_agent".into(),
        summary: preview.clone(),
    });
    Ok(preview)
}

/// Limpia el parcial en vivo y emite la transcripción finalizada al feed de Dive In.
pub(super) fn commit_dive_transcript(
    buf: &mut String,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> String {
    let text = std::mem::take(buf).trim().to_string();
    let _ = ev_tx.send(LiveVoiceEvent::InputPartial(String::new()));
    if !text.is_empty() {
        let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(text.clone()));
    }
    text
}

/// Lanza el enrutado al agente Cockpit en `spawn_blocking` reportando errores como `Notice`.
pub(super) fn spawn_dive_in_route(
    utterance: String,
    ctx: Arc<Mutex<LiveVoiceContext>>,
    guide_only: bool,
    dry_run: bool,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    tokio::task::spawn_blocking(move || {
        if let Err(err) = dispatch_dive_in_command(&utterance, &ctx, guide_only, dry_run, &ev_tx) {
            let _ = ev_tx.send(LiveVoiceEvent::Notice(err));
        }
    });
}

/// Ejecuta primero un reflejo determinista `<10ms` si aplica; si no, enruta la orden al agente real.
pub(super) fn try_fire_reflex_or_route(
    utterance: &str,
    cfg: &super::LiveVoiceConfig,
    ctx: &Arc<Mutex<LiveVoiceContext>>,
    reflex_cache: &Arc<super::tools::RecentReflexCache>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> bool {
    if is_emergency_stop_utterance(utterance) {
        super::dive_agent::cancel_active_pra_run();
        crate::pc_overlay::abort_pc_control("Dive In: detener");
        let _ = ev_tx.send(LiveVoiceEvent::Notice(
            "Emergency stop triggered.".into(),
        ));
        return true;
    }
    if cfg.voice_fast_reflexes
        && !cfg.guide_only
        && !cfg.dry_run
        && let Some(reflex) = super::voice_reflex::parse_voice_reflex(utterance)
    {
        if reflex_cache.is_recent_reflex(&reflex, REFLEX_REPEAT_COOLDOWN) {
            return true;
        }
        super::dive_agent::cancel_active_pra_run();
        reflex_cache.record(&reflex);
        let ev_c = ev_tx.clone();
        tokio::task::spawn_blocking(move || match super::voice_reflex::execute_voice_reflex(&reflex) {
            Ok(msg) => {
                let _ = ev_c.send(LiveVoiceEvent::ToolDispatched {
                    tool: "voice_reflex".into(),
                    summary: msg,
                });
            }
            Err(err) => {
                let _ = ev_c.send(LiveVoiceEvent::Notice(err));
            }
        });
        return true;
    }
    if should_route_to_agent(utterance) {
        spawn_dive_in_route(
            utterance.to_string(),
            Arc::clone(ctx),
            cfg.guide_only,
            cfg.dry_run,
            ev_tx.clone(),
        );
        return true;
    }
    false
}

/// Despacha la transcripción acumulada al cierre del turno si aún no se enrutó ni disparó reflejo.
pub(super) fn flush_pending_dive_route(
    utterance: &str,
    turn_agent_routed: &mut bool,
    turn_reflex_fired: bool,
    cfg: &super::LiveVoiceConfig,
    ctx: &Arc<Mutex<LiveVoiceContext>>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) {
    let pc_ok = ctx.lock().is_ok_and(|g| g.pc_control_enabled);
    if pc_ok && !turn_reflex_fired && !*turn_agent_routed && should_route_to_agent(utterance) {
        *turn_agent_routed = true;
        spawn_dive_in_route(
            utterance.to_string(),
            Arc::clone(ctx),
            cfg.guide_only,
            cfg.dry_run,
            ev_tx.clone(),
        );
    }
}
