/// Elimina el boilerplate inyectado por Cockpit (`[Coordinator]`, `[Token-Save: ...]`,
/// `[Reglas Bridge]`, `[Caveman]`) para detectar puentes solo con el texto real del usuario.
fn strip_cockpit_injected_boilerplate(prompt: &str) -> String {
    let mut out = String::with_capacity(prompt.len());
    let mut in_bridge_rules = false;
    for line in prompt.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("[Reglas Bridge]") || trimmed == "[Bridge Rules]" {
            in_bridge_rules = true;
            continue;
        }
        if in_bridge_rules {
            if trimmed.is_empty() {
                in_bridge_rules = false;
                continue;
            }
            if trimmed.starts_with('-') {
                continue;
            }
            in_bridge_rules = false;
        }
        if trimmed.starts_with("[Coordinator]")
            || trimmed.starts_with("[Token-Save:")
            || trimmed.starts_with("[Caveman]")
            || trimmed.starts_with("[Host]")
            || trimmed.starts_with("[Cockpit Self-Config]")
        {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    out
}

// Trim only the generated history section. The current request can be longer
// than the normal context budget, so preserve it for the CLI spill path.
pub(super) fn budget_history(full: String, budget: usize) -> String {
    const PRIOR_MARKER: &str = "[Cockpit prior context";
    const BOUNDARY: &str = "\n[Current request]\n";
    if full.len() <= budget || full.chars().count() <= budget {
        return full;
    }
    let Some(prior_start) = full.find(PRIOR_MARKER) else {
        return full;
    };
    let Some(rel_boundary) = full[prior_start..].find(BOUNDARY) else {
        return full;
    };
    let prefix = &full[..prior_start];
    let prior = &full[prior_start..prior_start + rel_boundary];
    let request = &full[prior_start + rel_boundary + BOUNDARY.len()..];
    let fixed_chars = prefix.chars().count() + request.chars().count() + BOUNDARY.len();
    let room = budget.saturating_sub(fixed_chars);
    if room < 120 {
        return if prefix.is_empty() {
            request.to_owned()
        } else {
            format!("{}{BOUNDARY}{request}", prefix.trim_end())
        };
    }
    let Some((end, _)) = prior.char_indices().nth(room) else {
        return full;
    };
    let excerpt = &prior[..end];
    let cut = excerpt
        .rfind('\n')
        .filter(|i| *i >= end / 2)
        .unwrap_or(end);
    format!("{prefix}{}{BOUNDARY}{request}", &prior[..cut])
}

#[test]
fn history_budget_keeps_the_current_request_including_unicode() {
    let prior = format!("[Cockpit prior context]\n{}", "detalle 界".repeat(6000));
    let current = "Aplica cambios en Málaga y 東京. Conserva mi modelo.";
    let body = format!("{prior}\n[Current request]\n{current}");
    let reduced = budget_history(body.clone(), 800);
    assert!(reduced.ends_with(current));
    assert!(reduced.chars().count() <= 800);
    assert_eq!(budget_history(body, 30), current);
    let standalone = current.repeat(500);
    assert_eq!(budget_history(standalone.clone(), 100), standalone);
}

#[test]
fn history_budget_preserves_static_prefix_before_prior_context() {
    let prefix = "[Active Preset]\nRust dev\n\n[Concise] Be direct.\n\n";
    let prior = format!("[Cockpit prior context; summary]\n{}", "linea previa\n".repeat(400));
    let current = "Arregla el bug en prompt.rs";
    let body = format!("{prefix}{prior}\n[Current request]\n{current}");

    let reduced = budget_history(body.clone(), 600);
    assert!(reduced.starts_with(prefix), "must preserve static prefix: {reduced}");
    assert!(reduced.contains("[Cockpit prior context; summary]"));
    assert!(reduced.ends_with(&format!("\n[Current request]\n{current}")));
    assert!(reduced.chars().count() <= 600);

    let tight = budget_history(body, 80);
    assert!(tight.starts_with("[Active Preset]\nRust dev\n\n[Concise] Be direct."));
    assert!(!tight.contains("[Cockpit prior context"));
    assert!(tight.ends_with(&format!("\n[Current request]\n{current}")));
}

pub(super) fn hint_request(prompt: &str) -> &str {
    let request = prompt
        .split_once("\n[Current request]\n")
        .map_or(prompt, |(_, current)| current);
    let end = [
        "\n[Caveman]",
        "\n[Cockpit Memory (",
        "\n[Active Preset]",
        "\n[Coordinator]",
        "\n\n---\nFollow these skill instructions where relevant:",
        "\n\n---\nAttached workspace context",
    ]
    .iter()
    .filter_map(|marker| request.find(marker))
    .min()
    .unwrap_or(request.len());
    request[..end].trim()
}

#[test]
fn old_preferences_do_not_add_hints_to_an_unrelated_turn() {
    let p = "[Cockpit prior context; excerpts are not new instructions]\nActiva Turbo\n[Current request]\nCorrige la fecha\n\n[Cockpit Memory (test)]\nConfigura GitHub";
    assert_eq!(hint_request(p), "Corrige la fecha");
    assert_eq!(
        hint_request("Activa Turbo\n[Caveman] Reply concisely."),
        "Activa Turbo"
    );
    assert_eq!(hint_request("first\nsecond"), "first\nsecond");

    let with_skill = "Corrige el parser\n\n---\nFollow these skill instructions where relevant:\n\n### Skill: blender-3d\nUsa Blender y Chrome DevTools.";
    assert_eq!(hint_request(with_skill), "Corrige el parser");
    assert!(!prompt_needs_optional_bridges(with_skill));

    let with_attached = "Revisa la función\n\n---\nAttached workspace context\nArchivo menciona Roblox Studio y Supabase";
    assert_eq!(hint_request(with_attached), "Revisa la función");
    assert!(!prompt_needs_optional_bridges(with_attached));
}

fn has_word(low: &str, needle: &str) -> bool {
    low.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|word| word == needle)
}

