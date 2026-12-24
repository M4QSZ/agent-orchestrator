//! Rutas de persistencia, escritura atómica segura, compactación en disco y borradores.

use std::borrow::Cow;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize as _;

use crate::skills::app_data_dir;

use super::types::{SavedThread, SavedTurn, SavedWorkspaceState};

/// Ruta del archivo monolítico heredado `workspace_state.json`.
pub fn workspace_state_path() -> PathBuf {
    app_data_dir().join("workspace_state.json")
}

/// Ruta del índice ligero actual `workspace_index.json`.
pub fn workspace_index_path() -> PathBuf {
    app_data_dir().join("workspace_index.json")
}

/// Ruta del respaldo verificado `workspace_index.json.bak` dentro de `base`.
pub fn workspace_index_bak_path_in(base: &Path) -> PathBuf {
    base.join("workspace_index.json.bak")
}

/// Directorio de instantáneas rotativas del índice dentro de `base`.
pub fn backups_dir_in(base: &Path) -> PathBuf {
    base.join("backups")
}

/// Directorio de transcripciones JSONL por hilo dentro de `base`.
pub fn sessions_dir_in(base: &Path) -> PathBuf {
    base.join("sessions")
}

/// Papelera de sesiones eliminadas del índice dentro de `base`.
pub fn sessions_trash_dir_in(base: &Path) -> PathBuf {
    sessions_dir_in(base).join("trash")
}

/// Directorio de espejos replicados desde otros equipos dentro de `base`.
pub fn peer_mirrors_dir_in(base: &Path) -> PathBuf {
    base.join("peer_mirrors")
}

/// Ruta del borrador inmediato del compositor (`composer_draft.txt`).
pub fn composer_draft_path() -> PathBuf {
    app_data_dir().join("composer_draft.txt")
}

pub(super) fn safe_file_stem(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "peer".into()
    } else {
        s
    }
}

pub(super) fn session_jsonl_path_in(base: &Path, thread_id: &str) -> PathBuf {
    let safe: String = thread_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    sessions_dir_in(base).join(format!("{safe}.jsonl"))
}

pub(super) fn session_jsonl_bak_path_in(base: &Path, thread_id: &str) -> PathBuf {
    let safe: String = thread_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    sessions_dir_in(base).join(format!("{safe}.jsonl.bak"))
}

pub(super) fn session_jsonl_restore_path_in(base: &Path, thread_id: &str) -> PathBuf {
    let safe: String = thread_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    sessions_dir_in(base).join(format!("{safe}.jsonl.restore"))
}

pub(super) fn atomic_write_bytes_inner(
    path: &Path,
    bytes: &[u8],
    durable: bool,
) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let result = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(bytes)?;
        if durable {
            tmp.as_file().sync_all()?;
        }
        // En Windows otro proceso puede estar leyendo el archivo justo al reemplazarlo;
        // reintentar brevemente evita perder la actualización.
        let mut attempt = 0;
        loop {
            match tmp.persist(path) {
                Ok(_) => break,
                Err(e) if attempt < 10 && e.error.kind() != std::io::ErrorKind::NotFound => {
                    tmp = e.file;
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
                Err(e) => return Err(e.error),
            }
        }
        #[cfg(unix)]
        if durable {
            std::fs::File::open(parent)?.sync_all()?;
        }
        Ok(())
    })();
    result.map_err(|e| e.to_string())
}

/// Reemplazo atómico rápido (archivo temporal + renombrado) sin bloquear en `sync_all()`.
/// Ideal para escrituras frecuentes en segundo plano con SSDs casi llenos.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    atomic_write_bytes_inner(path, bytes, false)
}

/// Reemplazo atómico durable con `sync_all()` explícito para cierres limpios y puntos críticos.
pub fn atomic_write_bytes_durable(path: &Path, bytes: &[u8]) -> Result<(), String> {
    atomic_write_bytes_inner(path, bytes, true)
}

pub(super) const FNV1A_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
pub(super) const FNV1A_PRIME: u64 = 0x100000001b3;

const KEEP_FULL_RECENT_TURNS: usize = 4;
const MAX_OLD_THINKING_CHARS: usize = 2_000;
const MAX_OLD_SNIPPET_CHARS: usize = 600;
const MAX_OLD_TOOLS: usize = 20;

