//! Prueba end-to-end real de TinyASR (descarga real de modelos ES+EN+Silero VAD+TinyLID,
//! reconocimiento real sobre audio hablado en inglés y español, streaming `TinyAsrStream`
//! y verificación de micrófono `cpal` WASAPI).

use std::path::Path;
use std::process::Command;

use orchestrator_runtime::live_voice::audio::list_input_devices;
use orchestrator_runtime::tiny_asr::{
    TinyAsrEngine, TinyAsrLanguage, TinyAsrStream, TinyAsrStreamEvent, decode_wav_to_16k_f32,
    ensure_models_in, model_dir,
};

#[cfg(target_os = "windows")]
fn synthesize_windows_sapi_wav(text: &str, lang_hint: &str, out_wav: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    let out_str = out_wav.to_string_lossy().replace('\'', "''");
    let text_esc = text.replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Speech; \
         $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
         $v = $s.GetInstalledVoices() | Where-Object {{ $_.VoiceInfo.Culture.TwoLetterISOLanguageName -eq '{lang_hint}' }} | Select-Object -First 1; \
         if ($v) {{ $s.SelectVoice($v.VoiceInfo.Name) }}; \
         $s.Rate = -1; \
         $s.SetOutputToWaveFile('{out_str}'); \
         $s.Speak('{text_esc}'); \
         $s.Dispose()"
    );
    Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .creation_flags(0x0800_0000)
        .status()
        .is_ok_and(|s| s.success() && out_wav.is_file())
}

#[test]
fn tiny_asr_downloads_loads_and_transcribes_real_en_and_es_speech() {
    let dir = model_dir();
    let paths = ensure_models_in(&dir, |file, pct| {
        if pct == 0 || pct == 100 || pct % 25 == 0 {
            eprintln!("[tiny_asr_e2e] download {file}: {pct}%");
        }
    })
    .expect("TinyASR models should download and unpack cleanly");

    assert!(paths.vad_path.is_file(), "silero_vad.onnx missing");
    assert!(paths.es_asr_path.is_file(), "ES .tzf missing");
    assert!(paths.en_asr_path.is_file(), "EN .tzf missing");

    let engine = std::sync::Arc::new(TinyAsrEngine::load(&paths).expect("TinyAsrEngine::load failed"));
    assert!(
        engine.models_for("es").langs().iter().any(|l| l.eq_ignore_ascii_case("es")),
        "ES model missing 'es': {:?}",
        engine.models_for("es").langs()
    );
    assert!(
        engine.models_for("en").langs().iter().any(|l| l.eq_ignore_ascii_case("en")),
        "EN model missing 'en': {:?}",
        engine.models_for("en").langs()
    );

    let devices = list_input_devices();
    eprintln!("[tiny_asr_e2e] cpal input devices ({}): {:?}", devices.len(), devices);

    #[cfg(target_os = "windows")]
    {
        let tmp = tempfile::tempdir().unwrap();

        // 1. Real spoken English WAV -> AutoEsEn auto-detect + voice::transcribe_audio_file + live streaming
        let en_wav = tmp.path().join("en.wav");
        if synthesize_windows_sapi_wav("Open the browser and check the weather today", "en", &en_wav) {
            let pcm_en = decode_wav_to_16k_f32(&en_wav).expect("decode EN wav");
            let (text_en, lang_en) = engine
                .transcribe_f32_16k(&pcm_en, TinyAsrLanguage::AutoEsEn, true)
                .expect("transcribe EN auto");
            eprintln!("[tiny_asr_e2e] EN AutoEsEn ({lang_en}): {text_en:?}");
            assert_eq!(lang_en, "en", "TinyLID should auto-detect English");
            let lower = text_en.to_ascii_lowercase();
            assert!(
                lower.contains("browser") || lower.contains("weather") || lower.contains("open"),
                "unexpected EN transcript: {text_en:?}"
            );

            // Verify voice::transcribe_audio_file end-to-end (mic button pipeline!)
            let mic_en = orchestrator_runtime::voice::transcribe_audio_file(&en_wav, None)
                .expect("voice::transcribe_audio_file EN failed");
            eprintln!("[tiny_asr_e2e] voice::transcribe_audio_file EN: {mic_en:?}");
            assert!(mic_en.to_ascii_lowercase().contains("browser"));

            // Also verify live streaming TinyAsrStream produces output!
            let mut stream = TinyAsrStream::new(std::sync::Arc::clone(&engine), TinyAsrLanguage::AutoEsEn, false)
                .expect("TinyAsrStream::new EN");
            let mut saw_any_text = false;
            for chunk in pcm_en.chunks(640) {
                for ev in stream.push(chunk) {
                    let (TinyAsrStreamEvent::Partial(t) | TinyAsrStreamEvent::Final { text: t, .. }) = ev;
                    if !t.is_empty() {
                        saw_any_text = true;
                    }
                }
            }
            for ev in stream.flush_utterance() {
                if let TinyAsrStreamEvent::Final { text, .. } = ev {
                    eprintln!("[tiny_asr_e2e] EN stream final: {text:?}");
                    if !text.is_empty() {
                        saw_any_text = true;
                    }
                }
            }
            assert!(saw_any_text, "TinyAsrStream produced no text on EN audio");
        }

        // 2. Real spoken Spanish WAV -> AutoEsEn auto-detect + voice::transcribe_audio_file
        let es_wav = tmp.path().join("es.wav");
        if synthesize_windows_sapi_wav("Hola mundo abre el navegador por favor", "es", &es_wav) {
            let pcm_es = decode_wav_to_16k_f32(&es_wav).expect("decode ES wav");
            let (text_es, lang_es) = engine
                .transcribe_f32_16k(&pcm_es, TinyAsrLanguage::AutoEsEn, false)
                .expect("transcribe ES auto");
            eprintln!("[tiny_asr_e2e] ES AutoEsEn ({lang_es}): {text_es:?}");
            assert_eq!(lang_es, "es", "TinyLID should auto-detect Spanish");
            assert!(!text_es.trim().is_empty(), "ES transcript was empty");
            let mic_es = orchestrator_runtime::voice::transcribe_audio_file(&es_wav, None)
                .expect("voice::transcribe_audio_file ES failed");
            eprintln!("[tiny_asr_e2e] voice::transcribe_audio_file ES: {mic_es:?}");
            assert!(mic_es.to_ascii_lowercase().contains("navegador"));
        }
    }
}
