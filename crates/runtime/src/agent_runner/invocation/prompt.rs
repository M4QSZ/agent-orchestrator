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
    const BOUNDARY: &str = "\n[Current request]\n";
    if full.len() <= budget || !full.starts_with("[Cockpit prior context") {
        return full;
    }
    let Some((prior, request)) = full.split_once(BOUNDARY) else {
        return full;
    };
    let room = budget.saturating_sub(request.chars().count() + BOUNDARY.len());
    if room < 120 {
        return request.to_owned();
    }
    let Some((end, _)) = prior.char_indices().nth(room) else {
        return full;
    };
    let excerpt = &prior[..end];
    let cut = excerpt
        .rfind('\n')
        .filter(|i| *i >= room / 2)
        .unwrap_or(end);
    format!("{}{BOUNDARY}{request}", &prior[..cut])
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

pub(super) fn hint_request(prompt: &str) -> &str {
    let request = if prompt.starts_with("[Cockpit prior context") {
        prompt
            .split_once("\n[Current request]\n")
            .map_or(prompt, |(_, current)| current)
    } else {
        prompt
    };
    let end = [
        "\n[Caveman]",
        "\n[Cockpit Memory (",
        "\n[Active Preset]",
        "\n[Coordinator]",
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
}

/// Devuelve `true` cuando el prompt del usuario (sin boilerplate interno de Cockpit) menciona
/// explícitamente puentes MCP externos opcionales (Roblox, Blender, Unity, navegador/Chrome,
/// Supabase, 3D, etc.).
pub fn prompt_needs_optional_bridges(prompt: &str) -> bool {
    let cleaned = strip_cockpit_injected_boilerplate(hint_request(prompt));
    let low = cleaned.to_ascii_lowercase();
    const KEYWORDS: &[&str] = &[
        "roblox",
        "studio",
        "luau",
        "place",
        "blender",
        "mesh",
        "3d",
        "glb",
        "fbx",
        "obj",
        "unity",
        "unity6",
        "csharp",
        "c#",
        "prefab",
        "shader",
        "urp",
        "hdrp",
        "brasas",
        "godot",
        "gdscript",
        "tscn",
        "tres",
        "chrome",
        "browser",
        "navegador",
        "devtools",
        "playwright",
        "firecrawl",
        "perplexity",
        "posthog",
        "composio",
        "dom",
        "localhost:",
        "http://",
        "https://",
        "web",
        "página",
        "pagina",
        "gmail",
        "correo",
        "email",
        "mail",
        "outlook",
        "calendar",
        "calendario",
        "google",
        "drive",
        "docs",
        "sheets",
        "slides",
        "onedrive",
        "notion",
        "figma",
        "canva",
        "excel",
        "xlsx",
        "word",
        "docx",
        "powerpoint",
        "pptx",
        "pdf",
        "libreoffice",
        "office",
        "ofimática",
        "ofimatica",
        "cv",
        "curriculum",
        "currículum",
        "hoja de vida",
        "supabase",
        "postgres",
        "sql",
        "github",
        "linear",
        "puente",
        "bridge",
        "mcp",
        "escena",
        "render",
        "terreno",
        "mapa",
    ];
    // Short bridge names are also parts of common words (objetivo, domingo,
    // password, replace). Avoid sending whole optional tool catalogs for these.
    KEYWORDS.iter().any(|&k| {
        if !low.contains(k) {
            return false;
        }
        match k {
            "dom" | "obj" | "cv" | "place" | "word" => low
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word == k),
            _ => true,
        }
    })
}

#[test]
fn optional_bridges_ignore_substrings_and_internal_hints() {
    for plain in [
        "[Cockpit prior context]\nConsulta los datos en Google Sheets\n[Current request]\nOrdena estas tareas",
        "El objetivo del domingo",
        "replace the password field",
        "Read the object and return its size",
        "Hola\n[Bridge Rules]\n- Browser: Chrome\n- Blender: mesh\n\n[Coordinator] mcp",
    ] {
        assert!(!prompt_needs_optional_bridges(plain), "{plain}");
    }
    for explicit in [
        "un archivo .obj",
        "actualiza mi CV",
        "Word",
        "DOM",
        "place de Roblox",
        "[Bridge Rules]\n- Chrome\n\nabre Canva",
        "OneDrive",
        "GitHub",
        "PostgreSQL",
        "Busca con Perplexity",
        "Firecrawl",
        "Revisa errores en PostHog",
        "Usa Composio Connect",
    ] {
        assert!(prompt_needs_optional_bridges(explicit), "{explicit}");
    }
}

/// Devuelve `true` si el prompt del usuario o el proyecto activo (Roblox/Unity) requiere puentes MCP externos.
pub fn prompt_or_workspace_needs_optional_bridges(
    prompt: &str,
    working_dir: &std::path::Path,
) -> bool {
    prompt_needs_optional_bridges(prompt)
        || crate::roblox_loop::is_roblox_project(working_dir)
        || crate::unity_audit::is_unity_project(working_dir)
}
