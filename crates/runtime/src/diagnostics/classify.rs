//! Clasificación determinista de errores de motores, cuotas, permisos y herramientas.

use super::{Category, Entry};

/// Tipo de fallo técnico detectado en el mensaje de un motor CLI o proveedor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Quota,
    Credits,
    Context,
    Region,
    Access,
    Interrupted,
    Other,
}

/// Clasifica un mensaje de error en una categoría de fallo conocida sin usar IA.
pub fn classify_failure(message: &str) -> FailureKind {
    let trimmed = message.trim_start();
    // Evita falsos positivos (p. ej. "403" dentro de documentación devuelta por una tool MCP en
    // eventos NDJSON crudos de Codex `{"type":"item.completed",...,"mcp_tool_call"...}`).
    if trimmed.starts_with("{\"type\":\"item.")
        && (trimmed.contains("\"mcp_tool_call\"") || trimmed.contains("\"command_execution\""))
    {
        return FailureKind::Other;
    }
    let lower = message.to_lowercase();
    let has = |markers: &[&str]| markers.iter().any(|marker| lower.contains(marker));
    if has(&[
        "network_edge_blocked",
        "unsupported region",
        "unsupported country",
        "unsupported_country_region_territory",
        "country, region, or territory not supported",
        "not available in your country",
        "not available in your region",
        "not supported in your location",
        "región no admitida",
        "país no admitido",
    ]) {
        FailureKind::Region
    } else if has(&[
        "insufficient_quota",
        "exceeded your current quota",
        "credit balance",
        "credits balance",
        "ai credits",
        "balance is too low",
        "out of credits",
        "insufficient credits",
        "not enough credits",
        "billing_error",
        "payment required",
        "subscription required",
        "suscripción inactiva",
        "plan no habilitado",
        "sin créditos",
        "sin saldo",
    ]) {
        FailureKind::Credits
    } else if has(&[
        "context_length_exceeded",
        "context window exceeded",
        "maximum context length",
        "context limit exceeded",
        "prompt is too long",
        "prompt too long",
        "request too large",
        "input is too long",
        "reduce your message size",
        "mensaje demasiado largo",
        "contexto demasiado largo",
    ]) {
        FailureKind::Context
    } else if !has(&[
        "access denied: path",
        "file access denied",
        "outside allowed roots",
    ]) && has(&[
        "403 forbidden",
        "http 403",
        "status 403",
        "error 403",
        "status code 403",
        "forbidden (403)",
        "401 unauthorized",
        "http 401",
        "status 401",
        "unauthorized",
        "authrequired",
        "auth_required",
        "authentication required",
        "not logged in",
        "api_key_expired",
        "invalid api key",
        "invalid or expired api key",
        "failed to authenticate",
        "oauth session expired",
        "session expired",
        "token expired",
        "could not be refreshed",
        "access denied",
        "requires an interactive terminal",
    ]) {
        FailureKind::Access
    } else if has(&[
        "rate_limit",
        "rate limit",
        "usage limit",
        "usage cap",
        "limit reached",
        "quota exceeded",
        "quota reached",
        "individual quota",
        "upgrade your subscription",
        "too many requests",
        "you've hit your limit",
        "you have hit your limit",
        "5-hour limit",
        "http 429",
        "status 429",
        "error 429",
        "status code 429",
        "status\":429",
        "status\": 429",
        "límite de uso",
        "límite de solicitudes",
        "límite de tokens",
        "tokens per minute limit",
    ]) {
        FailureKind::Quota
    } else if has(&[
        "se cerró la app/pc mientras respondía",
        "failed to drain session",
    ]) {
        FailureKind::Interrupted
    } else {
        FailureKind::Other
    }
}

