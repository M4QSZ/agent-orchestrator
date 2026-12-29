//! Mapeo bilingüe (ES/EN) de categorías y badges para entradas parseadas de `CHANGELOG.md` y GitHub Releases.

pub(super) fn section_heading_badge(line: &str) -> Option<(&'static str, &'static str)> {
    let heading = line.strip_prefix("### ")?.trim().to_ascii_lowercase();
    if heading.starts_with("add") || heading.starts_with("new") {
        Some(("Novedad", "Added"))
    } else if heading.starts_with("fix") {
        Some(("Corrección", "Fixed"))
    } else if heading.starts_with("perf") {
        Some(("Rendimiento", "Performance"))
    } else if heading.starts_with("chang") || heading.starts_with("improv") {
        Some(("Mejora", "Improved"))
    } else {
        None
    }
}

pub(super) fn map_scope_badge(raw: &str) -> Option<(&'static str, &'static str)> {
    let lower = raw.trim().to_ascii_lowercase();
    let primary = lower
        .split([',', '&', '/', '+'])
        .map(str::trim)
        .find(|s| !s.is_empty())?;
    let pair = match primary {
        "predictive" | "autocomplete" => ("Predictivo", "Predictive"),
        "ui" | "ux" | "glass" => ("Interfaz", "UI"),
        "runtime" | "core" => ("Motor", "Runtime"),
        "pet" | "pets" => ("Mascotas", "Pets"),
        "suite" | "cluster" => ("Suite", "Suite"),
        "settings" => ("Ajustes", "Settings"),
        "mcp" | "mcp bridges" | "bridge" | "bridges" => ("MCP", "MCP"),
        "relay" => ("Remoto", "Relay"),
        "diagnostics" => ("Diagnóstico", "Diagnostics"),
        "persistence" => ("Persistencia", "Persistence"),
        "dive in" | "dive-in" => ("Dive In", "Dive In"),
        "rts" => ("Tests", "RTS"),
        "android" => ("Android", "Android"),
        "ios" => ("iOS", "iOS"),
        "mobile" | "pwa" => ("Móvil", "Mobile"),
        "web" => ("Web", "Web"),
        "linux" => ("Linux", "Linux"),
        "macos" => ("macOS", "macOS"),
        "windows" => ("Windows", "Windows"),
        "release" | "updater" | "ci" => ("Actualizador", "Release"),
        "security" => ("Seguridad", "Security"),
        "voice" | "audio" => ("Voz", "Voice"),
        "git" => ("Git", "Git"),
        "terminal" => ("Terminal", "Terminal"),
        "browser" => ("Navegador", "Browser"),
        "skills" => ("Skills", "Skills"),
        "performance" | "perf" => ("Rendimiento", "Performance"),
        "fix" | "fixed" => ("Corrección", "Fix"),
        "feature" | "added" => ("Novedad", "Feature"),
        "improvements" | "refactor" => ("Mejora", "Improvements"),
        "docs" => ("Docs", "Docs"),
        "roblox" => ("Roblox", "Roblox"),
        "blender" => ("Blender", "Blender"),
        "canva" => ("Canva", "Canva"),
        "billing" => ("Cuenta", "Billing"),
        "cloud" => ("Cloud", "Cloud"),
        "maintenance" | "build" | "quality" => ("Mantenimiento", "Maintenance"),
        _ => return None,
    };
    Some(pair)
}

pub(super) fn infer_badge_from_text(text: &str) -> (&'static str, &'static str) {
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("fix ") || lower.starts_with("fixes ") || lower.starts_with("resolve") {
        ("Corrección", "Fix")
    } else if lower.starts_with("add ") || lower.starts_with("introduce") || lower.starts_with("new ") {
        ("Novedad", "Feature")
    } else if lower.starts_with("cut ")
        || lower.starts_with("optimi")
        || lower.starts_with("cache ")
        || lower.contains("cpu")
        || lower.contains("ram")
    {
        ("Rendimiento", "Performance")
    } else if lower.contains("android")
        || lower.contains("ios")
        || lower.contains("mobile")
        || lower.contains("pwa")
    {
        ("Móvil", "Mobile")
    } else if lower.contains("predictive") || lower.contains("autocomplete") {
        ("Predictivo", "Predictive")
    } else if lower.starts_with("upgrade")
        || lower.starts_with("improv")
        || lower.starts_with("polish")
        || lower.starts_with("raise")
    {
        ("Mejora", "Improved")
    } else {
        ("Novedad", "Update")
    }
}