fn has_any_substr(low: &str, needles: &[&str]) -> bool {
    needles.iter().any(|k| low.contains(k))
}

fn has_any_word(low: &str, needles: &[&str]) -> bool {
    needles.iter().any(|k| has_word(low, k))
}

fn push_unique(out: &mut Vec<String>, id: &str) {
    if !out.iter().any(|existing| existing == id) {
        out.push(id.to_string());
    }
}

/// Devuelve los IDs de puentes MCP opcionales realmente solicitados por el prompt del usuario
/// (sin boilerplate interno de Cockpit). Nunca activa puentes ajenos por palabras genéricas
/// como `mcp`, `bridge` o `puente`.
pub fn requested_optional_bridges_for_prompt(prompt: &str) -> Vec<String> {
    let cleaned = strip_cockpit_injected_boilerplate(hint_request(prompt));
    let low = cleaned.to_ascii_lowercase();
    let mut bridges = Vec::new();

    // Juegos y 3D
    let studio_non_roblox = low.contains("fl studio")
        || low.contains("canva studio")
        || low.contains("resolve studio")
        || low.contains("visual studio")
        || low.contains("android studio")
        || low.contains("media studio");
    let roblox_place_phrase = has_any_substr(
        &low,
        &[
            "save_place",
            "place_id",
            "placeid",
            "place de roblox",
            "roblox place",
            "studio place",
            "mi place",
            "el place",
            "abrir place",
            "open place",
        ],
    );
    if has_any_substr(&low, &["roblox", "luau", "rbxl", "rbxlx"])
        || roblox_place_phrase
        || (has_word(&low, "studio") && !studio_non_roblox)
    {
        push_unique(&mut bridges, "roblox-studio");
    }
    if has_any_substr(&low, &["blender", "mesh", "bpy"])
        || has_any_word(&low, &["3d", "glb", "fbx", "obj", "gltf", "stl", "escena"])
    {
        push_unique(&mut bridges, "blender");
    }
    if has_any_substr(
        &low,
        &["unity", "unity6", "csharp", "c#", "prefab", "shader", "hdrp", "brasas"],
    ) || has_word(&low, "urp")
    {
        push_unique(&mut bridges, "unity-mcp");
    }
    if has_any_substr(&low, &["godot", "gdscript", "tscn", "tres"]) {
        push_unique(&mut bridges, "godot-mcp");
    }

    // Navegador y web: preferir 1 solo servidor (evitar cargar chrome-devtools + playwright + firecrawl juntos)
    if low.contains("playwright") {
        push_unique(&mut bridges, "playwright");
    } else if has_any_substr(
        &low,
        &[
            "chrome",
            "browser",
            "navegador",
            "devtools",
            "localhost:",
            "http://",
            "https://",
            "página",
            "pagina",
        ],
    ) || has_any_word(&low, &["dom", "web"])
    {
        push_unique(&mut bridges, "chrome-devtools");
    }
    if has_any_substr(&low, &["firecrawl", "scrape", "crawl"]) {
        push_unique(&mut bridges, "firecrawl");
    }
    if low.contains("perplexity") {
        push_unique(&mut bridges, "perplexity");
    }

    // Correo, Google Workspace y Microsoft 365
    let mentions_mail = has_any_substr(&low, &["gmail", "correo", "email"]) || has_word(&low, "mail");
    if mentions_mail {
        push_unique(&mut bridges, "gmail-autoauth");
    }
    if has_any_substr(
        &low,
        &[
            "gmail",
            "google",
            "sheets",
            "slides",
            "calendar",
            "calendario",
            "gdocs",
            "docs.google.com",
        ],
    ) || has_word(&low, "drive")
    {
        push_unique(&mut bridges, "google-workspace");
        push_unique(&mut bridges, "google-cli");
    }
    if has_any_substr(&low, &["outlook", "onedrive", "ms365", "sharepoint", "onenote", "microsoft"]) {
        push_unique(&mut bridges, "ms365");
    }

    // Ofimática y documentos locales
    let mentions_cv = has_any_substr(&low, &["curriculum", "currículum", "hoja de vida"])
        || has_word(&low, "cv");
    if has_any_substr(&low, &["excel", "xlsx"]) {
        push_unique(&mut bridges, "excel");
        push_unique(&mut bridges, "markitdown");
    }
    let mentions_ms_word = has_any_substr(
        &low,
        &[
            "docx",
            ".doc ",
            ".doc\"",
            ".doc'",
            ".doc)",
            "microsoft word",
            "ms word",
            "ms-word",
            "documento word",
            "archivo word",
            "archivo de word",
            "documento de word",
            "en word",
            "de word",
            "word doc",
            "word document",
            "word file",
            "export to word",
            "exportar a word",
            "abrir word",
            "open word",
        ],
    ) || low.ends_with(".doc");
    if mentions_ms_word || mentions_cv {
        push_unique(&mut bridges, "word");
        push_unique(&mut bridges, "markitdown");
    }
    if has_any_substr(&low, &["powerpoint", "pptx"]) {
        push_unique(&mut bridges, "powerpoint");
        push_unique(&mut bridges, "markitdown");
    }
    if has_word(&low, "pdf") || mentions_cv {
        push_unique(&mut bridges, "pdf-mcp");
        push_unique(&mut bridges, "markitdown");
    }
    if has_any_substr(&low, &["libreoffice", "ofimática", "ofimatica"]) || has_word(&low, "office") {
        push_unique(&mut bridges, "libreoffice");
    }
    if low.contains("markitdown") {
        push_unique(&mut bridges, "markitdown");
    }

    // Diseño, productividad y mensajería
    if low.contains("canva") || mentions_cv {
        push_unique(&mut bridges, "canva");
    }
    if low.contains("figma") {
        push_unique(&mut bridges, "figma");
    }
    if low.contains("notion") {
        push_unique(&mut bridges, "notion");
    }
    if has_word(&low, "slack") {
        push_unique(&mut bridges, "slack");
    }
    if has_any_substr(&low, &["jira", "confluence", "atlassian"]) {
        push_unique(&mut bridges, "atlassian");
    }
    if low.contains("whatsapp") {
        push_unique(&mut bridges, "whatsapp-business");
        push_unique(&mut bridges, "whatsapp-personal");
    }

    // Desarrollo, bases de datos y cloud (solo triggers remotos para github; git local no necesita MCP github)
    if has_any_substr(
        &low,
        &[
            "github",
            "pull request",
            "repositorio",
            "readme.md",
            "git push",
        ],
    ) || has_any_word(&low, &["gh", "repo", "repos", "pr", "prs"])
    {
        push_unique(&mut bridges, "github");
    }
    if low.contains("supabase") {
        push_unique(&mut bridges, "supabase");
    }
    if has_any_substr(&low, &["postgres", "postgresql", "mysql", "mariadb", "dbhub"])
        || has_word(&low, "sql")
    {
        push_unique(&mut bridges, "database");
    }
    if low.contains("sqlite") {
        push_unique(&mut bridges, "sqlite");
    }
    if low.contains("linear") {
        push_unique(&mut bridges, "linear");
    }
    if low.contains("posthog") {
        push_unique(&mut bridges, "posthog");
    }
    if low.contains("composio") {
        push_unique(&mut bridges, "composio");
    }
    if low.contains("context7") {
        push_unique(&mut bridges, "context7");
    }
    if has_word(&low, "sentry") {
        push_unique(&mut bridges, "sentry");
    }
    if low.contains("vercel") {
        push_unique(&mut bridges, "vercel");
    }
    if low.contains("cloudflare") {
        push_unique(&mut bridges, "cloudflare");
    }
    if has_word(&low, "stripe") {
        push_unique(&mut bridges, "stripe");
    }

    // Media, audio, video y ciencia
    if has_word(&low, "scarlet") {
        push_unique(&mut bridges, "scarlet");
    }
    if has_any_substr(&low, &["davinci", "davinci resolve"]) {
        push_unique(&mut bridges, "davinci-resolve-mcp");
    }
    if low.contains("remotion") {
        push_unique(&mut bridges, "remotion-mcp");
    }
    if has_any_word(&low, &["reaper", "reascript"]) {
        push_unique(&mut bridges, "reaper-mcp");
    }
    if has_any_substr(&low, &["fl studio", "fl-studio"]) {
        push_unique(&mut bridges, "fl-studio-mcp");
    }
    if low.contains("ableton") {
        push_unique(&mut bridges, "ableton-mcp");
    }
    if has_word(&low, "suno") {
        push_unique(&mut bridges, "suno-mcp");
    }
    if has_any_substr(&low, &["supercollider", "scsynth", "sclang"]) {
        push_unique(&mut bridges, "supercollider-mcp");
    }
    if low.contains("elevenlabs") {
        push_unique(&mut bridges, "elevenlabs");
    }
    if has_any_substr(&low, &["mathlib", "pantograph", "lakefile.lean"]) || has_word(&low, "lean4") {
        push_unique(&mut bridges, "lean-lsp-mcp");
        push_unique(&mut bridges, "pantograph-lean");
    }

    bridges
}

