//! Apertura multiplataforma en editor/sistema y extracción de rutas de imágenes por hilo.

use super::*;

pub(in crate::app) fn open_path_in_editor_at_line(path: &std::path::Path, line: usize) {
    if !path.exists() {
        return;
    }
    let spec = format!("{}:{}", path.display(), line.max(1));
    #[cfg(target_os = "windows")]
    let candidates: &[(&str, &[&str])] = &[
        ("code.cmd", &["-g"]),
        ("cursor.cmd", &["-g"]),
        ("antigravity.cmd", &["-g"]),
        ("zed.exe", &[]),
    ];
    #[cfg(not(target_os = "windows"))]
    let candidates: &[(&str, &[&str])] = &[
        ("code", &["-g"]),
        ("cursor", &["-g"]),
        ("antigravity", &["-g"]),
        ("zed", &[]),
    ];
    for &(bin, flags) in candidates {
        let mut cmd = std::process::Command::new(bin);
        cmd.args(flags).arg(&spec);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if cmd.spawn().is_ok() {
            return;
        }
    }
    open_path_in_system(path);
}

pub(in crate::app) fn run_hidden_python(script: &std::path::Path, cwd: &std::path::Path) {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    if let Ok(appdata) = std::env::var("APPDATA") {
        let uv_py = PathBuf::from(&appdata).join("uv").join("python");
        if let Ok(entries) = std::fs::read_dir(&uv_py) {
            for e in entries.flatten() {
                let p = e.path().join("python.exe");
                if p.is_file() {
                    candidates.push(p);
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    if let Some(home) = std::env::var_os("HOME") {
        let xdg_data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(home).join(".local").join("share"));
        let uv_py = xdg_data.join("uv").join("python");
        if let Ok(entries) = std::fs::read_dir(&uv_py) {
            for e in entries.flatten() {
                let p = e.path().join("bin").join("python3");
                if p.is_file() {
                    candidates.push(p);
                }
            }
        }
    }
    candidates.push(PathBuf::from(if cfg!(windows) { "python" } else { "python3" }));
    if !cfg!(windows) {
        candidates.push(PathBuf::from("python"));
    }
    for py in candidates {
        let mut cmd = std::process::Command::new(&py);
        cmd.arg(script).current_dir(cwd);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if let Ok(st) = cmd.status()
            && st.success()
        {
            return;
        }
    }
}

/// Opens a file or image in the OS default viewer (Windows Photo Viewer, Linux xdg-open, macOS open).
/// On macOS, falls back to revealing the file in Finder (`open -R`) if no default app can open it.
pub(in crate::app) fn open_path_in_system(path: &std::path::Path) {
    if !path.exists() {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // `rundll32 url.dll,FileProtocolHandler` evita errores de `cmd /C start` con rutas que
        // contienen `&`, `%`, paréntesis o espacios.
        let path_str = path.display().to_string();
        let ok = std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &path_str])
            .creation_flags(0x0800_0000)
            .spawn()
            .is_ok();
        if !ok {
            let _ = std::process::Command::new("explorer.exe")
                .arg(path)
                .creation_flags(0x0800_0000)
                .spawn();
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let owned = path.to_path_buf();
        std::thread::spawn(move || {
            let ok = std::process::Command::new("open")
                .arg(&owned)
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                let _ = std::process::Command::new("open").arg("-R").arg(&owned).spawn();
            }
        });
    }
}

/// Reveals a local file or directory in the OS file manager (Finder / Explorer / xdg-open).
pub(in crate::app) fn reveal_path_in_file_manager(path: &std::path::Path) {
    if !path.exists() {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let arg = format!("/select,{}", path.display());
        let ok = std::process::Command::new("explorer.exe")
            .arg(&arg)
            .creation_flags(0x0800_0000)
            .spawn()
            .is_ok();
        if !ok && let Some(parent) = path.parent() {
            let _ = std::process::Command::new("explorer.exe")
                .arg(parent)
                .creation_flags(0x0800_0000)
                .spawn();
        }
    }
    #[cfg(target_os = "linux")]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}

fn parse_link_line_fragment(frag: &str) -> Option<usize> {
    let trimmed = frag.trim();
    let rest = trimmed
        .strip_prefix('L')
        .or_else(|| trimmed.strip_prefix('l'))
        .unwrap_or(trimmed);
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<usize>().ok().filter(|&n| n > 0)
    }
}

fn split_trailing_colon_line(raw: &str) -> (&str, Option<usize>) {
    let Some(idx) = raw.rfind(':') else {
        return (raw, None);
    };
    let tail = &raw[idx + 1..];
    if tail.is_empty() || !tail.chars().all(|c| c.is_ascii_digit()) {
        return (raw, None);
    }
    // Preserve Windows drive prefix like `C:`
    if idx == 1 && raw.as_bytes()[0].is_ascii_alphabetic() {
        return (raw, None);
    }
    match tail.parse::<usize>().ok().filter(|&n| n > 0) {
        Some(line) => (&raw[..idx], Some(line)),
        None => (raw, None),
    }
}

fn expand_tilde_path(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\"))
        && let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

fn looks_like_non_file_uri(raw: &str) -> bool {
    let Some(colon) = raw.find(':') else {
        return false;
    };
    if colon <= 1 {
        // Single char like Windows drive `C:\...` is a path, not a URI scheme.
        return false;
    }
    let scheme = &raw[..colon];
    if !scheme
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return false;
    }
    !scheme.eq_ignore_ascii_case("file") && !scheme.eq_ignore_ascii_case("sandbox")
}

/// Resolves a markdown link target to a local filesystem path (plus optional line number)
/// without passing bare paths or unencoded spaces to OS URL handlers (which causes macOS -50).
pub(in crate::app) fn resolve_local_link_path(
    target: &str,
    working_dir: &std::path::Path,
) -> Option<(PathBuf, Option<usize>)> {
    let mut trimmed = target.trim();
    if trimmed.starts_with('<') && trimmed.ends_with('>') && trimmed.len() >= 2 {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
    }
    if trimmed.is_empty() || looks_like_non_file_uri(trimmed) {
        return None;
    }

    // Strip `sandbox:` prefix emitted by some assistants (`sandbox:/path/to/file`).
    let had_file_or_sandbox_scheme = trimmed
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("file://"))
        || trimmed
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("sandbox:"));
    if let Some(rest) = trimmed
        .get(..8)
        .filter(|p| p.eq_ignore_ascii_case("sandbox:"))
        .map(|_| &trimmed[8..])
    {
        trimmed = rest.trim();
    }

    // Extract `#L123` / `#L123-L145` fragment when present (unless a literal file with `#` exists).
    let (without_frag, mut line_num) = if let Some(hash_idx) = trimmed.rfind('#') {
        let candidate_raw = attachments::strip_file_uri(trimmed);
        if PathBuf::from(&candidate_raw).exists() {
            (trimmed, None)
        } else {
            let frag = &trimmed[hash_idx + 1..];
            (&trimmed[..hash_idx], parse_link_line_fragment(frag))
        }
    } else {
        (trimmed, None)
    };

    // Convert `file://` URI (also percent-decodes `%20`, handles Windows `/C:/...`).
    let stripped = attachments::strip_file_uri(without_frag);
    let mut candidates: Vec<(String, Option<usize>)> = vec![(stripped.clone(), line_num)];

    // If bare path was percent-encoded (e.g. `/Users/foo/My%20File.pdf`), also try decoded.
    if stripped.contains('%') {
        let fake_uri = if stripped.starts_with('/') {
            format!("file://{stripped}")
        } else {
            format!("file:///{stripped}")
        };
        let decoded = attachments::strip_file_uri(&fake_uri);
        if decoded != stripped {
            candidates.push((decoded, line_num));
        }
    }

    // Try stripping `:line` suffix (e.g. `src/main.rs:42`).
    if line_num.is_none() {
        let (base, parsed_line) = split_trailing_colon_line(&stripped);
        if parsed_line.is_some() {
            candidates.push((base.to_string(), parsed_line));
            line_num = parsed_line;
        }
    }

    let mut fallback_abs: Option<(PathBuf, Option<usize>)> = None;
    for (cand_str, cand_line) in candidates {
        let p = expand_tilde_path(&cand_str);
        if p.is_absolute() {
            if p.exists() {
                return Some((p, cand_line));
            }
            if fallback_abs.is_none() {
                fallback_abs = Some((p, cand_line));
            }
        } else {
            let joined = working_dir.join(&p);
            if joined.exists() {
                return Some((joined, cand_line));
            }
        }
    }

    // If the target explicitly looked like a local path (`file://`, `sandbox:`, `/...`, `~/...`,
    // or Windows drive path), return it even when missing so callers don't feed a raw path into
    // `cx.open_url` (which triggers macOS Finder error -50).
    if had_file_or_sandbox_scheme || fallback_abs.is_some() {
        return fallback_abs.or_else(|| Some((expand_tilde_path(&stripped), line_num)));
    }
    None
}

