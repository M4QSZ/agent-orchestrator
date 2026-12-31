//! Reglas de permisos `allow`/`deny` para el perfil `AcceptEdits` (`[Permissions: EDIT]`)
//! en sesiones headless de Antigravity (`agy`).
//!
//! Antigravity evalúa permisos con precedencia estricta `Deny > Ask > Allow`.
//! En modo headless (`-p`) no existe prompt interactivo, así que cualquier comando fuera de
//! `allow` aborta el turno ("Antigravity bloqueó acción(es) sin permiso en modo headless: Bash").
//! Permitimos comandos generales en `allow` y bloqueamos operaciones destructivas y rutas
//! sensibles en `deny` (tanto `command(...)` como `unsandboxed(...)`).

use std::path::Path;

use super::normalize_agy_permission_path;

/// Allow project edits and routine shell/dev commands in headless `AcceptEdits` mode;
/// destructive commands and sensitive paths are blocked with higher precedence by
/// `append_edit_mode_deny_rules` (`Deny > Ask > Allow`).
pub(super) fn append_edit_mode_allow_rules(home_dir: Option<&Path>, allow: &mut Vec<String>) {
    allow.push("mcp(cockpit/*)".into());
    allow.push("read_file(*)".into());
    allow.push("write_file(*)".into());
    if let Some(home) = home_dir {
        let mcp_dir = normalize_agy_permission_path(
            &home.join(".gemini").join("antigravity-cli").join("mcp"),
        );
        if !mcp_dir.is_empty() {
            allow.push(format!("read_file({mcp_dir})"));
        }
    }
    // Wildcard + multiline regex cover all routine CLIs (`gh`, `rustup`, PowerShell cmdlets,
    // relative scripts, env prefixes) on both sandboxed and Windows unsandboxed hosts.
    for rule in [
        "command(*)",
        "unsandboxed(*)",
        "command(regex:[\\s\\S]+)",
        "unsandboxed(regex:[\\s\\S]+)",
        "command(git)",
        "unsandboxed(git)",
        "command(cargo)",
        "unsandboxed(cargo)",
        "command(gh)",
        "unsandboxed(gh)",
    ] {
        allow.push(rule.to_string());
    }
}

/// Deny destructive shell commands and sensitive system/credential paths in `AcceptEdits`.
pub(super) fn append_edit_mode_deny_rules(home_dir: Option<&Path>, deny: &mut Vec<String>) {
    const EDIT_HIGH_RISK_CMDS: &[&str] = &[
        "rm -rf",
        "rm -fr",
        "sudo",
        "git push --force",
        "git push -f",
        "git reset --hard",
        "git clean -f",
        "chmod 777",
        "chown -R",
        "dd",
        "mkfs",
        "shutdown",
        "reboot",
        "format-volume",
        "reg delete",
        "diskpart",
        "bcdedit",
    ];
    for cmd in EDIT_HIGH_RISK_CMDS {
        deny.push(format!("command({cmd})"));
        deny.push(format!("unsandboxed({cmd})"));
    }

    const EDIT_HIGH_RISK_REGEX: &str = "regex:(?i)[\\s\\S]*(rm\\s+-[a-z]*r[a-z]*f|rm\\s+-[a-z]*f[a-z]*r|\\bsudo\\s+|git\\s+push\\s+[^\\n]*(--force|-f\\b)|git\\s+reset\\s+--hard|git\\s+clean\\s+-[a-z]*f|chmod\\s+777|chown\\s+-R|\\|\\s*(sh|bash|iex)\\b|Invoke-Expression|DROP\\s+(TABLE|DATABASE)|TRUNCATE\\s+TABLE|dd\\s+if=|\\bmkfs\\.|\\bshutdown\\b|\\breboot\\b|format-volume|reg\\s+delete|\\bdiskpart\\b|\\bbcdedit\\b|del\\s+/f|rmdir\\s+/s)[\\s\\S]*";
    deny.push(format!("command({EDIT_HIGH_RISK_REGEX})"));
    deny.push(format!("unsandboxed({EDIT_HIGH_RISK_REGEX})"));

    for path in ["/etc", "/System", "/usr"] {
        deny.push(format!("write_file({path})"));
    }
    if let Some(home) = home_dir {
        for sensitive in [".ssh", ".aws", ".gnupg"] {
            let p = normalize_agy_permission_path(&home.join(sensitive));
            if !p.is_empty() {
                deny.push(format!("read_file({p})"));
                deny.push(format!("write_file({p})"));
            }
        }
    }
}
