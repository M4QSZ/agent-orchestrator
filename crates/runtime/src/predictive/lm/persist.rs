//! Persistencia binaria atómica (`CKLM` v1 raw / v2 gzip) y migración desde `AutocompleteUsage`.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

use super::ingest::ingest_user_text;
use super::langid::Lang;
use super::store::{NextCount, NgramStore};
use crate::autocomplete_usage::AutocompleteUsage;
use crate::workspace_state::atomic_write_bytes;

const MAGIC: &[u8; 4] = b"CKLM";
const VERSION_V1: u8 = 1;
const VERSION_V2_GZ: u8 = 2;

pub fn store_path_in(base_dir: &Path, lang: Lang) -> PathBuf {
    base_dir.join(format!("predictive_lm_{}.bin", lang.code()))
}

pub fn save_store_in(store: &NgramStore, base_dir: &Path, lang: Lang) -> Result<(), String> {
    let mut payload = Vec::with_capacity(4096);
    payload.push(u8::from(store.backfilled));
    put_u64(&mut payload, store.total_tokens);
    put_u64(&mut payload, store.total_unique_bigrams);
    put_u32(&mut payload, store.vocab.len() as u32);
    for i in 0..store.vocab.len() {
        put_str(&mut payload, &store.vocab[i]);
        put_str(&mut payload, &store.display[i]);
        put_u32(&mut payload, store.unigrams[i]);
        put_u32(&mut payload, store.cont_left[i]);
    }
    put_map_u32(&mut payload, &store.bigrams);
    put_map_u64(&mut payload, &store.trigrams);
    put_map_u64(&mut payload, &store.fourgrams);
    let mut out = Vec::with_capacity(payload.len() / 2 + 16);
    out.extend_from_slice(MAGIC);
    out.push(VERSION_V2_GZ);
    let mut enc = GzEncoder::new(out, Compression::fast());
    enc.write_all(&payload).map_err(|e| e.to_string())?;
    let compressed = enc.finish().map_err(|e| e.to_string())?;
    atomic_write_bytes(&store_path_in(base_dir, lang), &compressed).map_err(|e| e.to_string())
}

pub fn load_store_in(base_dir: &Path, lang: Lang) -> Option<NgramStore> {
    let bytes = std::fs::read(store_path_in(base_dir, lang)).ok()?;
    if bytes.len() < 16 || &bytes[..4] != MAGIC {
        return None;
    }
    let decoded_buf: Vec<u8>;
    let mut cur: &[u8] = match bytes[4] {
        VERSION_V1 => {
            if bytes.len() < 26 {
                return None;
            }
            &bytes[5..]
        }
        VERSION_V2_GZ => {
            let mut dec = GzDecoder::new(&bytes[5..]);
            let mut buf = Vec::new();
            dec.read_to_end(&mut buf).ok()?;
            if buf.len() < 21 {
                return None;
            }
            decoded_buf = buf;
            &decoded_buf
        }
        _ => return None,
    };
    let backfilled = take_u8(&mut cur)? != 0;
    let total_tokens = take_u64(&mut cur)?;
    let total_unique_bigrams = take_u64(&mut cur)?;
    let vocab_len = take_u32(&mut cur)? as usize;
    if vocab_len > 250_000 {
        return None;
    }
    let mut store = NgramStore {
        vocab: Vec::with_capacity(vocab_len),
        display: Vec::with_capacity(vocab_len),
        word_to_id: HashMap::with_capacity(vocab_len),
        prefix2: HashMap::with_capacity(vocab_len / 4 + 16),
        unigrams: Vec::with_capacity(vocab_len),
        cont_left: Vec::with_capacity(vocab_len),
        total_tokens,
        total_unique_bigrams,
        bigrams: HashMap::new(),
        trigrams: HashMap::new(),
        fourgrams: HashMap::new(),
        backfilled,
        triggers: super::triggers::TriggerIndex::default(),
    };
    for id in 0..vocab_len {
        let k = take_str(&mut cur)?;
        let d = take_str(&mut cur)?;
        let uni = take_u32(&mut cur)?;
        let cont = take_u32(&mut cur)?;
        store.word_to_id.insert(k.clone(), id as u32);
        store.vocab.push(k);
        store.display.push(d);
        store.unigrams.push(uni);
        store.cont_left.push(cont);
    }
    store.bigrams = take_map_u32(&mut cur)?;
    store.trigrams = take_map_u64(&mut cur)?;
    store.fourgrams = take_map_u64(&mut cur)?;
    store.sanitize_and_reindex();
    Some(store)
}

