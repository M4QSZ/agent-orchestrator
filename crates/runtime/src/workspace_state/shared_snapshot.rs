//! Instantáneas compartidas de cero copias (`Arc<SavedTurn>`) con hash FNV-1a cacheado por turno.
//!
//! Permite que la UI envíe solo referencias `Arc` para hilos modificados y marcadores `Unchanged`
//! para hilos dormidos ya confirmados en disco, eliminando la 3ª copia profunda de historiales y
//! la re-serialización JSON de turnos inmutables sin alterar el formato en disco ni debilitar la
//! durabilidad ante apagones.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use super::io::{FNV1A_OFFSET_BASIS, FNV1A_PRIME, Fnv1aWriter};
use super::types::{SavedTurn, SavedWorkspaceState};

/// Turno serializable inmutable compartido mediante `Arc` con hash FNV-1a perezoso.
/// El hash se calcula como máximo una vez en el hilo `cockpit-persist` y se reutiliza en cada guardado.
#[derive(Debug)]
pub struct SharedTurn {
    pub turn: Arc<SavedTurn>,
    disk_hash: OnceLock<u64>,
}

impl SharedTurn {
    pub fn new(turn: Arc<SavedTurn>) -> Self {
        Self {
            turn,
            disk_hash: OnceLock::new(),
        }
    }

    /// Hash FNV-1a de 64 bits del JSON del turno (idéntico bit a bit a `io::hash_turns`).
    #[inline]
    pub fn disk_hash(&self) -> u64 {
        *self.disk_hash.get_or_init(|| hash_one_turn(&self.turn))
    }
}

/// Hash FNV-1a de 64 bits de un único `SavedTurn` serializado en JSON (0 asignaciones).
#[inline]
pub(super) fn hash_one_turn(turn: &SavedTurn) -> u64 {
    let mut w = Fnv1aWriter::new();
    if serde_json::to_writer(&mut w, turn).is_ok() {
        w.finish()
    } else {
        FNV1A_OFFSET_BASIS
    }
}

/// Combina hashes individuales de turnos con la misma fórmula exacta que `io::hash_turns`.
#[inline]
pub(super) fn fold_turn_hashes(hashes: &[u64]) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS;
    for &th in hashes {
        h ^= th;
        h = h.wrapping_mul(FNV1A_PRIME);
    }
    h
}

/// Calcula hashes individuales y hash agregado de un slice de `SavedTurn` en una sola pasada.
pub(super) fn hash_turns_detailed(turns: &[SavedTurn]) -> (Vec<u64>, u64) {
    let mut per_turn = Vec::with_capacity(turns.len());
    let mut agg = FNV1A_OFFSET_BASIS;
    for t in turns {
        let th = hash_one_turn(t);
        per_turn.push(th);
        agg ^= th;
        agg = agg.wrapping_mul(FNV1A_PRIME);
    }
    (per_turn, agg)
}

/// Calcula hashes individuales y hash agregado de un slice de `Arc<SharedTurn>` reutilizando
/// el `OnceLock<u64>` de cada turno (O(1) en turnos inmutables).
pub(super) fn hash_shared_turns_detailed(turns: &[Arc<SharedTurn>]) -> (Vec<u64>, u64) {
    let mut per_turn = Vec::with_capacity(turns.len());
    let mut agg = FNV1A_OFFSET_BASIS;
    for st in turns {
        let th = st.disk_hash();
        per_turn.push(th);
        agg ^= th;
        agg = agg.wrapping_mul(FNV1A_PRIME);
    }
    (per_turn, agg)
}

/// Carga útil de turnos por hilo dentro de un `SharedWorkspaceSnapshot`.
pub enum SharedThreadTurns {
    /// Lista completa de turnos pre-compactados compartidos vía `Arc` (0 copias profundas).
    Provided {
        ui_fp: u64,
        turns: Arc<Vec<Arc<SharedTurn>>>,
    },
    /// Los turnos del hilo no cambiaron desde el último `ui_fp` confirmado en disco.
    /// Si falta `workspace.db` o `sessions/<id>.jsonl`, el runtime los auto-repara desde la copia sana.
    Unchanged { ui_fp: u64, turn_count: usize },
}

