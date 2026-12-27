use super::*;

/// Localiza `ffmpeg` o `ffprobe` en Windows, macOS o Linux, incluyendo rutas de Homebrew/WinGet/Scoop
/// cuando la app GUI hereda un `PATH` mínimo.
fn find_media_cli_exe(name: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for ext in exts {
                let p = dir.join(format!("{name}{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(windows)]
    {
        let exe_name = format!("{name}.exe");
        let mut preferred = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let l = PathBuf::from(&local);
            preferred.push(l.join("Microsoft").join("WinGet").join("Links").join(&exe_name));
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            let h = PathBuf::from(&home);
            preferred.push(h.join("scoop").join("shims").join(&exe_name));
            preferred.push(h.join(".local").join("bin").join(&exe_name));
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(pf) = std::env::var(var) {
                let base = PathBuf::from(pf);
                preferred.push(base.join("ffmpeg").join("bin").join(&exe_name));
                preferred.push(base.join("FFmpeg").join("bin").join(&exe_name));
            }
        }
        if let Ok(pd) = std::env::var("ProgramData") {
            preferred.push(PathBuf::from(pd).join("chocolatey").join("bin").join(&exe_name));
        }
        for p in preferred {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let mut preferred = vec![
            PathBuf::from("/opt/homebrew/bin").join(name),
            PathBuf::from("/usr/local/bin").join(name),
            PathBuf::from("/usr/bin").join(name),
        ];
        if let Ok(home) = std::env::var("HOME") {
            let h = PathBuf::from(home);
            preferred.push(h.join(".local").join("bin").join(name));
            preferred.push(h.join(".homebrew").join("bin").join(name));
        }
        for p in preferred {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Localiza el binario `ffmpeg` en Windows, macOS o Linux.
pub fn find_ffmpeg_exe() -> Option<PathBuf> {
    find_media_cli_exe("ffmpeg")
}

/// Localiza el binario `ffprobe` en Windows, macOS o Linux.
pub fn find_ffprobe_exe() -> Option<PathBuf> {
    find_media_cli_exe("ffprobe")
}

/// Instrucción de instalación de FFmpeg adaptada al sistema operativo actual.
pub fn ffmpeg_install_hint() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "brew install ffmpeg"
    }
    #[cfg(windows)]
    {
        "winget install Gyan.FFmpeg"
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        "sudo apt install ffmpeg"
    }
}