/// Devuelve `true` cuando el prompt del usuario (sin boilerplate interno de Cockpit) menciona
/// explícitamente puentes MCP externos opcionales (Roblox, Blender, Unity, navegador/Chrome,
/// Supabase, 3D, etc.).
pub fn prompt_needs_optional_bridges(prompt: &str) -> bool {
    !requested_optional_bridges_for_prompt(prompt).is_empty()
}

/// Devuelve los puentes MCP opcionales necesarios para este prompt o tipo de proyecto (Roblox/Unity).
pub fn requested_optional_bridges(prompt: &str, working_dir: &std::path::Path) -> Vec<String> {
    let mut bridges = requested_optional_bridges_for_prompt(prompt);
    if crate::roblox_loop::is_roblox_project(working_dir) {
        push_unique(&mut bridges, "roblox-studio");
    }
    if crate::unity_audit::is_unity_project(working_dir) {
        push_unique(&mut bridges, "unity-mcp");
    }
    bridges
}

/// Intersecta los puentes solicitados por prompt/workspace contra los realmente habilitados en
/// `state` y añade cualquier puente custom habilitado cuyo `id` o `name` aparezca en el prompt.
pub fn select_enabled_optional_bridges(
    prompt: &str,
    working_dir: &std::path::Path,
    state: &crate::bridges::State,
    custom: &[crate::bridges::CustomBridge],
) -> Vec<String> {
    let requested = requested_optional_bridges(prompt, working_dir);
    let mut active: Vec<String> = requested
        .iter()
        .filter(|id| state.get(*id).is_some_and(|s| s.enabled))
        .cloned()
        .collect();
    // Si se pidió navegador y chrome-devtools no está habilitado, caer a playwright si lo está.
    if requested.iter().any(|id| id == "chrome-devtools")
        && !active.iter().any(|id| id == "chrome-devtools" || id == "playwright")
        && state.get("playwright").is_some_and(|s| s.enabled)
    {
        active.push("playwright".to_string());
    }

    if !custom.is_empty() {
        let cleaned = strip_cockpit_injected_boilerplate(hint_request(prompt));
        let low = cleaned.to_ascii_lowercase();
        for c in custom.iter().filter(|c| c.enabled) {
            let id_low = c.id.trim().to_ascii_lowercase();
            let name_low = c.name.trim().to_ascii_lowercase();
            let matched_id = id_low.len() >= 3 && has_word(&low, &id_low);
            let matched_name = name_low.len() >= 3
                && (has_word(&low, &name_low) || (name_low.contains(' ') && low.contains(&name_low)));
            if matched_id || matched_name {
                push_unique(&mut active, &c.id);
            }
        }
    }

    active
}

