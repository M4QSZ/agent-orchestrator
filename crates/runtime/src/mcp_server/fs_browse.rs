//! Exploración de árbol de archivos (`fs_tree`), búsqueda rankeada (`fs_search`) y tablas TOON.

use super::*;

pub(super) fn should_skip_fs_dir(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "target"
            | "node_modules"
            | ".next"
            | "dist"
            | "build"
            | "__pycache__"
            | ".venv"
            | ".cockpit-worktrees"
    )
}

pub(super) fn resolve_fs_path(raw: Option<&str>) -> std::path::PathBuf {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => std::path::PathBuf::from(p),
        None => std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")),
    }
}

/// Resuelve symlinks y `..` hasta el ancestro existente más cercano para comprobaciones de seguridad.
pub(super) fn canonicalize_for_security(path: &std::path::Path) -> std::path::PathBuf {
    crate::hooks::canonicalize_for_security(path)
}

pub(super) fn handle_fs_tree(args: &serde_json::Value) -> serde_json::Value {
    let root = resolve_fs_path(args.get("path").and_then(|v| v.as_str()));
    let max_depth = args
        .get("max_depth")
        .or_else(|| args.get("depth"))
        .and_then(|v| v.as_u64())
        .unwrap_or(3)
        .clamp(1, 5) as usize;
    if !root.exists() {
        return err_text(format!("Path does not exist: {}", root.display()));
    }
    let mut lines = Vec::<String>::new();
    let mut q = std::collections::VecDeque::from([(root.clone(), 0usize)]);
    while let Some((dir, depth)) = q.pop_front() {
        if lines.len() >= 250 || depth >= max_depth {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut items: Vec<_> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let n = e.file_name().to_string_lossy().to_string();
                let is_dir = p.is_dir();
                if is_dir && should_skip_fs_dir(&n) {
                    return None;
                }
                Some((is_dir, n, p))
            })
            .collect();
        items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (is_dir, _, p) in items {
            let rel = p.strip_prefix(&root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            lines.push(if is_dir { format!("{rel}/") } else { rel });
            if lines.len() >= 250 {
                break;
            }
            if is_dir {
                q.push_back((p, depth + 1));
            }
        }
    }
    ok_text(if lines.is_empty() {
        "(empty)".into()
    } else {
        lines.join("\n")
    })
}

pub(super) fn should_skip_fs_search_file(path: &std::path::Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cargo.lock"
            | "package-lock.json"
            | "pnpm-lock.yaml"
            | "yarn.lock"
            | "bun.lock"
            | "bun.lockb"
            | "poetry.lock"
            | "uv.lock"
            | "composer.lock"
    ) || lower.ends_with(".min.js")
        || lower.ends_with(".min.css")
        || lower.ends_with(".map")
        || lower.ends_with(".svg")
        || lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".gif")
        || lower.ends_with(".ico")
        || lower.ends_with(".webp")
        || lower.ends_with(".woff")
        || lower.ends_with(".woff2")
        || lower.ends_with(".ttf")
        || lower.ends_with(".pdf")
        || lower.ends_with(".zip")
        || lower.ends_with(".tar")
        || lower.ends_with(".gz")
        || lower.ends_with(".7z")
        || lower.ends_with(".rar")
        || lower.ends_with(".exe")
        || lower.ends_with(".dll")
        || lower.ends_with(".pdb")
        || lower.ends_with(".so")
        || lower.ends_with(".dylib")
        || lower.ends_with(".rlib")
        || lower.ends_with(".rmeta")
        || lower.ends_with(".wasm")
        || lower.ends_with(".bin")
        || lower.ends_with(".dat")
        || lower.ends_with(".pak")
        || lower.ends_with(".pyc")
        || lower.ends_with(".class")
        || lower.ends_with(".sqlite")
        || lower.ends_with(".db")
        // 3D / CAD / Game / Roblox binary & huge asset files
        || lower.ends_with(".glb")
        || lower.ends_with(".gltf")
        || lower.ends_with(".blend")
        || lower.ends_with(".blend1")
        || lower.ends_with(".fbx")
        || lower.ends_with(".obj")
        || lower.ends_with(".mtl")
        || lower.ends_with(".dae")
        || lower.ends_with(".stl")
        || lower.ends_with(".ply")
        || lower.ends_with(".usd")
        || lower.ends_with(".usda")
        || lower.ends_with(".usdc")
        || lower.ends_with(".usdz")
        || lower.ends_with(".rbxl")
        || lower.ends_with(".rbxlx")
        || lower.ends_with(".rbxm")
        || lower.ends_with(".rbxmx")
        // Video / Audio / Raw textures
        || lower.ends_with(".mp4")
        || lower.ends_with(".mov")
        || lower.ends_with(".mkv")
        || lower.ends_with(".webm")
        || lower.ends_with(".avi")
        || lower.ends_with(".mp3")
        || lower.ends_with(".wav")
        || lower.ends_with(".ogg")
        || lower.ends_with(".flac")
        || lower.ends_with(".m4a")
        || lower.ends_with(".dds")
        || lower.ends_with(".tga")
        || lower.ends_with(".exr")
        || lower.ends_with(".hdr")
        || lower.ends_with(".psd")
        || lower.ends_with(".tif")
        || lower.ends_with(".tiff")
        || lower.ends_with(".bmp")
}

