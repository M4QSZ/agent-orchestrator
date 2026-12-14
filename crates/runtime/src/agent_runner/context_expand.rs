//! Expansión segura de menciones `@ruta/relativa` en el prompt del usuario,
//! confinada estrictamente al directorio de trabajo mediante `canonicalize`.

use std::path::Path;

const SKELETON_LINE_THRESHOLD: usize = 160;
const SKELETON_CHAR_THRESHOLD: usize = 5_000;
const FALLBACK_HEAD_CHARS: usize = 4_000;
const MAX_TOTAL_ATTACHED_BYTES: usize = 20_000;

fn is_skipped_lock_or_minified(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cargo.lock" | "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock"
    ) || lower.ends_with(".min.js")
        || lower.ends_with(".min.css")
        || lower.ends_with(".map")
}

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
            if is_skipped_lock_or_minified(&target_canon) {
                let size_note = std::fs::metadata(&target_canon)
                    .map(|m| format!(" ({} bytes)", m.len()))
                    .unwrap_or_default();
                let note = format!(
                    "### Skipped `{clean_rel}`{size_note}: lockfile/minified asset omitted to save tokens (use `fs_read_range` if needed)."
                );
                total_bytes += note.len();
                attached.push(note);
            } else if let Ok(content) = std::fs::read_to_string(&target_canon) {
                let total_lines = content.lines().count();
                let total_chars = content.chars().count();
                if (total_lines > SKELETON_LINE_THRESHOLD || total_chars > SKELETON_CHAR_THRESHOLD)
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
                    let snippet: String = if total_chars > SKELETON_CHAR_THRESHOLD {
                        let head: String = content.chars().take(FALLBACK_HEAD_CHARS).collect();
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

        if attached.len() >= 4 || total_bytes >= MAX_TOTAL_ATTACHED_BYTES {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_lockfiles_and_minified_bundles_and_enforces_tighter_token_budget() {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("Cargo.lock");
        let min_js = dir.path().join("bundle.min.js");
        let source_map = dir.path().join("bundle.js.map");
        let big_rs = dir.path().join("large.rs");

        std::fs::write(&lock, "LOCK_SECRET_DUMP\n".repeat(600)).unwrap();
        std::fs::write(&min_js, "var MINIFIED_BLOB=1;".repeat(500)).unwrap();
        std::fs::write(&source_map, "{\"mappings\":\"AAAA\"}".repeat(400)).unwrap();

        let mut rs_body = String::new();
        for i in 0..175 {
            rs_body.push_str(&format!("pub fn func_{i}() -> usize {{ {i} }}\n"));
        }
        std::fs::write(&big_rs, &rs_body).unwrap();

        let out = expand_at_context_in_prompt(
            "Inspect @Cargo.lock @bundle.min.js @bundle.js.map @large.rs",
            dir.path(),
        );
        assert!(out.contains("Skipped `Cargo.lock`"));
        assert!(out.contains("Skipped `bundle.min.js`"));
        assert!(out.contains("Skipped `bundle.js.map`"));
        assert!(!out.contains("LOCK_SECRET_DUMP"));
        assert!(!out.contains("MINIFIED_BLOB"));
        assert!(
            out.contains("### File skeleton: `large.rs`"),
            "expected >160-line Rust file to skeletonize: {out}"
        );

        // Verify 20_000-byte total cap stops attaching further files before the 4-file limit.
        for idx in 1..=3 {
            let p = dir.path().join(format!("notes_{idx}.txt"));
            // 4,000 multi-byte chars (8,000 bytes each) stays under the 5,000-char single-file cap
            // while crossing the 20,000-byte total budget after 3 files.
            std::fs::write(&p, "é".repeat(4_000)).unwrap();
        }
        std::fs::write(dir.path().join("notes_4.txt"), "MARKER_FOURTH_FILE").unwrap();
        let capped = expand_at_context_in_prompt(
            "@notes_1.txt @notes_2.txt @notes_3.txt @notes_4.txt",
            dir.path(),
        );
        assert!(
            !capped.contains("MARKER_FOURTH_FILE"),
            "expected 20_000-byte cap to stop before attaching 4th file"
        );
    }
}
