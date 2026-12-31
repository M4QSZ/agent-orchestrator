//! Grabador de notas de voz unificado con `cpal` (WASAPI / CoreAudio / ALSA) y transcripción
//! local `$0` bilingüe ES+EN con **TinyASR** en streaming (con fallback automático a Groq/OpenAI).

mod capture;
mod live_stream;
mod transcribe;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};

pub use crate::voice_playback::{play_audio_file, stop_audio_playback};
pub use live_stream::merge_voice_draft;
pub use transcribe::{
    TranscriptionEndpoint, find_groq_key_in_home, parse_whisper_response, transcribe_audio_file,
};

/// Grabador de audio PCM 16 kHz mono con medición RMS y dictado streaming en vivo.
pub struct VoiceRecorder {
    stop_tx: mpsc::Sender<mpsc::Sender<Result<PathBuf, String>>>,
    rms_bits: Arc<AtomicU32>,
    live: Option<live_stream::LiveDictationHandle>,
}

impl VoiceRecorder {
    fn from_parts(
        stop_tx: mpsc::Sender<mpsc::Sender<Result<PathBuf, String>>>,
        rms_bits: Arc<AtomicU32>,
        live: Option<live_stream::LiveDictationHandle>,
    ) -> Self {
        Self { stop_tx, rms_bits, live }
    }

    /// Inicia captura unificada `cpal` 16 kHz mono (WASAPI/CoreAudio/ALSA) con dictado en vivo ES+EN.
    pub fn start() -> Result<Self, String> {
        Self::start_with_language(true)
    }

    /// Inicia captura con pista de idioma inicial (`prefer_spanish`) para el streaming TinyASR.
    pub fn start_with_language(prefer_spanish: bool) -> Result<Self, String> {
        #[cfg(not(target_os = "windows"))]
        {
            capture::start_cpal_recorder(prefer_spanish).or_else(|_| capture::start_unix_recorder())
        }
        #[cfg(target_os = "windows")]
        {
            capture::start_cpal_recorder(prefer_spanish)
        }
    }

    /// Nivel RMS suavizado `[0.0, 1.0]` del micrófono mientras graba.
    pub fn rms_level(&self) -> f32 {
        f32::from_bits(self.rms_bits.load(Ordering::Relaxed))
    }

    /// Devuelve `(revisión, texto_en_vivo)` actualizado en tiempo real mientras hablas.
    pub fn live_snapshot(&self) -> (u64, String) {
        self.live
            .as_ref()
            .map(live_stream::LiveDictationHandle::snapshot)
            .unwrap_or((0, String::new()))
    }

    /// Detiene la grabación y devuelve la ruta del WAV 16 kHz mono generado en disco.
    pub fn stop(self) -> Result<PathBuf, String> {
        let (wav_res, _live) = self.stop_with_live();
        wav_res
    }

    fn stop_with_live(mut self) -> (Result<PathBuf, String>, Option<String>) {
        let (tx, rx) = mpsc::channel();
        let wav_res = match self.stop_tx.send(tx) {
            Ok(()) => rx
                .recv()
                .map_err(|_| "No se pudo finalizar el archivo de audio.".to_string())
                .and_then(|r| r),
            Err(_) => Err("La sesión de grabación ya terminó.".to_string()),
        };
        let streamed = self.live.take().and_then(live_stream::LiveDictationHandle::finish);
        (wav_res, streamed)
    }
}

/// Detiene la grabación, devuelve el texto streaming TinyASR si ya existe (instantáneo) o cae a
/// transcripción completa WAV (TinyASR -> Groq/OpenAI) y limpia el WAV temporal.
pub fn stop_and_transcribe(recorder: VoiceRecorder, proxy: Option<&str>) -> Result<String, String> {
    let (wav_res, streamed) = recorder.stop_with_live();
    match wav_res {
        Ok(wav) => {
            let res = match streamed {
                Some(text) if !text.trim().is_empty() => Ok(text),
                _ => transcribe::transcribe_wav(&wav, proxy),
            };
            let _ = std::fs::remove_file(&wav);
            res
        }
        Err(err) => match streamed {
            Some(text) if !text.trim().is_empty() => Ok(text),
            _ => Err(err),
        },
    }
}

/// Attempts to execute a short spoken transcript as an instant local computer-control reflex (<10ms).
pub fn execute_quick_voice_command(
    transcript: &str,
    pc_control_enabled: bool,
) -> Option<Result<String, String>> {
    let reflex = crate::live_voice::voice_reflex::parse_voice_reflex(transcript)?;
    if !pc_control_enabled && !matches!(reflex, crate::live_voice::voice_reflex::VoiceReflex::Abort) {
        return None;
    }
    Some(crate::live_voice::voice_reflex::execute_voice_reflex(&reflex))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_groq_key_and_parses_whisper_json() {
        let root = std::env::temp_dir().join(format!("voicetest-{}", std::process::id()));
        let dir = root.join(".local").join("share").join("opencode");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("account.json"),
            r#"{"accounts":{"a1":{"serviceID":"groq","credential":{"key":"gsk_test_123"}}}}"#,
        )
        .unwrap();
        assert_eq!(find_groq_key_in_home(&root).as_deref(), Some("gsk_test_123"));
        assert_eq!(parse_whisper_response(r#"{"text":" Hola mundo "}"#).unwrap(), "Hola mundo");
        assert!(parse_whisper_response(r#"{"error":{"message":"bad key"}}"#).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn merge_voice_draft_avoids_duplicate_spaces() {
        assert_eq!(merge_voice_draft("", "hola mundo"), "hola mundo");
        assert_eq!(merge_voice_draft("  ", "hola"), "hola");
        assert_eq!(merge_voice_draft("Hola", "mundo"), "Hola mundo");
        assert_eq!(merge_voice_draft("Hola ", "mundo"), "Hola mundo");
        assert_eq!(merge_voice_draft("Hola", "   "), "Hola");
    }
}
