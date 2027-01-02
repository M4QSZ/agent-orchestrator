// cockpit-size: Range and symbol readers share cache keys, line numbering and incremental read accounting.
//! Lectura paginada con hashlines/dedup (`fs_read_range`) y esqueletos de código (`fs_skeleton`).

use super::*;

/// Detects common raster image extensions so `fs_read_range` can return a multimodal image block
/// instead of failing with a UTF-8 `InvalidData` error when agents inspect attachment screenshots.
fn image_mime_for_path(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

fn try_read_image_response(raw_path: &str, path: &std::path::Path) -> Option<serde_json::Value> {
    let mime = image_mime_for_path(path)?;
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return Some(err_text(read_error_text(raw_path, path, &e))),
    };
    const MAX_INLINE_IMAGE_BYTES: usize = 4 * 1024 * 1024;
    if bytes.len() <= MAX_INLINE_IMAGE_BYTES {
        use base64::Engine as _;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        return Some(json!({
            "content": [
                { "type": "image", "data": b64, "mimeType": mime },
                { "type": "text", "text": format!("# {raw_path}\nImagen ({mime}, {} bytes) devuelta directamente por fs_read_range.", bytes.len()) }
            ]
        }));
    }
    // Downscale large images (>4 MB) to JPEG so MCP payloads stay compact.
    if let Ok(img) = image::load_from_memory(&bytes) {
        let resized = img.thumbnail(1440, 1440);
        let mut out = std::io::Cursor::new(Vec::new());
        if resized.write_to(&mut out, image::ImageFormat::Jpeg).is_ok() {
            use base64::Engine as _;
            let jpeg = out.into_inner();
            let b64 = base64::engine::general_purpose::STANDARD.encode(&jpeg);
            return Some(json!({
                "content": [
                    { "type": "image", "data": b64, "mimeType": "image/jpeg" },
                    { "type": "text", "text": format!("# {raw_path}\nImagen redimensionada ({}x{}, {} bytes JPEG desde {} bytes originales).", resized.width(), resized.height(), jpeg.len(), bytes.len()) }
                ]
            }));
        }
    }
    Some(ok_text(format!(
        "# {raw_path}\nArchivo de imagen ({mime}, {} bytes; excede el límite inline de 4 MB).",
        bytes.len()
    )))
}

