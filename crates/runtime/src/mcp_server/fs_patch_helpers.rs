//! Utilidades de anclaje por hash, parcheo difuso por indentación y chequeo post-edición.

pub(super) fn line_hash2(line: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in line.trim().as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{:02x}", (h & 0xFF) as u8)
}

pub(super) fn parse_hash_anchor(anchor: &str) -> Result<(usize, String), String> {
    let clean = anchor.trim().trim_start_matches('L');
    let Some((lno, hex)) = clean.split_once('#') else {
        return Err(format!("Invalid hash anchor `{anchor}`; expected `<line>#<2-hex>` (e.g. `42#a3`)."));
    };
    let line: usize = lno
        .trim()
        .parse()
        .map_err(|_| format!("Invalid line number in anchor `{anchor}`."))?;
    let hex_clean = hex.trim().to_ascii_lowercase();
    if line == 0 || hex_clean.len() != 2 {
        return Err(format!("Invalid hash anchor `{anchor}`; expected 1-based line and 2-char hex."));
    }
    Ok((line, hex_clean))
}

pub(super) fn apply_hash_anchor_patch(
    src_lf: &str,
    start_anchor: &str,
    end_anchor: Option<&str>,
    replacement_lf: &str,
) -> Result<(String, usize), String> {
    let (s_line, s_hex) = parse_hash_anchor(start_anchor)?;
    let (e_line, e_hex) = match end_anchor {
        Some(ea) => parse_hash_anchor(ea)?,
        None => (s_line, s_hex.clone()),
    };
    let mut lines: Vec<&str> = src_lf.split('\n').collect();
    if s_line > lines.len() || e_line > lines.len() || e_line < s_line {
        return Err(format!(
            "Hash anchor range L{s_line}-L{e_line} out of bounds (file has {} lines).",
            lines.len()
        ));
    }
    let actual_s = line_hash2(lines[s_line - 1]);
    if actual_s != s_hex {
        return Err(format!(
            "Hash mismatch at L{s_line}: expected `#{s_hex}`, actual `#{actual_s}`. Re-read with `hashline:true`."
        ));
    }
    let actual_e = line_hash2(lines[e_line - 1]);
    if actual_e != e_hex {
        return Err(format!(
            "Hash mismatch at L{e_line}: expected `#{e_hex}`, actual `#{actual_e}`. Re-read with `hashline:true`."
        ));
    }
    let rep_lines: Vec<&str> = if replacement_lf.is_empty() {
        Vec::new()
    } else {
        replacement_lf.split('\n').collect()
    };
    lines.splice((s_line - 1)..e_line, rep_lines);
    Ok((lines.join("\n"), s_line))
}

pub(super) fn detect_cargo_package_name(manifest_dir: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(manifest_dir.join("Cargo.toml")).ok()?;
    let mut in_pkg = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_pkg = t == "[package]";
            continue;
        }
        if in_pkg
            && let Some(rest) = t.strip_prefix("name")
            && let Some((_, val)) = rest.split_once('=')
        {
            let clean = val.trim().trim_matches(['"', '\'']);
            if !clean.is_empty() {
                return Some(clean.to_string());
            }
        }
    }
    None
}