/// Selecciona el texto de error más específico entre el reportado y evidencias adicionales.
pub fn prefer_failure_text<'a>(
    reported: Option<&'a str>,
    evidence: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let rank = |kind| match kind {
        FailureKind::Region => 5,
        FailureKind::Credits | FailureKind::Context => 4,
        FailureKind::Access => 3,
        FailureKind::Quota => 2,
        FailureKind::Interrupted => 1,
        FailureKind::Other => 0,
    };
    let mut chosen = reported.filter(|message| !message.trim().is_empty());
    let mut best = chosen.map_or(0, |message| rank(classify_failure(message)));
    for message in evidence {
        let score = rank(classify_failure(message));
        if score > best {
            chosen = Some(message);
            best = score;
        }
    }
    chosen
}

fn contains(haystack: &str, needle: &str) -> bool {
    haystack.to_ascii_lowercase().contains(needle)
}

fn is_permission_block(message: &str) -> bool {
    [
        "requires approval",
        "approval policy",
        "can't be checked before it runs",
        "contains subexpressions",
        "script block that may execute",
        "permission denied by",
        "not allowed",
        "escritura bloqueada por seguridad:",
    ]
    .iter()
    .any(|needle| contains(message, needle))
}

fn has_transport_or_timeout_error(message: &str) -> bool {
    [
        "timed out",
        "timeout",
        "transport closed",
        "connection refused",
        "connection reset",
        "periodo de tiempo",
        "no respondió adecuadamente",
        "no respondio adecuadamente",
        "os error 10060",
        "os error 10061",
        "os error 10054",
        "wsaetimedout",
        "wsaeconnrefused",
        "wsaeconnreset",
        "denegó expresamente dicha conexión",
        "denego expresamente dicha conexion",
        "interrupción de una conexión existente",
        "interrupcion de una conexion existente",
    ]
    .iter()
    .any(|needle| contains(message, needle))
}

/// Herramientas integradas de los CLIs (`Bash`, `Read`, ...): sus códigos de salida
/// distintos de cero son trabajo ordinario y no errores de Cockpit.
fn is_builtin_server(server: &str) -> bool {
    matches!(server, "claude" | "codex" | "opencode" | "agy" | "")
}

/// Errores ordinarios de ejecución o búsqueda devueltos por herramientas de Roblox Studio
/// (`execute_luau`, `script_read`, `inspect_instance`, etc.), equivalentes a un `exit 1`
/// o `File not found` de herramientas integradas, no un bug de Cockpit.
fn is_ordinary_roblox_tool_error(server: &str, tool: &str, message: &str) -> bool {
    let is_roblox = server.eq_ignore_ascii_case("roblox-studio")
        || server.eq_ignore_ascii_case("roblox_studio")
        || contains(server, "roblox");
    if !is_roblox {
        return false;
    }
    if contains(message, "play mode")
        || contains(message, "not connected")
        || contains(message, "missing required argument")
        || contains(message, "connection refused")
        || contains(message, "timed out")
        || contains(message, "timeout")
        || contains(message, "approval policy")
        || contains(message, "requires approval")
    {
        return false;
    }
    if tool.eq_ignore_ascii_case("execute_luau") {
        return contains(message, "executeluautool")
            || contains(message, "commandexecution:")
            || contains(message, "assistantcommand:");
    }
    matches!(
        tool.to_ascii_lowercase().as_str(),
        "script_read" | "inspect_instance" | "script_search" | "multi_edit"
    ) && (contains(message, "script not found at path")
        || contains(message, "instance not found")
        || contains(message, "readfiletool:")
        || contains(message, "inspectinstancetool:"))
}

