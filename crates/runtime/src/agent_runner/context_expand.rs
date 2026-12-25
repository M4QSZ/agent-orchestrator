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

enum AtSelector<'a> {
    Full,
    LineRange(usize, usize),
    Symbol(&'a str),
}

fn parse_at_target(raw: &str) -> (&str, AtSelector<'_>) {
    if let Some((path, sym)) = raw.split_once('#')
        && !path.is_empty()
        && !sym.trim().is_empty()
    {
        return (path, AtSelector::Symbol(sym.trim()));
    }
    if let Some((path, range_raw)) = raw.rsplit_once(':')
        && !path.is_empty()
    {
        let r = range_raw.trim().trim_start_matches(['L', 'l']);
        if let Some((a, b)) = r.split_once('-') {
            let b_clean = b.trim_start_matches(['L', 'l']);
            if let (Ok(s), Ok(e)) = (a.parse::<usize>(), b_clean.parse::<usize>())
                && s >= 1
                && e >= s
            {
                return (path, AtSelector::LineRange(s, e));
            }
        } else if let Ok(line) = r.parse::<usize>()
            && line >= 1
        {
            return (path, AtSelector::LineRange(line, line));
        }
    }
    (raw, AtSelector::Full)
}

fn slice_numbered_lines(content: &str, start_line: usize, end_line: usize) -> String {
    let mut out = String::new();
    for (idx, line) in content.lines().enumerate() {
        let ln = idx + 1;
        if ln < start_line {
            continue;
        }
        if ln > end_line {
            break;
        }
        out.push_str(&format!("{ln}| {line}\n"));
    }
    out
}

/// Resuelve menciones `@ruta/relativa`, `@ruta/relativa:L10-L40` y `@ruta/relativa#simbolo`
/// contra `working_dir` (validando que no escapen del directorio raíz) y adjunta su contenido,
/// rango exacto o esqueleto compacto al final del prompt.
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
        let clean_full = candidate
            .trim_end_matches([',', '.', ';', ':', ')', ']', '"', '\''])
            .trim_start_matches(['/', '\\']);
        if clean_full.is_empty() || !seen.insert(clean_full.to_string()) {
            continue;
        }
        let (clean_rel, selector) = parse_at_target(clean_full);
        if clean_rel.is_empty() {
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
                match selector {
                    AtSelector::LineRange(s, e) => {
                        let clamped_end = e.min(total_lines.max(1)).min(s.saturating_add(240));
                        let slice = slice_numbered_lines(&content, s, clamped_end);
                        total_bytes += slice.len();
                        attached.push(format!(
                            "### File slice: `{clean_rel}` (L{s}-L{clamped_end} of {total_lines}L)\n```\n{slice}```"
                        ));
                    }
                    AtSelector::Symbol(sym_query) => {
                        let q_low = sym_query.to_ascii_lowercase();
                        let spans = crate::code_intel::symbol_ranges_for_file(&target_canon, &content);
                        let matched = spans
                            .iter()
                            .find(|sp| {
                                sp.signature
                                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                                    .any(|w| w.eq_ignore_ascii_case(sym_query))
                            })
                            .or_else(|| {
                                spans
                                    .iter()
                                    .find(|sp| sp.signature.to_ascii_lowercase().contains(&q_low))
                            });
                        if let Some(sp) = matched {
                            let end_line = sp.end_line.min(sp.start_line.saturating_add(240));
                            let slice = slice_numbered_lines(&content, sp.start_line, end_line);
                            total_bytes += slice.len();
                            attached.push(format!(
                                "### Symbol `{sym_query}` in `{clean_rel}` (L{}-L{end_line} of {total_lines}L)\n```\n{slice}```",
                                sp.start_line
                            ));
                        } else if crate::code_intel::is_skeleton_supported(&target_canon) {
                            let skel = crate::code_intel::extract_skeleton(
                                &target_canon,
                                &content,
                                false,
                                Some(120),
                            );
                            total_bytes += skel.len();
                            attached.push(format!(
                                "### File skeleton: `{clean_rel}` (symbol `{sym_query}` not found; {total_lines}L)\n```\n{skel}\n```"
                            ));
                        }
                    }
                    AtSelector::Full => {
                        if (total_lines > SKELETON_LINE_THRESHOLD
                            || total_chars > SKELETON_CHAR_THRESHOLD)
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

    #[test]
    fn expands_at_file_line_ranges_and_symbols_without_dumping_whole_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mod.rs");
        let mut src = String::new();
        for i in 0..80 {
            src.push_str(&format!("fn filler_{i}() -> usize {{ {i} }}\n"));
        }
        src.push_str("pub fn target_solver(x: usize) -> usize {\n    x.saturating_mul(42)\n}\n");
        for i in 80..120 {
            src.push_str(&format!("fn tail_{i}() -> usize {{ {i} }}\n"));
        }
        std::fs::write(&path, &src).unwrap();

        let sym_out = expand_at_context_in_prompt("Fix @mod.rs#target_solver now", dir.path());
        assert!(sym_out.contains("Symbol `target_solver`"), "missing symbol header: {sym_out}");
        assert!(sym_out.contains("saturating_mul(42)"), "missing symbol body: {sym_out}");
        assert!(!sym_out.contains("filler_0"), "must not attach unrelated lines: {sym_out}");

        let range_out = expand_at_context_in_prompt("Check @mod.rs:L81-L83", dir.path());
        assert!(range_out.contains("File slice: `mod.rs` (L81-L83"), "missing range header: {range_out}");
        assert!(range_out.contains("81| pub fn target_solver"), "missing numbered line: {range_out}");
        assert!(!range_out.contains("filler_0"), "range leaked earlier lines: {range_out}");
    }
}