pub(in crate::app) fn is_archive_or_package_path(path: &std::path::Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "dmg" | "pkg"
    )
}

/// Resuelve la carpeta de Descargas del usuario de forma multiplataforma (Windows/macOS/Linux).
pub(in crate::app) fn user_downloads_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DOWNLOAD_DIR") {
        let p = PathBuf::from(xdg);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(home) = std::env::var_os("HOME") {
        let home_str = PathBuf::from(&home).to_string_lossy().into_owned();
        let cfg_root = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&home).join(".config"));
        if let Ok(raw) = std::fs::read_to_string(cfg_root.join("user-dirs.dirs")) {
            for line in raw.lines() {
                let trimmed = line.trim();
                if let Some(val) = trimmed.strip_prefix("XDG_DOWNLOAD_DIR=") {
                    let unquoted = val.trim().trim_matches('"').trim_matches('\'');
                    let expanded = unquoted.replace("$HOME", &home_str);
                    if !expanded.is_empty() {
                        return PathBuf::from(expanded);
                    }
                }
            }
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        return PathBuf::from(home).join("Downloads");
    }
    std::env::temp_dir()
}

/// Guarda una copia de una imagen local en `~/Downloads` sin sobrescribir archivos existentes.
pub(in crate::app) fn save_image_to_downloads(src: &std::path::Path) -> Result<PathBuf, String> {
    let raw = src.to_string_lossy();
    let cleaned = attachments::strip_file_uri(&raw);
    let src_path = PathBuf::from(&cleaned);
    if !src_path.is_file() {
        return Err(format!("No se encontró la imagen en `{}`.", src_path.display()));
    }
    let downloads = user_downloads_dir();
    std::fs::create_dir_all(&downloads)
        .map_err(|e| format!("No se pudo crear la carpeta Descargas: {e}"))?;
    let stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("imagen");
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("png");

    let mut dest = downloads.join(format!("{stem}.{ext}"));
    let mut counter = 2usize;
    while dest.exists() {
        dest = downloads.join(format!("{stem} ({counter}).{ext}"));
        counter += 1;
        if counter > 9999 {
            break;
        }
    }
    std::fs::copy(&src_path, &dest)
        .map_err(|e| format!("Error al copiar a Descargas: {e}"))?;
    Ok(dest)
}

