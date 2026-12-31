//! Streaming de dictado en vivo con TinyASR (`$0` local ES+EN) para [`super::VoiceRecorder`].
//!
//! Recibe audio mono 16 kHz desde el callback `cpal` sin bloquearlo, emite parciales en
//! tiempo real y finaliza con puntuación al detener la grabación.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use crate::tiny_asr::{TinyAsrLanguage, TinyAsrStream, TinyAsrStreamEvent};

/// Estado compartido del texto dictado en vivo mientras la grabación está activa.
#[derive(Default)]
struct LiveDictationState {
    committed: String,
    partial: String,
}

impl LiveDictationState {
    fn combined(&self) -> String {
        merge_voice_draft(&self.committed, &self.partial)
    }

    fn apply_event(&mut self, ev: TinyAsrStreamEvent) -> bool {
        match ev {
            TinyAsrStreamEvent::Partial(text) => {
                let clean = text.trim().to_string();
                if clean.is_empty() || self.partial == clean {
                    return false;
                }
                self.partial = clean;
                true
            }
            TinyAsrStreamEvent::Final { text, .. } => {
                let clean = text.trim();
                self.partial.clear();
                if clean.is_empty() {
                    return false;
                }
                self.committed = merge_voice_draft(&self.committed, clean);
                true
            }
        }
    }
}

/// Hilo de reconocimiento streaming asociado a una grabación activa.
pub(super) struct LiveDictationHandle {
    state: Arc<Mutex<LiveDictationState>>,
    revision: Arc<AtomicU64>,
    worker: Option<std::thread::JoinHandle<Option<String>>>,
}

impl LiveDictationHandle {
    /// Arranca el worker TinyASR y devuelve `(handle, sender_pcm_16k)`.
    /// Cuando el callback de audio suelta `sender_pcm_16k`, el worker hace `flush_utterance` y termina.
    pub(super) fn spawn(prefer_spanish: bool) -> (Self, mpsc::Sender<Vec<f32>>) {
        let (audio_tx, audio_rx) = mpsc::channel::<Vec<f32>>();
        let state = Arc::new(Mutex::new(LiveDictationState::default()));
        let revision = Arc::new(AtomicU64::new(0));
        let state_bg = Arc::clone(&state);
        let rev_bg = Arc::clone(&revision);

        let worker = std::thread::Builder::new()
            .name("cockpit-voice-asr".into())
            .spawn(move || run_live_asr_worker(audio_rx, state_bg, rev_bg, prefer_spanish))
            .ok();

        (Self { state, revision, worker }, audio_tx)
    }

    /// Devuelve `(revisión_monotónica, texto_vivo_actual)` sin bloquear el hilo de UI.
    pub(super) fn snapshot(&self) -> (u64, String) {
        let rev = self.revision.load(Ordering::Relaxed);
        let text = self
            .state
            .lock()
            .map(|s| s.combined())
            .unwrap_or_default();
        (rev, text)
    }

    /// Espera al flush final tras cerrar la captura de audio y devuelve el texto consolidado.
    pub(super) fn finish(mut self) -> Option<String> {
        if let Some(handle) = self.worker.take()
            && let Ok(res) = handle.join()
        {
            return res;
        }
        let text = self
            .state
            .lock()
            .map(|s| s.combined())
            .unwrap_or_default();
        (!text.trim().is_empty()).then_some(text)
    }
}

fn run_live_asr_worker(
    audio_rx: mpsc::Receiver<Vec<f32>>,
    state: Arc<Mutex<LiveDictationState>>,
    revision: Arc<AtomicU64>,
    prefer_spanish: bool,
) -> Option<String> {
    let engine = match crate::tiny_asr::shared_engine(|_, _| {}) {
        Ok(e) => e,
        Err(err) => {
            tracing::warn!(target: "voice", "Live TinyASR unavailable: {err}");
            // Drain channel until capture stops so sender never sees unexpected error.
            while audio_rx.recv().is_ok() {}
            return None;
        }
    };
    let mut stream = match TinyAsrStream::new(engine, TinyAsrLanguage::AutoEsEn, prefer_spanish) {
        Ok(s) => s,
        Err(err) => {
            tracing::warn!(target: "voice", "Live TinyAsrStream init error: {err}");
            while audio_rx.recv().is_ok() {}
            return None;
        }
    };

    // Feed ~100ms frames (1600 samples @ 16 kHz) for crisp real-time word-by-word updates.
    const STEP_SAMPLES: usize = 1_600;
    let mut pending = Vec::<f32>::with_capacity(STEP_SAMPLES * 2);

    while let Ok(chunk) = audio_rx.recv() {
        pending.extend_from_slice(&chunk);
        while pending.len() >= STEP_SAMPLES {
            let frame: Vec<f32> = pending.drain(..STEP_SAMPLES).collect();
            let events = stream.push(&frame);
            apply_events(&state, &revision, events);
        }
    }

    if !pending.is_empty() {
        let events = stream.push(&pending);
        apply_events(&state, &revision, events);
    }
    let final_events = stream.flush_utterance();
    apply_events(&state, &revision, final_events);

    let final_text = state
        .lock()
        .map(|s| s.combined())
        .unwrap_or_default()
        .trim()
        .to_string();
    (!final_text.is_empty()).then_some(final_text)
}

fn apply_events(
    state: &Arc<Mutex<LiveDictationState>>,
    revision: &Arc<AtomicU64>,
    events: Vec<TinyAsrStreamEvent>,
) {
    if events.is_empty() {
        return;
    }
    if let Ok(mut guard) = state.lock() {
        let mut changed = false;
        for ev in events {
            if guard.apply_event(ev) {
                changed = true;
            }
        }
        if changed {
            revision.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Combina un borrador previo con texto dictado en vivo sin duplicar espacios.
pub fn merge_voice_draft(base: &str, spoken: &str) -> String {
    let spoken = spoken.trim();
    if spoken.is_empty() {
        return base.to_string();
    }
    if base.trim().is_empty() {
        return spoken.to_string();
    }
    if base.ends_with(char::is_whitespace) {
        format!("{base}{spoken}")
    } else {
        format!("{base} {spoken}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_dictation_state_streams_partials_and_commits_cleanly() {
        let mut st = LiveDictationState::default();
        assert!(st.apply_event(TinyAsrStreamEvent::Partial("Hola".into())));
        assert_eq!(st.combined(), "Hola");
        assert!(!st.apply_event(TinyAsrStreamEvent::Partial("Hola".into())));
        assert!(st.apply_event(TinyAsrStreamEvent::Partial("Hola mundo".into())));
        assert_eq!(st.combined(), "Hola mundo");
        assert!(st.apply_event(TinyAsrStreamEvent::Final {
            text: "Hola mundo.".into(),
            lang: "es".into(),
        }));
        assert_eq!(st.combined(), "Hola mundo.");
        assert!(st.apply_event(TinyAsrStreamEvent::Partial("¿Cómo estás".into())));
        assert_eq!(st.combined(), "Hola mundo. ¿Cómo estás");
        assert!(st.apply_event(TinyAsrStreamEvent::Final {
            text: "¿Cómo estás?".into(),
            lang: "es".into(),
        }));
        assert_eq!(st.combined(), "Hola mundo. ¿Cómo estás?");
    }
}
