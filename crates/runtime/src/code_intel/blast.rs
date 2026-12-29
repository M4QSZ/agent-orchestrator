//! Análisis de radio de impacto (`blast_radius`), minería de co-cambios en Git
//! (`cochange_neighbors`) y análisis de tests impactados (`impacted_tests_hint`).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use super::repomap::git_short_output;
use super::symbols::{
    SymbolSpan, contains_symbol_word, enclosing_symbol, is_symbol_definition_line,
    symbol_ranges_for_file,
};

fn skip_blast_dir(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "target"
            | "node_modules"
            | "dist"
            | "build"
            | ".next"
            | "out"
            | "vendor"
            | ".venv"
            | "__pycache__"
            | ".cockpit-worktrees"
    )
}

fn skip_blast_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cargo.lock"
            | "package-lock.json"
            | "pnpm-lock.yaml"
            | "yarn.lock"
            | "bun.lock"
            | "uv.lock"
    ) || lower.ends_with(".min.js")
        || lower.ends_with(".min.css")
        || lower.ends_with(".map")
        || lower.ends_with(".svg")
        || lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".exe")
        || lower.ends_with(".dll")
        || lower.ends_with(".pdb")
}

/// Calcula el radio de impacto (definiciones, llamadores agrupados por símbolo envolvente
/// y co-cambios históricos en Git) para `symbol` bajo `root`.
pub fn blast_radius(root: &Path, symbol: &str, max_refs: usize) -> String {
    let sym = symbol.trim();
    if sym.is_empty() {
        return "Missing `symbol`".into();
    }
    let cap = max_refs.clamp(5, 120);
    let mut defs = Vec::<String>::new();
    let mut refs = Vec::<String>::new();
    let mut touched_files = BTreeSet::<String>::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(cur) = stack.pop() {
        if cur.is_file() {
            if skip_blast_file(&cur) {
                continue;
            }
            if cur.metadata().map(|m| m.len() <= 512_000).unwrap_or(false)
                && let Ok(text) = std::fs::read_to_string(&cur)
            {
                if !text.contains(sym) {
                    continue;
                }
                let rel = cur
                    .strip_prefix(root)
                    .unwrap_or(&cur)
                    .to_string_lossy()
                    .replace('\\', "/");
                let mut spans_cache: Option<Vec<SymbolSpan>> = None;
                for (ix, line) in text.lines().enumerate() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("//")
                        || trimmed.starts_with("# ")
                        || trimmed.starts_with("* ")
                    {
                        continue;
                    }
                    if !contains_symbol_word(line, sym) {
                        continue;
                    }
                    let line_no = ix + 1;
                    let clipped: String = trimmed.chars().take(110).collect();
                    touched_files.insert(rel.clone());
                    if is_symbol_definition_line(trimmed, sym) {
                        if defs.len() < 20 {
                            defs.push(format!("  {rel}:{line_no}: {clipped}"));
                        }
                    } else if refs.len() < cap {
                        let spans =
                            spans_cache.get_or_insert_with(|| symbol_ranges_for_file(&cur, &text));
                        if let Some(enc) = enclosing_symbol(spans, line_no) {
                            refs.push(format!(
                                "  {rel}:{line_no} [en {} L{}-L{}]: {clipped}",
                                enc.signature, enc.start_line, enc.end_line
                            ));
                        } else {
                            refs.push(format!("  {rel}:{line_no}: {clipped}"));
                        }
                    }
                }
            }
        } else if cur.is_dir()
            && let Ok(rd) = std::fs::read_dir(&cur)
        {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir()
                    && (skip_blast_dir(&entry.file_name().to_string_lossy())
                        || (p != root && p.join(".git").is_dir()))
                {
                    continue;
                }
                stack.push(p);
            }
        }
    }

    if defs.is_empty() && refs.is_empty() {
        return format!("No references found for `{sym}`.");
    }
    let mut out = format!(
        "Blast radius `{sym}` ({} def, {} ref en {} archivos):\n",
        defs.len(),
        refs.len(),
        touched_files.len()
    );
    if !defs.is_empty() {
        out.push_str("[Definiciones]\n");
        out.push_str(&defs.join("\n"));
        out.push('\n');
    }
    if !refs.is_empty() {
        out.push_str("[Referencias / Llamadores]\n");
        out.push_str(&refs.join("\n"));
        out.push('\n');
    }
    let mut def_files: Vec<String> = defs
        .iter()
        .filter_map(|line| line.trim().split(':').next().map(str::to_string))
        .collect();
    def_files.sort();
    def_files.dedup();
    if let Some(primary) = def_files.first() {
        let cochanges = cochange_neighbors(root, primary, 200, 5);
        if !cochanges.is_empty() {
            out.push_str("[Co-cambios frecuentes en Git]\n");
            for (rel, count) in cochanges {
                out.push_str(&format!("  {rel} ({count} commits junto a {primary})\n"));
            }
        }
    }
    out.trim_end().to_string()
}