/// Hasher FNV-1a de 64 bits con cero asignaciones (`std::io::Write`), alimentable
/// directamente desde `serde_json::to_writer` sin reservar `Vec<u8>`.
pub(super) struct Fnv1aWriter(u64);

impl Fnv1aWriter {
    #[inline]
    pub(super) const fn new() -> Self {
        Self(FNV1A_OFFSET_BASIS)
    }

    #[inline]
    pub(super) fn write_bytes(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(FNV1A_PRIME);
        }
        self.0 = h;
    }

    #[inline]
    pub(super) const fn finish(self) -> u64 {
        self.0
    }
}

impl Write for Fnv1aWriter {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.write_bytes(buf);
        Ok(buf.len())
    }

    #[inline]
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut w = Fnv1aWriter::new();
    w.write_bytes(bytes);
    w.finish()
}

pub(super) fn hash_turns(turns: &[SavedTurn]) -> u64 {
    let mut h: u64 = FNV1A_OFFSET_BASIS;
    for t in turns {
        let mut w = Fnv1aWriter::new();
        if serde_json::to_writer(&mut w, t).is_ok() {
            h ^= w.finish();
            h = h.wrapping_mul(FNV1A_PRIME);
        }
    }
    h
}

struct EmptySeq;

impl serde::Serialize for EmptySeq {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq as _;
        serializer.serialize_seq(Some(0))?.end()
    }
}

struct ReplaceTopFieldSerializer<S, R> {
    inner: S,
    replace_key: &'static str,
    replacement: R,
}

struct ReplaceTopFieldStruct<S, R> {
    inner: S,
    replace_key: &'static str,
    replacement: R,
}

impl<S: serde::ser::SerializeStruct, R: serde::Serialize> serde::ser::SerializeStruct
    for ReplaceTopFieldStruct<S, R>
{
    type Ok = S::Ok;
    type Error = S::Error;

    fn serialize_field<T>(&mut self, key: &'static str, value: &T) -> Result<(), Self::Error>
    where
        T: ?Sized + serde::Serialize,
    {
        if key == self.replace_key {
            self.inner.serialize_field(key, &self.replacement)
        } else {
            self.inner.serialize_field(key, value)
        }
    }

    fn skip_field(&mut self, key: &'static str) -> Result<(), Self::Error> {
        self.inner.skip_field(key)
    }

    fn end(self) -> Result<Self::Ok, Self::Error> {
        self.inner.end()
    }
}

impl<S: serde::Serializer, R: serde::Serialize> serde::Serializer
    for ReplaceTopFieldSerializer<S, R>
{
    type Ok = S::Ok;
    type Error = S::Error;
    type SerializeSeq = S::SerializeSeq;
    type SerializeTuple = S::SerializeTuple;
    type SerializeTupleStruct = S::SerializeTupleStruct;
    type SerializeTupleVariant = S::SerializeTupleVariant;
    type SerializeMap = S::SerializeMap;
    type SerializeStruct = ReplaceTopFieldStruct<S::SerializeStruct, R>;
    type SerializeStructVariant = S::SerializeStructVariant;

    fn serialize_bool(self, v: bool) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_bool(v)
    }
    fn serialize_i8(self, v: i8) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_i8(v)
    }
    fn serialize_i16(self, v: i16) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_i16(v)
    }
    fn serialize_i32(self, v: i32) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_i32(v)
    }
    fn serialize_i64(self, v: i64) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_i64(v)
    }
    fn serialize_i128(self, v: i128) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_i128(v)
    }
    fn serialize_u8(self, v: u8) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_u8(v)
    }
    fn serialize_u16(self, v: u16) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_u16(v)
    }
    fn serialize_u32(self, v: u32) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_u32(v)
    }
    fn serialize_u64(self, v: u64) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_u64(v)
    }
    fn serialize_u128(self, v: u128) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_u128(v)
    }
    fn serialize_f32(self, v: f32) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_f32(v)
    }
    fn serialize_f64(self, v: f64) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_f64(v)
    }
    fn serialize_char(self, v: char) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_char(v)
    }
    fn serialize_str(self, v: &str) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_str(v)
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_bytes(v)
    }
    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_none()
    }
    fn serialize_some<T>(self, value: &T) -> Result<Self::Ok, Self::Error>
    where
        T: ?Sized + serde::Serialize,
    {
        self.inner.serialize_some(value)
    }
    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_unit()
    }
    fn serialize_unit_struct(self, name: &'static str) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_unit_struct(name)
    }
    fn serialize_unit_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner
            .serialize_unit_variant(name, variant_index, variant)
    }
    fn serialize_newtype_struct<T>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error>
    where
        T: ?Sized + serde::Serialize,
    {
        self.inner.serialize_newtype_struct(name, value)
    }
    fn serialize_newtype_variant<T>(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error>
    where
        T: ?Sized + serde::Serialize,
    {
        self.inner
            .serialize_newtype_variant(name, variant_index, variant, value)
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        self.inner.serialize_seq(len)
    }
    fn serialize_tuple(self, len: usize) -> Result<Self::SerializeTuple, Self::Error> {
        self.inner.serialize_tuple(len)
    }
    fn serialize_tuple_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        self.inner.serialize_tuple_struct(name, len)
    }
    fn serialize_tuple_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        self.inner
            .serialize_tuple_variant(name, variant_index, variant, len)
    }
    fn serialize_map(self, len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        self.inner.serialize_map(len)
    }
    fn serialize_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Ok(ReplaceTopFieldStruct {
            inner: self.inner.serialize_struct(name, len)?,
            replace_key: self.replace_key,
            replacement: self.replacement,
        })
    }
    fn serialize_struct_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        self.inner
            .serialize_struct_variant(name, variant_index, variant, len)
    }
    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

