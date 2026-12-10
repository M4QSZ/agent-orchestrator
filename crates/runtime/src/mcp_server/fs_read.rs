//! Lectura paginada con hashlines/dedup (`fs_read_range`) y esqueletos de código (`fs_skeleton`).

use super::*;

pub(super) fn handle_fs_read_range(args: &serde_json::Value) -> serde_json::Value {
    let Some(raw_path) = args.get("path").and_then(|v| v.as_str()) else {
        return err_text("Missing `path`".into());
    };
    let resolved_spill = if raw_path.trim().starts_with("@spill:") {
        match crate::cli_filter::resolve_spill_path(raw_path) {
            Some(p) => Some(p.to_string_lossy().to_string()),
            None => return err_text(format!("Spill ticket not found or expired: `{raw_path}`")),
        }
    } else {
        None
    };
    let path = resolved_spill.as_deref().unwrap_or(raw_path);
    let path_ref = std::path::Path::new(path);
    let canon_path = canonicalize_for_security(path_ref);
    let allow_sensitive = args.get("allow_sensitive").and_then(|v| v.as_bool()).unwrap_or(false)
        && !is_session_tainted();
    if resolved_spill.is_none()
        && !allow_sensitive
        && (crate::hooks::is_sensitive_path(path_ref) || crate::hooks::is_sensitive_path(&canon_path))
    {
        return err_text(if is_session_tainted() {
            format!(
                "IFC Taint Guard: lectura de `{raw_path}` bloqueada (sesión contaminada por datos externos no confiables)."
            )
        } else {
            format!(
                "Lectura bloqueada por seguridad: `{raw_path}` puede contener secretos/credenciales. Pide confirmación al usuario o pasa `allow_sensitive: true` si es estrictamente necesario."
            )
        });
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return err_text(format!("Cannot read `{raw_path}`"));
    };
    if let Some(sym) = args
        .get("symbol")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return match crate::code_intel::extract_symbol_source(std::path::Path::new(path), &text, sym) {
            Ok((span, body)) => {
                let numbered = body
                    .lines()
                    .enumerate()
                    .map(|(i, l)| format!("{}| {l}", span.start_line + i))
                    .collect::<Vec<_>>()
                    .join("\n");
                crate::telemetry::record_token_saving("symbol_read", text.len(), numbered.len(), path);
                ok_text(format!(
                    "# {path} · symbol `{sym}` (L{}-L{})\n{numbered}",
                    span.start_line, span.end_line
                ))
            }
            Err(e) => err_text(e),
        };
    }
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    let raw_start = args.get("start_line").and_then(|v| v.as_u64()).unwrap_or(1).max(1);
    let start = usize::try_from(raw_start).unwrap_or(usize::MAX);
    if start > total && total > 0 {
        return err_text(format!("start_line {start} > total lines {total}"));
    }
    let raw_end = args.get("end_line").and_then(|v| v.as_u64());
    if let Some(re) = raw_end {
        let req_end = usize::try_from(re).unwrap_or(usize::MAX);
        if req_end < start {
            return err_text(format!("end_line {req_end} < start_line {start}"));
        }
    }
    let end = raw_end
        .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
        .unwrap_or_else(|| start.saturating_add(120))
        .min(start.saturating_add(250))
        .max(start)
        .min(total);

    let force = args.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
    let compact = args.get("compact").and_then(|v| v.as_bool()).unwrap_or(false);
    let hashline = args.get("hashline").and_then(|v| v.as_bool()).unwrap_or(false);
    let focus_query = args
        .get("focus_query")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let thread_id = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
    let (dedup_scope, persist_dedup) = current_dedup_scope();
    let canon = std::fs::canonicalize(path)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string());
    let (mtime, len) = file_stamp(path);
    let use_dedup = !force && !compact && !hashline && focus_query.is_none() && !thread_id.is_empty();
    let prev_slice = if use_dedup {
        let key = (thread_id.clone(), dedup_scope.clone(), canon.clone(), start, end);
        if let Ok(map) = read_dedup_cache().lock()
            && let Some(entry) = map.get(&key)
        {
            if entry.mtime == mtime && entry.len == len {
                crate::telemetry::record_token_saving("read_dedup", entry.slice.len().max(len as usize), 110, path);
                return ok_text(format!(
                    "# {path} (L{start}-L{end})\n[Sin cambios desde lectura previa en esta sesión; pasa force=true para re-leer]"
                ));
            }
            Some(entry.slice.clone())
        } else if persist_dedup
            && lookup_persisted_dedup(&thread_id, &dedup_scope, &canon, start, end, mtime, len)
        {
            crate::telemetry::record_token_saving("read_dedup", len as usize, 120, path);
            return ok_text(format!(
                "# {path} (L{start}-L{end})\n[Ya está en tu contexto del turno anterior; sin cambios; pasa force=true para re-leer]"
            ));
        } else {
            None
        }
    } else {
        None
    };

    let slice = if total == 0 {
        String::new()
    } else if let Some(fq) = focus_query {
        filter_slice_with_focus(&lines, start, end, fq)
    } else if compact {
        let mut out = Vec::new();
        let mut prev_blank = false;
        for (i, l) in lines[start - 1..end].iter().enumerate() {
            let trimmed = l.trim();
            if trimmed.is_empty() {
                if !prev_blank {
                    prev_blank = true;
                    out.push(format!("{}|", start + i));
                }
                continue;
            }
            // Skip purely decorative separator comments when compact=true.
            if (trimmed.starts_with("//") || trimmed.starts_with('#'))
                && trimmed
                    .trim_start_matches(['/', '#', ' '])
                    .chars()
                    .all(|c| matches!(c, '-' | '=' | '*' | '_' | '~'))
            {
                continue;
            }
            prev_blank = false;
            out.push(format!("{}| {l}", start + i));
        }
        out.join("\n")
    } else if hashline {
        lines[start - 1..end]
            .iter()
            .enumerate()
            .map(|(i, l)| format!("{}#{}| {l}", start + i, line_hash2(l)))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        lines[start - 1..end]
            .iter()
            .enumerate()
            .map(|(i, l)| format!("{}| {l}", start + i))
            .collect::<Vec<_>>()
            .join("\n")
    };

    if use_dedup {
        let key = (thread_id.clone(), dedup_scope.clone(), canon.clone(), start, end);
        if let Ok(mut map) = read_dedup_cache().lock() {
            if map.len() > 256 {
                map.clear();
            }
            map.insert(
                key,
                ReadCacheEntry {
                    mtime,
                    len,
                    slice: if slice.len() <= 32_768 {
                        slice.clone()
                    } else {
                        String::new()
                    },
                },
            );
        }
        if persist_dedup {
            record_persisted_dedup(&thread_id, &dedup_scope, &canon, start, end, mtime, len);
        }
        if let Some(prev) = prev_slice
            && let Some(delta) = compact_slice_delta(&prev, &slice)
        {
            crate::telemetry::record_token_saving("read_dedup", slice.len(), delta.len(), path);
            record_mcp_file_touch(path, false);
            return ok_text(format!(
                "# {path} (L{start}-L{end} of {total})\n[Delta desde lectura previa]\n{delta}"
            ));
        }
    }
    if compact || focus_query.is_some() {
        let raw_len: usize = lines[start.saturating_sub(1)..end.min(lines.len())]
            .iter()
            .map(|l| l.len() + 6)
            .sum();
        crate::telemetry::record_token_saving("fs_compact", raw_len, slice.len(), path);
    }

    record_mcp_file_touch(path, false);
    let immunity_prefix = std::env::var("COCKPIT_PROJECT_ROOT")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(std::path::PathBuf::from)
        .or_else(detect_cockpit_repo_root)
        .map(|root| crate::cli_filter::immunity_notes_for_file(&root, std::path::Path::new(path)))
        .filter(|notes| !notes.is_empty())
        .map(|notes| format!("[Inmunidad: {}]\n", notes.join(" | ")))
        .unwrap_or_default();
    ok_text(format!("# {path} (L{start}-L{end} of {total})\n{immunity_prefix}{slice}"))
}