pub(in crate::app) fn extract_image_paths_from_text(text: &str, out: &mut Vec<PathBuf>) {
    let mut seen: HashSet<String> = out.iter().map(|p| normalize_image_key(p)).collect();
    for raw in text.split(|c: char| matches!(c, ' ' | '\n' | '\r' | '\t' | '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '<' | '>' | ',' | ';')) {
        let stripped = attachments::strip_file_uri(raw);
        let cleaned = stripped.trim_end_matches('.');
        if cleaned.len() < 5 {
            continue;
        }
        let lower = cleaned.to_ascii_lowercase();
        let is_img = lower.ends_with(".png")
            || lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".webp")
            || lower.ends_with(".gif");
        if !is_img {
            continue;
        }
        let candidate = PathBuf::from(cleaned);
        let key = normalize_image_key(&candidate);
        if seen.contains(&key) {
            continue;
        }
        if candidate.is_file() {
            seen.insert(key);
            out.push(candidate);
        }
    }
}

pub(in crate::app) fn is_transient_network_drop(err_text: &str) -> bool {
    let low = err_text.to_ascii_lowercase();
    low.contains("wsarecv")
        || low.contains("connection was aborted")
        || low.contains("connection reset by peer")
        || low.contains("forcibly closed by the remote host")
        || low.contains("unexpected eof")
        || low.contains("broken pipe")
        || low.contains("tls handshake timeout")
        || low.contains("stream closed")
        || low.contains("stream disconnected")
        || low.contains("http2 error")
        || low.contains("connection closed before message completed")
        || low.contains("workspace routing discovery")
        || low.contains("bad gateway")
        || low.contains("gateway timeout")
        || low.contains("service unavailable")
}

