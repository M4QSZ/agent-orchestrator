//! Grabador de notas de voz multiplataforma (Win32 MCI en Windows; `rec`/`sox`/`ffmpeg`/`arecord`
//! en macOS y Linux), transcripción rápida con Whisper vía `curl` y reproducción de previsualización.

use std::path::{Path, PathBuf};
#[cfg(not(target_os = "windows"))]
use std::process::Command;
use std::sync::mpsc;

#[cfg(not(target_os = "windows"))]
use std::sync::{Mutex, OnceLock};

#[cfg(not(target_os = "windows"))]
static UNIX_PLAY_CHILD: OnceLock<Mutex<Option<std::process::Child>>> = OnceLock::new();

/// Grabador de audio PCM 16 kHz mono controlado por canal para detener y guardar a WAV.
pub struct VoiceRecorder {
    stop_tx: mpsc::Sender<mpsc::Sender<Result<PathBuf, String>>>,
}

fn temp_voice_wav_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "cockpit-voice-{}-{}.wav",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ))
}

impl VoiceRecorder {
    /// Inicia captura de audio 16 kHz mono 16-bit PCM desde el micrófono predeterminado.
    pub fn start() -> Result<Self, String> {
        #[cfg(target_os = "windows")]
        {
            if unsafe { win::waveInGetNumDevs() } == 0 {
                return Err("No se detectó ningún micrófono conectado.".into());
            }
            let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
            let (stop_tx, stop_rx) = mpsc::channel::<mpsc::Sender<Result<PathBuf, String>>>();
            let wav_path = temp_voice_wav_path();

            std::thread::Builder::new()
                .name("cockpit-voice-mci".into())
                .spawn(move || {
                    let _ = win::mci("close cockpit_mic");
                    if let Err(e) = win::mci("open new type waveaudio alias cockpit_mic") {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                    let _ = win::mci(
                        "set cockpit_mic time format ms bitspersample 16 channels 1 samplespersec 16000",
                    );
                    if let Err(e) = win::mci("record cockpit_mic") {
                        let _ = win::mci("close cockpit_mic");
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                    let _ = ready_tx.send(Ok(()));

                    if let Ok(reply) = stop_rx.recv() {
                        let res = (|| -> Result<PathBuf, String> {
                            win::mci("stop cockpit_mic")?;
                            let quoted = wav_path.to_string_lossy().replace('"', "");
                            win::mci(&format!("save cockpit_mic \"{quoted}\""))?;
                            Ok(wav_path)
                        })();
                        let _ = win::mci("close cockpit_mic");
                        let _ = reply.send(res);
                    } else {
                        let _ = win::mci("stop cockpit_mic");
                        let _ = win::mci("close cockpit_mic");
                    }
                })
                .map_err(|e| format!("Error iniciando hilo de audio: {e}"))?;

            ready_rx
                .recv()
                .map_err(|_| "El grabador de audio se cerró inesperadamente.".to_string())??;
            Ok(Self { stop_tx })
        }

        #[cfg(not(target_os = "windows"))]
        {
            start_cpal_recorder().or_else(|_| start_unix_recorder())
        }
    }

    /// Detiene la grabación y devuelve la ruta del WAV generado en disco.
    pub fn stop(self) -> Result<PathBuf, String> {
        let (tx, rx) = mpsc::channel();
        self.stop_tx
            .send(tx)
            .map_err(|_| "La sesión de grabación ya terminó.".to_string())?;
        rx.recv()
            .map_err(|_| "No se pudo finalizar el archivo de audio.".to_string())?
    }
}

#[cfg(not(target_os = "windows"))]
fn write_pcm16_mono_wav(path: &Path, sample_rate: u32, pcm_le: &[u8]) -> Result<(), String> {
    let data_len = pcm_le.len() as u32;
    let riff_len = 36u32.saturating_add(data_len);
    let byte_rate = sample_rate * 2;
    let mut header = Vec::with_capacity(44 + pcm_le.len());
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&riff_len.to_le_bytes());
    header.extend_from_slice(b"WAVE");
    header.extend_from_slice(b"fmt ");
    header.extend_from_slice(&16u32.to_le_bytes());
    header.extend_from_slice(&1u16.to_le_bytes()); // PCM
    header.extend_from_slice(&1u16.to_le_bytes()); // mono
    header.extend_from_slice(&sample_rate.to_le_bytes());
    header.extend_from_slice(&byte_rate.to_le_bytes());
    header.extend_from_slice(&2u16.to_le_bytes()); // block align
    header.extend_from_slice(&16u16.to_le_bytes()); // bits/sample
    header.extend_from_slice(b"data");
    header.extend_from_slice(&data_len.to_le_bytes());
    header.extend_from_slice(pcm_le);
    std::fs::write(path, &header).map_err(|e| format!("No se pudo guardar WAV nativo: {e}"))
}

#[cfg(not(target_os = "windows"))]
fn start_cpal_recorder() -> Result<VoiceRecorder, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::{Arc, Mutex};

    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    let (stop_tx, stop_rx) = mpsc::channel::<mpsc::Sender<Result<PathBuf, String>>>();
    let wav_path = temp_voice_wav_path();