/// Instantánea del espacio de trabajo sin copias profundas de `SavedTurn`.
/// `ws.threads[i].turns` debe ir vacío; los turnos viven en `thread_turns[i]`.
pub struct SharedWorkspaceSnapshot {
    pub ws: SavedWorkspaceState,
    pub thread_turns: Vec<SharedThreadTurns>,
}

/// Vista prestada de los turnos de un hilo usada internamente por `split_store` y `sqlite_store`.
#[derive(Clone, Copy)]
pub(super) enum ThreadTurnsRef<'a> {
    Owned(&'a [SavedTurn]),
    Shared(&'a [Arc<SharedTurn>]),
    Unchanged { turn_count: usize },
}

impl<'a> ThreadTurnsRef<'a> {
    #[inline]
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Owned(s) => s.len(),
            Self::Shared(s) => s.len(),
            Self::Unchanged { turn_count } => *turn_count,
        }
    }

    #[inline]
    pub(super) fn get(&self, idx: usize) -> Option<&'a SavedTurn> {
        match self {
            Self::Owned(s) => s.get(idx),
            Self::Shared(s) => s.get(idx).map(|st| st.turn.as_ref()),
            Self::Unchanged { .. } => None,
        }
    }

    pub(super) fn serialize_jsonl_into(&self, buf: &mut Vec<u8>) -> Result<(), String> {
        buf.clear();
        match self {
            Self::Owned(turns) => {
                for turn in *turns {
                    serde_json::to_writer(&mut *buf, turn).map_err(|e| e.to_string())?;
                    buf.push(b'\n');
                }
            }
            Self::Shared(turns) => {
                for turn in *turns {
                    serde_json::to_writer(&mut *buf, turn.turn.as_ref())
                        .map_err(|e| e.to_string())?;
                    buf.push(b'\n');
                }
            }
            Self::Unchanged { .. } => {
                return Err("cannot serialize unchanged turn placeholder".into());
            }
        }
        Ok(())
    }

    pub(super) fn serialize_jsonl_range_into(
        &self,
        start: usize,
        buf: &mut Vec<u8>,
    ) -> Result<(), String> {
        buf.clear();
        match self {
            Self::Owned(turns) => {
                for turn in &turns[start..] {
                    serde_json::to_writer(&mut *buf, turn).map_err(|e| e.to_string())?;
                    buf.push(b'\n');
                }
            }
            Self::Shared(turns) => {
                for turn in &turns[start..] {
                    serde_json::to_writer(&mut *buf, turn.turn.as_ref())
                        .map_err(|e| e.to_string())?;
                    buf.push(b'\n');
                }
            }
            Self::Unchanged { .. } => {
                return Err("cannot serialize unchanged turn placeholder".into());
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct PersistedUiAcks {
    epoch: u64,
    by_thread: HashMap<String, u64>,
}

fn persisted_ui_acks() -> &'static Mutex<PersistedUiAcks> {
    static ACKS: OnceLock<Mutex<PersistedUiAcks>> = OnceLock::new();
    ACKS.get_or_init(|| Mutex::new(PersistedUiAcks::default()))
}

/// Permite a la UI consultar qué hilos tienen su huella de turnos ya confirmada en disco
/// sin clonar el mapa de confirmaciones.
pub fn with_persisted_turn_acks<R>(f: impl FnOnce(u64, &HashMap<String, u64>) -> R) -> R {
    let guard = persisted_ui_acks()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    f(guard.epoch, &guard.by_thread)
}

/// Invalida la confirmación de un hilo específico (p.ej. antes de un `HistoryEdit` confirmado).
pub fn invalidate_persisted_turn_ack(thread_id: &str) {
    if let Ok(mut guard) = persisted_ui_acks().lock() {
        guard.by_thread.remove(thread_id);
    }
}

pub(super) fn update_persisted_ui_acks(
    state: &SavedWorkspaceState,
    turns: &[SharedThreadTurns],
    needs_resync: bool,
) {
    let mut guard = persisted_ui_acks()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if needs_resync {
        guard.epoch = guard.epoch.wrapping_add(1);
        guard.by_thread.clear();
        return;
    }
    let live: HashSet<&str> = state.threads.iter().map(|t| t.id.as_str()).collect();
    guard.by_thread.retain(|k, _| live.contains(k.as_str()));
    for (th, st) in state.threads.iter().zip(turns) {
        if let SharedThreadTurns::Provided { ui_fp, turns } = st
            && !turns.is_empty()
        {
            guard.by_thread.insert(th.id.clone(), *ui_fp);
        }
    }
}

pub(super) enum PendingWsPayload {
    Owned(Box<SavedWorkspaceState>),
    Shared(Box<SharedWorkspaceSnapshot>),
}

/// Al coalescer dos `SharedWorkspaceSnapshot` en la cola de `cockpit-persist`, preserva cualquier
/// `Provided` aún no escrito si la instantánea más nueva marcó ese hilo como `Unchanged`.
pub(super) fn preserve_pending_provided_turns(
    prev: SharedWorkspaceSnapshot,
    next: &mut SharedWorkspaceSnapshot,
) {
    let any_unchanged = next
        .thread_turns
        .iter()
        .any(|t| matches!(t, SharedThreadTurns::Unchanged { .. }));
    if !any_unchanged {
        return;
    }
    let mut prev_provided: HashMap<String, (u64, Arc<Vec<Arc<SharedTurn>>>)> = HashMap::new();
    for (th, turns) in prev.ws.threads.into_iter().zip(prev.thread_turns) {
        if let SharedThreadTurns::Provided { ui_fp, turns } = turns {
            prev_provided.insert(th.id, (ui_fp, turns));
        }
    }
    if prev_provided.is_empty() {
        return;
    }
    for (th, turns) in next.ws.threads.iter().zip(next.thread_turns.iter_mut()) {
        if let SharedThreadTurns::Unchanged { ui_fp, .. } = *turns
            && let Some((prev_fp, prev_turns)) = prev_provided.remove(&th.id)
            && prev_fp == ui_fp
        {
            *turns = SharedThreadTurns::Provided {
                ui_fp: prev_fp,
                turns: prev_turns,
            };
        }
    }
}

pub(super) fn coalesce_pending_ws(
    slot: &mut Option<PendingWsPayload>,
    incoming: PendingWsPayload,
) {
    match (slot.take(), incoming) {
        (Some(PendingWsPayload::Shared(prev)), PendingWsPayload::Shared(mut next)) => {
            preserve_pending_provided_turns(*prev, &mut next);
            *slot = Some(PendingWsPayload::Shared(next));
        }
        (Some(PendingWsPayload::Owned(prev)), PendingWsPayload::Shared(mut next)) => {
            if next
                .thread_turns
                .iter()
                .any(|t| matches!(t, SharedThreadTurns::Unchanged { .. }))
            {
                let mut prev_map: HashMap<String, Vec<SavedTurn>> = prev
                    .threads
                    .into_iter()
                    .map(|t| (t.id, t.turns))
                    .collect();
                for (th, turns) in next.ws.threads.iter().zip(next.thread_turns.iter_mut()) {
                    if let SharedThreadTurns::Unchanged { ui_fp, .. } = *turns
                        && let Some(prev_turns) = prev_map.remove(&th.id)
                    {
                        let shared: Vec<Arc<SharedTurn>> = prev_turns
                            .into_iter()
                            .map(|tu| Arc::new(SharedTurn::new(Arc::new(tu))))
                            .collect();
                        *turns = SharedThreadTurns::Provided {
                            ui_fp,
                            turns: Arc::new(shared),
                        };
                    }
                }
            }
            *slot = Some(PendingWsPayload::Shared(next));
        }
        (_, next) => *slot = Some(next),
    }
}
