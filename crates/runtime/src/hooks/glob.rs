//! Detección de archivos con secretos, emparejamiento glob multiplataforma y raíz del proyecto.

use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path
}

/// Resuelve symlinks (en el propio path o en el ancestro existente más cercano) y normaliza
/// segmentos `.` / `..` para comprobaciones de seguridad consistentes en lecturas y escrituras.
pub fn canonicalize_for_security(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    if let Ok(canon) = std::fs::canonicalize(&abs) {
        return strip_verbatim_prefix(canon);
    }
    let mut out = PathBuf::new();
    let mut still_exists = true;
    for comp in abs.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
                if let Ok(canon) = std::fs::canonicalize(&out) {
                    out = strip_verbatim_prefix(canon);
                    still_exists = true;
                }
            }
            Component::Normal(seg) => {
                out.push(seg);
                if still_exists {
                    if let Ok(canon) = std::fs::canonicalize(&out) {
                        out = strip_verbatim_prefix(canon);
                    } else {
                        still_exists = false;
                    }
                }
            }
        }
    }
    out
}

fn norm_slash_lower(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

fn is_inside_dir_norm(path_norm: &str, dir_norm: &str) -> bool {
    !dir_norm.is_empty()
        && (path_norm == dir_norm
            || (path_norm.starts_with(dir_norm)
                && path_norm.as_bytes().get(dir_norm.len()) == Some(&b'/')))
}

fn cached_app_data_dirs_norm() -> (String, String) {
    static CACHE: OnceLock<Mutex<Option<(PathBuf, String, String)>>> = OnceLock::new();
    let app_dir = crate::skills::app_data_dir();
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock()
        && let Some((cached_dir, raw, canon)) = guard.as_ref()
        && *cached_dir == app_dir
    {
        return (raw.clone(), canon.clone());
    }
    let app_raw = norm_slash_lower(&app_dir);
    let app_canon = norm_slash_lower(&canonicalize_for_security(&app_dir));
    if let Ok(mut guard) = lock.lock() {
        *guard = Some((app_dir, app_raw.clone(), app_canon.clone()));
    }
    (app_raw, app_canon)
}

/// Devuelve `true` si `path` apunta a un archivo de secretos o credenciales que no debe leerse
/// silenciosamente sin `allow_sensitive: true`.
pub fn is_sensitive_path(path: &Path) -> bool {
    let norm = norm_slash_lower(path);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // Permite plantillas inofensivas de variables de entorno.
    if file_name.starts_with(".env") {
        let safe_template = file_name == ".env.example"
            || file_name == ".env.sample"
            || file_name == ".env.template"
            || file_name == ".env.dist";
        return !safe_template;
    }

    if file_name.starts_with("cockpit_brain.db") {
        return true;
    }

    if matches!(
        file_name.as_str(),
        "bridges.json"
            | "custom-bridges.json"
            | "whatsapp_config.json"
            | "permanent_approvals.json"
            | "pending_approvals.json"
            | "trusted_workspaces.json"
            | "remote_key.json"
            | "remote_devices.json"
            | "remote_push_tokens.json"
            | "p2p_identity.json"
            | "license.json"
            | "cloud_session.json"
            | ".git-credentials"
            | "credentials.json"
            | "service-account.json"
            | "secrets.json"
            | "secrets.yaml"
            | "secrets.yml"
            | ".npmrc"
            | ".netrc"
            | ".pypirc"
            | "id_rsa"
            | "id_ed25519"
            | "id_ecdsa"
    ) {
        return true;
    }

    if file_name.ends_with(".pem")
        || file_name.ends_with(".key")
        || file_name.ends_with(".p12")
        || file_name.ends_with(".pfx")
    {
        return true;
    }

    if norm.contains("/.ssh/id_")
        || norm.contains("/.ssh/")
        || norm.contains("/.aws/credentials")
        || norm.contains("/.aws/")
        || norm.contains("/.claude/.credentials.json")
        || norm.contains("/.codex/auth.json")
        || norm.contains("/vpn-profiles/")
        || norm.ends_with("/vpn-profiles")
        || file_name == "vpn-profiles"
    {
        return true;
    }

    // Proteger secretos, aprobaciones y estado de seguridad dentro de `app_data_dir()` de Cockpit.
    let (app_raw, app_canon) = cached_app_data_dirs_norm();
    if is_inside_dir_norm(&norm, &app_raw) || is_inside_dir_norm(&norm, &app_canon) {
        let sensitive_app_entry = file_name.ends_with(".json")
            || file_name.ends_with(".db")
            || file_name.ends_with(".db-wal")
            || file_name.ends_with(".db-shm")
            || file_name.ends_with(".key")
            || file_name.ends_with(".pem")
            || norm.contains("approval")
            || norm.contains("secret")
            || norm.contains("token")
            || norm.contains("credential")
            || norm.contains("trusted_workspace")
            || norm.contains("whatsapp")
            || norm.contains("remote_")
            || norm.contains("p2p_identity")
            || norm.contains("license")
            || norm.contains("cloud_session")
            || norm.contains("vpn-profiles")
            || norm.contains("live_voice");
        if sensitive_app_entry {
            return true;
        }
    }

    false
}

/// Comparador glob simple con soporte para `*`, `**` y `?` sobre rutas normalizadas con `/`.
pub fn glob_matches(pattern: &str, rel_path: &str) -> bool {
    let pat = pattern.trim().replace('\\', "/").to_ascii_lowercase();
    let text = rel_path
        .trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_ascii_lowercase();
    if pat.is_empty() {
        return false;
    }
    if pat == "*" || pat == "**" || pat == "**/*" {
        return true;
    }
    if !pat.contains('/')
        && let Some(base) = text.rsplit('/').next()
        && wildcard_match(pat.as_bytes(), base.as_bytes())
    {
        return true;
    }
    if let Some(rest) = pat.strip_prefix("**/")
        && glob_matches(rest, &text)
    {
        return true;
    }
    wildcard_match(pat.as_bytes(), text.as_bytes())
}

fn wildcard_match(pat: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (None, 0usize);
    while t < text.len() {
        if p < pat.len() && (pat[p] == b'?' || pat[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pat.len() && pat[p] == b'*' {
            while p < pat.len() && pat[p] == b'*' {
                p += 1;
            }
            star_p = Some(p);
            star_t = t;
        } else if let Some(sp) = star_p {
            star_t += 1;
            t = star_t;
            p = sp;
        } else {
            return false;
        }
    }
    while p < pat.len() && pat[p] == b'*' {
        p += 1;
    }
    p == pat.len()
}

/// Busca el directorio raíz más cercano con `.cockpit/` o `.git/`, usando `fallback` si no existe.
pub fn detect_hook_root(path_hint: Option<&Path>, fallback: &Path) -> PathBuf {
    let start = path_hint
        .map(|p| if p.is_file() { p.parent().unwrap_or(p) } else { p })
        .unwrap_or(fallback);
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join(".cockpit").is_dir() || dir.join(".git").exists() {
            return dir.to_path_buf();
        }
        cur = dir.parent();
    }
    fallback.to_path_buf()
}