    std::thread::Builder::new()
        .name("cockpit-voice-cpal".into())
        .spawn(move || {
            let host = cpal::default_host();
            let Some(dev) = host.default_input_device() else {
                let _ = ready_tx.send(Err("No default input device.".into()));
                return;
            };
            let Ok(sup) = dev.default_input_config() else {
                let _ = ready_tx.send(Err("Unsupported input config.".into()));
                return;
            };
            let channels = sup.channels() as usize;
            let in_rate = sup.sample_rate().0;
            let config: cpal::StreamConfig = sup.config();
            let pcm_buf: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::with_capacity(64 * 1024)));
            let buf_cb = Arc::clone(&pcm_buf);
            let err_fn = |_| {};
            let stream_res = match sup.sample_format() {
                cpal::SampleFormat::F32 => dev.build_input_stream(
                    &config,
                    move |data: &[f32], _| {
                        let chunk = crate::live_voice::resample::resample_f32_to_pcm16le(
                            data, channels, in_rate, 16_000,
                        );
                        if let Ok(mut g) = buf_cb.lock()
                            && g.len() < 16_000 * 2 * 120
                        {
                            g.extend_from_slice(&chunk);
                        }
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::I16 => dev.build_input_stream(
                    &config,
                    move |data: &[i16], _| {
                        let f: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                        let chunk = crate::live_voice::resample::resample_f32_to_pcm16le(
                            &f, channels, in_rate, 16_000,
                        );
                        if let Ok(mut g) = buf_cb.lock()
                            && g.len() < 16_000 * 2 * 120
                        {
                            g.extend_from_slice(&chunk);
                        }
                    },
                    err_fn,
                    None,
                ),
                _ => {
                    let _ = ready_tx.send(Err("Unsupported cpal sample format.".into()));
                    return;
                }
            };
            let Ok(stream) = stream_res else {
                let _ = ready_tx.send(Err("Failed to build cpal input stream.".into()));
                return;
            };
            if stream.play().is_err() {
                let _ = ready_tx.send(Err("Failed to start cpal capture.".into()));
                return;
            }
            let _ = ready_tx.send(Ok(()));
            if let Ok(reply) = stop_rx.recv() {
                drop(stream);
                let data = pcm_buf.lock().map(|g| g.clone()).unwrap_or_default();
                let res = if data.len() < 640 {
                    Err("Grabación demasiado corta.".into())
                } else {
                    write_pcm16_mono_wav(&wav_path, 16_000, &data).map(|()| wav_path)
                };
                let _ = reply.send(res);
            }
        })
        .map_err(|e| format!("Error iniciando hilo cpal: {e}"))?;

    ready_rx
        .recv()
        .map_err(|_| "Grabador cpal cerró inesperadamente.".to_string())??;
    Ok(VoiceRecorder { stop_tx })
}

/// Attempts to execute a short spoken transcript as an instant local computer-control reflex (<10ms).
/// Returns `Some(result)` if handled locally, or `None` when it should go to the AI model/chat.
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