pub(super) fn search_line_rank(trimmed: &str) -> u8 {
    if trimmed.starts_with("//")
        || trimmed.starts_with("/*")
        || trimmed.starts_with("* ")
        || trimmed.starts_with("# ")
        || trimmed.starts_with("-- ")
        || trimmed.starts_with('"')
        || trimmed.starts_with('\'')
    {
        return 2;
    }
    let def_prefixes = [
        "fn ",
        "pub fn ",
        "pub(crate) fn ",
        "pub(super) fn ",
        "async fn ",
        "pub async fn ",
        "pub(crate) async fn ",
        "struct ",
        "pub struct ",
        "pub(crate) struct ",
        "enum ",
        "pub enum ",
        "pub(crate) enum ",
        "trait ",
        "pub trait ",
        "impl ",
        "impl<",
        "type ",
        "pub type ",
        "const ",
        "pub const ",
        "static ",
        "pub static ",
        "mod ",
        "pub mod ",
        "class ",
        "export class ",
        "def ",
        "async def ",
        "function ",
        "export function ",
        "export async function ",
        "interface ",
        "export interface ",
    ];
    if def_prefixes.iter().any(|p| trimmed.starts_with(p)) {
        0
    } else {
        1
    }
}

pub(super) fn to_toon_table(name: &str, headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = format!("{name}[{}]{{{}}}:\n", rows.len(), headers.join(","));
    for row in rows {
        let cells: Vec<String> = row
            .iter()
            .map(|c| c.replace(['\r', '\n'], " ").replace(',', ";"))
            .collect();
        out.push_str("  ");
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    out.trim_end().to_string()
}

fn contains_ascii_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    let n = needle_lower.as_bytes();
    if n.is_empty() {
        return true;
    }
    let h = haystack.as_bytes();
    if n.len() > h.len() {
        return false;
    }
    let first = n[0];
    let last_start = h.len() - n.len();
    let mut i = 0;
    while i <= last_start {
        if h[i].to_ascii_lowercase() == first
            && h[i + 1..i + n.len()]
                .iter()
                .zip(&n[1..])
                .all(|(a, b)| a.to_ascii_lowercase() == *b)
        {
            return true;
        }
        i += 1;
    }
    false
}

