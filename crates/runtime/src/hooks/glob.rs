//! Detección de archivos con secretos, emparejamiento glob multiplataforma y raíz del proyecto.

use std::path::{Path, PathBuf};

/// Devuelve `true` si `path` apunta a un archivo de secretos o credenciales que no debe leerse
/// silenciosamente sin `allow_sensitive: true`.
pub fn is_sensitive_path(path: &Path) -> bool {
    let norm = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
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

    if matches!(
        file_name.as_str(),
        "bridges.json"
            | "custom-bridges.json"
            | "remote_key.json"
            | "remote_devices.json"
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

    norm.contains("/.ssh/id_")
        || norm.contains("/.aws/credentials")
        || norm.contains("/.claude/.credentials.json")
        || norm.contains("/.codex/auth.json")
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