struct ThreadWithoutTurns<'a>(&'a SavedThread);

impl serde::Serialize for ThreadWithoutTurns<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(ReplaceTopFieldSerializer {
            inner: serializer,
            replace_key: "turns",
            replacement: EmptySeq,
        })
    }
}

struct ThreadsWithoutTurns<'a>(&'a [SavedThread]);

impl serde::Serialize for ThreadsWithoutTurns<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq as _;
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for thread in self.0 {
            seq.serialize_element(&ThreadWithoutTurns(thread))?;
        }
        seq.end()
    }
}

struct WorkspaceWithoutThreads<'a>(&'a SavedWorkspaceState);

impl serde::Serialize for WorkspaceWithoutThreads<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(ReplaceTopFieldSerializer {
            inner: serializer,
            replace_key: "threads",
            replacement: EmptySeq,
        })
    }
}

struct WorkspaceIndexView<'a>(&'a SavedWorkspaceState);

impl serde::Serialize for WorkspaceIndexView<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(ReplaceTopFieldSerializer {
            inner: serializer,
            replace_key: "threads",
            replacement: ThreadsWithoutTurns(&self.0.threads),
        })
    }
}

/// Serializa los metadatos de un `SavedThread` con `"turns": []` sin clonar ni mutar `thread`.
pub(super) fn write_thread_meta_json<W: Write>(
    writer: W,
    thread: &SavedThread,
) -> Result<(), String> {
    serde_json::to_writer(writer, &ThreadWithoutTurns(thread)).map_err(|e| e.to_string())
}

/// Serializa los metadatos globales de `SavedWorkspaceState` con `"threads": []` sin clonar.
pub(super) fn write_workspace_meta_json<W: Write>(
    writer: W,
    state: &SavedWorkspaceState,
) -> Result<(), String> {
    serde_json::to_writer(writer, &WorkspaceWithoutThreads(state)).map_err(|e| e.to_string())
}

/// Serializa `workspace_index.json` (todos los hilos con `"turns": []`) sin clonar `state`.
pub(super) fn serialize_workspace_index_bytes(
    state: &SavedWorkspaceState,
) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&WorkspaceIndexView(state)).map_err(|e| e.to_string())
}

/// Hash FNV-1a sin asignaciones de todo `SavedWorkspaceState` combinando los metadatos
/// del índice con `turn_hashes` precomputados (evita recorrer los turnos dos veces).
pub(super) fn hash_workspace_state_with_turn_hashes(
    state: &SavedWorkspaceState,
    turn_hashes: &[u64],
) -> u64 {
    let mut w = Fnv1aWriter::new();
    let _ = serde_json::to_writer(&mut w, &WorkspaceIndexView(state));
    for &th in turn_hashes {
        w.write_bytes(&th.to_le_bytes());
    }
    w.finish()
}

