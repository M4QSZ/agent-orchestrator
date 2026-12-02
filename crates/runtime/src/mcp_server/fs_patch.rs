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


pub(super) fn handle_fs_patch(args: &serde_json::Value) -> serde_json::Value {
    let Some(path) = args.get("path").and_then(|v| v.as_str()) else {
        return err_text("Missing `path`".into());
    };
    let resolved = resolve_fs_path(Some(path));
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

    if let Some(edits_arr) = args.get("edits").and_then(|v| v.as_array()) {
        if edits_arr.is_empty() {
            return err_text("`edits` array is empty.".into());
        }
        let Ok(src) = std::fs::read_to_string(path) else {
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
            let Some(t) = item.get("target").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
                return err_text(format!(
                    "Atomic multi-edit aborted at hunk #{hunk_no}/{total_hunks} (file unchanged): missing non-empty `target`."
                ));
            };
            let Some(r) = item.get("replacement").and_then(|v| v.as_str()) else {
                return err_text(format!(
                    "Atomic multi-edit aborted at hunk #{hunk_no}/{total_hunks} (file unchanged): missing `replacement`."
                ));
            };
            let ra = item.get("replace_all").and_then(|v| v.as_bool()).unwrap_or(false);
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
        return match std::fs::write(path, final_content) {
            Ok(()) => {
                invalidate_read_dedup_for(path);
                crate::speculative_cache::invalidate_path(std::path::Path::new(path));
                record_mcp_file_touch(path, true);
                if fuzzy_hunks == 0 && balance_warn.is_empty() {
                    let span = first_hunk_preview
                        .map(|(line, rep)| {
                            let end = line + rep.lines().count().saturating_sub(1);
                            format!(", L{line}-L{end}")
                        })
                        .unwrap_or_default();
                    ok_text(format!(
                        "OK `{path}` ({total_hunks} hunk, {total_replacements} rep{span}, balance ok)"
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
                        "Patched `{path}` ({total_hunks} hunk(s), {total_replacements} replacement(s){mode}).{balance_warn}\n{ctx}"
                    ))
                }
            }
            Err(e) => err_text(e.to_string()),
        };
    }

    let verify_inline = args.get("verify").and_then(|v| v.as_bool()).unwrap_or(false);
    let target = args.get("target").and_then(|v| v.as_str()).unwrap_or("");
    let replacement = args.get("replacement").and_then(|v| v.as_str()).unwrap_or("");
    let replace_all = args.get("replace_all").and_then(|v| v.as_bool()).unwrap_or(false);

    if let Some(sym) = args
        .get("symbol")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let Ok(src) = std::fs::read_to_string(path) else {
            return err_text(format!("Cannot read `{path}`"));
        };
        let res = match crate::code_intel::replace_symbol_body(
            std::path::Path::new(path),
            &src,
            sym,
            replacement,
        ) {
            Ok(v) => v,
            Err(e) => return err_text(e),
        };
        return match std::fs::write(path, &res.updated_source) {
            Ok(()) => {
                invalidate_read_dedup_for(path);
                crate::speculative_cache::invalidate_path(std::path::Path::new(path));
                record_mcp_file_touch(path, true);
                let check_note = if verify_inline {
                    run_inline_post_edit_check(&resolved)
                } else {
                    String::new()
                };
                ok_text(format!(
                    "OK `{path}` (symbol `{sym}`, L{}-L{}, {} -> {} lines){check_note}",
                    res.start_line, res.end_line, res.replaced_lines, res.new_lines
                ))
            }
            Err(e) => err_text(e.to_string()),
        };
    }

    if let Some(start_anchor) = args.get("start_hash").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        let end_anchor = args.get("end_hash").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
        let Ok(src) = std::fs::read_to_string(path) else {
            return err_text(format!("Cannot read `{path}`"));
        };
        let had_crlf = src.contains("\r\n");
        let src_lf = src.replace("\r\n", "\n");
        let rep_lf = replacement.replace("\r\n", "\n");
        let (next_lf, first_line) = match apply_hash_anchor_patch(&src_lf, start_anchor, end_anchor, &rep_lf) {
            Ok(v) => v,
            Err(e) => return err_text(e),
        };
        let final_content = if had_crlf { next_lf.replace('\n', "\r\n") } else { next_lf };
        return match std::fs::write(path, final_content) {
            Ok(()) => {
                invalidate_read_dedup_for(path);
                crate::speculative_cache::invalidate_path(std::path::Path::new(path));
                record_mcp_file_touch(path, true);
                let check_note = if verify_inline {
                    run_inline_post_edit_check(&resolved)
                } else {
                    String::new()
                };
                ok_text(format!(
                    "OK `{path}` (hash-anchor `{start_anchor}`, L{first_line}){check_note}"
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
        return match std::fs::write(p, replacement) {
            Ok(()) => {
                invalidate_read_dedup_for(path);
                record_mcp_file_touch(path, true);
                ok_text(format!("Wrote `{path}` ({} bytes).", replacement.len()))
            }
            Err(e) => err_text(e.to_string()),
        };
    }

    let Ok(src) = std::fs::read_to_string(path) else {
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
    match std::fs::write(path, final_content) {
        Ok(()) => {
            invalidate_read_dedup_for(path);
            crate::speculative_cache::invalidate_path(&resolved);
            record_mcp_file_touch(path, true);
            let check_note = if verify_inline {
                run_inline_post_edit_check(&resolved)
            } else {
                String::new()
            };
            let cwd_fallback = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            let hook_root = crate::hooks::detect_hook_root(Some(&resolved), &cwd_fallback);
            let hook_note = crate::hooks::run_on_file_edit(&hook_root, &resolved)
                .map(|n| format!("\n{n}"))
                .unwrap_or_default();
            let arch_note = crate::hooks::check_architecture_drift(&hook_root, &resolved, &next_lf)
                .map(|n| format!("\n{n}"))
                .unwrap_or_default();
            let tdad_note = crate::code_intel::impacted_tests_hint(&hook_root, &resolved)
                .map(|n| format!("\n{n}"))
                .unwrap_or_default();
            if !used_fuzzy && balance_warn.is_empty() {
                let end_line = first_changed_line + replacement_lf.lines().count().saturating_sub(1);
                ok_text(format!(
                    "OK `{path}` ({applied_count} rep, L{first_changed_line}-L{end_line}, balance ok){check_note}{hook_note}{arch_note}{tdad_note}"
                ))
            } else {
                let ctx = patch_context_window(&next_lf, first_changed_line, &replacement_lf);
                let mode = if used_fuzzy { " (fuzzy whitespace)" } else { "" };
                ok_text(format!(
                    "Patched `{path}` ({applied_count} replacement(s){mode}).{balance_warn}\n{ctx}{check_note}{hook_note}{arch_note}{tdad_note}"
                ))
            }
        }
        Err(e) => err_text(e.to_string()),
    }
}