const COCHANGE_CACHE_MAX_ENTRIES: usize = 16;
type CoMap = HashMap<String, HashMap<String, usize>>;
type CochangeCacheKey = (PathBuf, String, usize);

fn next_cochange_seq() -> u64 {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

fn insert_bounded_cochange_cache(
    cache: &mut HashMap<CochangeCacheKey, (u64, CoMap)>,
    key: CochangeCacheKey,
    map: CoMap,
) {
    let seq = next_cochange_seq();
    cache.insert(key.clone(), (seq, map));
    while cache.len() > COCHANGE_CACHE_MAX_ENTRIES {
        let oldest = cache
            .iter()
            .filter(|(k, _)| **k != key)
            .min_by_key(|(_, (s, _))| *s)
            .map(|(k, _)| k.clone());
        if let Some(old_key) = oldest {
            cache.remove(&old_key);
        } else {
            break;
        }
    }
}

/// Analiza hasta `max_commits` del historial Git (cacheado por `(root, HEAD)`) para encontrar
/// archivos que suelen cambiar junto a `target_rel`, omitiendo commits masivos (>25 archivos).
pub fn cochange_neighbors(
    root: &Path,
    target_rel: &str,
    max_commits: usize,
    limit: usize,
) -> Vec<(String, usize)> {
    static CACHE: OnceLock<Mutex<HashMap<CochangeCacheKey, (u64, CoMap)>>> = OnceLock::new();

    let norm_target = target_rel
        .trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_string();
    if norm_target.is_empty() {
        return Vec::new();
    }
    let Some(head) = git_short_output(root, &["rev-parse", "HEAD"]) else {
        return Vec::new();
    };
    let canon_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let key = (canon_root, head, max_commits);
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));

    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((seq, _)) = guard.get_mut(&key) {
        *seq = next_cochange_seq();
    } else {
        let mut map: CoMap = HashMap::new();
        let cap_arg = format!("-n{}", max_commits.clamp(10, 400));
        if let Some(log_out) = git_short_output(
            root,
            &["log", &cap_arg, "--name-only", "--pretty=format:---COMMIT---"],
        ) {
            let mut current: Vec<String> = Vec::new();
            let flush = |files: &mut Vec<String>, m: &mut CoMap| {
                files.sort();
                files.dedup();
                if files.len() >= 2 && files.len() <= 25 {
                    for i in 0..files.len() {
                        for j in (i + 1)..files.len() {
                            *m.entry(files[i].clone())
                                .or_default()
                                .entry(files[j].clone())
                                .or_insert(0) += 1;
                            *m.entry(files[j].clone())
                                .or_default()
                                .entry(files[i].clone())
                                .or_insert(0) += 1;
                        }
                    }
                }
                files.clear();
            };
            for line in log_out.lines() {
                let trimmed = line.trim();
                if trimmed == "---COMMIT---" {
                    flush(&mut current, &mut map);
                } else if !trimmed.is_empty() {
                    current.push(trimmed.replace('\\', "/"));
                }
            }
            flush(&mut current, &mut map);
        }
        insert_bounded_cochange_cache(&mut guard, key.clone(), map);
    }

    let mut ranked: Vec<(String, usize)> = guard
        .get(&key)
        .and_then(|(_, matrix)| matrix.get(&norm_target))
        .map(|peers| {
            peers
                .iter()
                .filter(|(_, count)| **count >= 2)
                .map(|(f, c)| (f.clone(), *c))
                .collect()
        })
        .unwrap_or_default();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.truncate(limit);
    ranked
}

