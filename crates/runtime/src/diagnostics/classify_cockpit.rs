//! Filtros deterministas de ruido / falsos positivos en herramientas locales de Cockpit
//! (`fs_read_range`, `fs_tree`, `fs_search`, `fs_patch`, `cockpit_self_rebuild`, `pc_*`,
//! `cockpit_security_scan`).

use super::classify::{FailureKind, classify_failure, contains, has_transport_or_timeout_error, is_permission_block};

/// Búsquedas, lecturas locales sin coincidencia, validación de argumentos, cancelación manual
/// por el usuario (`Escape` en Control PC) y errores ordinarios de compilación/tests en
/// `cockpit_self_rebuild`. No son bugs de Cockpit.
pub(super) fn is_ordinary_cockpit_lookup_miss(server: &str, tool: &str, message: &str) -> bool {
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
    if is_cockpit_subtool(&tool_lc, message, "fs_search") && contains(message, "missing `query`") {
        return true;
    }
    if (is_cockpit_subtool(&tool_lc, message, "fs_read_range")
        || is_cockpit_subtool(&tool_lc, message, "fs_skeleton"))
        && contains(message, "missing `path`")
    {
        return true;
    }
    if is_cockpit_subtool(&tool_lc, message, "cockpit_security_scan")
        && contains(message, "pass `command` and/or `text` to `cockpit_security_scan`")
    {
        return true;
    }
    // Cancelación intencional del usuario con tecla Escape en Control PC (`pc_*`).
    if (tool_lc.starts_with("pc_")
        || matches!(tool_lc.as_str(), "cockpit_execute" | "cockpit_batch"))
        && (contains(message, "control pc detenido por el usuario")
            || contains(message, "usuario presionó escape")
            || contains(message, "usuario presiono escape")
            || contains(message, "pc control stopped by user"))
    {
        return true;
    }
    // Fallos normales de compilación/tests durante desarrollo al validar con `cockpit_self_rebuild`.
    if is_cockpit_subtool(&tool_lc, message, "cockpit_self_rebuild")
        && (contains(message, "pruebas fallaron (no se reinicia la app)")
            || contains(message, "compilación ui falló (no se reinicia la app)")
            || contains(message, "compilacion ui fallo (no se reinicia la app)")
            || contains(message, "compilación release falló (no se reinicia la app)")
            || contains(message, "compilacion release fallo (no se reinicia la app)"))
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
            "el sistema no puede encontrar",
            "no puede encontrar el archivo",
            "no puede encontrar la ruta",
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
pub(super) fn is_ordinary_cockpit_patch_feedback(server: &str, tool: &str, message: &str) -> bool {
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
    let is_patch_tool = is_cockpit_subtool(&tool_lc, message, "fs_patch")
        || (matches!(tool_lc.as_str(), "cockpit_execute" | "cockpit_batch")
            && contains(message, "exceeds 500 lines.")
            && contains(message, "[source size]"));
    if !is_patch_tool {
        return false;
    }
    (contains(message, "exceeds 500 lines.") && contains(message, "[source size]"))
        || contains(message, "`target` not found verbatim in file")
        || (contains(message, "`target` matched ")
            && contains(message, "provide more surrounding context"))
}

fn is_cockpit_subtool(tool_lc: &str, message: &str, op: &str) -> bool {
    tool_lc == op
        || (matches!(tool_lc, "cockpit_execute" | "cockpit_batch")
            && (contains(message, &format!("# {op}")) || contains(message, &format!("\t{op}\t"))))
}
