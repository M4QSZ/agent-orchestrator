//! Saneamiento de fragmentos de error y reporte compacto deduplicado para portapapeles.

use super::{Entry, humanize_entry, redact_secrets};

fn clip_str(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in text.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// Elimina páginas HTML extensas y espacios redundantes para mantener bajos los tokens y legible la UI.
pub fn sanitize_error_snippet(raw: &str, max_chars: usize) -> String {
    let mut redacted = redact_secrets(raw);
    // El puntero cambia entre intentos del mismo fallo de macOS. Conservar la
    // ruta y el código de la causa en el resumen, y el mensaje íntegro en Entry.
    if redacted.starts_with("Computer Use server error ")
        && let Some((prefix, rest)) = redacted.split_once("NSUnderlyingError=0x")
        && let Some((pointer, cause)) = rest.split_once(" {Error Domain=")
        && !pointer.is_empty()
        && pointer.bytes().all(|b| b.is_ascii_hexdigit())
    {
        redacted = format!("{prefix}NSUnderlyingError={{Error Domain={cause}");
    }
    let lower = redacted.to_ascii_lowercase();
    let trimmed = if let Some(idx) = lower.find("<!doctype").or_else(|| lower.find("<html")) {
        let prefix = redacted[..idx].trim();
        if prefix.is_empty() {
            "[HTML omitido]".to_string()
        } else {
            format!("{prefix} [HTML omitido]")
        }
    } else {
        redacted
    };
    let collapsed = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > max_chars && collapsed.starts_with("[Subagente:") {
        let header_end = collapsed.find(']').map(|i| i + 1);
        let tail_marker = ["[Error:", "[Timeout tras", "[Subagente detenido", "[Salida sin éxito"]
            .iter()
            .filter_map(|m| collapsed.find(m))
            .min();
        if let (Some(h_end), Some(m_idx)) = (header_end, tail_marker)
            && m_idx >= h_end
            && m_idx + 1 > max_chars / 2
        {
            let head = &collapsed[..h_end];
            let compact_head = if head.chars().count() > max_chars / 2 {
                if let Some(dot) = head.find(" · ") {
                    format!("{}]", &head[..dot])
                } else {
                    format!("{}]", clip_str(&head[..head.len().saturating_sub(1)], max_chars / 2))
                }
            } else {
                head.to_string()
            };
            let cause = &collapsed[m_idx..];
            let combined = format!("{compact_head} {cause}");
            return clip_str(&combined, max_chars);
        }
    }
    clip_str(&collapsed, max_chars)
}

/// A rejected project path stays in the permission log with its recovery
/// instructions. It does not represent a new application fault.
pub fn is_workspace_boundary(entry: &Entry) -> bool {
    entry.category == super::Category::Permission
        && matches!(super::recovery::for_entry(entry), Some(super::recovery::Recovery::WorkspaceBoundary))
}

/// Genera un reporte compacto y deduplicado optimizado para gastar pocos tokens al pegarlo en una IA.
pub fn format_compact_report(entries: &[Entry]) -> String {
    if entries.is_empty() {
        return "### Cockpit · Detector de bugs\nSin errores registrados.\n".into();
    }
    struct Group<'a> {
        entry: &'a Entry,
        count: usize,
        clean_msg: String,
        tag: &'static str,
        hint: &'static str,
    }
    let mut groups: Vec<Group<'_>> = Vec::new();
    for entry in entries {
        let summary = humanize_entry(entry);
        let clean_msg = sanitize_error_snippet(&entry.message, 220);
        if let Some(existing) = groups.iter_mut().find(|g| {
            g.entry.category == entry.category
                && g.entry.tool == entry.tool
                && g.entry.engine == entry.engine
                && g.entry.model == entry.model
                && g.tag == summary.tag
                && g.hint == summary.hint
                && g.clean_msg == clean_msg
        }) {
            existing.count += 1;
        } else {
            groups.push(Group {
                entry,
                count: 1,
                clean_msg,
                tag: summary.tag,
                hint: summary.hint,
            });
        }
    }

    let title = if entries.iter().all(is_workspace_boundary) {
        "Permisos del proyecto"
    } else {
        "Bugs"
    };
    let mut buf = if groups.len() == entries.len() {
        format!("### Cockpit · {title} ({})\n", entries.len())
    } else {
        format!(
            "### Cockpit · {title} ({} únicos / {} totales)\n",
            groups.len(),
            entries.len()
        )
    };
    for g in groups {
        let d = g.entry;
        let count_prefix = if g.count > 1 {
            format!("x{} · ", g.count)
        } else {
            String::new()
        };
        let exit = d
            .exit_code
            .map(|c| format!("exit {c}"))
            .unwrap_or_else(|| "exit n/a".into());
        buf.push_str(&format!(
            "\n- [{}{}] [{}] {} / {} ({} · {})\n  Error: {}\n",
            count_prefix, d.timestamp, g.tag, d.engine, d.model, exit, d.mode, g.clean_msg
        ));
        if g.tag.starts_with("Computer Use ·")
            || g.tag.starts_with("Canva ·")
            || g.tag.starts_with("Code Mode ·")
            || g.tag.starts_with("Escritorio ·")
            || g.tag.starts_with("Suite IPC ·")
            || g.tag.starts_with("Workspace ·")
            || g.tag.starts_with("Navegador ·")
            || g.tag.starts_with("GitHub ·")
            || matches!(
                g.tag,
                "OpenCode · Sesión" | "Roblox · Documentación" | "Roblox · Sesión"
            )
        {
            buf.push_str(&format!("  {}\n", g.hint));
        }
        if let Some(tool) = &d.tool {
            let args_part = d
                .arguments
                .as_deref()
                .filter(|a| !a.trim().is_empty())
                .map(|a| format!(" · Args: {}", sanitize_error_snippet(a, 160)))
                .unwrap_or_default();
            buf.push_str(&format!("  Tool: {tool}{args_part}\n"));
        }
        if !d.turn_prompt.trim().is_empty() {
            buf.push_str(&format!(
                "  Turno: {}\n",
                sanitize_error_snippet(&d.turn_prompt, 140)
            ));
        }
        let mut kept_tail: Vec<String> = Vec::new();
        for line in &d.raw_tail {
            let clean = sanitize_error_snippet(line, 160);
            if clean.is_empty() || clean == g.clean_msg || kept_tail.contains(&clean) {
                continue;
            }
            kept_tail.push(clean);
            if kept_tail.len() >= 3 {
                break;
            }
        }
        if !kept_tail.is_empty() {
            buf.push_str("  Tail:\n");
            for line in kept_tail {
                buf.push_str(&format!("    {line}\n"));
            }
        }
    }
    buf
}
