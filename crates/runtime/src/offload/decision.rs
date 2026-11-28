//! Motor de decisión para determinar si una tarea se ejecuta localmente o se deriva a un par remoto.

use crate::remote_client::{self, Peer};
use crate::resource_guard::{self, Resources};

use super::{OffloadDecision, is_game_mode};

/// Detecta si el texto de la tarea describe una carga pesada candidata a offload
/// (render de video, Blender headless, compilación release, benchmarks o transcripción).
pub fn is_heavy_offloadable_task(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    [
        "ffmpeg",
        "render_short",
        "render video",
        "blender --background",
        "cargo build --release",
        "benchmark",
        "faster-whisper",
        "transcribe",
        "batch render",
    ]
    .iter()
    .any(|k| low.contains(k))
}

/// Función pura (testeable sin red ni hardware real) que selecciona si ejecutar en local o
/// derivar a un par remoto respetando **Modo Juego**, saturación CPU/RAM y presión multi-chat.
pub fn evaluate_offload_detailed(
    task_text: &str,
    res: &Resources,
    peers: &[Peer],
    game_mode: bool,
    active_local_chats: usize,
    force_offload: bool,
) -> OffloadDecision {
    let saturated = res.sampled_at > 0 && (res.ram_used_pct >= 82.0 || res.cpu_pct >= 85.0);
    let multi_chat_ram_tight =
        res.sampled_at > 0 && active_local_chats >= 2 && res.ram_used_pct >= 72.0;
    let heavy = is_heavy_offloadable_task(task_text);
    let chosen_peer = peers.iter().find(|p| p.trusted).or_else(|| peers.first());

    if let Some(peer) = chosen_peer
        && (game_mode
            || force_offload
            || saturated
            || multi_chat_ram_tight
            || (heavy && res.ram_used_pct >= 62.0))
    {
        let reason = if game_mode {
            format!(
                "Modo Juego activo: derivando todo a `{}` para dejar este equipo libre.",
                peer.label
            )
        } else if force_offload {
            "Offload solicitado explícitamente hacia equipo remoto.".into()
        } else if saturated {
            format!(
                "Equipo local saturado (CPU {:.0}% · RAM {:.0}%): derivando a `{}`.",
                res.cpu_pct, res.ram_used_pct, peer.label
            )
        } else if multi_chat_ram_tight {
            format!(
                "RAM local justa ({:.0}%) con {} chats activos: balanceando hacia `{}`.",
                res.ram_used_pct, active_local_chats, peer.label
            )
        } else {
            format!(
                "Tarea pesada detectada con RAM {:.0}%: derivando a `{}`.",
                res.ram_used_pct, peer.label
            )
        };
        return OffloadDecision::OffloadToPeer {
            peer_id: peer.id.clone(),
            peer_label: peer.label.clone(),
            peer_origin: peer.origin.clone(),
            cpu_pct: res.cpu_pct,
            ram_used_pct: res.ram_used_pct,
            reason,
        };
    }

    let reason = if chosen_peer.is_none() && (game_mode || force_offload || saturated) {
        if game_mode {
            "Modo Juego activo pero sin equipos remotos emparejados en EQUIPOS; empareja otro equipo por red local o Relay 4G.".into()
        } else {
            "Sin equipos remotos emparejados en EQUIPOS; ejecutando en local.".into()
        }
    } else {
        format!(
            "Recursos locales holgados (CPU {:.0}% · RAM {:.0}%): ejecutar en local.",
            res.cpu_pct, res.ram_used_pct
        )
    };
    OffloadDecision::RunLocal {
        cpu_pct: res.cpu_pct,
        ram_used_pct: res.ram_used_pct,
        reason,
    }
}

/// Envoltorio retrocompatible sobre [`evaluate_offload_detailed`].
pub fn evaluate_offload_with(
    task_text: &str,
    res: &Resources,
    peers: &[Peer],
    force_offload: bool,
) -> OffloadDecision {
    evaluate_offload_detailed(task_text, res, peers, false, 0, force_offload)
}

/// Evalúa la decisión de offload usando telemetría en vivo, pares emparejados y Modo Juego actual.
pub fn evaluate_offload(task_text: &str, force_offload: bool) -> OffloadDecision {
    let res = resource_guard::snapshot();
    let peers = remote_client::load_peers();
    let active_chats = crate::coordination::active_sessions().len();
    evaluate_offload_detailed(
        task_text,
        &res,
        &peers,
        is_game_mode(),
        active_chats,
        force_offload,
    )
}