#[cfg(not(target_os = "windows"))]
fn spawn_unix_mic_process(wav_path: &Path) -> Result<std::process::Child, String> {
    use std::process::Stdio;
    let out = wav_path.to_string_lossy().to_string();
    let candidates: Vec<(&str, Vec<String>)> = if cfg!(target_os = "macos") {
        vec![
            (
                "rec",
                vec![
                    "-q".into(), "-r".into(), "16000".into(), "-c".into(), "1".into(),
                    "-b".into(), "16".into(), out.clone(),
                ],
            ),
            (
                "sox",
                vec![
                    "-q".into(), "-d".into(), "-r".into(), "16000".into(), "-c".into(),
                    "1".into(), "-b".into(), "16".into(), out.clone(),
                ],
            ),
            (
                "ffmpeg",
                vec![
                    "-y".into(), "-loglevel".into(), "error".into(), "-f".into(),
                    "avfoundation".into(), "-i".into(), ":0".into(), "-ar".into(),
                    "16000".into(), "-ac".into(), "1".into(), out,
                ],
            ),
        ]
    } else {
        vec![
            (
                "arecord",
                vec![
                    "-q".into(), "-f".into(), "S16_LE".into(), "-r".into(), "16000".into(),
                    "-c".into(), "1".into(), "-t".into(), "wav".into(), out.clone(),
                ],
            ),
            (
                "rec",
                vec![
                    "-q".into(), "-r".into(), "16000".into(), "-c".into(), "1".into(),
                    "-b".into(), "16".into(), out.clone(),
                ],
            ),
            (
                "ffmpeg",
                vec![
                    "-y".into(), "-loglevel".into(), "error".into(), "-f".into(),
                    "pulse".into(), "-i".into(), "default".into(), "-ar".into(),
                    "16000".into(), "-ac".into(), "1".into(), out,
                ],
            ),
        ]
    };

    for (bin, args) in candidates {
        if let Ok(child) = Command::new(bin)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            return Ok(child);
        }
    }
    Err(if cfg!(target_os = "macos") {
        "Instala `sox` (`brew install sox`) o `ffmpeg` (`brew install ffmpeg`) para grabar notas de voz en macOS.".into()
    } else {
        "Instala `alsa-utils` (`arecord`), `sox` o `ffmpeg` para grabar notas de voz en Linux.".into()
    })
}

