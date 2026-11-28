//! Expansión segura de menciones `@ruta/relativa` en el prompt del usuario,
//! confinada estrictamente al directorio de trabajo mediante `canonicalize`.

use std::path::Path;

/// Resuelve menciones `@ruta/relativa` contra `working_dir` (validando que no escapen del
/// directorio raíz) y adjunta su contenido o esqueleto compacto al final del prompt.
pub fn expand_at_context_in_prompt(prompt: &str, working_dir: &Path) -> String {
    let Ok(root_canon) = std::fs::canonicalize(working_dir) else {
        return prompt.to_string();
    };

    let mut attached = Vec::<String>::new();
    let mut total_bytes = 0usize;
    let mut seen = std::collections::HashSet::<String>::new();

    for raw_token in prompt.split_whitespace() {
        let Some(candidate) = raw_token.strip_prefix('@') else {
            continue;
        };
        let clean_rel = candidate
            .trim_end_matches([',', '.', ';', ':', ')', ']', '"', '\''])
            .trim_start_matches(['/', '\\']);
        if clean_rel.is_empty() || !seen.insert(clean_rel.to_string()) {
            continue;
        }

        let joined = root_canon.join(clean_rel);
        let Ok(target_canon) = std::fs::canonicalize(&joined) else {
            continue;
        };
        if !target_canon.starts_with(&root_canon) {
            continue;
        }

        if target_canon.is_file() {
            if let Ok(content) = std::fs::read_to_string(&target_canon) {
                let total_lines = content.lines().count();
                let total_chars = content.chars().count();
                if (total_lines > 250 || total_chars > 8_000)
                    && crate::code_intel::is_skeleton_supported(&target_canon)
                {
                    let skel = crate::code_intel::extract_skeleton(
                        &target_canon,
                        &content,
                        false,
                        Some(120),
                    );
                    total_bytes += skel.len();
                    attached.push(format!(
                        "### File skeleton: `{clean_rel}` ({total_lines}L — usa `fs_read_range` sobre `[Lstart-Lend]` para leer el cuerpo exacto)\n```\n{skel}\n```"
                    ));
                } else {
                    let snippet: String = if total_chars > 8_000 {
                        let head: String = content.chars().take(6_000).collect();
                        format!(
                            "{head}\n... [omitido: {total_chars} chars; usa fs_skeleton o fs_read_range sobre `{clean_rel}`]"
                        )
                    } else {
                        content
                    };
                    total_bytes += snippet.len();
                    attached.push(format!("### File: `{clean_rel}`\n```\n{snippet}\n```"));
                }
            }
        } else if target_canon.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&target_canon) {
                let mut listing: Vec<String> = entries
                    .flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        let suffix = if e.path().is_dir() { "/" } else { "" };
                        Some(format!("- {name}{suffix}"))
                    })
                    .take(60)
                    .collect();
                listing.sort();
                let block = format!("### Directory: `{clean_rel}`\n{}", listing.join("\n"));
                total_bytes += block.len();
                attached.push(block);
            }
        }

        if attached.len() >= 4 || total_bytes >= 32_000 {
            break;
        }
    }

    if attached.is_empty() {
        prompt.to_string()
    } else {
        format!(
            "{prompt}\n\n---\nAttached workspace context (`{}`):\n\n{}",
            working_dir.display(),
            attached.join("\n\n")
        )
    }
}