pub(super) fn run_inline_post_edit_check(edited_path: &std::path::Path) -> String {
    let ext = edited_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "json" {
        if let Ok(raw) = std::fs::read_to_string(edited_path) {
            return match serde_json::from_str::<serde_json::Value>(&raw) {
                Ok(_) => "\n[Inline verify (json): OK]".to_string(),
                Err(e) => format!("\n[Inline verify (json) FAILED]\nJSON inválido: {e}"),
            };
        }
        return String::new();
    }

    if ext == "luau" || ext == "lua" {
        let mut parts: Vec<String> = Vec::new();
        let mut sourcemap: Option<std::path::PathBuf> = None;
        let mut dir = edited_path.parent().unwrap_or(edited_path).to_path_buf();
        for _ in 0..6 {
            let sm = dir.join("sourcemap.json");
            if sm.is_file() {
                sourcemap = Some(sm);
                break;
            }
            if !dir.pop() {
                break;
            }
        }
        let mut luau_cmd = std::process::Command::new("luau-lsp");
        luau_cmd.arg("analyze");
        if let Some(ref sm) = sourcemap {
            luau_cmd.arg(format!("--sourcemap={}", sm.display()));
        }
        luau_cmd.arg("--").arg(edited_path);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            luau_cmd.creation_flags(0x0800_0000);
        }
        if let Ok(out) = luau_cmd.output() {
            if out.status.success() {
                parts.push("[Inline verify (luau-lsp): OK]".to_string());
            } else {
                let combined = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                let short: String = combined.trim().chars().take(700).collect();
                parts.push(format!("[Inline verify (luau-lsp) FAILED]\n{short}"));
            }
        }

        let mut selene_cmd = std::process::Command::new("selene");
        let selene_root = edited_path.parent().unwrap_or_else(|| std::path::Path::new("."));
        if let Some(cfg) = crate::roblox_loop::ensure_default_selene_config(selene_root) {
            selene_cmd.arg("--config").arg(cfg);
        }
        selene_cmd.args(["--display-style=quiet", "--", &edited_path.to_string_lossy()]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            selene_cmd.creation_flags(0x0800_0000);
        }
        if let Ok(out) = selene_cmd.output() {
            if out.status.success() {
                parts.push("[Inline verify (selene): OK]".to_string());
            } else {
                let combined = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                let short: String = combined.trim().chars().take(700).collect();
                parts.push(format!("[Inline verify (selene) FAILED]\n{short}"));
            }
        }
        if !parts.is_empty() {
            return format!("\n{}", parts.join("\n"));
        }
        return String::new();
    }

    if ext == "py" {
        let mut parts: Vec<String> = Vec::new();
        let py_bins: &[&str] = if cfg!(windows) {
            &["python", "py"]
        } else {
            &["python3", "python"]
        };
        let mut py_out = None;
        for bin in py_bins {
            let mut cmd = std::process::Command::new(bin);
            cmd.args(["-m", "py_compile", &edited_path.to_string_lossy()]);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if let Ok(out) = cmd.output() {
                py_out = Some(out);
                break;
            }
        }
        if let Some(out) = py_out {
            if out.status.success() {
                parts.push("[Inline verify (py_compile): OK]".to_string());
            } else {
                let stderr = String::from_utf8_lossy(&out.stderr);
                let short: String = stderr.trim().chars().take(600).collect();
                parts.push(format!("[Inline verify (py_compile) FAILED]\n{short}"));
            }
        }
        let mut ruff = std::process::Command::new("ruff");
        ruff.args([
            "check",
            "--output-format=concise",
            "--",
            &edited_path.to_string_lossy(),
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            ruff.creation_flags(0x0800_0000);
        }
        if let Ok(out) = ruff.output()
            && !out.status.success()
        {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let short: String = stdout.trim().chars().take(600).collect();
            if !short.is_empty() {
                parts.push(format!("[Inline verify (ruff) ISSUES]\n{short}"));
            }
        }
        if !parts.is_empty() {
            return format!("\n{}", parts.join("\n"));
        }
        return String::new();
    }

    let mut cur = edited_path.parent().unwrap_or(edited_path).to_path_buf();
    let mut project_root: Option<(std::path::PathBuf, &'static str)> = None;
    for _ in 0..8 {
        if cur.join("Cargo.toml").is_file() {
            project_root = Some((cur.clone(), "cargo"));
            break;
        }
        if cur.join("tsconfig.json").is_file() {
            project_root = Some((cur.clone(), "tsc"));
            break;
        }
        if !cur.pop() {
            break;
        }
    }
    let Some((root, kind)) = project_root else {
        return String::new();
    };
    let pkg_name = if kind == "cargo" {
        detect_cargo_package_name(&root)
    } else {
        None
    };
    let mut cmd = if kind == "cargo" {
        let mut c = std::process::Command::new("cargo");
        c.arg("check");
        if let Some(ref pkg) = pkg_name {
            c.args(["-p", pkg]);
        }
        c.args(["--message-format=short", "--quiet"]);
        c
    } else {
        let mut c = std::process::Command::new(if cfg!(windows) { "npx.cmd" } else { "npx" });
        c.args(["--no-install", "tsc", "--noEmit", "--pretty", "false"]);
        c
    };
    cmd.current_dir(&root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else {
        return String::new();
    };
    let label = match (&pkg_name, kind) {
        (Some(p), "cargo") => format!("cargo -p {p}"),
        _ => kind.to_string(),
    };
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    crate::cli_filter::record_compiler_outcome(&root, &combined, out.status.success());
    if out.status.success() {
        return format!("\n[Inline verify ({label}): OK]");
    }
    let filtered = crate::cli_filter::filter_cli_output(Some(kind), &combined, Some(1_200));
    crate::telemetry::record_token_saving("cli_filter", combined.len(), filtered.text.len(), kind);
    format!("\n[Inline verify ({label}) FAILED]\n{}", filtered.text)
}

/// Retroalimentación determinista post-edición unificada para TODAS las rutas de `fs_patch`:
/// validación JSON `$0`, verificación inline opcional, hooks `on_file_edit`, frontera
/// `.cockpit/arch.json`, tests impactados (TDAD) e inmunidad de compilador.
pub(super) fn collect_post_edit_feedback(
    resolved: &std::path::Path,
    content_lf: &str,
    verify_inline: bool,
) -> String {
    let mut out = crate::hooks::source_size::feedback(resolved, content_lf).to_owned();
    let is_json = resolved
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if verify_inline {
        out.push_str(&run_inline_post_edit_check(resolved));
    } else if is_json
        && let Err(e) = serde_json::from_str::<serde_json::Value>(content_lf)
    {
        out.push_str(&format!("\n[AVISO sintaxis JSON inválido: {e}]"));
    }

    let is_py = resolved
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("py"));
    if is_py
        && let Some(bpy_warn) = crate::blender_audit::format_bpy_lint_inline(content_lf)
    {
        out.push('\n');
        out.push_str(&bpy_warn);
    }

    let cwd_fallback = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let hook_root = crate::hooks::detect_hook_root(Some(resolved), &cwd_fallback);
    if let Some(lsp_diags) = crate::lsp_client::warm_diagnostics(&hook_root, resolved) {
        out.push_str("\n[LSP post-edit diagnostics]\n");
        out.push_str(&lsp_diags.join("\n"));
    }
    if let Some(n) = crate::hooks::run_on_file_edit(&hook_root, resolved) {
        out.push('\n');
        out.push_str(&n);
    }
    if let Some(n) = crate::hooks::check_architecture_drift(&hook_root, resolved, content_lf) {
        out.push('\n');
        out.push_str(&n);
    }
    if let Some(n) = crate::code_intel::impacted_tests_hint(&hook_root, resolved) {
        out.push('\n');
        out.push_str(&n);
    }
    let immunity = crate::cli_filter::immunity_notes_for_file(&hook_root, resolved);
    if !immunity.is_empty() {
        out.push_str("\n[Inmunidad compilador: ");
        out.push_str(&immunity.into_iter().take(2).collect::<Vec<_>>().join(" ; "));
        out.push(']');
    }
    out
}

pub(super) fn leading_ws(s: &str) -> &str {
    let idx = s
        .char_indices()
        .find(|(_, c)| !matches!(c, ' ' | '\t'))
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    &s[..idx]
}

pub(super) fn reindent_replacement(target_lines: &[&str], matched_src_lines: &[&str], replacement: &str) -> Vec<String> {
    let target_base = target_lines
        .iter()
        .find(|l| !l.trim().is_empty())
        .map(|l| leading_ws(l))
        .unwrap_or("");
    let src_base = matched_src_lines
        .iter()
        .find(|l| !l.trim().is_empty())
        .map(|l| leading_ws(l))
        .unwrap_or("");
    replacement
        .split('\n')
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else if let Some(rest) = line.strip_prefix(target_base) {
                format!("{src_base}{rest}")
            } else {
                format!("{src_base}{}", line.trim_start())
            }
        })
        .collect()
}