/// Análisis de impacto de tests estilo TDAD: mapea un archivo editado al comando exacto
/// (`cargo test -p <pkg> <mod>`, `pytest -q <test>` o archivo hermano `.test`/`.spec`).
pub fn impacted_tests_hint(project_root: &Path, edited_file: &Path) -> Option<String> {
    let ext = edited_file
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let stem = edited_file.file_stem().and_then(|s| s.to_str())?.trim();
    if stem.is_empty() {
        return None;
    }

    match ext.as_str() {
        "rs" => {
            let mut cur = edited_file.parent();
            let mut pkg_name: Option<String> = None;
            while let Some(dir) = cur {
                let manifest = dir.join("Cargo.toml");
                if manifest.is_file()
                    && let Ok(text) = std::fs::read_to_string(&manifest)
                {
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
                                pkg_name = Some(clean.to_string());
                                break;
                            }
                        }
                    }
                    if pkg_name.is_some() {
                        break;
                    }
                }
                if dir == project_root {
                    break;
                }
                cur = dir.parent();
            }
            let cmd = match (pkg_name, stem) {
                (Some(pkg), "lib" | "main" | "mod") => format!("cargo test -p {pkg}"),
                (Some(pkg), module) => format!("cargo test -p {pkg} {module}"),
                (None, "lib" | "main" | "mod") => "cargo test".to_string(),
                (None, module) => format!("cargo test {module}"),
            };
            Some(format!("[Tests impactados: `{cmd}`]"))
        }
        "py" => {
            let parent = edited_file.parent().unwrap_or(project_root);
            let candidates = [
                parent.join(format!("test_{stem}.py")),
                project_root.join("tests").join(format!("test_{stem}.py")),
            ];
            if let Some(hit) = candidates.into_iter().find(|p| p.is_file()) {
                let rel = hit
                    .strip_prefix(project_root)
                    .unwrap_or(&hit)
                    .to_string_lossy()
                    .replace('\\', "/");
                Some(format!("[Tests impactados: `pytest -q {rel}`]"))
            } else if stem.starts_with("test_") {
                let rel = edited_file
                    .strip_prefix(project_root)
                    .unwrap_or(edited_file)
                    .to_string_lossy()
                    .replace('\\', "/");
                Some(format!("[Tests impactados: `pytest -q {rel}`]"))
            } else {
                None
            }
        }
        "ts" | "tsx" | "js" | "jsx" => {
            let parent = edited_file.parent().unwrap_or(project_root);
            for suffix in ["test.ts", "spec.ts", "test.tsx", "spec.tsx", "test.js", "spec.js"] {
                let cand = parent.join(format!("{stem}.{suffix}"));
                if cand.is_file() {
                    let rel = cand
                        .strip_prefix(project_root)
                        .unwrap_or(&cand)
                        .to_string_lossy()
                        .replace('\\', "/");
                    return Some(format!("[Tests impactados: `npx vitest run {rel}`]"));
                }
            }
            None
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cochange_cache_evicts_oldest_entries_beyond_sixteen() {
        let mut cache = HashMap::new();
        for i in 0..(COCHANGE_CACHE_MAX_ENTRIES + 8) {
            let key: CochangeCacheKey = (PathBuf::from(format!("/repo-{i}")), format!("head-{i}"), 200);
            insert_bounded_cochange_cache(&mut cache, key, HashMap::new());
        }
        assert_eq!(cache.len(), COCHANGE_CACHE_MAX_ENTRIES);
        assert!(
            !cache.contains_key(&(PathBuf::from("/repo-0"), "head-0".into(), 200)),
            "oldest repo entry must be evicted"
        );
        let last = COCHANGE_CACHE_MAX_ENTRIES + 7;
        assert!(
            cache.contains_key(&(PathBuf::from(format!("/repo-{last}")), format!("head-{last}"), 200)),
            "newest repo entry must remain cached"
        );
    }
}