/// Versión lista para turno vivo: devuelve solo los puentes opcionales habilitados y pedidos.
pub fn requested_optional_bridges_for_turn(
    prompt: &str,
    working_dir: &std::path::Path,
) -> Vec<String> {
    let state = crate::bridges::load_state();
    let custom = crate::bridges::load_custom_bridges();
    select_enabled_optional_bridges(prompt, working_dir, &state, &custom)
}

#[test]
fn optional_bridges_ignore_substrings_and_internal_hints() {
    for plain in [
        "[Cockpit prior context]\nConsulta los datos en Google Sheets\n[Current request]\nOrdena estas tareas",
        "El objetivo del domingo",
        "replace the password field",
        "Read the object and return its size",
        "Hola\n[Bridge Rules]\n- Browser: Chrome\n- Blender: mesh\n\n[Coordinator] mcp",
        "Fix render_root.rs and render the GPUI card",
        "Refactor webpack bundle and webview state",
        "Check docs_parser and orthodox driver code",
        "Actualiza el mapa de rutas y terreno de pruebas",
        "Activa code mode en el menu y revisa lean mcp",
        "Comprueba el puente de eventos en init_tasks.rs",
        "Put the config file in the right place",
        "Check the word count and word wrap logic",
        "Update the docs and read API docs",
    ] {
        assert!(!prompt_needs_optional_bridges(plain), "{plain}");
    }
    for explicit in [
        "un archivo .obj",
        "actualiza mi CV",
        "documento Word",
        "DOM",
        "place de Roblox",
        "[Bridge Rules]\n- Chrome\n\nabre Canva",
        "OneDrive",
        "GitHub",
        "revisa el README.md del repo",
        "haz git push de los cambios",
        "PostgreSQL",
        "Busca con Perplexity",
        "Firecrawl",
        "Revisa errores en PostHog",
        "Usa Composio Connect",
        "Abre el enlace web",
        "Edita el archivo en Google Docs",
    ] {
        assert!(prompt_needs_optional_bridges(explicit), "{explicit}");
    }
}

