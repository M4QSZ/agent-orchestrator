//! Motor compartido `TinyAsrEngine` (ES + EN con detección automática `tinylid` + streaming `Session` + `Transcription`).

use std::sync::{Arc, OnceLock};

use super::download::{ModelPaths, ensure_models_in, model_dir};

static ENGINE_CACHE: OnceLock<Arc<TinyAsrEngine>> = OnceLock::new();

/// Idioma objetivo o detección automática bilingüe ES/EN.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TinyAsrLanguage {
    #[default]
    AutoEsEn,
    Spanish,
    English,
}

impl TinyAsrLanguage {
    pub fn fallback_code(self, prefer_spanish: bool) -> &'static str {
        match self {
            Self::Spanish => "es",
            Self::English => "en",
            Self::AutoEsEn => if prefer_spanish { "es" } else { "en" },
        }
    }
}

/// Evento incremental emitido por [`TinyAsrStream`] durante dictado o Dive In en vivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TinyAsrStreamEvent {
    /// Hipótesis en vivo de la frase abierta (reemplaza la parcial anterior).
    Partial(String),
    /// Frase finalizada tras EOU/pausa natural con puntuación y mayúsculas.
    Final { text: String, lang: String },
}

/// Instancia inmutable compartida de TinyASR (modelos ES, EN y TinyLID).
pub struct TinyAsrEngine {
    es_models: Arc<tinyasr::Models>,
    en_models: Arc<tinyasr::Models>,
    lid: Option<Arc<tinyasr::lid::Model>>,
}

impl TinyAsrEngine {
    /// Carga los modelos desde rutas locales ya descomprimidas (streaming por tensor para mínima RAM).
    pub fn load(paths: &ModelPaths) -> Result<Self, String> {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(2);

        let mut es = tinyasr::Models::load_file(&paths.es_asr_path, &paths.vad_path)
            .map_err(|e| format!("Error cargando modelo TinyASR ES: {e}"))?;
        es.set_threads(threads);
        let es_arc = Arc::new(es);

        let en_arc = if paths.en_asr_path == paths.es_asr_path {
            Arc::clone(&es_arc)
        } else {
            let mut en = tinyasr::Models::load_file(&paths.en_asr_path, &paths.vad_path)
                .map_err(|e| format!("Error cargando modelo TinyASR EN: {e}"))?;
            en.set_threads(threads);
            Arc::new(en)
        };

        let lid = if let Some(lid_p) = &paths.lid_path {
            match (std::fs::read(lid_p), std::fs::read(&paths.vad_path)) {
                (Ok(lid_bytes), Ok(vad_bytes)) => match tinyasr::lid::Model::from_bytes(&lid_bytes) {
                    Ok(mut m) => {
                        let _ = m.set_vad(&vad_bytes);
                        m.set_threads(threads);
                        Some(Arc::new(m))
                    }
                    Err(err) => {
                        tracing::warn!(target: "tiny_asr", "TinyLID load error: {err}");
                        None
                    }
                },
                _ => None,
            }
        } else {
            None
        };

        Ok(Self { es_models: es_arc, en_models: en_arc, lid })
    }

    pub fn models_for(&self, lang: &str) -> &Arc<tinyasr::Models> {
        if lang.eq_ignore_ascii_case("en") {
            &self.en_models
        } else {
            &self.es_models
        }
    }

    /// Detecta automáticamente entre `"es"` y `"en"` usando TinyLID + Silero VAD (0 ruido/silencio).
    pub fn detect_es_en(&self, pcm_16k: &[f32], fallback: &str) -> (String, f32) {
        if pcm_16k.len() < 4_800 {
            return (fallback.to_string(), 0.5);
        }
        if let Some(lid) = &self.lid
            && let Some((lang, prob)) = lid.detect(pcm_16k, &["es", "en"])
            && prob >= 0.55
        {
            return (lang, prob);
        }
        (fallback.to_string(), 0.5)
    }

    /// Transcribe una grabación completa (16 kHz mono f32) en modo segunda pasada completa (`beam=4`).
    pub fn transcribe_f32_16k(
        &self,
        pcm_16k: &[f32],
        lang_pref: TinyAsrLanguage,
        prefer_spanish: bool,
    ) -> Result<(String, String), String> {
        if pcm_16k.len() < 1_600 {
            return Ok((String::new(), lang_pref.fallback_code(prefer_spanish).to_string()));
        }
        let lang = match lang_pref {
            TinyAsrLanguage::Spanish => "es".to_string(),
            TinyAsrLanguage::English => "en".to_string(),
            TinyAsrLanguage::AutoEsEn => {
                self.detect_es_en(pcm_16k, if prefer_spanish { "es" } else { "en" }).0
            }
        };
        let models = self.models_for(&lang);
        let mut tr = tinyasr::Transcription::new(models.as_ref(), &lang, tinyasr::DEFAULT_BEAM)?;
        tr.push(pcm_16k);
        tr.finish();
        let mut all_words = Vec::new();
        for piece in tr {
            all_words.extend(piece);
        }
        let text = clean_transcript(&words_to_text(&all_words));
        Ok((text, lang))
    }
}

