use std::path::PathBuf;

use super::{clean_utterance, fold_latin_diacritics};

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn user_folder(sub: &str) -> String {
    user_home_dir()
        .map(|h| h.join(sub).to_string_lossy().into_owned())
        .unwrap_or_else(|| sub.to_string())
}

/// Strips optional EN/ES articles ("the", "my", "el", "la", "mis") and trailing "app"/"folder"/"carpeta"
/// from an `open <target>` phrase so "abre el navegador" or "open my downloads folder" resolve cleanly.
pub(super) fn strip_open_wrappers(raw: &str) -> String {
    let mut s = clean_utterance(raw);
    for _ in 0..2 {
        let low = fold_latin_diacritics(&s);
        let stripped = [
            "up ",
            "the ",
            "my ",
            "el ",
            "la ",
            "los ",
            "las ",
            "mi ",
            "mis ",
            "carpeta de ",
            "carpeta ",
        ]
        .iter()
        .find_map(|p| {
            low.starts_with(p).then(|| {
                s.chars().skip(p.chars().count()).collect::<String>().trim().to_string()
            })
        });
        match stripped {
            Some(next) if !next.is_empty() => s = next,
            _ => break,
        }
    }
    let low = fold_latin_diacritics(&s);
    for suffix in [" app", " aplicacion", " folder", " carpeta"] {
        if low.ends_with(suffix) {
            let keep = s.chars().count().saturating_sub(suffix.chars().count());
            let trimmed: String = s.chars().take(keep).collect();
            if !trimmed.trim().is_empty() {
                s = trimmed.trim().to_string();
                break;
            }
        }
    }
    s
}

