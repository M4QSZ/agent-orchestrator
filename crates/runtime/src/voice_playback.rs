//! Reproducción asíncrona de previsualización de archivos de audio/MIDI multiplataforma.

use std::path::Path;
#[cfg(not(target_os = "windows"))]
use std::process::Command;
#[cfg(not(target_os = "windows"))]
use std::sync::{Mutex, OnceLock};

#[cfg(not(target_os = "windows"))]
static UNIX_PLAY_CHILD: OnceLock<Mutex<Option<std::process::Child>>> = OnceLock::new();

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

/// Detiene cualquier reproducción activa iniciada por [`play_audio_file`].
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