pub(super) fn handle_fs_search(args: &serde_json::Value) -> serde_json::Value {
    let Some(query) = ["query", "pattern", "q", "regex", "text"]
        .iter()
        .find_map(|k| args.get(*k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
    else {
        if args.get("start_line").is_some() || args.get("end_line").is_some() {
            return err_text(
                "Missing `query` (received `start_line`/`end_line` — did you mean `fs_read_range`?)"
                    .into(),
            );
        }
        return err_text("Missing `query`".into());
    };
    let root = resolve_fs_path(args.get("path").and_then(|v| v.as_str()));
    let max_results = args.get("max_results").and_then(|v| v.as_u64()).unwrap_or(40).clamp(1, 100) as usize;
    let candidate_cap = (max_results * 3).min(300);
    let mut terms: Vec<String> = query
        .split('|')
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    if terms.is_empty() {
        terms.push(query.to_ascii_lowercase());
    }
    let mut hits = Vec::<(u8, String, usize, Option<String>, String)>::new();
    let root_is_symlink = std::fs::symlink_metadata(&root)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    let mut stack = vec![(root.clone(), root_is_symlink)];
    let search_started = Instant::now();
    let mut visited_files = 0usize;
    let mut capped = false;
    const MAX_SEARCH_FILES: usize = 3_000;
    const MAX_SEARCH_DURATION: std::time::Duration = std::time::Duration::from_secs(8);
    while let Some((cur, under_symlink)) = stack.pop() {
        if hits.len() >= candidate_cap {
            break;
        }
        if visited_files >= MAX_SEARCH_FILES || search_started.elapsed() >= MAX_SEARCH_DURATION {
            capped = true;
            break;
        }
        let Ok(sym_meta) = std::fs::symlink_metadata(&cur) else {
            continue;
        };
        let is_symlink = sym_meta.file_type().is_symlink();
        let entry_under_symlink = under_symlink || is_symlink;
        let is_file = if is_symlink {
            cur.is_file()
        } else {
            sym_meta.is_file()
        };
        if is_file {
            if should_skip_fs_search_file(&cur) {
                continue;
            }
            if crate::hooks::is_sensitive_path(&cur) {
                continue;
            }
            if entry_under_symlink {
                let canon_cur = canonicalize_for_security(&cur);
                if crate::hooks::is_sensitive_path(&canon_cur) {
                    continue;
                }
            }
            visited_files += 1;
            let within_size = if is_symlink {
                cur.metadata().map(|m| m.len() <= 512_000).unwrap_or(false)
            } else {
                sym_meta.len() <= 512_000
            };
            if within_size
                && let Ok(text) = std::fs::read_to_string(&cur)
            {
                let rel = cur
                    .strip_prefix(&root)
                    .ok()
                    .filter(|p| !p.as_os_str().is_empty())
                    .or_else(|| cur.file_name().map(std::path::Path::new))
                    .unwrap_or(&cur)
                    .to_string_lossy()
                    .replace('\\', "/");
                let mut spans_cache: Option<Vec<crate::code_intel::SymbolSpan>> = None;
                for (ix, line) in text.lines().enumerate() {
                    if terms.iter().any(|t| contains_ascii_ignore_case(line, t)) {
                        let line_no = ix + 1;
                        let spans = spans_cache
                            .get_or_insert_with(|| crate::code_intel::symbol_ranges_for_file(&cur, &text));
                        let trimmed = line.trim();
                        let rank = search_line_rank(trimmed);
                        let clipped: String = trimmed.chars().take(120).collect();
                        let sym_hdr = crate::code_intel::enclosing_symbol(spans, line_no).map(|sym| {
                            let short_sig: String = sym.signature.chars().take(64).collect();
                            format!("[{short_sig} L{}-L{}]", sym.start_line, sym.end_line)
                        });
                        hits.push((rank, rel.clone(), line_no, sym_hdr, clipped));
                        if hits.len() >= candidate_cap {
                            break;
                        }
                    }
                }
            }
        } else if (if is_symlink { cur.is_dir() } else { sym_meta.is_dir() })
            && let Ok(rd) = std::fs::read_dir(&cur)
        {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir()
                    && (should_skip_fs_dir(&entry.file_name().to_string_lossy())
                        || (p != root && p.join(".git").is_dir()))
                {
                    continue;
                }
                stack.push((p, entry_under_symlink));
            }
        }
    }
    hits.sort_by_key(|(rank, _, _, _, _)| *rank);
    hits.truncate(max_results);
    if hits.is_empty() {
        if capped {
            return ok_text(format!(
                "No matches for `{query}` (búsqueda acotada tras {visited_files} archivos; especifica un subdirectorio)."
            ));
        }
        return ok_text(format!("No matches for `{query}`"));
    }
    // Group matches by file + enclosing symbol header (`--heading` style) while preserving rank order.
    let mut by_file: std::collections::BTreeMap<String, Vec<(u8, usize, Option<String>, String)>> =
        std::collections::BTreeMap::new();
    for (rank, rel, line_no, sym, clipped) in hits {
        by_file.entry(rel).or_default().push((rank, line_no, sym, clipped));
    }
    let mut out = String::new();
    for (rel, mut rows) in by_file {
        rows.sort_by_key(|(rank, ln, _, _)| (*rank, *ln));
        out.push_str(&format!("# {rel}\n"));
        let mut last_sym: Option<String> = None;
        for (_, ln, sym, clipped) in rows {
            if sym != last_sym {
                if let Some(ref s) = sym {
                    out.push_str(&format!("  {s}\n"));
                }
                last_sym = sym;
            }
            out.push_str(&format!("  L{ln}: {clipped}\n"));
        }
    }
    ok_text(out.trim_end().to_string())
}

#[cfg(test)]
mod browse_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fs_tree_accepts_depth_alias_and_fs_search_hints_fs_read_range() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("leaf.txt"), "ok").unwrap();

        let d1 = handle_fs_tree(&json!({"path": dir.path(), "depth": 1}));
        let t1 = d1["content"][0]["text"].as_str().unwrap_or("");
        assert!(t1.contains("a/"), "{t1}");
        assert!(!t1.contains("leaf.txt"), "{t1}");

        let err = handle_fs_search(&json!({"path": "foo.rs", "start_line": 10, "end_line": 20}));
        assert_eq!(err["isError"], true);
        let msg = err["content"][0]["text"].as_str().unwrap_or("");
        assert!(msg.contains("Missing `query`") && msg.contains("fs_read_range"), "{msg}");
    }
}