/// Actionable read error: reason + resolved path + cwd so agents stop retrying blind.
fn read_error_text(shown: &str, path: &std::path::Path, e: &std::io::Error) -> String {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(path)).unwrap_or_else(|_| path.to_path_buf())
    };
    let hint = match e.kind() {
        std::io::ErrorKind::NotFound => {
            " El archivo no existe (¿el comando que lo genera aún no terminó o escribió en otra ruta?). Usa fs_search/fs_tree."
        }
        std::io::ErrorKind::InvalidData => " No es texto UTF-8.",
        _ => "",
    };
    format!("Cannot read `{shown}` ({}): {e}.{hint}", abs.display())
}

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
    let scope = if resolved_spill.is_none() {
        patch_workspace().map(|root| patch_scope_note(&canon_path, &root)).unwrap_or_default()
    } else {
        ""
    };
    let force = args.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
    let thread_id = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
    let (dedup_scope, persist_dedup) = current_dedup_scope();
    let canon = canon_path.to_string_lossy().to_string();
    let (mtime, len) = file_stamp(path);
    let sym_arg = args
        .get("symbol")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let compact = args.get("compact").and_then(|v| v.as_bool()).unwrap_or(false);
    let hashline = args.get("hashline").and_then(|v| v.as_bool()).unwrap_or(false);
    let focus_query = args
        .get("focus_query")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let dedup_canon_early = if hashline {
        format!("{canon}#hashline")
    } else if compact {
        format!("{canon}#compact")
    } else {
        canon.clone()
    };
    // Fast-path dedup BEFORE reading file contents when an explicit line range is requested.
    if sym_arg.is_none() && !force && focus_query.is_none() && !thread_id.is_empty() && mtime > 0 {
        let raw_start = args.get("start_line").and_then(|v| v.as_u64()).unwrap_or(1).max(1);
        let req_start = usize::try_from(raw_start).unwrap_or(usize::MAX);
        if let Some(re) = args.get("end_line").and_then(|v| v.as_u64()) {
            let req_end = usize::try_from(re)
                .unwrap_or(usize::MAX)
                .min(req_start.saturating_add(250));
            if req_end >= req_start {
                if let Ok(mut map) = read_dedup_cache().lock()
                    && let Some((cs, ce, saved_len)) = find_covering_cached_range(
                        &mut map,
                        &thread_id,
                        &dedup_scope,
                        &dedup_canon_early,
                        req_start,
                        req_end,
                        mtime,
                        len,
                    )
                {
                    let est_raw = if saved_len > 0 {
                        saved_len
                    } else {
                        req_end
                            .saturating_sub(req_start)
                            .saturating_add(1)
                            .saturating_mul(52)
                            .min(len as usize)
                    };
                    crate::telemetry::record_token_saving("read_dedup", est_raw, 110, path);
                    let note = if cs == req_start && ce == req_end {
                        "[Sin cambios desde lectura previa en esta sesión; pasa force=true para re-leer]".to_string()
                    } else {
                        format!(
                            "[Sin cambios; ya cubierto por lectura previa L{cs}-L{ce} en esta sesión; pasa force=true para re-leer]"
                        )
                    };
                    return ok_text(format!("# {path} (L{req_start}-L{req_end})\n{note}"));
                }
                if persist_dedup
                    && let Some((cs, ce)) = lookup_persisted_dedup(
                        &thread_id,
                        &dedup_scope,
                        &dedup_canon_early,
                        req_start,
                        req_end,
                        mtime,
                        len,
                    )
                {
                    let est_raw = req_end
                        .saturating_sub(req_start)
                        .saturating_add(1)
                        .saturating_mul(52)
                        .min(len as usize);
                    crate::telemetry::record_token_saving("read_dedup", est_raw, 110, path);
                    let note = if cs == req_start && ce == req_end {
                        "[Sin cambios desde lectura previa en esta sesión; pasa force=true para re-leer]".to_string()
                    } else {
                        format!(
                            "[Sin cambios; ya cubierto por lectura previa L{cs}-L{ce} en esta sesión; pasa force=true para re-leer]"
                        )
                    };
                    return ok_text(format!("# {path} (L{req_start}-L{req_end})\n{note}"));
                }
            }
        }
    }
    if let Some(img_resp) = try_read_image_response(raw_path, path_ref) {
        return img_resp;
    }
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => return err_text(read_error_text(raw_path, path_ref, &e)),
    };
    if let Some(sym) = sym_arg {
        return match crate::code_intel::extract_symbol_source(std::path::Path::new(path), &text, sym) {
            Ok((span, body)) => {
                let s_start = span.start_line;
                let s_end = span.end_line;
                let use_sym_dedup = !force && !thread_id.is_empty();
                let mut prev_sym_slice = None;
                if use_sym_dedup {
                    if let Ok(mut map) = read_dedup_cache().lock() {
                        if let Some((cs, ce, saved_len)) = find_covering_cached_range(
                            &mut map,
                            &thread_id,
                            &dedup_scope,
                            &canon,
                            s_start,
                            s_end,
                            mtime,
                            len,
                        ) {
                            crate::telemetry::record_token_saving("read_dedup", saved_len.max(body.len()), 110, path);
                            return ok_text(format!(
                                "# {path} · symbol `{sym}` (L{s_start}-L{s_end})\n[Sin cambios; ya cubierto por lectura previa L{cs}-L{ce} en esta sesión; pasa force=true para re-leer]"
                            ));
                        }
                        let exact_key = (thread_id.clone(), dedup_scope.clone(), canon.clone(), s_start, s_end);
                        if let Some(entry) = map.get_mut(&exact_key) {
                            entry.seq = next_read_cache_seq();
                            prev_sym_slice = Some(entry.slice.clone());
                        }
                    }
                    if prev_sym_slice.is_none()
                        && persist_dedup
                        && let Some((cs, ce)) = lookup_persisted_dedup(
                            &thread_id,
                            &dedup_scope,
                            &canon,
                            s_start,
                            s_end,
                            mtime,
                            len,
                        )
                    {
                        crate::telemetry::record_token_saving("read_dedup", body.len(), 120, path);
                        return ok_text(format!(
                            "# {path} · symbol `{sym}` (L{s_start}-L{s_end})\n[Ya está en tu contexto del turno anterior (L{cs}-L{ce}); sin cambios; pasa force=true para re-leer]"
                        ));
                    }
                }
                let numbered = body
                    .lines()
                    .enumerate()
                    .map(|(i, l)| format!("{}| {l}", s_start + i))
                    .collect::<Vec<_>>()
                    .join("\n");
                if use_sym_dedup {
                    let key = (thread_id.clone(), dedup_scope.clone(), canon.clone(), s_start, s_end);
                    if let Ok(mut map) = read_dedup_cache().lock() {
                        let cached = if numbered.len() <= 32_768 { numbered.clone() } else { String::new() };
                        insert_read_dedup_entry(&mut map, key, mtime, len, cached);
                    }
                    if persist_dedup {
                        record_persisted_dedup(&thread_id, &dedup_scope, &canon, s_start, s_end, mtime, len);
                    }
                    if let Some(prev) = prev_sym_slice
                        && let Some(delta) = compact_slice_delta(&prev, &numbered)
                    {
                        crate::telemetry::record_token_saving("read_dedup", numbered.len(), delta.len(), path);
                        record_mcp_file_touch(path, false);
                        return ok_text(format!(
                            "# {path} · symbol `{sym}` (L{s_start}-L{s_end})\n[Delta desde lectura previa]\n{delta}"
                        ));
                    }
                }
                crate::telemetry::record_token_saving("symbol_read", text.len(), numbered.len(), path);
                record_mcp_file_touch(path, false);
                ok_text(format!(
                    "# {path} · symbol `{sym}` (L{s_start}-L{s_end})\n{scope}{numbered}"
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

    let compact = args.get("compact").and_then(|v| v.as_bool()).unwrap_or(false);
    let hashline = args.get("hashline").and_then(|v| v.as_bool()).unwrap_or(false);
    let focus_query = args
        .get("focus_query")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let dedup_canon = if hashline {
        format!("{canon}#hashline")
    } else if compact {
        format!("{canon}#compact")
    } else {
        canon.clone()
    };
    let use_dedup = !force && focus_query.is_none() && !thread_id.is_empty();
    let prev_slice = if use_dedup {
        let key = (thread_id.clone(), dedup_scope.clone(), dedup_canon.clone(), start, end);
        if let Ok(mut map) = read_dedup_cache().lock() {
            if let Some((cs, ce, saved_len)) = find_covering_cached_range(
                &mut map,
                &thread_id,
                &dedup_scope,
                &dedup_canon,
                start,
                end,
                mtime,
                len,
            ) {
                let est_raw = if saved_len > 0 {
                    saved_len
                } else {
                    end.saturating_sub(start)
                        .saturating_add(1)
                        .saturating_mul(52)
                        .min(len as usize)
                };
                crate::telemetry::record_token_saving("read_dedup", est_raw, 110, path);
                let note = if cs == start && ce == end {
                    "[Sin cambios desde lectura previa en esta sesión; pasa force=true para re-leer]".to_string()
                } else {
                    format!(
                        "[Sin cambios; ya cubierto por lectura previa L{cs}-L{ce} en esta sesión; pasa force=true para re-leer]"
                    )
                };
                return ok_text(format!("# {path} (L{start}-L{end})\n{note}"));
            }
            if let Some(entry) = map.get_mut(&key) {
                entry.seq = next_read_cache_seq();
                Some(entry.slice.clone())
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    if use_dedup
        && prev_slice.is_none()
        && persist_dedup
        && let Some((cs, ce)) = lookup_persisted_dedup(
            &thread_id,
            &dedup_scope,
            &dedup_canon,
            start,
            end,
            mtime,
            len,
        )
    {
        let est_raw = end
            .saturating_sub(start)
            .saturating_add(1)
            .saturating_mul(52)
            .min(len as usize);
        crate::telemetry::record_token_saving("read_dedup", est_raw, 120, path);
        let note = if cs == start && ce == end {
            "[Ya está en tu contexto del turno anterior; sin cambios; pasa force=true para re-leer]".to_string()
        } else {
            format!(
                "[Ya está en tu contexto del turno anterior (L{cs}-L{ce}); sin cambios; pasa force=true para re-leer]"
            )
        };
        return ok_text(format!("# {path} (L{start}-L{end})\n{note}"));
    }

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
        let key = (thread_id.clone(), dedup_scope.clone(), dedup_canon.clone(), start, end);
        if let Ok(mut map) = read_dedup_cache().lock() {
            let cached_slice = if slice.len() <= 32_768 {
                slice.clone()
            } else {
                String::new()
            };
            insert_read_dedup_entry(&mut map, key, mtime, len, cached_slice);
        }
        if persist_dedup {
            record_persisted_dedup(&thread_id, &dedup_scope, &dedup_canon, start, end, mtime, len);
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
    ok_text(format!("# {path} (L{start}-L{end} of {total})\n{scope}{immunity_prefix}{slice}"))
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
        && let Some(cached) =
            crate::speculative_cache::get_skeleton(&canon_path, include_docstrings, max_lines)
    {
        if let Ok(meta) = std::fs::metadata(&canon_path) {
            crate::telemetry::record_token_saving(
                "fs_skeleton",
                meta.len() as usize,
                cached.len(),
                path,
            );
        }
        record_mcp_file_touch(path, false);
        return ok_text(format!("# skeleton {path} [cache-hit]\n{cached}"));
    }
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => return err_text(read_error_text(path, path_ref, &e)),
    };
    let skel = crate::code_intel::extract_skeleton_focused(
        path_ref,
        &text,
        include_docstrings,
        max_lines,
        focus_query,
    );
    crate::telemetry::record_token_saving("fs_skeleton", text.len(), skel.len(), path);
    if focus_query.is_none() {
        crate::speculative_cache::put_skeleton(
            &canon_path,
            include_docstrings,
            max_lines,
            skel.clone(),
        );
    }
    record_mcp_file_touch(path, false);
    ok_text(format!("# skeleton {path}\n{skel}"))
}

#[cfg(test)]
mod scope_tests {
    use super::*;

    #[test]
    fn workspace_advisory_matches_the_patch_boundary() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("active");
        std::fs::create_dir(&project).unwrap();
        let inside = canonicalize_for_security(&project.join("file.rs"));
        let outside = canonicalize_for_security(&temp.path().join("active-copy/file.rs"));
        assert_eq!(patch_scope_note(&inside, &project), "");
        assert!(patch_scope_note(&outside, &project).contains("Solo lectura"));
        assert!(validate_fs_patch_path(&outside, Some(&project), false, false).is_err());
        assert!(!outside.exists());
    }
}

#[cfg(test)]
mod image_read_tests {
    use super::*;

    #[test]
    fn fs_read_range_returns_image_content_for_png() {
        let dir = tempfile::tempdir().unwrap();
        let img_path = dir.path().join("sample.png");
        // Minimal 1x1 PNG header + data
        let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]));
        img.save(&img_path).unwrap();
        let res = handle_fs_read_range(&json!({
            "path": img_path.to_string_lossy(),
            "start_line": 1,
            "end_line": 50
        }));
        assert_ne!(res.get("isError").and_then(Value::as_bool), Some(true), "res={res}");
        assert_eq!(res["content"][0]["type"], "image");
        assert_eq!(res["content"][0]["mimeType"], "image/png");
        assert!(!res["content"][0]["data"].as_str().unwrap_or("").is_empty());
    }
}