/// Migra frases ya acumuladas en `AutocompleteUsage` cuando el LM está vacío.
pub fn migrate_from_usage(
    store_es: &mut NgramStore,
    store_en: &mut NgramStore,
    usage: &AutocompleteUsage,
    default_es: bool,
) -> usize {
    let mut total = 0usize;
    for entry in usage.phrases.values() {
        let w = entry.count.clamp(1, 5);
        total += ingest_user_text(store_es, store_en, &entry.text, default_es, w, entry.last_used_secs);
    }
    total
}

fn put_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn put_u64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn put_str(b: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    put_u32(b, bytes.len() as u32);
    b.extend_from_slice(bytes);
}
fn put_entries(b: &mut Vec<u8>, entries: &[NextCount]) {
    put_u32(b, entries.len() as u32);
    for e in entries {
        put_u32(b, e.word_id);
        put_u32(b, e.count);
        put_u64(b, e.last_used_secs);
    }
}
fn put_map_u32(b: &mut Vec<u8>, m: &HashMap<u32, Vec<NextCount>>) {
    put_u32(b, m.len() as u32);
    for (&k, v) in m {
        put_u32(b, k);
        put_entries(b, v);
    }
}
fn put_map_u64(b: &mut Vec<u8>, m: &HashMap<u64, Vec<NextCount>>) {
    put_u32(b, m.len() as u32);
    for (&k, v) in m {
        put_u64(b, k);
        put_entries(b, v);
    }
}

fn take_u8(c: &mut &[u8]) -> Option<u8> {
    let (&v, rest) = c.split_first()?;
    *c = rest;
    Some(v)
}
fn take_u32(c: &mut &[u8]) -> Option<u32> {
    if c.len() < 4 { return None; }
    let v = u32::from_le_bytes(c[..4].try_into().ok()?);
    *c = &c[4..];
    Some(v)
}
fn take_u64(c: &mut &[u8]) -> Option<u64> {
    if c.len() < 8 { return None; }
    let v = u64::from_le_bytes(c[..8].try_into().ok()?);
    *c = &c[8..];
    Some(v)
}
fn take_str(c: &mut &[u8]) -> Option<String> {
    let len = take_u32(c)? as usize;
    if len > 256 || c.len() < len { return None; }
    let s = std::str::from_utf8(&c[..len]).ok()?.to_string();
    *c = &c[len..];
    Some(s)
}
fn take_entries(c: &mut &[u8]) -> Option<Vec<NextCount>> {
    let n = take_u32(c)? as usize;
    if n > 128 { return None; }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(NextCount {
            word_id: take_u32(c)?,
            count: take_u32(c)?,
            last_used_secs: take_u64(c)?,
        });
    }
    Some(out)
}
fn take_map_u32(c: &mut &[u8]) -> Option<HashMap<u32, Vec<NextCount>>> {
    let n = take_u32(c)? as usize;
    if n > 100_000 { return None; }
    let mut m = HashMap::with_capacity(n);
    for _ in 0..n {
        let k = take_u32(c)?;
        m.insert(k, take_entries(c)?);
    }
    Some(m)
}
fn take_map_u64(c: &mut &[u8]) -> Option<HashMap<u64, Vec<NextCount>>> {
    let n = take_u32(c)? as usize;
    if n > 100_000 { return None; }
    let mut m = HashMap::with_capacity(n);
    for _ in 0..n {
        let k = take_u64(c)?;
        m.insert(k, take_entries(c)?);
    }
    Some(m)
}