pub(super) fn handle_fs_skeleton(args: &serde_json::Value) -> serde_json::Value {
    let Some(path) = args.get("path").and_then(|v| v.as_str()) else {
        return err_text("Missing `path`".into());
    };
    let allow_sensitive = args.get("allow_sensitive").and_then(|v| v.as_bool()).unwrap_or(false)
        && !is_session_tainted();
    let path_ref = std::path::Path::new(path);
    let canon_path = canonicalize_for_security(path_ref);
    if !allow_sensitive
        && (crate::hooks::is_sensitive_path(path_ref) || crate::hooks::is_sensitive_path(&canon_path))
    {
        return err_text(if is_session_tainted() {
            format!(
                "IFC Taint Guard: lectura de `{path}` bloqueada (sesión contaminada por datos externos no confiables)."
            )
        } else {
            format!(
                "Lectura bloqueada por seguridad: `{path}` puede contener secretos/credenciales."
            )
        });
    }
    let include_docstrings = args
        .get("include_docstrings")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let max_lines = args
        .get("max_lines")
        .and_then(|v| v.as_u64())
        .map(|n| (n as usize).clamp(10, 400));
    let focus_query = args
        .get("focus_query")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    // PASTE (#33): 0ms mtime-validated hit when no custom focus_query is set.
    if focus_query.is_none()
        && let Some(cached) = crate::speculative_cache::get_skeleton(path_ref, include_docstrings, max_lines)
    {
        record_mcp_file_touch(path, false);
        return ok_text(format!("# skeleton {path} [cache-hit]\n{cached}"));
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return err_text(format!("Cannot read `{path}`"));
    };
    let skel = crate::code_intel::extract_skeleton_focused(
        path_ref,
        &text,
        include_docstrings,
        max_lines,
        focus_query,
    );
    if focus_query.is_none() {
        crate::speculative_cache::put_skeleton(path_ref, include_docstrings, max_lines, skel.clone());
    }
    record_mcp_file_touch(path, false);
    ok_text(format!("# skeleton {path}\n{skel}"))
}