pub(super) fn fuzzy_whitespace_patch(
    src_lf: &str,
    target_lf: &str,
    replacement_lf: &str,
    replace_all: bool,
) -> Result<(String, usize, usize), String> {
    let target_lines: Vec<&str> = target_lf.split('\n').collect();
    if target_lines.is_empty() || target_lines.iter().all(|l| l.trim().is_empty()) {
        return Err("`target` not found verbatim in file; inspect with fs_read_range first.".into());
    }
    let src_lines: Vec<&str> = src_lf.split('\n').collect();
    if target_lines.len() > src_lines.len() {
        return Err("`target` not found verbatim in file; inspect with fs_read_range first.".into());
    }
    let mut match_starts = Vec::new();
    let mut i = 0usize;
    while i + target_lines.len() <= src_lines.len() {
        let matched = (0..target_lines.len())
            .all(|k| src_lines[i + k].trim() == target_lines[k].trim());
        if matched {
            match_starts.push(i);
            i += target_lines.len();
        } else {
            i += 1;
        }
    }
    if match_starts.is_empty() {
        return Err("`target` not found verbatim in file; inspect with fs_read_range first.".into());
    }
    if match_starts.len() > 1 && !replace_all {
        return Err(format!(
            "`target` matched {} times (fuzzy whitespace); provide more surrounding context or set replace_all=true.",
            match_starts.len()
        ));
    }
    let mut out_lines: Vec<String> = Vec::with_capacity(src_lines.len());
    let mut cursor = 0usize;
    let first_line = match_starts[0] + 1;
    let applied = if replace_all { match_starts.len() } else { 1 };
    for &start in match_starts.iter().take(applied) {
        out_lines.extend(src_lines[cursor..start].iter().map(|s| (*s).to_string()));
        let matched_slice = &src_lines[start..start + target_lines.len()];
        let reindented = reindent_replacement(&target_lines, matched_slice, replacement_lf);
        out_lines.extend(reindented);
        cursor = start + target_lines.len();
    }
    out_lines.extend(src_lines[cursor..].iter().map(|s| (*s).to_string()));
    Ok((out_lines.join("\n"), applied, first_line))
}

pub(super) fn patch_context_window(next_lf: &str, first_changed_line: usize, replacement_lf: &str) -> String {
    let lines: Vec<&str> = next_lf.lines().collect();
    if lines.is_empty() {
        return String::new();
    }
    let repl_lines = replacement_lf.lines().count().max(1);
    let lo = first_changed_line.saturating_sub(5).max(1);
    let hi = (first_changed_line + repl_lines + 4).min(lines.len());
    (lo..=hi)
        .map(|ln| format!("{ln}| {}", lines[ln - 1]))
        .collect::<Vec<_>>()
        .join("\n")
}

