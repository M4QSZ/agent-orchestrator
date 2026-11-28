//! Guardrails deterministas SWE ($0) para bloquear modelos inactivos, fugas de secretos
//! y comandos destructivos o procesos Windows sin `CREATE_NO_WINDOW`.

fn is_test_fixture_path(path: &str) -> bool {
    let norm = format!("/{}/", path.replace('\\', "/").to_ascii_lowercase());
    norm.contains("/fixtures/")
        || norm.contains("/fixture/")
        || norm.contains("/testdata/")
        || norm.contains("/__fixtures__/")
        || path
            .rsplit(['/', '\\'])
            .next()
            .is_some_and(|name| name.to_ascii_lowercase().contains("fixture"))
}

fn contains_real_secret(text: &str) -> bool {
    const PREFIXES: [&str; 4] = ["sk-ant-api", "sk-proj-", "ghp_", "AIzaSy"];
    for prefix in PREFIXES {
        let mut rest = text;
        while let Some(idx) = rest.find(prefix) {
            let after = &rest[idx + prefix.len()..];
            let token_len = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .count();
            if token_len >= 20 {
                return true;
            }
            rest = after;
        }
    }
    false
}

fn has_git_push_force_short(cmd_low: &str) -> bool {
    let mut rest = cmd_low;
    while let Some(idx) = rest.find("git push -f") {
        let after = &rest[idx + "git push -f".len()..];
        if after.is_empty()
            || after.starts_with(|c: char| {
                c.is_whitespace() || matches!(c, ';' | '&' | '|' | '"' | '\'')
            })
        {
            return true;
        }
        rest = after;
    }
    false
}

/// Evalúa invariantes deterministas de seguridad/coste antes de ejecutar una herramienta.
/// Devuelve `Some(motivo)` si la llamada debe bloquearse.
pub fn check_swe_guardrails(tool: &str, args: &serde_json::Value) -> Option<String> {
    // a) Modelos bloqueados por cuota o plan inactivo
    if let Some(model) = args.get("model").and_then(|v| v.as_str()) {
        let model_low = model.to_ascii_lowercase();
        if model_low.contains("opencode-go/") || model_low.contains("qwen3.8-27b") {
            return Some(
                "Guardrail: modelo bloqueado (opencode-go inactivo / groq qwen3.8-27b ITPM bajo)."
                    .to_string(),
            );
        }
    }

    // b) Protección contra fugas de secretos en `fs_patch`
    if tool == "fs_patch"
        && let Some(replacement) = args.get("replacement").and_then(|v| v.as_str())
    {
        let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
        if !is_test_fixture_path(path) && contains_real_secret(replacement) {
            return Some("Guardrail: posible secreto detectado en fs_patch replacement.".to_string());
        }
    }

    // c) Protección contra comandos destructivos de shell
    let tool_low = tool.to_ascii_lowercase();
    if tool == "pc_run_command_queued" || tool_low.contains("command") {
        let allow_destructive = args
            .get("allow_destructive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !allow_destructive {
            let cmd_text = args
                .get("command")
                .or_else(|| args.get("cmd"))
                .or_else(|| args.get("script"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| args.to_string());
            let cmd_low = cmd_text.to_ascii_lowercase();
            let is_destructive = cmd_low.contains("rm -rf /")
                || cmd_low.contains("git reset --hard")
                || cmd_low.contains("git push --force")
                || has_git_push_force_short(&cmd_low)
                || cmd_low.contains("remove-item -recurse -force c:\\")
                || cmd_low.contains("remove-item -recurse -force c:/");
            if is_destructive {
                return Some(
                    "Guardrail: comando destructivo bloqueado (pasa allow_destructive: true si es intencional)."
                        .to_string(),
                );
            }
        }
    }

    // d) Exigir `creation_flags(0x0800_0000)` en `Command::new` de parches Rust
    if tool == "fs_patch"
        && let Some(path) = args.get("path").and_then(|v| v.as_str())
        && path.to_ascii_lowercase().ends_with(".rs")
        && let Some(replacement) = args.get("replacement").and_then(|v| v.as_str())
        && replacement.contains("Command::new(")
        && !replacement.contains("creation_flags")
        && !replacement.contains("#[cfg(test)]")
    {
        return Some(
            "Guardrail: Command::new en Rust Windows requiere creation_flags(0x0800_0000) para evitar ventanas cmd."
                .to_string(),
        );
    }

    None
}