/// Errores ordinarios de búsqueda o rango en conectores externos (Google Sheets/Drive/Workspace,
/// `codex_apps`, Canva, Slack) cuando la IA consulta una pestaña o ruta inexistente antes de listar
/// la estructura real (p. ej. `400 INVALID_ARGUMENT: Unable to parse range: 'Marketing Calendar'!A1:R2100`).
/// Nunca oculta errores reales de autenticación (401/403), cuota (429), 5xx, red o permisos.
fn is_ordinary_external_lookup_error(server: &str, tool: &str, message: &str) -> bool {
    let is_external_connector = server.eq_ignore_ascii_case("codex_apps")
        || contains(server, "google")
        || contains(server, "gsheets")
        || contains(server, "gdrive")
        || contains(server, "gdocs")
        || contains(server, "gmail")
        || contains(server, "canva")
        || contains(server, "slack")
        || contains(tool, "google_drive.")
        || contains(tool, "sheets");
    if !is_external_connector {
        return false;
    }
    if !matches!(classify_failure(message), FailureKind::Other)
        || is_permission_block(message)
        || contains(message, "timed out")
        || contains(message, "timeout")
        || contains(message, "connection refused")
        || contains(message, "connection reset")
        || contains(message, "500")
        || contains(message, "502")
        || contains(message, "503")
        || contains(message, "504")
    {
        return false;
    }
    if contains(message, "unable to parse range")
        || contains(message, "exceeds grid limits")
        || (contains(message, "invalid_argument")
            && (contains(message, "sheets.googleapis.com")
                || contains(tool, "spreadsheet")
                || contains(tool, "sheet")))
    {
        return true;
    }
    let is_read_lookup_tool = contains(tool, "search")
        || contains(tool, "read")
        || contains(tool, "get_")
        || contains(tool, ".get_")
        || contains(tool, "fetch")
        || contains(tool, "find");
    is_read_lookup_tool
        && (contains(message, "requested entity was not found")
            || contains(message, "file not found")
            || contains(message, "not_found"))
}

/// La protección contra acciones sobre una ventana modificada es una petición de
/// volver a leer el estado, no un fallo de la aplicación ni del transporte.
fn is_cua_refresh_request(server: &str, tool: &str, message: &str) -> bool {
    server == "cua_repl"
        && tool == "js"
        && message.starts_with("The user changed ")
        && message.ends_with("Re-query the latest state with `get_app_state` before sending more actions.")
}

/// Búsquedas o lecturas locales sin coincidencia en herramientas propias de Cockpit
/// (`cockpit_search`, `fs_read_range`, `fs_tree`, `cockpit_execute`, etc.), p. ej.
/// `No tool matched query \`helium\`` o `No se encontró la definición del símbolo ...`.
/// Equivalen a un `grep`/`Read` sin resultados y no son un bug de Cockpit.
fn is_ordinary_cockpit_lookup_miss(server: &str, tool: &str, message: &str) -> bool {
    if !(server.eq_ignore_ascii_case("cockpit") || server.is_empty()) {
        return false;
    }
    if !matches!(classify_failure(message), FailureKind::Other)
        || is_permission_block(message)
        || has_transport_or_timeout_error(message)
    {
        return false;
    }
    let tool_lc = tool.to_ascii_lowercase();
    if matches!(tool_lc.as_str(), "cockpit_search" | "cockpit_tool_search")
        && contains(message, "no tool matched query")
    {
        return true;
    }
    if (tool_lc == "fs_search"
        || (matches!(tool_lc.as_str(), "cockpit_execute" | "cockpit_batch")
            && (contains(message, "# fs_search") || contains(message, "\tfs_search\t"))))
        && contains(message, "missing `query`")
    {
        return true;
    }
    if (matches!(tool_lc.as_str(), "fs_read_range" | "fs_skeleton")
        || (matches!(tool_lc.as_str(), "cockpit_execute" | "cockpit_batch")
            && (contains(message, "# fs_read_range")
                || contains(message, "\tfs_read_range\t")
                || contains(message, "# fs_skeleton")
                || contains(message, "\tfs_skeleton\t"))))
        && contains(message, "missing `path`")
    {
        return true;
    }
    if matches!(
        tool_lc.as_str(),
        "pc_ui_tree" | "pc_focus_window" | "cockpit_execute" | "cockpit_batch"
    ) && !contains(message, "\tpc_act\t")
        && (contains(message, "no matching visible window")
            || contains(message, "no visible window matching")
            || contains(message, "no se encontró la ventana solicitada"))
    {
        return true;
    }
    let is_cockpit_fs_or_exec = matches!(
        tool_lc.as_str(),
        "fs_read_range"
            | "fs_tree"
            | "fs_search"
            | "fs_skeleton"
            | "fs_fast_context"
            | "cockpit_execute"
            | "cockpit_batch"
    );
    is_cockpit_fs_or_exec
        && [
            "no se encontró la definición del símbolo",
            "no se encontro la definicion del simbolo",
            "spill ticket not found or expired",
            "no existe el archivo",
            "no existe la ruta",
            "no existe el directorio",
            "path does not exist",
            "the system cannot find the file specified",
            "the system cannot find the path specified",
            "no such file or directory",
            "< start_line",
            "> total lines",
        ]
        .iter()
        .any(|needle| contains(message, needle))
}

