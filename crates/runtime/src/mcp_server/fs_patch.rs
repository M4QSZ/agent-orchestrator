// cockpit-size: Las variantes de parche comparten el bloqueo exclusivo y el mismo ciclo de validación antes de escribir.
//! Parcheo atómico de archivos (`fs_patch`) con bloqueo exclusivo y verificación opcional.

use super::*;

pub(super) fn apply_single_hunk_lf(
    src_lf: &str,
    target_lf: &str,
    replacement_lf: &str,
    replace_all: bool,
) -> Result<(String, usize, usize, bool), String> {
    let exact_count = src_lf.matches(target_lf).count();
    if exact_count > 0 {
        if exact_count > 1 && !replace_all {
            return Err(format!(
                "`target` matched {exact_count} times; provide more surrounding context or set replace_all=true."
            ));
        }
        let first_byte = src_lf.find(target_lf).unwrap_or(0);
        let first_line = src_lf[..first_byte].bytes().filter(|&b| b == b'\n').count() + 1;
        let next = if replace_all {
            src_lf.replace(target_lf, replacement_lf)
        } else {
            src_lf.replacen(target_lf, replacement_lf, 1)
        };
        Ok((
            next,
            if replace_all { exact_count } else { 1 },
            first_line,
            false,
        ))
    } else {
        fuzzy_whitespace_patch(src_lf, target_lf, replacement_lf, replace_all)
            .map(|(next, count, first_line)| (next, count, first_line, true))
    }
}


fn norm_path_slash_lower(p: &std::path::Path) -> String {
    p.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

fn is_path_within(candidate: &std::path::Path, root: &std::path::Path) -> bool {
    let c = norm_path_slash_lower(candidate);
    let r = norm_path_slash_lower(root);
    !r.is_empty() && (c == r || c.starts_with(&format!("{r}/")))
}

/// Valida que `fs_patch` nunca escriba en directorios de control/secretos del usuario ni
/// escape del workspace activo (incluso a través de symlinks o `..`).
pub(super) fn validate_fs_patch_path(
    target: &std::path::Path,
    workspace_root: Option<&std::path::Path>,
    allow_temp_dir: bool,
    allow_sensitive: bool,
) -> Result<std::path::PathBuf, String> {
    let canon = canonicalize_for_security(target);
    let norm = norm_path_slash_lower(&canon);
    let file_name = canon
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // 1. Bloqueo incondicional sobre `app_data_dir()` de Cockpit (jamás auto-editar aprobaciones,
    //    confianza de workspace ni configuración global).
    let app_dir = canonicalize_for_security(&crate::skills::app_data_dir());
    if is_path_within(&canon, &app_dir) {
        return Err(format!(
            "Escritura bloqueada por seguridad: `{}` está dentro del directorio de datos interno de Cockpit (`app_data_dir`).",
            target.display()
        ));
    }
    if matches!(
        file_name.as_str(),
        "permanent_approvals.json"
            | "pending_approvals.json"
            | "trusted_workspaces.json"
            | "app_settings.json"
            | "ui_settings_snapshot.json"
            | "whatsapp_config.json"
            | "remote_key.json"
            | "remote_devices.json"
            | "remote_push_tokens.json"
            | "p2p_identity.json"
            | "license.json"
            | "cloud_session.json"
    ) {
        return Err(format!(
            "Escritura bloqueada por seguridad: `{}` es un archivo de seguridad protegido de Cockpit.",
            target.display()
        ));
    }

    // 2. Bloqueo incondicional sobre ~/.ssh, ~/.aws, scripts de arranque de shell y .git/hooks/*
    if norm.contains("/.ssh/")
        || norm.ends_with("/.ssh")
        || norm.contains("/.aws/")
        || norm.ends_with("/.aws")
        || norm.contains("/.git/hooks/")
        || norm.ends_with("/.git/hooks")
        || norm.contains("/.config/fish/config.fish")
        || matches!(
            file_name.as_str(),
            ".zshrc"
                | ".zshenv"
                | ".zprofile"
                | ".zlogin"
                | ".bashrc"
                | ".bash_profile"
                | ".bash_login"
                | ".profile"
                | ".cshrc"
                | ".tcshrc"
                | ".kshrc"
        )
    {
        return Err(format!(
            "Escritura bloqueada por seguridad: `{}` es una ruta crítica del sistema/shell/git-hooks.",
            target.display()
        ));
    }

    // 3. Bloqueo de archivos sensibles (ej. .env, claves privadas) salvo opt-in en sesión limpia.
    if (!allow_sensitive || is_session_tainted())
        && (crate::hooks::is_sensitive_path(target) || crate::hooks::is_sensitive_path(&canon))
    {
        return Err(format!(
            "Escritura bloqueada por seguridad: `{}` apunta a una ruta sensible/credenciales.",
            target.display()
        ));
    }

    // 4. Confinamiento al workspace activo (permitiendo `temp_dir` en tests cuando se solicita).
    if let Some(ws) = workspace_root {
        let ws_canon = canonicalize_for_security(ws);
        let in_ws = is_path_within(&canon, &ws_canon);
        let in_tmp = allow_temp_dir && {
            let tmp_canon = canonicalize_for_security(&std::env::temp_dir());
            is_path_within(&canon, &tmp_canon)
        };
        if !in_ws && !in_tmp {
            return Err(format!(
                "Escritura bloqueada por seguridad: `{}` queda fuera del workspace activo `{}`. No se modificó el archivo. Abre su proyecto o usa una ruta relativa del proyecto activo.",
                target.display(),
                ws_canon.display()
            ));
        }
    }

    Ok(canon)
}

pub(super) fn patch_workspace() -> Option<std::path::PathBuf> {
    std::env::var("COCKPIT_PROJECT_ROOT")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
}

pub(super) fn patch_scope_note(canon: &std::path::Path, root: &std::path::Path) -> &'static str {
    if is_path_within(canon, &canonicalize_for_security(root)) {
        ""
    } else {
        "[Solo lectura para fs_patch. Fuera del proyecto activo. Abre el proyecto de origen antes de editar.]\n"
    }
}