pub(super) fn truncate_chars_in_place(s: &mut String, max_chars: usize) {
    if s.len() <= max_chars {
        return;
    }
    if let Some((byte_idx, _)) = s.char_indices().nth(max_chars) {
        s.truncate(byte_idx);
        s.push('…');
    }
}

pub(super) fn state_needs_compaction(state: &SavedWorkspaceState) -> bool {
    for thread in &state.threads {
        let keep_from = thread.turns.len().saturating_sub(KEEP_FULL_RECENT_TURNS);
        for turn in thread.turns.iter().take(keep_from) {
            if turn.was_active {
                continue;
            }
            if turn.thinking_text.len() > MAX_OLD_THINKING_CHARS
                && turn
                    .thinking_text
                    .char_indices()
                    .nth(MAX_OLD_THINKING_CHARS)
                    .is_some()
            {
                return true;
            }
            for mf in &turn.modified_files {
                if let Some(snippet) = mf.snippet.as_ref()
                    && snippet.len() > MAX_OLD_SNIPPET_CHARS
                    && snippet.char_indices().nth(MAX_OLD_SNIPPET_CHARS).is_some()
                {
                    return true;
                }
            }
            if turn.tools.len() > MAX_OLD_TOOLS {
                return true;
            }
        }
    }
    false
}

/// Evita clonar `SavedWorkspaceState` cuando todos los turnos antiguos ya cumplen los límites
/// de compactación en disco.
pub(super) fn compact_cow(state: &SavedWorkspaceState) -> Cow<'_, SavedWorkspaceState> {
    if state_needs_compaction(state) {
        let mut owned = state.clone();
        compact_state_for_disk(&mut owned);
        Cow::Owned(owned)
    } else {
        Cow::Borrowed(state)
    }
}

/// Recorta metadatos históricos voluminosos (razonamiento, diffs, logs de herramientas) en
/// turnos antiguos ya finalizados, manteniendo intactos los últimos 4 turnos y todo el Markdown.
pub fn compact_state_for_disk(state: &mut SavedWorkspaceState) {
    for thread in &mut state.threads {
        let keep_from = thread.turns.len().saturating_sub(KEEP_FULL_RECENT_TURNS);
        for turn in thread.turns.iter_mut().take(keep_from) {
            if turn.was_active {
                continue;
            }
            truncate_chars_in_place(&mut turn.thinking_text, MAX_OLD_THINKING_CHARS);
            for mf in &mut turn.modified_files {
                if let Some(snippet) = mf.snippet.as_mut() {
                    truncate_chars_in_place(snippet, MAX_OLD_SNIPPET_CHARS);
                }
            }
            if turn.tools.len() > MAX_OLD_TOOLS {
                let drop_n = turn.tools.len() - MAX_OLD_TOOLS;
                turn.tools.drain(..drop_n);
            }
        }
    }
}

/// Carga el borrador del compositor desde una ruta específica.
pub fn load_composer_draft_from(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Guarda el borrador del compositor de forma atómica en una ruta específica.
pub fn save_composer_draft_to(path: &Path, text: &str) {
    let _ = atomic_write_bytes(path, text.as_bytes());
}

/// Carga el borrador del compositor desde `app_data_dir()`.
pub fn load_composer_draft() -> String {
    load_composer_draft_from(&composer_draft_path())
}

/// Guarda el borrador del compositor en `app_data_dir()`.
pub fn save_composer_draft(text: &str) {
    save_composer_draft_to(&composer_draft_path(), text);
}

/// Lee un archivo JSON de estado del espacio de trabajo desde la ruta indicada.
pub fn load_workspace_state_from(path: &Path) -> Option<SavedWorkspaceState> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn serialize_workspace_state(state: &SavedWorkspaceState) -> Result<Vec<u8>, String> {
    let compacted = compact_cow(state);
    serde_json::to_vec(compacted.as_ref()).map_err(|e| e.to_string())
}

/// Serializa y guarda de forma atómica el estado monolítico en la ruta indicada.
pub fn save_workspace_state_to(path: &Path, state: &SavedWorkspaceState) -> Result<(), String> {
    let json = serialize_workspace_state(state)?;
    atomic_write_bytes(path, &json)
}