/// Obtiene o inicializa (descargando una sola vez si falta) el motor global de TinyASR.
pub fn shared_engine(
    on_progress: impl FnMut(&str, u8),
) -> Result<Arc<TinyAsrEngine>, String> {
    if let Some(cached) = ENGINE_CACHE.get() {
        return Ok(Arc::clone(cached));
    }
    let paths = ensure_models_in(&model_dir(), on_progress)?;
    let engine = Arc::new(TinyAsrEngine::load(&paths)?);
    let _ = ENGINE_CACHE.set(Arc::clone(&engine));
    Ok(ENGINE_CACHE.get().map(Arc::clone).unwrap_or(engine))
}

/// Une palabras de `tinyasr::Word` respetando `word.join` y espacios limpios.
pub fn words_to_text(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for w in words {
        let piece = w.text.trim();
        if piece.is_empty() {
            continue;
        }
        let starts_punct = piece
            .chars()
            .next()
            .is_some_and(|c| matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']'));
        if !out.is_empty() && !w.join && !starts_punct && !out.ends_with('\n') {
            out.push(' ');
        }
        out.push_str(piece);
    }
    out.trim().to_string()
}

/// Limpia artefactos de silencio/fin de turno como `"..."` sueltos o back-channels vacíos.
pub fn clean_transcript(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches("...").trim();
    if trimmed.is_empty() || !trimmed.chars().any(char::is_alphanumeric) {
        return String::new();
    }
    trimmed.to_string()
}

/// Sesión de streaming bilingüe ES/EN con detección natural de fin de frase (Silero VAD + EOU)
/// y cambio automático de idioma por frase cuando el usuario alterna entre español e inglés.
pub struct TinyAsrStream {
    engine: Arc<TinyAsrEngine>,
    lang_pref: TinyAsrLanguage,
    active_lang: String,
    session: Option<OwnedSession>,
    utterance_pcm: Vec<f32>,
    committed_words: Vec<tinyasr::Word>,
    last_partial: String,
}

/// Wrapper seguro que mantiene `Arc<tinyasr::Models>` vivo junto al `Session<'static>` derivado.
struct OwnedSession {
    // Drop order matters: `session` MUST be declared before `_models` so it drops first!
    session: tinyasr::Session<'static>,
    _models: Arc<tinyasr::Models>,
}

impl OwnedSession {
    fn new(models: Arc<tinyasr::Models>, lang: &str) -> Result<Self, String> {
        let ptr: *const tinyasr::Models = Arc::as_ptr(&models);
        // SAFETY: `_models` stays pinned on the heap inside `Arc` and is dropped AFTER `session`.
        let static_ref: &'static tinyasr::Models = unsafe { &*ptr };
        let opts = tinyasr::Options {
            beam: 2, // Fast real-time beam for live Dive In responsiveness.
            ..Default::default()
        };
        let session = tinyasr::Session::new(static_ref, lang, opts)?;
        Ok(Self { session, _models: models })
    }
}

impl TinyAsrStream {
    pub fn new(
        engine: Arc<TinyAsrEngine>,
        lang_pref: TinyAsrLanguage,
        prefer_spanish: bool,
    ) -> Result<Self, String> {
        let active_lang = lang_pref.fallback_code(prefer_spanish).to_string();
        let session = OwnedSession::new(Arc::clone(engine.models_for(&active_lang)), &active_lang)?;
        Ok(Self {
            engine,
            lang_pref,
            active_lang,
            session: Some(session),
            utterance_pcm: Vec::with_capacity(16_000 * 6),
            committed_words: Vec::new(),
            last_partial: String::new(),
        })
    }

    pub fn active_lang(&self) -> &str {
        &self.active_lang
    }

    /// Alimenta audio PCM 16 kHz mono `f32` y devuelve parciales en vivo o frases finalizadas por EOU.
    pub fn push(&mut self, pcm_16k: &[f32]) -> Vec<TinyAsrStreamEvent> {
        if pcm_16k.is_empty() {
            return Vec::new();
        }
        // Keep bounded utterance buffer (~15s max) for language switch re-decode if needed.
        if self.utterance_pcm.len() < 16_000 * 15 {
            self.utterance_pcm.extend_from_slice(pcm_16k);
        }
        let events = match self.session.as_mut() {
            Some(s) => s.session.push(pcm_16k),
            None => return Vec::new(),
        };
        self.handle_events(events)
    }