pub(super) fn handle_fs_patch(args: &serde_json::Value) -> serde_json::Value {
    let Some(path) = args.get("path").and_then(|v| v.as_str()) else {
        return err_text("Missing `path`".into());
    };
    let resolved = resolve_fs_path(Some(path));
    let workspace_root = patch_workspace();
    let allow_sensitive = args
        .get("allow_sensitive")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let canon = match validate_fs_patch_path(
        &resolved,
        workspace_root.as_deref(),
        cfg!(test),
        allow_sensitive,
    ) {
        Ok(c) => c,
        Err(msg) => return err_text(msg),
    };
    let resolved = canon;
    let own_thread = std::env::var("COCKPIT_THREAD_ID")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("pid:{}", std::process::id()));
    let own_run = std::env::var("COCKPIT_RUN_ID").unwrap_or_default();
    let own_model = std::env::var("COCKPIT_MODEL").unwrap_or_default();
    let force_override = args.get("force_lock_override").and_then(|v| v.as_bool()).unwrap_or(false);
    let lock_ttl = args.get("lock_ttl_secs").and_then(|v| v.as_i64()).unwrap_or(120);

    if let Err(holder) = crate::coordination::acquire_file_lock(
        &resolved,
        &own_thread,
        &own_run,
        &own_model,
        lock_ttl,
        force_override,
    ) {
        let remaining = (holder.expires_at - chrono::Utc::now().timestamp()).max(0);
        return err_text(format!(
            "File locked by thread `{}` ({}) for {}s more. Wait, coordinate via `cockpit_message_peer`, or pass `force_lock_override: true`. File unchanged.",
            holder.owner_thread, holder.owner_model, remaining
        ));
    }
    if !force_override {
        if let Some(other) = crate::coordination::conflict(&resolved, &own_thread) {
            return err_text(format!(
                "File actively modified by thread `{}` ({}). Wait or pass `force_lock_override: true`; file unchanged.",
                other.thread_id, other.model
            ));
        }
    }

    let verify_inline = args.get("verify").and_then(|v| v.as_bool()).unwrap_or(false);

    const EDITS_SHAPE_HINT: &str = "Required shape: {\"edits\":[{\"target\":\"exact old text\",\"replacement\":\"new text\"}]} (or pass top-level `target` and `replacement` for a single edit).";
    fn extract_target(obj: &serde_json::Map<String, serde_json::Value>) -> Option<&str> {
        for key in ["target", "old_text", "old_string", "old", "find", "search", "before"] {
            if let Some(s) = obj.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                return Some(s);
            }
        }
        None
    }
    fn extract_replacement(obj: &serde_json::Map<String, serde_json::Value>) -> Option<&str> {
        for key in ["replacement", "new_text", "new_string", "new", "replace", "after"] {
            if let Some(s) = obj.get(key).and_then(|v| v.as_str()) {
                return Some(s);
            }
        }
        None
    }

    if let Some(edits_val) = args.get("edits")
        && !edits_val.is_null()
        && !edits_val.is_array()
    {
        return err_text(format!("`edits` must be a JSON array. {EDITS_SHAPE_HINT}"));
    }

    if let Some(edits_arr) = args.get("edits").and_then(|v| v.as_array()) {
        if edits_arr.is_empty() {
            return err_text(format!("`edits` array is empty. {EDITS_SHAPE_HINT}"));
        }
        let Ok(src) = std::fs::read_to_string(&resolved) else {
            return err_text(format!("Cannot read `{path}`"));
        };
        let had_crlf = src.contains("\r\n");
        let src_lf = src.replace("\r\n", "\n");
        let mut cur_lf = src_lf.clone();
        let mut total_replacements = 0usize;
        let mut fuzzy_hunks = 0usize;
        let mut first_hunk_preview: Option<(usize, String)> = None;
        let total_hunks = edits_arr.len();

        for (idx, item) in edits_arr.iter().enumerate() {
            let hunk_no = idx + 1;
            let Some(obj) = item.as_object() else {
                let got = if item.is_null() {
                    "null"
                } else if item.is_string() {
                    "string"
                } else if item.is_array() {
                    "array"
                } else if item.is_number() {
                    "number"
                } else if item.is_boolean() {
                    "boolean"
                } else {
                    "non-object"
                };
                return err_text(format!(
                    "Atomic multi-edit aborted at hunk #{hunk_no}/{total_hunks} (file unchanged): expected JSON object with string `target` and `replacement`, got `{got}`. {EDITS_SHAPE_HINT}"
                ));
            };
            let Some(t) = extract_target(obj) else {
                return err_text(format!(
                    "Atomic multi-edit aborted at hunk #{hunk_no}/{total_hunks} (file unchanged): missing non-empty string `target`. {EDITS_SHAPE_HINT}"
                ));
            };
            let Some(r) = extract_replacement(obj) else {
                return err_text(format!(
                    "Atomic multi-edit aborted at hunk #{hunk_no}/{total_hunks} (file unchanged): missing string `replacement`. {EDITS_SHAPE_HINT}"
                ));
            };
            let ra = obj.get("replace_all").and_then(|v| v.as_bool()).unwrap_or(false);
            let t_lf = t.replace("\r\n", "\n");
            let r_lf = r.replace("\r\n", "\n");
            match apply_single_hunk_lf(&cur_lf, &t_lf, &r_lf, ra) {
                Ok((next, count, first_line, used_fuzzy)) => {
                    cur_lf = next;
                    total_replacements += count;
                    if used_fuzzy {
                        fuzzy_hunks += 1;
                    }
                    if first_hunk_preview.is_none() {
                        first_hunk_preview = Some((first_line, r_lf));
                    }
                }
                Err(msg) => {
                    return err_text(format!(
                        "Atomic multi-edit aborted at hunk #{hunk_no}/{total_hunks} (file unchanged): {msg}"
                    ));
                }
            }
        }

        let before_bal = crate::code_intel::check_delimiter_balance(&src_lf);
        let after_bal = crate::code_intel::check_delimiter_balance(&cur_lf);
        let balance_warn = if (after_bal.brace_diff != 0 && after_bal.brace_diff != before_bal.brace_diff)
            || (after_bal.paren_diff != 0 && after_bal.paren_diff != before_bal.paren_diff)
        {
            format!(
                "\n[AVISO sintaxis: balance alterado tras parche — `{{}}` delta={} (antes {}), `()` delta={} (antes {})]",
                after_bal.brace_diff, before_bal.brace_diff, after_bal.paren_diff, before_bal.paren_diff
            )
        } else {
            String::new()
        };

        let final_content = if had_crlf {
            cur_lf.replace('\n', "\r\n")
        } else {
            cur_lf.clone()
        };
        let _ = crate::local_history::record_before_write(&resolved);
        return match crate::hooks::source_size::write_checked(&resolved, final_content) {
            Ok(()) => {
                invalidate_read_dedup_for(path);
                crate::speculative_cache::invalidate_path(&resolved);
                record_mcp_file_touch(path, true);
                let feedback = collect_post_edit_feedback(&resolved, &cur_lf, verify_inline);
                if fuzzy_hunks == 0 && balance_warn.is_empty() {
                    let span = first_hunk_preview
                        .map(|(line, rep)| {
                            let end = line + rep.lines().count().saturating_sub(1);
                            format!(", L{line}-L{end}")
                        })
                        .unwrap_or_default();
                    ok_text(format!(
                        "OK `{path}` ({total_hunks} hunk, {total_replacements} rep{span}, balance ok){feedback}"
                    ))
                } else {
                    let ctx = first_hunk_preview
                        .map(|(line, rep)| patch_context_window(&cur_lf, line, &rep))
                        .unwrap_or_default();
                    let mode = if fuzzy_hunks > 0 {
                        format!(" ({fuzzy_hunks} fuzzy)")
                    } else {
                        String::new()
                    };
                    ok_text(format!(
                        "Patched `{path}` ({total_hunks} hunk(s), {total_replacements} replacement(s){mode}).{balance_warn}\n{ctx}{feedback}"
                    ))
                }
            }
            Err(e) => err_text(e.to_string()),
        };
    }

    let target = args
        .as_object()
        .and_then(|obj| extract_target(obj))
        .unwrap_or("");
    let replacement = args
        .as_object()
        .and_then(|obj| extract_replacement(obj))
        .unwrap_or("");
    let replace_all = args.get("replace_all").and_then(|v| v.as_bool()).unwrap_or(false);

    if let Some(sym) = args
        .get("symbol")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let Ok(src) = std::fs::read_to_string(&resolved) else {
            return err_text(format!("Cannot read `{path}`"));
        };
        let res = match crate::code_intel::replace_symbol_body(
            &resolved,
            &src,
            sym,
            replacement,
        ) {
            Ok(v) => v,
            Err(e) => return err_text(e),
        };
        let _ = crate::local_history::record_before_write(&resolved);
        return match crate::hooks::source_size::write_checked(&resolved, &res.updated_source) {
            Ok(()) => {
                invalidate_read_dedup_for(path);
                crate::speculative_cache::invalidate_path(&resolved);
                record_mcp_file_touch(path, true);
                let updated_lf = res.updated_source.replace("\r\n", "\n");
                let feedback = collect_post_edit_feedback(&resolved, &updated_lf, verify_inline);
                ok_text(format!(
                    "OK `{path}` (symbol `{sym}`, L{}-L{}, {} -> {} lines){feedback}",
                    res.start_line, res.end_line, res.replaced_lines, res.new_lines
                ))
            }
            Err(e) => err_text(e.to_string()),
        };
    }

    if let Some(start_anchor) = args.get("start_hash").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        let end_anchor = args.get("end_hash").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
        let Ok(src) = std::fs::read_to_string(&resolved) else {
            return err_text(format!("Cannot read `{path}`"));
        };
        let had_crlf = src.contains("\r\n");
        let src_lf = src.replace("\r\n", "\n");
        let rep_lf = replacement.replace("\r\n", "\n");
        let (next_lf, first_line) = match apply_hash_anchor_patch(&src_lf, start_anchor, end_anchor, &rep_lf) {
            Ok(v) => v,
            Err(e) => return err_text(e),
        };
        let final_content = if had_crlf { next_lf.replace('\n', "\r\n") } else { next_lf.clone() };
        let _ = crate::local_history::record_before_write(&resolved);
        return match crate::hooks::source_size::write_checked(&resolved, final_content) {
            Ok(()) => {
                invalidate_read_dedup_for(path);
                crate::speculative_cache::invalidate_path(&resolved);
                record_mcp_file_touch(path, true);
                let feedback = collect_post_edit_feedback(&resolved, &next_lf, verify_inline);
                ok_text(format!(
                    "OK `{path}` (hash-anchor `{start_anchor}`, L{first_line}){feedback}"
                ))
            }
            Err(e) => err_text(e.to_string()),
        };
    }

    if target.is_empty() {
        let p = std::path::Path::new(path);
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = crate::local_history::record_before_write(&resolved);
        return match crate::hooks::source_size::write_checked(&resolved, replacement) {
            Ok(()) => {
                invalidate_read_dedup_for(path);
                crate::speculative_cache::invalidate_path(&resolved);
                record_mcp_file_touch(path, true);
                let rep_lf = replacement.replace("\r\n", "\n");
                let feedback = collect_post_edit_feedback(&resolved, &rep_lf, verify_inline);
                ok_text(format!("Wrote `{path}` ({} bytes).{feedback}", replacement.len()))
            }
            Err(e) => err_text(e.to_string()),
        };
    }

    let Ok(src) = std::fs::read_to_string(&resolved) else {
        return err_text(format!("Cannot read `{path}`"));
    };
    let had_crlf = src.contains("\r\n");
    let src_lf = src.replace("\r\n", "\n");
    let target_lf = target.replace("\r\n", "\n");
    let replacement_lf = replacement.replace("\r\n", "\n");

    let (next_lf, applied_count, first_changed_line, used_fuzzy) =
        match apply_single_hunk_lf(&src_lf, &target_lf, &replacement_lf, replace_all) {
            Ok(v) => v,
            Err(msg) => return err_text(msg),
        };

    let before_bal = crate::code_intel::check_delimiter_balance(&src_lf);
    let after_bal = crate::code_intel::check_delimiter_balance(&next_lf);
    let balance_warn = if (after_bal.brace_diff != 0 && after_bal.brace_diff != before_bal.brace_diff)
        || (after_bal.paren_diff != 0 && after_bal.paren_diff != before_bal.paren_diff)
    {
        format!(
            "\n[AVISO sintaxis: balance alterado tras parche — `{{}}` delta={} (antes {}), `()` delta={} (antes {})]",
            after_bal.brace_diff, before_bal.brace_diff, after_bal.paren_diff, before_bal.paren_diff
        )
    } else {
        String::new()
    };

    let final_content = if had_crlf {
        next_lf.replace('\n', "\r\n")
    } else {
        next_lf.clone()
    };
    let _ = crate::local_history::record_before_write(&resolved);
    match crate::hooks::source_size::write_checked(&resolved, final_content) {
        Ok(()) => {
            invalidate_read_dedup_for(path);
            crate::speculative_cache::invalidate_path(&resolved);
            record_mcp_file_touch(path, true);
            let feedback = collect_post_edit_feedback(&resolved, &next_lf, verify_inline);
            if !used_fuzzy && balance_warn.is_empty() {
                let end_line = first_changed_line + replacement_lf.lines().count().saturating_sub(1);
                ok_text(format!(
                    "OK `{path}` ({applied_count} rep, L{first_changed_line}-L{end_line}, balance ok){feedback}"
                ))
            } else {
                let ctx = patch_context_window(&next_lf, first_changed_line, &replacement_lf);
                let mode = if used_fuzzy { " (fuzzy whitespace)" } else { "" };
                ok_text(format!(
                    "Patched `{path}` ({applied_count} replacement(s){mode}).{balance_warn}\n{ctx}{feedback}"
                ))
            }
        }
        Err(e) => err_text(e.to_string()),
    }
}

