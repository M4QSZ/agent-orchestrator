//! Transcripción de archivos de audio: TinyASR local (`$0`, ES+EN) con fallback Groq/OpenAI Whisper.

use std::path::{Path, PathBuf};

use crate::tiny_asr::TinyAsrLanguage;

pub enum TranscriptionEndpoint {
    Groq(String),
    OpenAi(String),
}

pub fn find_groq_key_in_home(home: &Path) -> Option<String> {
    let dir = home.join(".local").join("share").join("opencode");
    if let Ok(raw) = std::fs::read_to_string(dir.join("account.json"))
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(accounts) = v.get("accounts").and_then(|a| a.as_object())
    {
        for item in accounts.values() {
            if item.get("serviceID").and_then(|s| s.as_str()) == Some("groq")
                && let Some(key) = item
                    .get("credential")
                    .and_then(|c| c.get("key"))
                    .and_then(|k| k.as_str())
                && !key.trim().is_empty()
            {
                return Some(key.trim().to_string());
            }
        }
    }
    if let Ok(raw) = std::fs::read_to_string(dir.join("auth.json"))
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(key) = v
            .get("groq")
            .and_then(|g| g.get("key"))
            .and_then(|k| k.as_str())
        && !key.trim().is_empty()
    {
        return Some(key.trim().to_string());
    }
    None
}

fn find_transcription_endpoint() -> Option<TranscriptionEndpoint> {
    if let Ok(k) = std::env::var("GROQ_API_KEY")
        && !k.trim().is_empty()
    {
        return Some(TranscriptionEndpoint::Groq(k.trim().to_string()));
    }
    if let Some(home) = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        && let Some(k) = find_groq_key_in_home(&home)
    {
        return Some(TranscriptionEndpoint::Groq(k));
    }
    if let Ok(k) = std::env::var("OPENAI_API_KEY")
        && !k.trim().is_empty()
    {
        return Some(TranscriptionEndpoint::OpenAi(k.trim().to_string()));
    }
    let cfg = crate::live_voice::load_config();
    if !cfg.openai_api_key.trim().is_empty() {
        return Some(TranscriptionEndpoint::OpenAi(
            cfg.openai_api_key.trim().to_string(),
        ));
    }
    None
}

pub fn parse_whisper_response(raw: &str) -> Result<String, String> {
    let v: serde_json::Value =
        serde_json::from_str(raw.trim()).map_err(|e| format!("Respuesta inválida de audio: {e}"))?;
    if let Some(err) = v
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return Err(err.to_string());
    }
    let text = v
        .get("text")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if text.is_empty() {
        return Err("No se detectó voz en la grabación.".into());
    }
    Ok(text)
}

fn audio_mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("ogg" | "oga" | "opus") => "audio/ogg",
        Some("mp3") => "audio/mpeg",
        Some("m4a" | "mp4") => "audio/mp4",
        Some("webm") => "audio/webm",
        Some("flac") => "audio/flac",
        _ => "audio/wav",
    }
}

/// Transcribe un archivo de audio (`.wav` con TinyASR local ES+EN primero; otros formatos o fallback vía Groq/OpenAI).
pub fn transcribe_audio_file(audio_path: &Path, proxy: Option<&str>) -> Result<String, String> {
    let meta = std::fs::metadata(audio_path)
        .map_err(|e| format!("No se pudo leer archivo de audio `{}`: {e}", audio_path.display()))?;
    if meta.len() < 256 {
        return Err("Nota de voz demasiado corta o vacía.".into());
    }
    let is_wav = audio_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"));

    let mut tiny_err: Option<String> = None;
    if is_wav {
        match crate::tiny_asr::decode_wav_to_16k_f32(audio_path)
            .and_then(|pcm| crate::tiny_asr::transcribe_f32_16k(&pcm, TinyAsrLanguage::AutoEsEn, true))
        {
            Ok(text) if !text.trim().is_empty() => return Ok(text),
            Ok(_) => return Err("No se detectó voz en la grabación.".into()),
            Err(err) => {
                tracing::warn!(target: "voice", "TinyASR fallback to cloud STT: {err}");
                tiny_err = Some(err);
            }
        }
    }

    let Some(endpoint) = find_transcription_endpoint() else {
        return Err(tiny_err.unwrap_or_else(|| {
            "TinyASR no disponible y no hay GROQ_API_KEY / OPENAI_API_KEY configurada.".into()
        }));
    };
    let (url, key, model) = match endpoint {
        TranscriptionEndpoint::Groq(k) => (
            "https://api.groq.com/openai/v1/audio/transcriptions",
            k,
            "whisper-large-v3-turbo",
        ),
        TranscriptionEndpoint::OpenAi(k) => (
            "https://api.openai.com/openai/v1/audio/transcriptions",
            k,
            "whisper-1",
        ),
    };
    let bearer = format!("Bearer {key}");
    let mime = audio_mime_for_path(audio_path);
    let resp = crate::http_client::post_multipart_file(
        url,
        &[("Authorization", bearer.as_str())],
        &[("model", model), ("response_format", "json")],
        "file",
        audio_path,
        mime,
        35,
        proxy,
    )
    .map_err(|e| format!("Error transcribiendo audio: {e}"))?;
    let stdout = resp.text_lossy();
    if !(200..300).contains(&resp.status) && stdout.trim().is_empty() {
        return Err(format!("Error transcribiendo audio: HTTP {}", resp.status));
    }
    parse_whisper_response(&stdout)
}

pub(super) fn transcribe_wav(wav: &Path, proxy: Option<&str>) -> Result<String, String> {
    let meta = std::fs::metadata(wav).map_err(|e| format!("No se pudo leer WAV: {e}"))?;
    if meta.len() < 1200 {
        return Err("Nota de voz demasiado corta.".into());
    }
    transcribe_audio_file(wav, proxy)
}