/// Normalizes spoken app & folder names ("browser", "navegador", "downloads", "descargas",
/// "chrome", "vs code", "ajustes", etc.) into launchable OS targets.
pub(super) fn normalize_app_target(raw: &str) -> String {
    let clean = strip_open_wrappers(raw);
    let low = fold_latin_diacritics(&clean);
    match low.as_str() {
        // Default browser (Opensky/Skydive parity: "open browser" / "abrir el navegador")
        "browser" | "web browser" | "default browser" | "navegador" | "navegador web" | "internet" => {
            if cfg!(target_os = "macos") {
                "Safari".into()
            } else {
                "https://www.google.com".into()
            }
        }
        // Standard user folders (EN + ES)
        "downloads" | "download" | "descargas" => user_folder("Downloads"),
        "desktop" | "escritorio" => user_folder("Desktop"),
        "documents" | "documentos" => user_folder("Documents"),
        "pictures" | "photos" | "imagenes" | "fotos" => user_folder("Pictures"),
        "videos" | "movies" | "peliculas" => user_folder("Videos"),
        "home" | "carpeta personal" => user_home_dir()
            .map(|h| h.to_string_lossy().into_owned())
            .unwrap_or(clean),
        // Browsers (include common ES/EN TinyASR phonetic variants so "abrir crome/come" stays local)
        "chrome"
        | "google chrome"
        | "crome"
        | "crom"
        | "chrom"
        | "chome"
        | "krome"
        | "kromo"
        | "come"
        | "google crome"
        | "gugol chrome"
        | "gugol crome"
        | "gugol crom" => {
            if cfg!(target_os = "macos") {
                "Google Chrome".into()
            } else if cfg!(target_os = "windows") {
                "chrome".into()
            } else {
                "google-chrome".into()
            }
        }
        "google" | "gugol" => "https://www.google.com".into(),
        "youtube" | "yutub" | "yutu" | "you tube" => "https://www.youtube.com".into(),
        "edge" | "microsoft edge" | "ech" | "edg" => {
            if cfg!(target_os = "windows") {
                "msedge".into()
            } else {
                "Microsoft Edge".into()
            }
        }
        "firefox" | "fairfox" | "fire fox" => {
            if cfg!(target_os = "macos") { "Firefox".into() } else { "firefox".into() }
        }
        "brave" => {
            if cfg!(target_os = "macos") { "Brave Browser".into() } else { "brave".into() }
        }
        "safari" => "Safari".into(),
        // Dev & productivity
        "vs code" | "vscode" | "visual studio code" => {
            if cfg!(target_os = "macos") { "Visual Studio Code".into() } else { "code".into() }
        }
        "finder" | "files" | "explorer" | "file explorer" | "archivos" | "explorador"
        | "explorador de archivos" => {
            if cfg!(target_os = "macos") {
                "Finder".into()
            } else if cfg!(target_os = "windows") {
                "explorer".into()
            } else {
                "nautilus".into()
            }
        }
        "terminal" | "consola" => {
            if cfg!(target_os = "macos") {
                "Terminal".into()
            } else if cfg!(target_os = "windows") {
                "wt".into()
            } else {
                "x-terminal-emulator".into()
            }
        }
        "notepad" | "textedit" | "bloc de notas" | "editor de texto" => {
            if cfg!(target_os = "windows") {
                "notepad".into()
            } else if cfg!(target_os = "macos") {
                "TextEdit".into()
            } else {
                clean
            }
        }
        "notes" | "notas" => {
            if cfg!(target_os = "windows") { "notepad".into() } else { "Notes".into() }
        }
        "calendar" | "calendario" => {
            if cfg!(target_os = "windows") { "outlookcal:".into() } else { "Calendar".into() }
        }
        "mail" | "correo" => {
            if cfg!(target_os = "windows") { "mailto:".into() } else { "Mail".into() }
        }
        "camera" | "camara" | "photo booth" => {
            if cfg!(target_os = "windows") {
                "microsoft.windows.camera:".into()
            } else if cfg!(target_os = "macos") {
                "Photo Booth".into()
            } else {
                "cheese".into()
            }
        }
        "music" | "musica" | "apple music" => {
            if cfg!(target_os = "macos") { "Music".into() } else { "spotify:".into() }
        }
        "word" | "microsoft word" => {
            if cfg!(target_os = "windows") { "winword".into() } else { "Microsoft Word".into() }
        }
        "excel" | "microsoft excel" => {
            if cfg!(target_os = "windows") { "excel".into() } else { "Microsoft Excel".into() }
        }
        "powerpoint" | "microsoft powerpoint" => {
            if cfg!(target_os = "windows") { "powerpnt".into() } else { "Microsoft PowerPoint".into() }
        }
        "teams" | "microsoft teams" => {
            if cfg!(target_os = "windows") { "msteams:".into() } else { "Microsoft Teams".into() }
        }
        "slack" => "Slack".into(),
        "spotify" => "Spotify".into(),
        "figma" => "Figma".into(),
        "notion" => "Notion".into(),
        "discord" => "Discord".into(),
        "messages" | "mensajes" => "Messages".into(),
        "calculator" | "calculadora" => {
            if cfg!(target_os = "windows") {
                "calc".into()
            } else if cfg!(target_os = "macos") {
                "Calculator".into()
            } else {
                "gnome-calculator".into()
            }
        }
        "whatsapp" | "wasap" | "wasa" | "whatsap" | "guatsap" => {
            if cfg!(target_os = "windows") { "whatsapp:".into() } else { "WhatsApp".into() }
        }
        "telegram" => {
            if cfg!(target_os = "windows") { "tg:".into() } else { "Telegram".into() }
        }
        "settings" | "system settings" | "system preferences" | "ajustes" | "configuracion"
        | "preferencias" | "preferencias del sistema" => {
            if cfg!(target_os = "macos") {
                "System Settings".into()
            } else if cfg!(target_os = "windows") {
                "ms-settings:".into()
            } else {
                "gnome-control-center".into()
            }
        }
        "paint" | "mspaint" | "dibujo" => {
            if cfg!(target_os = "windows") { "mspaint".into() } else { clean }
        }
        "task manager" | "administrador de tareas" | "gestor de tareas" | "monitor de actividad" => {
            if cfg!(target_os = "windows") {
                "taskmgr".into()
            } else if cfg!(target_os = "macos") {
                "Activity Monitor".into()
            } else {
                "gnome-system-monitor".into()
            }
        }
        "powershell" | "power shell" => "powershell".into(),
        "cmd" | "simbolo del sistema" | "command prompt" => {
            if cfg!(target_os = "windows") { "cmd".into() } else { "terminal".into() }
        }
        "control panel" | "panel de control" => {
            if cfg!(target_os = "windows") { "control".into() } else { "System Settings".into() }
        }
        "snipping tool" | "recortes" | "herramienta recortes" => {
            if cfg!(target_os = "windows") { "ms-screenclip:".into() } else { clean }
        }
        "store" | "microsoft store" | "tienda" => {
            if cfg!(target_os = "windows") { "ms-windows-store:".into() } else { "App Store".into() }
        }
        "steam" => if cfg!(target_os = "windows") { "steam://open/main".into() } else { "Steam".into() },
        "obs" | "obs studio" => resolve_start_menu_app("obs").unwrap_or_else(|| "obs64".into()),
        "blender" => resolve_start_menu_app("blender").unwrap_or_else(|| "blender".into()),
        "roblox" | "roblox studio" => {
            resolve_start_menu_app("roblox studio").unwrap_or_else(|| "Roblox Studio".into())
        }
        "vlc" => resolve_start_menu_app("vlc").unwrap_or_else(|| "vlc".into()),
        "zoom" => resolve_start_menu_app("zoom").unwrap_or_else(|| "Zoom".into()),
        "cursor" => resolve_start_menu_app("cursor").unwrap_or_else(|| "cursor".into()),
        "zed" => resolve_start_menu_app("zed").unwrap_or_else(|| "zed".into()),
        "postman" => resolve_start_menu_app("postman").unwrap_or_else(|| "Postman".into()),
        "github desktop" => {
            resolve_start_menu_app("github desktop").unwrap_or_else(|| "GitHub Desktop".into())
        }
        _ => resolve_start_menu_app(&low).unwrap_or(clean),
    }
}

/// Scans Windows Start Menu `.lnk` shortcuts (user + machine) so `"abre <any installed app>"`
/// resolves dynamically without hardcoding every program.
#[cfg(target_os = "windows")]
fn resolve_start_menu_app(query_low: &str) -> Option<String> {
    let q = query_low.trim();
    if q.len() < 2 {
        return None;
    }
    let mut roots = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(appdata).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(progdata) = std::env::var_os("PROGRAMDATA") {
        roots.push(PathBuf::from(progdata).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    let mut best_contains: Option<PathBuf> = None;
    for root in roots {
        if let Some(found) = scan_lnk_dir(&root, q, 2, &mut best_contains) {
            return Some(found.to_string_lossy().into_owned());
        }
    }
    best_contains.map(|p| p.to_string_lossy().into_owned())
}

#[cfg(target_os = "windows")]
fn scan_lnk_dir(
    dir: &std::path::Path,
    q: &str,
    depth: u8,
    best_contains: &mut Option<PathBuf>,
) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                if let Some(exact) = scan_lnk_dir(&path, q, depth - 1, best_contains) {
                    return Some(exact);
                }
            }
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let stem_low = fold_latin_diacritics(stem);
        if stem_low == q {
            return Some(path);
        }
        if best_contains.is_none() && stem_low.contains(q) && !stem_low.contains("uninstall") {
            *best_contains = Some(path);
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn resolve_start_menu_app(_query_low: &str) -> Option<String> {
    None
}