pub(in crate::app) fn normalize_image_key(path: &Path) -> String {
    attachments::normalize_media_key(path)
}

pub(in crate::app) fn extract_turn_image_paths(turn: &ChatTurn) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::<String>::new();
    for path_str in &turn.analyzed_files {
        let p = PathBuf::from(path_str);
        if attachments::is_image_path(&p) {
            let key = normalize_image_key(&p);
            if !seen.contains(&key) && p.is_file() {
                seen.insert(key);
                out.push(p);
            }
        }
    }
    for m in &turn.modified_files {
        let p = PathBuf::from(&m.path);
        if attachments::is_image_path(&p) {
            let key = normalize_image_key(&p);
            if !seen.contains(&key) && p.is_file() {
                seen.insert(key);
                out.push(p);
            }
        }
    }
    for (tool, detail) in &turn.tools {
        extract_image_paths_from_text(tool, &mut out);
        extract_image_paths_from_text(detail, &mut out);
    }
    extract_image_paths_from_text(&turn.markdown_text, &mut out);
    out
}

pub(in crate::app) fn turn_image_preview_from_parts(
    is_user: bool,
    user_text: &str,
    markdown_text: &str,
    model_label: &str,
) -> String {
    let raw = if is_user {
        user_text.split("\n\n[Adjuntos:").next().unwrap_or(user_text)
    } else {
        markdown_text
    };
    let line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    if line.is_empty() {
        if is_user {
            "Adjunto enviado".to_string()
        } else {
            format!("Respuesta de {model_label}")
        }
    } else {
        clip_chars(line, 72)
    }
}

pub(in crate::app) fn turn_image_preview(turn: &ChatTurn) -> String {
    turn_image_preview_from_parts(
        turn.is_user,
        &turn.user_text,
        &turn.markdown_text,
        &turn.model_label,
    )
}

/// Instantánea `Send` mínima de un turno para indexar imágenes en `background_executor()` sin tocar la UI.
pub(in crate::app) struct BgTurnImageInput {
    pub id: usize,
    pub is_user: bool,
    pub user_text: String,
    pub attachments: Vec<AttachmentItem>,
    pub analyzed_files: Vec<String>,
    pub modified_paths: Vec<String>,
    pub tools: Vec<(String, String)>,
    pub markdown_text: String,
    pub model_label: String,
}