#[cfg(not(target_os = "windows"))]
fn start_unix_recorder() -> Result<VoiceRecorder, String> {
    let wav_path = temp_voice_wav_path();
    let mut child = spawn_unix_mic_process(&wav_path)?;
    let (stop_tx, stop_rx) = mpsc::channel::<mpsc::Sender<Result<PathBuf, String>>>();
    std::thread::Builder::new()
        .name("cockpit-voice-unix".into())
        .spawn(move || {
            let stop_child = |c: &mut std::process::Child| {
                // SIGINT permite a `arecord`/`sox`/`ffmpeg` cerrar la cabecera WAV limpiamente.
                let pid = c.id().to_string();
                let _ = Command::new("kill").args(["-INT", &pid]).status();
                for _ in 0..20 {
                    if let Ok(Some(_)) = c.try_wait() {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                let _ = c.kill();
                let _ = c.wait();
            };

            if let Ok(reply) = stop_rx.recv() {
                stop_child(&mut child);
                let res = if wav_path.is_file() {
                    Ok(wav_path)
                } else {
                    Err("No se generó el archivo WAV de grabación.".into())
                };
                let _ = reply.send(res);
            } else {
                stop_child(&mut child);
                let _ = std::fs::remove_file(&wav_path);
            }
        })
        .map_err(|e| format!("Error iniciando hilo de audio Unix: {e}"))?;

    Ok(VoiceRecorder { stop_tx })
}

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

/// Detiene la grabación, envía el WAV a Groq/OpenAI Whisper y borra el archivo temporal.
pub fn stop_and_transcribe(
    recorder: VoiceRecorder,
    proxy: Option<&str>,
) -> Result<String, String> {
    let wav = recorder.stop()?;
    let res = transcribe_wav(&wav, proxy);
    let _ = std::fs::remove_file(&wav);
    res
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

/// Transcribe cualquier archivo de audio local (`.ogg`/`.opus` de WhatsApp, `.wav`, `.mp3`, `.m4a`, `.webm`)
/// usando Groq Whisper (`whisper-large-v3-turbo`) u OpenAI (`whisper-1`).
pub fn transcribe_audio_file(audio_path: &Path, proxy: Option<&str>) -> Result<String, String> {
    let meta = std::fs::metadata(audio_path)
        .map_err(|e| format!("No se pudo leer archivo de audio `{}`: {e}", audio_path.display()))?;
    if meta.len() < 256 {
        return Err("Nota de voz demasiado corta o vacía.".into());
    }
    let Some(endpoint) = find_transcription_endpoint() else {
        return Err(
            "Conecta Groq en OpenCode (o define GROQ_API_KEY / OPENAI_API_KEY) para transcribir voz."
                .into(),
        );
    };
    let (url, key, model) = match endpoint {
        TranscriptionEndpoint::Groq(k) => (
            "https://api.groq.com/openai/v1/audio/transcriptions",
            k,
            "whisper-large-v3-turbo",
        ),
        TranscriptionEndpoint::OpenAi(k) => (
            "https://api.openai.com/v1/audio/transcriptions",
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

fn transcribe_wav(wav: &Path, proxy: Option<&str>) -> Result<String, String> {
    let meta = std::fs::metadata(wav).map_err(|e| format!("No se pudo leer WAV: {e}"))?;
    if meta.len() < 1200 {
        return Err("Nota de voz demasiado corta.".into());
    }
    transcribe_audio_file(wav, proxy)
}

/// Reproduce un archivo de audio local de forma asíncrona (MCI en Windows, `afplay` en macOS,
/// `paplay`/`aplay`/`ffplay` en Linux).
pub fn play_audio_file(path: &Path) -> Result<String, String> {
    if !path.is_file() {
        return Err(format!("No existe el archivo de audio/MIDI: `{}`", path.display()));
    }
    #[cfg(target_os = "windows")]
    {
        let quoted = path.to_string_lossy().replace('"', "");
        let _ = win::mci("stop cockpit_play");
        let _ = win::mci("close cockpit_play");
        win::mci(&format!("open \"{quoted}\" alias cockpit_play"))?;
        win::mci("play cockpit_play")?;
        Ok(format!("Reproduciendo `{}` (usa `stop:true` para detener).", path.display()))
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::process::Stdio;
        let _ = stop_audio_playback();
        let path_str = path.to_string_lossy().to_string();
        let players: Vec<(&str, Vec<&str>)> = if cfg!(target_os = "macos") {
            vec![
                ("afplay", vec![path_str.as_str()]),
                ("ffplay", vec!["-nodisp", "-autoexit", "-loglevel", "quiet", path_str.as_str()]),
            ]
        } else {
            vec![
                ("paplay", vec![path_str.as_str()]),
                ("aplay", vec!["-q", path_str.as_str()]),
                ("ffplay", vec!["-nodisp", "-autoexit", "-loglevel", "quiet", path_str.as_str()]),
            ]
        };
        for (bin, args) in players {
            if let Ok(child) = Command::new(bin)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                let slot = UNIX_PLAY_CHILD.get_or_init(|| Mutex::new(None));
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(child);
                }
                return Ok(format!(
                    "Reproduciendo `{}` con `{bin}` (usa `stop:true` para detener).",
                    path.display()
                ));
            }
        }
        Err("No se encontró reproductor de audio (`afplay`, `paplay`, `aplay` o `ffplay`).".into())
    }
}

/// Detiene cualquier reproducción activa iniciada por `play_audio_file`.
pub fn stop_audio_playback() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let _ = win::mci("stop cockpit_play");
        let _ = win::mci("close cockpit_play");
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(slot) = UNIX_PLAY_CHILD.get()
            && let Ok(mut guard) = slot.lock()
            && let Some(mut child) = guard.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod win {
    #[link(name = "winmm")]
    unsafe extern "system" {
        pub fn waveInGetNumDevs() -> u32;
        fn mciSendStringW(
            lpszCommand: *const u16,
            lpszReturnString: *mut u16,
            cchReturn: u32,
            hwndCallback: usize,
        ) -> u32;
        fn mciGetErrorStringW(fdwError: u32, lpszErrorText: *mut u16, cchErrorText: u32) -> i32;
    }

    pub fn mci(command: &str) -> Result<(), String> {
        let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
        let err = unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, 0) };
        if err == 0 {
            return Ok(());
        }
        let mut buf = [0u16; 256];
        let ok = unsafe { mciGetErrorStringW(err, buf.as_mut_ptr(), buf.len() as u32) };
        if ok != 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Err(String::from_utf16_lossy(&buf[..end]))
        } else {
            Err(format!("Error MCI ({err})"))
        }
    }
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
        assert_eq!(
            parse_whisper_response(r#"{"text":" Hola mundo "}"#).unwrap(),
            "Hola mundo"
        );
        assert!(parse_whisper_response(r#"{"error":{"message":"bad key"}}"#).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
