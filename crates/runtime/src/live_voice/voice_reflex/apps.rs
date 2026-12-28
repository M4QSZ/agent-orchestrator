use super::{clean_utterance, fold_latin_diacritics};

/// Normalizes spoken app names ("chrome", "safari", "vs code", "finder", "ajustes") into launchable targets.
pub(super) fn normalize_app_target(raw: &str) -> String {
    let clean = clean_utterance(raw);
    let low = fold_latin_diacritics(&clean);
    match low.as_str() {
        "chrome" | "google chrome" => {
            if cfg!(target_os = "macos") {
                "Google Chrome".into()
            } else if cfg!(target_os = "windows") {
                "chrome".into()
            } else {
                "google-chrome".into()
            }
        }
        "edge" | "microsoft edge" => {
            if cfg!(target_os = "windows") {
                "msedge".into()
            } else {
                "Microsoft Edge".into()
            }
        }
        "firefox" => {
            if cfg!(target_os = "macos") {
                "Firefox".into()
            } else {
                "firefox".into()
            }
        }
        "vs code" | "vscode" | "visual studio code" => {
            if cfg!(target_os = "macos") {
                "Visual Studio Code".into()
            } else {
                "code".into()
            }
        }
        "safari" => "Safari".into(),
        "finder" | "files" | "explorer" | "archivos" => {
            if cfg!(target_os = "macos") {
                "Finder".into()
            } else if cfg!(target_os = "windows") {
                "explorer".into()
            } else {
                "nautilus".into()
            }
        }
        "terminal" => {
            if cfg!(target_os = "macos") {
                "Terminal".into()
            } else if cfg!(target_os = "windows") {
                "wt".into()
            } else {
                "x-terminal-emulator".into()
            }
        }
        "notepad" | "bloc de notas" => {
            if cfg!(target_os = "windows") {
                "notepad".into()
            } else {
                clean
            }
        }
        "notes" | "notas" => "Notes".into(),
        "calendar" | "calendario" => "Calendar".into(),
        "mail" | "correo" => "Mail".into(),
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
        "whatsapp" => "WhatsApp".into(),
        "telegram" => "Telegram".into(),
        "settings" | "system settings" | "ajustes" | "configuracion" => {
            if cfg!(target_os = "macos") {
                "System Settings".into()
            } else if cfg!(target_os = "windows") {
                "ms-settings:".into()
            } else {
                "gnome-control-center".into()
            }
        }
        _ => clean,
    }
}