/// Guardrails locales de higiene y desajustes ordinarios de edición en `fs_patch` (p. ej. límite
/// `[Source size]` >500 líneas o `target` no encontrado), equivalentes a rechazos locales de
/// `Edit` en herramientas integradas y no a fallos de Cockpit.
fn is_ordinary_cockpit_patch_feedback(server: &str, tool: &str, message: &str) -> bool {
    if !(server.eq_ignore_ascii_case("cockpit") || server.is_empty()) {
        return false;
    }
    if !matches!(classify_failure(message), FailureKind::Other)
        || is_permission_block(message)
        || has_transport_or_timeout_error(message)
    {
        return false;
    }
    let tool_lc = tool.to_ascii_lowercase();
    let is_patch_tool = tool_lc == "fs_patch"
        || (matches!(tool_lc.as_str(), "cockpit_execute" | "cockpit_batch")
            && (contains(message, "# fs_patch")
                || contains(message, "\tfs_patch\t")
                || (contains(message, "exceeds 500 lines.") && contains(message, "[source size]"))));
    if !is_patch_tool {
        return false;
    }
    (contains(message, "exceeds 500 lines.") && contains(message, "[source size]"))
        || contains(message, "`target` not found verbatim in file")
        || (contains(message, "`target` matched ")
            && contains(message, "provide more surrounding context"))
}

/// Clasifica un fallo de herramienta. Devuelve `None` si no merece ser registrado.
pub fn classify(server: &str, tool: &str, message: &str) -> Option<Category> {
    let is_supabase_tool = contains(server, "supabase") || contains(tool, "supabase");
    let is_delegate = contains(tool, "delegate")
        || contains(message, "[subagente:");
    if is_supabase_tool {
        Some(Category::Supabase)
    } else if is_delegate {
        Some(Category::Delegation)
    } else if (server.is_empty() || server.eq_ignore_ascii_case("mcp"))
        && (contains(message, "supabase_access_token")
            || contains(message, "mcp-server-supabase")
            || (tool.is_empty() && contains(message, "supabase")))
    {
        Some(Category::Supabase)
    } else if contains(message, "parameters failed connector schema validation")
        || contains(message, "additionalproperties") && contains(message, "is not allowed")
    {
        Some(Category::Agent)
    } else if is_permission_block(message) {
        Some(Category::Permission)
    } else if (is_builtin_server(server) && !tool.is_empty())
        || is_cua_refresh_request(server, tool, message)
        || is_ordinary_cockpit_lookup_miss(server, tool, message)
        || is_ordinary_cockpit_patch_feedback(server, tool, message)
        || is_ordinary_roblox_tool_error(server, tool, message)
        || is_ordinary_external_lookup_error(server, tool, message)
    {
        None
    } else {
        Some(Category::Agent)
    }
}

/// Reaplica las reglas actuales sobre una entrada guardada por una versión anterior.
pub fn reclassify(entry: &Entry) -> Option<Category> {
    match entry.tool.as_deref().and_then(|t| t.split_once('/')) {
        Some((server, tool)) => classify(server, tool, &entry.message),
        None => Some(entry.category),
    }
}