#[cfg(test)]
mod alias_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn oversized_multi_edit_preserves_original() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.ts");
        std::fs::write(&file, "first\nlast\n").unwrap();
        let result = handle_fs_patch(&json!({
            "path": file,
            "edits": [{"target": "first", "replacement": "changed"},
                      {"target": "last", "replacement": "x\n".repeat(501)}]
        }));
        assert!(result.to_string().contains("cockpit-size:"), "{result}");
        assert_eq!(std::fs::read_to_string(file).unwrap(), "first\nlast\n");
    }

    #[test]
    fn fs_patch_accepts_old_new_and_old_text_new_text_aliases() {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_fs_patch_aliases_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("sample.rs");
        std::fs::write(&file, "let a = 1;\nlet b = 2;\nlet c = 3;\n").unwrap();
        let path_str = file.to_string_lossy().to_string();

        let r1 = handle_fs_patch(&json!({
            "path": path_str,
            "edits": [
                {"old_text": "let a = 1;", "new_text": "let a = 10;"},
                {"old": "let b = 2;", "new": "let b = 20;"}
            ]
        }));
        assert_ne!(r1.get("isError").and_then(|v| v.as_bool()), Some(true), "unexpected error: {r1}");

        let r2 = handle_fs_patch(&json!({
            "path": path_str,
            "old_string": "let c = 3;",
            "new_string": "let c = 30;"
        }));
        assert_ne!(r2.get("isError").and_then(|v| v.as_bool()), Some(true), "unexpected error: {r2}");

        let updated = std::fs::read_to_string(&file).unwrap();
        assert_eq!(updated, "let a = 10;\nlet b = 20;\nlet c = 30;\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