    /// Fuerza el cierre de la frase actual (ej. al soltar Push-to-Talk) y reinicia el stream limpio.
    pub fn flush_utterance(&mut self) -> Vec<TinyAsrStreamEvent> {
        let events = match self.session.as_mut() {
            Some(s) => s.session.finish(),
            None => Vec::new(),
        };
        let mut out = self.handle_events(events);
        if !self.committed_words.is_empty() {
            if let Some(ev) = self.finalize_utterance() {
                out.push(ev);
            }
        }
        self.reset_session();
        out
    }

    fn handle_events(&mut self, events: Vec<tinyasr::Event>) -> Vec<TinyAsrStreamEvent> {
        let mut out = Vec::new();
        let mut saw_eou = false;

        for ev in events {
            match ev {
                tinyasr::Event::Commit(words) => {
                    if !words.is_empty() {
                        self.committed_words.extend(words);
                        let partial = clean_transcript(&words_to_text(&self.committed_words));
                        if !partial.is_empty() && partial != self.last_partial {
                            self.last_partial = partial.clone();
                            out.push(TinyAsrStreamEvent::Partial(partial));
                        }
                    }
                }
                tinyasr::Event::Replace(words) => {
                    self.committed_words = words;
                    let partial = clean_transcript(&words_to_text(&self.committed_words));
                    if !partial.is_empty() && partial != self.last_partial {
                        self.last_partial = partial.clone();
                        out.push(TinyAsrStreamEvent::Partial(partial));
                    }
                }
                tinyasr::Event::Partial { open, tail } => {
                    let mut combined = self.committed_words.clone();
                    combined.extend(open);
                    combined.extend(tail);
                    let partial = clean_transcript(&words_to_text(&combined));
                    if !partial.is_empty() && partial != self.last_partial {
                        self.last_partial = partial.clone();
                        out.push(TinyAsrStreamEvent::Partial(partial));
                    }
                }
                tinyasr::Event::Eou { p, .. } if p >= 0.5 => {
                    saw_eou = true;
                }
                tinyasr::Event::Eou { .. } => {}
            }
        }

        // Only finalize a full utterance on EOU (or 12s safety cap) so mid-sentence Zipformer2
        // Commit chunks never slice one spoken command into multiple duplicate dispatches.
        let hit_max_len = self.utterance_pcm.len() >= 16_000 * 12;
        if (saw_eou || hit_max_len) && !self.committed_words.is_empty() {
            if let Some(ev) = self.finalize_utterance() {
                out.push(ev);
            }
        }
        out
    }

    fn finalize_utterance(&mut self) -> Option<TinyAsrStreamEvent> {
        let streamed = clean_transcript(&words_to_text(&self.committed_words));
        let pcm = std::mem::take(&mut self.utterance_pcm);
        self.committed_words.clear();
        self.last_partial.clear();

        if streamed.is_empty() && pcm.len() < 4_800 {
            return None;
        }

        // Skip expensive AutoEsEn re-decode when the streamed text already matches a
        // deterministic local voice reflex (saves ~300-500ms on instant commands).
        let is_instant_reflex = !streamed.is_empty()
            && crate::live_voice::voice_reflex::parse_voice_reflex(&streamed).is_some();

        // Auto bilingual ES <-> EN switch: if user clearly spoke the other language, re-decode cleanly
        // with full-context pass and pivot the streaming session to that language.
        if !is_instant_reflex && self.lang_pref == TinyAsrLanguage::AutoEsEn && pcm.len() >= 8_000 {
            let (detected, prob) = self.engine.detect_es_en(&pcm, &self.active_lang);
            if prob >= 0.72 && detected != self.active_lang {
                let lang_enum = if detected == "en" {
                    TinyAsrLanguage::English
                } else {
                    TinyAsrLanguage::Spanish
                };
                if let Ok((redecoded, _)) = self.engine.transcribe_f32_16k(&pcm, lang_enum, detected == "es")
                    && !redecoded.is_empty()
                {
                    self.active_lang = detected.clone();
                    self.reset_session();
                    return Some(TinyAsrStreamEvent::Final { text: redecoded, lang: detected });
                }
            }
        }

        if streamed.is_empty() {
            None
        } else {
            Some(TinyAsrStreamEvent::Final { text: streamed, lang: self.active_lang.clone() })
        }
    }

    fn reset_session(&mut self) {
        self.utterance_pcm.clear();
        self.committed_words.clear();
        self.last_partial.clear();
        let models = Arc::clone(self.engine.models_for(&self.active_lang));
        self.session = OwnedSession::new(models, &self.active_lang).ok();
    }
}