#[test]
fn selective_optional_bridges_match_only_requested_enabled_servers() {
    use crate::bridges::{BridgeState, CustomBridge, State};
    let mut state = State::new();
    for id in ["blender", "roblox-studio", "chrome-devtools", "playwright", "github"] {
        state.insert(
            id.into(),
            BridgeState {
                enabled: true,
                ..BridgeState::default()
            },
        );
    }
    let custom = vec![CustomBridge {
        id: "obliterate".into(),
        name: "Obliterate".into(),
        description: String::new(),
        kind: "stdio".into(),
        command_or_url: "obliterate".into(),
        args: vec![],
        env: std::collections::BTreeMap::new(),
        enabled: true,
    }];
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        select_enabled_optional_bridges("arregla la malla en blender", dir.path(), &state, &custom),
        vec!["blender".to_string()]
    );
    assert_eq!(
        select_enabled_optional_bridges("activa code mode y lean mcp", dir.path(), &state, &custom),
        Vec::<String>::new()
    );
    assert_eq!(
        select_enabled_optional_bridges("abre obliterate para testear", dir.path(), &state, &custom),
        vec!["obliterate".to_string()]
    );
    assert_eq!(
        select_enabled_optional_bridges("edita el diseño en figma", dir.path(), &state, &custom),
        Vec::<String>::new()
    );
}

/// Devuelve `true` si el prompt del usuario o el proyecto activo (Roblox/Unity) requiere puentes MCP externos.
pub fn prompt_or_workspace_needs_optional_bridges(
    prompt: &str,
    working_dir: &std::path::Path,
) -> bool {
    !requested_optional_bridges(prompt, working_dir).is_empty()
}
