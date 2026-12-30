//! Utilidades ligeras de directorio de datos y escritura atómica para `cockpit-predictive`.

use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(test)]
pub(crate) fn app_data_dir() -> PathBuf {
    thread_local! {
        static ROOT: tempfile::TempDir = tempfile::Builder::new()
            .prefix("cockpit-predictive-test-")
            .tempdir()
            .expect("isolated Cockpit predictive test data");
    }
    ROOT.with(|root| root.path().to_path_buf())
}

#[cfg(not(test))]
pub(crate) fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("agent-orchestrator");
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("agent-orchestrator");
    }

    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("agent-orchestrator");
    }
    if let Some(base) = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
    {
        return base.join("agent-orchestrator");
    }
    PathBuf::from(".agent-orchestrator")
}

/// Reemplazo atómico rápido (archivo temporal + renombrado) sin bloquear en `sync_all()`.
pub(crate) fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let result = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(bytes)?;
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
        Ok(())
    })();
    result.map_err(|e| e.to_string())
}