/// Resultado de indexar todas las imágenes de un hilo fuera del hilo principal de GPUI.
pub(in crate::app) struct BgThreadImagesResult {
    pub per_turn_paths: HashMap<usize, Vec<PathBuf>>,
    pub cached_images: Vec<ThreadImageItem>,
}

pub(in crate::app) fn compute_thread_images_bg(turns: Vec<BgTurnImageInput>) -> BgThreadImagesResult {
    let mut user_attached: HashSet<String> = HashSet::new();
    let mut scratch: Vec<PathBuf> = Vec::new();
    for t in &turns {
        if t.is_user {
            for att in &t.attachments {
                if att.is_image {
                    user_attached.insert(normalize_image_key(&att.path));
                }
            }
            scratch.clear();
            extract_image_paths_from_text(&t.user_text, &mut scratch);
            for p in &scratch {
                user_attached.insert(normalize_image_key(p));
            }
        }
    }

    let mut per_turn_paths: HashMap<usize, Vec<PathBuf>> = HashMap::new();
    let mut items: Vec<ThreadImageItem> = Vec::new();
    let mut seen_items: HashSet<String> = HashSet::new();
    let mut user_turn_num = 0usize;

    for (turn_index, t) in turns.iter().enumerate() {
        if t.is_user {
            user_turn_num += 1;
            let preview = turn_image_preview_from_parts(true, &t.user_text, "", &t.model_label);
            for att in &t.attachments {
                if !att.is_image {
                    continue;
                }
                let key = normalize_image_key(&att.path);
                if seen_items.contains(&key) || !att.path.is_file() {
                    continue;
                }
                seen_items.insert(key);
                let size_label = if att.size_bytes > 0 {
                    attachments::fmt_bytes(att.size_bytes)
                } else {
                    std::fs::metadata(&att.path)
                        .map(|m| attachments::fmt_bytes(m.len()))
                        .unwrap_or_default()
                };
                items.push(ThreadImageItem {
                    path: att.path.clone(),
                    label: att.name.clone(),
                    from_user: true,
                    size_label,
                    turn_index,
                    turn_number: user_turn_num,
                    turn_preview: preview.clone(),
                });
            }
        } else {
            let mut out: Vec<PathBuf> = Vec::new();
            let mut seen_turn: HashSet<String> = HashSet::new();
            for path_str in &t.analyzed_files {
                let p = PathBuf::from(path_str);
                if attachments::is_image_path(&p) {
                    let key = normalize_image_key(&p);
                    if !seen_turn.contains(&key) && !user_attached.contains(&key) && p.is_file() {
                        seen_turn.insert(key);
                        out.push(p);
                    }
                }
            }
            for path_str in &t.modified_paths {
                let p = PathBuf::from(path_str);
                if attachments::is_image_path(&p) {
                    let key = normalize_image_key(&p);
                    if !seen_turn.contains(&key) && !user_attached.contains(&key) && p.is_file() {
                        seen_turn.insert(key);
                        out.push(p);
                    }
                }
            }
            for (tool, detail) in &t.tools {
                extract_image_paths_from_text(tool, &mut out);
                extract_image_paths_from_text(detail, &mut out);
            }
            extract_image_paths_from_text(&t.markdown_text, &mut out);
            out.retain(|p| !user_attached.contains(&normalize_image_key(p)));

            let preview = turn_image_preview_from_parts(false, "", &t.markdown_text, &t.model_label);
            let turn_number = user_turn_num.max(1);
            for path in &out {
                let key = normalize_image_key(path);
                if seen_items.contains(&key) {
                    continue;
                }
                seen_items.insert(key);
                let label = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Captura".to_string());
                let size_label = std::fs::metadata(path)
                    .map(|m| attachments::fmt_bytes(m.len()))
                    .unwrap_or_default();
                items.push(ThreadImageItem {
                    path: path.clone(),
                    label,
                    from_user: false,
                    size_label,
                    turn_index,
                    turn_number,
                    turn_preview: preview.clone(),
                });
            }
            if !out.is_empty() {
                per_turn_paths.insert(t.id, out);
            }
        }
    }

    BgThreadImagesResult {
        per_turn_paths,
        cached_images: items,
    }
}

pub(in crate::app) fn collect_thread_images(thread: &ChatThread) -> Vec<ThreadImageItem> {
    let mut items: Vec<ThreadImageItem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut user_turn_num = 0usize;
    for (turn_index, turn) in thread.turns.iter().enumerate() {
        if turn.is_user {
            user_turn_num += 1;
            let preview = turn_image_preview(turn);
            for att in &turn.attachments {
                if !att.is_image {
                    continue;
                }
                let key = normalize_image_key(&att.path);
                if seen.contains(&key) || !att.path.is_file() {
                    continue;
                }
                seen.insert(key);
                let size_label = if att.size_bytes > 0 {
                    attachments::fmt_bytes(att.size_bytes)
                } else {
                    std::fs::metadata(&att.path)
                        .map(|m| attachments::fmt_bytes(m.len()))
                        .unwrap_or_default()
                };
                items.push(ThreadImageItem {
                    path: att.path.clone(),
                    label: att.name.clone(),
                    from_user: true,
                    size_label,
                    turn_index,
                    turn_number: user_turn_num,
                    turn_preview: preview.clone(),
                });
            }
        } else {
            let preview = turn_image_preview(turn);
            let turn_number = user_turn_num.max(1);
            for path in turn.cached_image_paths.iter().cloned() {
                let key = normalize_image_key(&path);
                if seen.contains(&key) {
                    continue;
                }
                seen.insert(key);
                let label = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Captura".to_string());
                let size_label = std::fs::metadata(&path)
                    .map(|m| attachments::fmt_bytes(m.len()))
                    .unwrap_or_default();
                items.push(ThreadImageItem {
                    path,
                    label,
                    from_user: false,
                    size_label,
                    turn_index,
                    turn_number,
                    turn_preview: preview.clone(),
                });
            }
        }
    }
    items
}

#[cfg(test)]
mod link_resolution_tests {
    use super::*;

    #[test]
    fn resolves_local_paths_with_spaces_angles_file_uri_and_lines() {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_link_resolve_{}",
            orchestrator_core::AgentId::new()
        ));
        let nested = dir.join("Character Pose Library");
        std::fs::create_dir_all(&nested).unwrap();
        let pdf = nested.join("Character Pose Guide.pdf");
        let zip = nested.join("Cockpit Pet Art.zip");
        std::fs::write(&pdf, b"%PDF-1.4").unwrap();
        std::fs::write(&zip, b"PK").unwrap();

        let bare_pdf = pdf.to_string_lossy().to_string();
        assert_eq!(resolve_local_link_path(&bare_pdf, &dir), Some((pdf.clone(), None)));

        let angled_zip = format!("<{}>", zip.display());
        assert_eq!(resolve_local_link_path(&angled_zip, &dir), Some((zip.clone(), None)));
        assert!(is_archive_or_package_path(&zip));
        assert!(!is_archive_or_package_path(&pdf));

        let uri = format!("{}#L12-L20", attachments::path_to_file_uri(&pdf));
        assert_eq!(resolve_local_link_path(&uri, &dir), Some((pdf.clone(), Some(12))));

        let sandbox = format!("sandbox:{}", zip.display());
        assert_eq!(resolve_local_link_path(&sandbox, &dir), Some((zip.clone(), None)));

        assert_eq!(
            resolve_local_link_path("Character Pose Library/Character Pose Guide.pdf", &dir),
            Some((pdf.clone(), None))
        );

        assert_eq!(resolve_local_link_path("https://example.com/file.zip", &dir), None);
        assert_eq!(resolve_local_link_path("mailto:test@example.com", &dir), None);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
