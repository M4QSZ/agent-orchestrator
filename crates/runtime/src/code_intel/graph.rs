//! Grafo de código ligero en Rust puro (`$0`, multiplataforma Windows/macOS/Linux):
//! resolución real de imports/módulos (Rust, TS/JS, Python, Go, Kotlin/Java, C/C++, Luau)
//! + aristas `cochange` desde Git, persistido en caché de usuario (nunca ensucia el repo).
//!
//! Expone 3 consultas compactas de alto ROI para `fs_graph`:
//! - `hubs`: archivos columna vertebral por fan-in/fan-out real + co-cambios.
//! - `path(from, to)`: camino estructural más corto entre 2 archivos/módulos.
//! - `neighbors(file, depth: 1..=2)`: dependencias salientes, entrantes y co-cambios.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use super::repomap::{
    dirty_workspace_paths, git_short_output, user_cache_root, workspace_cache_key_with_dirty,
};
use super::symbols::fnv1a64;

const GRAPH_CACHE_VERSION: &str = "v1";
const MAX_GRAPH_FILES: usize = 3_000;
const MAX_GRAPH_FILE_BYTES: u64 = 512_000;
const MAX_COCHANGE_COMMITS: usize = 200;
const MAX_COCHANGE_PEERS_PER_FILE: usize = 12;
const MAX_MEMORY_CACHED_GRAPHS: usize = 8;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CodeGraph {
    key: String,
    nodes: Vec<String>,
    /// Directed structural imports: `from -> [to, ...]`.
    imports: BTreeMap<String, Vec<String>>,
    /// Reverse structural imports: `to -> [from, ...]`.
    imported_by: BTreeMap<String, Vec<String>>,
    /// Frequent Git co-change peers (count >= 2): `file -> [(peer, count), ...]`.
    cochanges: BTreeMap<String, Vec<(String, usize)>>,
}

fn skip_graph_dir(name: &str) -> bool {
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
            | ".gradle"
            | ".idea"
            | ".kotlin"
            | ".cargo"
            | ".cockpit"
            | ".agent-orchestrator"
            | "DerivedData"
            | "Pods"
            | ".build"
            | "canva_packs"
    )
}

fn is_graph_source_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "rs" | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "py"
            | "go"
            | "kt"
            | "kts"
            | "java"
            | "swift"
            | "c"
            | "cc"
            | "cpp"
            | "h"
            | "hpp"
            | "cs"
            | "luau"
            | "lua"
    )
}

fn normalize_rel(raw: &str) -> String {
    let slash = raw.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for seg in slash.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn join_rel(base_dir: &str, rel: &str) -> Option<String> {
    let joined = if base_dir.is_empty() {
        rel.to_string()
    } else {
        format!("{base_dir}/{rel}")
    };
    let slash = joined.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for seg in slash.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

fn parent_rel(rel: &str) -> &str {
    rel.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

fn file_stem_rel(rel: &str) -> &str {
    let fname = rel.rsplit_once('/').map(|(_, f)| f).unwrap_or(rel);
    fname.rsplit_once('.').map(|(s, _)| s).unwrap_or(fname)
}

fn graph_cache_path(root: &Path) -> Option<PathBuf> {
    let canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let hash = fnv1a64(canon.to_string_lossy().as_bytes());
    Some(user_cache_root()?.join(format!("code_graph_{hash:016x}.json")))
}

fn parse_cargo_package_name(raw: &str) -> Option<String> {
    let mut in_pkg = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_pkg = trimmed == "[package]";
            continue;
        }
        if !in_pkg {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("name") {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let name = val.trim().trim_matches('"').trim_matches('\'').trim();
                if !name.is_empty() {
                    return Some(name.replace('-', "_"));
                }
            }
        }
    }
    None
}

fn collect_workspace_files(
    root: &Path,
) -> (Vec<String>, HashMap<String, String>, Vec<String>) {
    let mut files: Vec<String> = Vec::new();
    let mut cargo_crates: HashMap<String, String> = HashMap::new();
    let mut crate_src_dirs: Vec<String> = Vec::new();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        if files.len() >= MAX_GRAPH_FILES {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            if files.len() >= MAX_GRAPH_FILES {
                break;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if skip_graph_dir(&name) {
                    continue;
                }
                // Skip nested standalone git repos so external checkouts never pollute this graph.
                if path != root && path.join(".git").exists() {
                    continue;
                }
                stack.push(path);
            } else if name == "Cargo.toml" {
                if let Ok(raw) = std::fs::read_to_string(&path)
                    && let Some(crate_name) = parse_cargo_package_name(&raw)
                {
                    let crate_dir = path.parent().unwrap_or(root);
                    let src_path = crate_dir.join("src");
                    let src_rel = src_path
                        .strip_prefix(root)
                        .unwrap_or(&src_path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    if src_path.is_dir() {
                        crate_src_dirs.push(src_rel.clone());
                        cargo_crates.insert(crate_name, src_rel);
                    }
                }
            } else if is_graph_source_file(&path)
                && path
                    .metadata()
                    .map(|m| m.len() <= MAX_GRAPH_FILE_BYTES)
                    .unwrap_or(false)
            {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                if !rel.is_empty() {
                    files.push(rel);
                }
            }
        }
    }

    files.sort();
    files.dedup();
    crate_src_dirs.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    crate_src_dirs.dedup();
    (files, cargo_crates, crate_src_dirs)
}

fn find_rust_crate_src<'a>(rel: &'a str, crate_src_dirs: &'a [String]) -> &'a str {
    for src_dir in crate_src_dirs {
        if src_dir.is_empty() {
            return "";
        }
        if rel.starts_with(src_dir.as_str())
            && rel.as_bytes().get(src_dir.len()) == Some(&b'/')
        {
            return src_dir.as_str();
        }
    }
    if let Some(idx) = rel.find("/src/") {
        return &rel[..idx + 4];
    }
    if rel.starts_with("src/") {
        return "src";
    }
    ""
}

fn rust_module_dir(rel: &str) -> String {
    let parent = parent_rel(rel);
    let stem = file_stem_rel(rel);
    if matches!(stem, "mod" | "lib" | "main") {
        parent.to_string()
    } else if parent.is_empty() {
        stem.to_string()
    } else {
        format!("{parent}/{stem}")
    }
}

fn resolve_rust_mod_candidate(
    base_dir: &str,
    segments: &[&str],
    file_set: &HashSet<&str>,
) -> Option<String> {
    if segments.is_empty() {
        return None;
    }
    // Try longest matching module prefix first (`a/b/c.rs`, `a/b/c/mod.rs`, then `a/b.rs`, ...).
    for len in (1..=segments.len()).rev() {
        let joined = segments[..len].join("/");
        let prefix = if base_dir.is_empty() {
            joined
        } else {
            format!("{base_dir}/{joined}")
        };
        let as_file = format!("{prefix}.rs");
        if file_set.contains(as_file.as_str()) {
            return Some(as_file);
        }
        let as_mod = format!("{prefix}/mod.rs");
        if file_set.contains(as_mod.as_str()) {
            return Some(as_mod);
        }
    }
    // Single-segment or top-level item re-exported from module/crate root (`mod.rs` / `lib.rs` / `main.rs`).
    for root_file in ["mod.rs", "lib.rs", "main.rs"] {
        let cand = if base_dir.is_empty() {
            root_file.to_string()
        } else {
            format!("{base_dir}/{root_file}")
        };
        if file_set.contains(cand.as_str()) {
            return Some(cand);
        }
    }
    None
}

/// Expands a Rust `use` path expression (including nested `{a, b::c}`) into flat `::` paths.
fn expand_rust_use_expr(expr: &str) -> Vec<String> {
    fn split_top_level_commas(s: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let mut depth = 0usize;
        let mut start = 0usize;
        for (i, b) in s.bytes().enumerate() {
            match b {
                b'{' => depth += 1,
                b'}' => depth = depth.saturating_sub(1),
                b',' if depth == 0 => {
                    out.push(&s[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        out.push(&s[start..]);
        out
    }

    fn expand_rec(prefix: &str, part: &str, out: &mut Vec<String>) {
        if out.len() >= 64 {
            return;
        }
        let clean = part.trim().trim_end_matches(';').trim();
        if clean.is_empty() {
            return;
        }
        if let Some(open) = clean.find('{')
            && let Some(close) = clean.rfind('}')
            && close > open
        {
            let head = clean[..open].trim().trim_end_matches("::");
            let next_prefix = match (prefix.is_empty(), head.is_empty()) {
                (true, true) => String::new(),
                (true, false) => head.to_string(),
                (false, true) => prefix.to_string(),
                (false, false) => format!("{prefix}::{head}"),
            };
            let inner = &clean[open + 1..close];
            for item in split_top_level_commas(inner) {
                expand_rec(&next_prefix, item, out);
            }
            return;
        }
        let no_alias = clean.split(" as ").next().unwrap_or(clean).trim();
        let full = if no_alias == "self" {
            prefix.to_string()
        } else if prefix.is_empty() {
            no_alias.to_string()
        } else {
            format!("{prefix}::{no_alias}")
        };
        let trimmed = full.trim_matches(':').to_string();
        if !trimmed.is_empty() {
            out.push(trimmed);
        }
    }

    let mut out = Vec::new();
    expand_rec("", expr, &mut out);
    out
}

fn strip_rust_line_comment(line: &str) -> &str {
    line.split("//").next().unwrap_or(line)
}

fn extract_rust_imports(
    rel: &str,
    content: &str,
    file_set: &HashSet<&str>,
    cargo_crates: &HashMap<String, String>,
    crate_src_dirs: &[String],
) -> Vec<String> {
    let mut targets = BTreeSet::new();
    let crate_src = find_rust_crate_src(rel, crate_src_dirs);
    let mod_dir = rust_module_dir(rel);
    let parent_dir = parent_rel(rel);

    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let clean = strip_rust_line_comment(lines[i]).trim();
        i += 1;
        if clean.is_empty() {
            continue;
        }

        // `mod foo;`, `pub mod foo;`, `pub(crate) mod foo;`, `pub(super) mod foo;`
        let after_vis = strip_rust_visibility(clean);
        if let Some(rest) = after_vis.strip_prefix("mod ") {
            if let Some(mod_name) = rest.strip_suffix(';').map(str::trim)
                && !mod_name.is_empty()
                && mod_name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                let mut resolved = None;
                for base in [mod_dir.as_str(), parent_dir] {
                    let cand_file = if base.is_empty() {
                        format!("{mod_name}.rs")
                    } else {
                        format!("{base}/{mod_name}.rs")
                    };
                    if file_set.contains(cand_file.as_str()) {
                        resolved = Some(cand_file);
                        break;
                    }
                    let cand_mod = if base.is_empty() {
                        format!("{mod_name}/mod.rs")
                    } else {
                        format!("{base}/{mod_name}/mod.rs")
                    };
                    if file_set.contains(cand_mod.as_str()) {
                        resolved = Some(cand_mod);
                        break;
                    }
                }
                if let Some(dst) = resolved
                    && dst != rel
                {
                    targets.insert(dst);
                }
            }
            continue;
        }

        // `use ...;` (single-line or multi-line up to 16 lines)
        if let Some(use_rest) = after_vis.strip_prefix("use ") {
            let mut stmt = use_rest.to_string();
            let mut extra = 0usize;
            while !stmt.contains(';') && i < lines.len() && extra < 16 {
                stmt.push(' ');
                stmt.push_str(strip_rust_line_comment(lines[i]).trim());
                i += 1;
                extra += 1;
            }
            let Some((expr, _)) = stmt.split_once(';') else {
                continue;
            };
            for full_path in expand_rust_use_expr(expr) {
                let segs: Vec<&str> = full_path
                    .split("::")
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
                if segs.is_empty() {
                    continue;
                }
                let resolved = match segs[0] {
                    "crate" => {
                        let tail: Vec<&str> =
                            segs[1..].iter().copied().filter(|s| *s != "*").collect();
                        resolve_rust_mod_candidate(crate_src, &tail, file_set)
                    }
                    "self" => {
                        let tail: Vec<&str> =
                            segs[1..].iter().copied().filter(|s| *s != "*").collect();
                        resolve_rust_mod_candidate(&mod_dir, &tail, file_set)
                            .or_else(|| resolve_rust_mod_candidate(parent_dir, &tail, file_set))
                    }
                    "super" => {
                        let mut ups = 0usize;
                        while ups < segs.len() && segs[ups] == "super" {
                            ups += 1;
                        }
                        let mut base = parent_dir.to_string();
                        // `mod.rs`/`lib.rs`/`main.rs` need one extra parent step for `super::`
                        // compared to sibling files (`foo.rs`'s parent module IS `parent_dir`).
                        let extra_up =
                            usize::from(matches!(file_stem_rel(rel), "mod" | "lib" | "main"));
                        for _ in 0..(ups.saturating_sub(1) + extra_up) {
                            base = parent_rel(&base).to_string();
                        }
                        let tail: Vec<&str> = segs[ups..]
                            .iter()
                            .copied()
                            .filter(|s| *s != "*")
                            .collect();
                        if tail.is_empty() {
                            // `use super::*;` -> parent `mod.rs` / `lib.rs`
                            ["mod.rs", "lib.rs", "main.rs"].iter().find_map(|f| {
                                let c = if base.is_empty() {
                                    (*f).to_string()
                                } else {
                                    format!("{base}/{f}")
                                };
                                file_set.contains(c.as_str()).then_some(c)
                            })
                        } else {
                            resolve_rust_mod_candidate(&base, &tail, file_set)
                        }
                    }
                    other => {
                        if let Some(ext_src) = cargo_crates.get(other) {
                            let tail: Vec<&str> =
                                segs[1..].iter().copied().filter(|s| *s != "*").collect();
                            if tail.is_empty() {
                                let lib = format!("{ext_src}/lib.rs");
                                file_set.contains(lib.as_str()).then_some(lib)
                            } else {
                                resolve_rust_mod_candidate(ext_src, &tail, file_set)
                            }
                        } else {
                            None
                        }
                    }
                };
                if let Some(dst) = resolved
                    && dst != rel
                {
                    targets.insert(dst);
                }
            }
        }
    }

    targets.into_iter().collect()
}

fn strip_rust_visibility(s: &str) -> &str {
    if let Some(rest) = s.strip_prefix("pub") {
        let rest = rest.trim_start();
        if let Some(after_paren) = rest.strip_prefix('(') {
            if let Some((_, tail)) = after_paren.split_once(')') {
                return tail.trim_start();
            }
        } else if s.starts_with("pub ") || s.starts_with("pub\t") {
            return rest;
        }
    }
    s
}

fn extract_quoted_specifier(s: &str) -> Option<&str> {
    let trimmed = s.trim_start();
    let quote = trimmed.as_bytes().first().copied()?;
    if quote != b'\'' && quote != b'"' {
        return None;
    }
    let rest = &trimmed[1..];
    let end = rest.find(quote as char)?;
    Some(&rest[..end])
}

fn resolve_js_ts_spec(base_dir: &str, spec: &str, file_set: &HashSet<&str>) -> Option<String> {
    let candidate_base = if spec.starts_with("./") || spec.starts_with("../") {
        join_rel(base_dir, spec)?
    } else if let Some(rest) = spec.strip_prefix("@/").or_else(|| spec.strip_prefix("~/")) {
        normalize_rel(&format!("src/{rest}"))
    } else {
        return None;
    };
    if file_set.contains(candidate_base.as_str()) {
        return Some(candidate_base);
    }
    // Strip `.js`/`.mjs` extension often used in ESM TypeScript imports (`./foo.js` -> `./foo.ts`).
    let stripped = candidate_base
        .strip_suffix(".js")
        .or_else(|| candidate_base.strip_suffix(".mjs"))
        .or_else(|| candidate_base.strip_suffix(".cjs"))
        .unwrap_or(&candidate_base);
    for ext in ["ts", "tsx", "js", "jsx", "mjs", "cjs"] {
        let c = format!("{stripped}.{ext}");
        if file_set.contains(c.as_str()) {
            return Some(c);
        }
    }
    for idx in ["index.ts", "index.tsx", "index.js", "index.jsx"] {
        let c = format!("{stripped}/{idx}");
        if file_set.contains(c.as_str()) {
            return Some(c);
        }
    }
    None
}

fn extract_js_ts_imports(rel: &str, content: &str, file_set: &HashSet<&str>) -> Vec<String> {
    let mut targets = BTreeSet::new();
    let base_dir = parent_rel(rel);

    for line in content.lines() {
        let t = line.trim();
        if t.starts_with("//") || t.starts_with('*') || t.starts_with("/*") {
            continue;
        }
        // `import ... from '...'` / `export ... from '...'`
        if let Some(idx) = t.find(" from ") {
            if let Some(spec) = extract_quoted_specifier(&t[idx + 6..])
                && let Some(dst) = resolve_js_ts_spec(base_dir, spec, file_set)
                && dst != rel
            {
                targets.insert(dst);
            }
        }
        // Side-effect `import '...'`
        if let Some(rest) = t.strip_prefix("import ")
            && let Some(spec) = extract_quoted_specifier(rest)
            && let Some(dst) = resolve_js_ts_spec(base_dir, spec, file_set)
            && dst != rel
        {
            targets.insert(dst);
        }
        // `require('...')` or dynamic `import('...')`
        for marker in ["require(", "import("] {
            let mut cursor = t;
            while let Some(pos) = cursor.find(marker) {
                let after = &cursor[pos + marker.len()..];
                if let Some(spec) = extract_quoted_specifier(after)
                    && let Some(dst) = resolve_js_ts_spec(base_dir, spec, file_set)
                    && dst != rel
                {
                    targets.insert(dst);
                }
                cursor = after;
            }
        }
    }
    targets.into_iter().collect()
}

fn resolve_python_mod(base_dir: &str, module: &str, file_set: &HashSet<&str>) -> Option<String> {
    let rel_mod = module.replace('.', "/");
    let mut bases = vec![base_dir];
    if base_dir.is_empty() {
        bases.push("src");
    }
    for base in bases {
        let prefix = if base.is_empty() {
            rel_mod.clone()
        } else if rel_mod.is_empty() {
            base.to_string()
        } else {
            format!("{base}/{rel_mod}")
        };
        if !prefix.is_empty() {
            let as_file = format!("{prefix}.py");
            if file_set.contains(as_file.as_str()) {
                return Some(as_file);
            }
            let as_pkg = format!("{prefix}/__init__.py");
            if file_set.contains(as_pkg.as_str()) {
                return Some(as_pkg);
            }
        }
    }
    None
}

fn extract_python_imports(rel: &str, content: &str, file_set: &HashSet<&str>) -> Vec<String> {
    let mut targets = BTreeSet::new();
    let parent = parent_rel(rel);

    for line in content.lines() {
        let t = line.split('#').next().unwrap_or(line).trim();
        if let Some(rest) = t.strip_prefix("from ") {
            if let Some((mod_part, import_part)) = rest.split_once(" import ") {
                let mod_trimmed = mod_part.trim();
                let dots = mod_trimmed.bytes().take_while(|b| *b == b'.').count();
                let tail = &mod_trimmed[dots..];
                let base = if dots > 0 {
                    let mut b = parent.to_string();
                    for _ in 1..dots {
                        b = parent_rel(&b).to_string();
                    }
                    b
                } else {
                    String::new()
                };
                if !tail.is_empty() {
                    if let Some(dst) = resolve_python_mod(&base, tail, file_set)
                        && dst != rel
                    {
                        targets.insert(dst);
                    }
                } else {
                    // `from . import foo, bar`
                    for item in import_part.trim_matches(|c| c == '(' || c == ')').split(',') {
                        let name = item.split(" as ").next().unwrap_or(item).trim();
                        if !name.is_empty()
                            && let Some(dst) = resolve_python_mod(&base, name, file_set)
                            && dst != rel
                        {
                            targets.insert(dst);
                        }
                    }
                }
            }
        } else if let Some(rest) = t.strip_prefix("import ") {
            for item in rest.split(',') {
                let mod_name = item.split(" as ").next().unwrap_or(item).trim();
                if !mod_name.is_empty()
                    && let Some(dst) = resolve_python_mod("", mod_name, file_set)
                    && dst != rel
                {
                    targets.insert(dst);
                }
            }
        }
    }
    targets.into_iter().collect()
}

fn extract_go_imports(
    rel: &str,
    content: &str,
    go_pkg_dirs: &HashMap<String, String>,
) -> Vec<String> {
    let mut targets = BTreeSet::new();
    let mut in_block = false;
    for line in content.lines() {
        let t = line.split("//").next().unwrap_or(line).trim();
        if t.starts_with("import (") {
            in_block = true;
            continue;
        }
        if in_block {
            if t == ")" {
                in_block = false;
                continue;
            }
            if let Some(spec) = t.split('"').nth(1) {
                resolve_go_spec(rel, spec, go_pkg_dirs, &mut targets);
            }
        } else if let Some(rest) = t.strip_prefix("import ") {
            if let Some(spec) = rest.split('"').nth(1) {
                resolve_go_spec(rel, spec, go_pkg_dirs, &mut targets);
            }
        }
    }
    targets.into_iter().collect()
}

fn resolve_go_spec(
    rel: &str,
    spec: &str,
    go_pkg_dirs: &HashMap<String, String>,
    targets: &mut BTreeSet<String>,
) {
    let segs: Vec<&str> = spec.split('/').filter(|s| !s.is_empty()).collect();
    for start in 0..segs.len() {
        let suffix = segs[start..].join("/");
        if let Some(dst) = go_pkg_dirs.get(&suffix)
            && dst != rel
        {
            targets.insert(dst.clone());
            return;
        }
    }
}

fn extract_c_cpp_includes(rel: &str, content: &str, file_set: &HashSet<&str>) -> Vec<String> {
    let mut targets = BTreeSet::new();
    let parent = parent_rel(rel);
    for line in content.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("#include") {
            let rest = rest.trim_start();
            if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.split('"').next()) {
                let cands = [
                    join_rel(parent, inner),
                    Some(normalize_rel(inner)),
                    Some(normalize_rel(&format!("include/{inner}"))),
                    Some(normalize_rel(&format!("src/{inner}"))),
                ];
                for cand in cands.into_iter().flatten() {
                    if cand != rel && file_set.contains(cand.as_str()) {
                        targets.insert(cand);
                        break;
                    }
                }
            }
        }
    }
    targets.into_iter().collect()
}

fn extract_jvm_imports(rel: &str, content: &str, suffix_map: &HashMap<String, Vec<String>>) -> Vec<String> {
    let mut targets = BTreeSet::new();
    for line in content.lines() {
        let t = line.trim();
        let Some(rest) = t.strip_prefix("import ") else {
            continue;
        };
        let path_raw = rest
            .strip_prefix("static ")
            .unwrap_or(rest)
            .split(" as ")
            .next()
            .unwrap_or(rest)
            .trim()
            .trim_end_matches(';');
        if path_raw.ends_with(".*") || path_raw.is_empty() {
            continue;
        }
        let slash = path_raw.replace('.', "/");
        for ext in ["kt", "kts", "java"] {
            let key = format!("{slash}.{ext}");
            if let Some(matches) = suffix_map.get(&key)
                && matches.len() == 1
                && matches[0] != rel
            {
                targets.insert(matches[0].clone());
            }
        }
    }
    targets.into_iter().collect()
}

fn extract_lua_imports(rel: &str, content: &str, file_set: &HashSet<&str>) -> Vec<String> {
    let mut targets = BTreeSet::new();
    let parent = parent_rel(rel);
    for line in content.lines() {
        let t = line.split("--").next().unwrap_or(line).trim();
        let mut cursor = t;
        while let Some(pos) = cursor.find("require(") {
            let after = &cursor[pos + 8..];
            if let Some(spec) = extract_quoted_specifier(after)
                && (spec.starts_with("./") || spec.starts_with("../"))
                && let Some(base) = join_rel(parent, spec)
            {
                for cand in [
                    base.clone(),
                    format!("{base}.luau"),
                    format!("{base}.lua"),
                    format!("{base}/init.luau"),
                    format!("{base}/init.lua"),
                ] {
                    if cand != rel && file_set.contains(cand.as_str()) {
                        targets.insert(cand);
                        break;
                    }
                }
            }
            cursor = after;
        }
    }
    targets.into_iter().collect()
}

fn build_cochange_edges(root: &Path, file_set: &HashSet<&str>) -> BTreeMap<String, Vec<(String, usize)>> {
    let cap_arg = format!("-n{MAX_COCHANGE_COMMITS}");
    let Some(log_out) = git_short_output(
        root,
        &["log", &cap_arg, "--name-only", "--pretty=format:---COMMIT---"],
    ) else {
        return BTreeMap::new();
    };
    let mut counts: HashMap<String, HashMap<String, usize>> = HashMap::new();
    let mut current: Vec<String> = Vec::new();

    let flush = |files: &mut Vec<String>, m: &mut HashMap<String, HashMap<String, usize>>| {
        files.retain(|f| file_set.contains(f.as_str()));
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
            flush(&mut current, &mut counts);
        } else if !trimmed.is_empty() {
            current.push(trimmed.replace('\\', "/"));
        }
    }
    flush(&mut current, &mut counts);

    let mut out = BTreeMap::new();
    for (file, peers) in counts {
        let mut ranked: Vec<(String, usize)> = peers
            .into_iter()
            .filter(|(_, c)| *c >= 2)
            .collect();
        if ranked.is_empty() {
            continue;
        }
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.truncate(MAX_COCHANGE_PEERS_PER_FILE);
        out.insert(file, ranked);
    }
    out
}

fn build_code_graph(root: &Path, key: String) -> CodeGraph {
    let (nodes, cargo_crates, crate_src_dirs) = collect_workspace_files(root);
    let file_set: HashSet<&str> = nodes.iter().map(String::as_str).collect();

    // Index Go package directories and JVM path suffixes once.
    let mut go_pkg_dirs: HashMap<String, String> = HashMap::new();
    let mut jvm_suffix_map: HashMap<String, Vec<String>> = HashMap::new();
    for rel in &nodes {
        if rel.ends_with(".go") && !rel.ends_with("_test.go") {
            let dir = parent_rel(rel).to_string();
            go_pkg_dirs.entry(dir).or_insert_with(|| rel.clone());
        } else if rel.ends_with(".kt") || rel.ends_with(".kts") || rel.ends_with(".java") {
            for marker in ["/java/", "/kotlin/", "/src/"] {
                if let Some(idx) = rel.find(marker) {
                    let suffix = &rel[idx + marker.len()..];
                    jvm_suffix_map
                        .entry(suffix.to_string())
                        .or_default()
                        .push(rel.clone());
                }
            }
        }
    }

    let mut imports: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut imported_by_sets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for rel in &nodes {
        let Ok(content) = std::fs::read_to_string(root.join(rel)) else {
            continue;
        };
        let ext = Path::new(rel)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let edges = match ext.as_str() {
            "rs" => extract_rust_imports(rel, &content, &file_set, &cargo_crates, &crate_src_dirs),
            "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => {
                extract_js_ts_imports(rel, &content, &file_set)
            }
            "py" => extract_python_imports(rel, &content, &file_set),
            "go" => extract_go_imports(rel, &content, &go_pkg_dirs),
            "c" | "cc" | "cpp" | "h" | "hpp" => extract_c_cpp_includes(rel, &content, &file_set),
            "kt" | "kts" | "java" => extract_jvm_imports(rel, &content, &jvm_suffix_map),
            "luau" | "lua" => extract_lua_imports(rel, &content, &file_set),
            _ => Vec::new(),
        };
        if !edges.is_empty() {
            for dst in &edges {
                imported_by_sets
                    .entry(dst.clone())
                    .or_default()
                    .insert(rel.clone());
            }
            imports.insert(rel.clone(), edges);
        }
    }

    let imported_by: BTreeMap<String, Vec<String>> = imported_by_sets
        .into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect();
    let cochanges = build_cochange_edges(root, &file_set);

    CodeGraph {
        key,
        nodes,
        imports,
        imported_by,
        cochanges,
    }
}

fn load_or_build_graph(root: &Path) -> Arc<CodeGraph> {
    static MEM_CACHE: OnceLock<Mutex<HashMap<PathBuf, (u64, Arc<CodeGraph>)>>> = OnceLock::new();
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    let canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let has_git = git_short_output(&canon, &["rev-parse", "HEAD"]).is_some();
    if !has_git {
        // Non-git workspaces skip persistent cache so newly edited files are never stale.
        return Arc::new(build_code_graph(&canon, format!("{GRAPH_CACHE_VERSION}:nogit")));
    }
    let dirty = dirty_workspace_paths(&canon);
    let raw_key = workspace_cache_key_with_dirty(&canon, &dirty);
    let key = format!("{GRAPH_CACHE_VERSION}:{raw_key}");

    let mem = MEM_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = mem.lock()
        && let Some((seq, existing)) = guard.get_mut(&canon)
        && existing.key == key
    {
        *seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return Arc::clone(existing);
    }

    let cache_path = graph_cache_path(&canon);
    if let Some(ref path) = cache_path
        && let Ok(raw) = std::fs::read_to_string(path)
        && let Ok(parsed) = serde_json::from_str::<CodeGraph>(&raw)
        && parsed.key == key
    {
        let arc = Arc::new(parsed);
        if let Ok(mut guard) = mem.lock() {
            let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            guard.insert(canon.clone(), (seq, Arc::clone(&arc)));
            while guard.len() > MAX_MEMORY_CACHED_GRAPHS {
                if let Some(oldest) = guard
                    .iter()
                    .filter(|(k, _)| **k != canon)
                    .min_by_key(|(_, (s, _))| *s)
                    .map(|(k, _)| k.clone())
                {
                    guard.remove(&oldest);
                } else {
                    break;
                }
            }
        }
        return arc;
    }

    let built = Arc::new(build_code_graph(&canon, key));
    if let Some(ref path) = cache_path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(serialized) = serde_json::to_string(&*built) {
            let _ = std::fs::write(path, serialized);
        }
    }
    if let Ok(mut guard) = mem.lock() {
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        guard.insert(canon.clone(), (seq, Arc::clone(&built)));
        while guard.len() > MAX_MEMORY_CACHED_GRAPHS {
            if let Some(oldest) = guard
                .iter()
                .filter(|(k, _)| **k != canon)
                .min_by_key(|(_, (s, _))| *s)
                .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest);
            } else {
                break;
            }
        }
    }
    built
}

fn resolve_node(graph: &CodeGraph, root: &Path, query: &str) -> Result<String, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err("Missing file path.".into());
    }
    // Strip workspace root prefix if caller passed an absolute path.
    let q_path = Path::new(trimmed);
    let rel_input = if q_path.is_absolute() {
        let canon_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let canon_q = std::fs::canonicalize(q_path).unwrap_or_else(|_| q_path.to_path_buf());
        canon_q
            .strip_prefix(&canon_root)
            .or_else(|_| q_path.strip_prefix(root))
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| trimmed.to_string())
    } else {
        trimmed.to_string()
    };
    let norm = normalize_rel(&rel_input);
    let norm_lc = norm.to_ascii_lowercase();

    if let Some(exact) = graph
        .nodes
        .iter()
        .find(|n| n.eq_ignore_ascii_case(&norm))
    {
        return Ok(exact.clone());
    }

    let suffix_slash = format!("/{norm_lc}");
    let mut suffix_hits: Vec<&str> = graph
        .nodes
        .iter()
        .filter(|n| {
            let nl = n.to_ascii_lowercase();
            nl.ends_with(&suffix_slash) || nl == norm_lc
        })
        .map(String::as_str)
        .collect();
    if suffix_hits.len() == 1 {
        return Ok(suffix_hits[0].to_string());
    }
    if suffix_hits.is_empty() {
        // Fallback: stem or substring match.
        suffix_hits = graph
            .nodes
            .iter()
            .filter(|n| n.to_ascii_lowercase().contains(&norm_lc))
            .map(String::as_str)
            .collect();
        if suffix_hits.len() == 1 {
            return Ok(suffix_hits[0].to_string());
        }
    }
    if suffix_hits.is_empty() {
        Err(format!("Node `{trimmed}` not found in code graph ({} indexed files).", graph.nodes.len()))
    } else {
        let preview = suffix_hits
            .iter()
            .take(8)
            .copied()
            .collect::<Vec<_>>()
            .join(", ");
        Err(format!(
            "Ambiguous node `{trimmed}` ({} matches: {preview}). Pass a more specific path.",
            suffix_hits.len()
        ))
    }
}

fn query_hubs(graph: &CodeGraph, limit: usize, include_cochange: bool) -> String {
    let import_edges: usize = graph.imports.values().map(Vec::len).sum();
    let cochange_pairs: usize = graph.cochanges.values().map(Vec::len).sum::<usize>() / 2;

    let mut ranked: Vec<(usize, usize, usize, usize, &str)> = graph
        .nodes
        .iter()
        .map(|node| {
            let fan_in = graph.imported_by.get(node).map_or(0, Vec::len);
            let fan_out = graph.imports.get(node).map_or(0, Vec::len);
            let co = if include_cochange {
                graph.cochanges.get(node).map_or(0, Vec::len)
            } else {
                0
            };
            let score = fan_in * 3 + fan_out + co;
            (score, fan_in, fan_out, co, node.as_str())
        })
        .filter(|(score, _, _, _, _)| *score > 0)
        .collect();

    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.4.cmp(b.4))
    });
    ranked.truncate(limit);

    let mut out = format!(
        "# fs_graph hubs ({} files, {} imports, {} cochange pairs)\n",
        graph.nodes.len(),
        import_edges,
        cochange_pairs
    );
    if ranked.is_empty() {
        out.push_str("(no resolved import or cochange edges)");
        return out;
    }
    out.push_str("file\tin\tout\tcochange\n");
    for (_, fan_in, fan_out, co, node) in ranked {
        out.push_str(&format!("{node}\t{fan_in}\t{fan_out}\t{co}\n"));
    }
    out.trim_end().to_string()
}

#[derive(Clone, Copy)]
enum EdgeLabel {
    Imports,
    ImportedBy,
    Cochange(usize),
}

fn bfs_shortest_path<'a>(
    graph: &'a CodeGraph,
    start: &'a str,
    goal: &'a str,
    allow_reverse: bool,
    allow_cochange: bool,
) -> Option<Vec<(&'a str, EdgeLabel, &'a str)>> {
    if start == goal {
        return Some(Vec::new());
    }
    let mut visited: HashSet<&'a str> = HashSet::new();
    let mut parent: HashMap<&'a str, (&'a str, EdgeLabel)> = HashMap::new();
    let mut queue: VecDeque<&'a str> = VecDeque::new();
    visited.insert(start);
    queue.push_back(start);

    while let Some(cur) = queue.pop_front() {
        if let Some(outs) = graph.imports.get(cur) {
            for next in outs {
                if visited.insert(next.as_str()) {
                    parent.insert(next.as_str(), (cur, EdgeLabel::Imports));
                    if next == goal {
                        return Some(reconstruct_path(start, goal, &parent));
                    }
                    queue.push_back(next.as_str());
                }
            }
        }
        if allow_reverse
            && let Some(ins) = graph.imported_by.get(cur)
        {
            for next in ins {
                if visited.insert(next.as_str()) {
                    parent.insert(next.as_str(), (cur, EdgeLabel::ImportedBy));
                    if next == goal {
                        return Some(reconstruct_path(start, goal, &parent));
                    }
                    queue.push_back(next.as_str());
                }
            }
        }
        if allow_cochange
            && let Some(peers) = graph.cochanges.get(cur)
        {
            for (next, cnt) in peers {
                if visited.insert(next.as_str()) {
                    parent.insert(next.as_str(), (cur, EdgeLabel::Cochange(*cnt)));
                    if next == goal {
                        return Some(reconstruct_path(start, goal, &parent));
                    }
                    queue.push_back(next.as_str());
                }
            }
        }
    }
    None
}

fn reconstruct_path<'a>(
    start: &'a str,
    goal: &'a str,
    parent: &HashMap<&'a str, (&'a str, EdgeLabel)>,
) -> Vec<(&'a str, EdgeLabel, &'a str)> {
    let mut hops = Vec::new();
    let mut cur = goal;
    while cur != start {
        let Some(&(prev, edge)) = parent.get(cur) else {
            break;
        };
        hops.push((prev, edge, cur));
        cur = prev;
    }
    hops.reverse();
    hops
}

fn query_path(
    graph: &CodeGraph,
    root: &Path,
    from_raw: &str,
    to_raw: &str,
    include_cochange: bool,
) -> Result<String, String> {
    let from = resolve_node(graph, root, from_raw)?;
    let to = resolve_node(graph, root, to_raw)?;
    if from == to {
        return Ok(format!("# fs_graph path (0 hops)\n{from}"));
    }

    let (mode, hops) = if let Some(h) = bfs_shortest_path(graph, &from, &to, false, false) {
        ("directed imports", h)
    } else if let Some(h) = bfs_shortest_path(graph, &from, &to, true, false) {
        ("undirected imports", h)
    } else if include_cochange
        && let Some(h) = bfs_shortest_path(graph, &from, &to, true, true)
    {
        ("imports+cochange", h)
    } else {
        return Ok(format!(
            "# fs_graph path: no connection found between `{from}` and `{to}`."
        ));
    };

    let mut out = format!("# fs_graph path ({} hops, {mode})\n", hops.len());
    for (src, edge, dst) in hops {
        match edge {
            EdgeLabel::Imports => out.push_str(&format!("  {src} -> {dst} [imports]\n")),
            EdgeLabel::ImportedBy => out.push_str(&format!("  {src} <- {dst} [imported_by]\n")),
            EdgeLabel::Cochange(c) => out.push_str(&format!("  {src} ~ {dst} [cochange {c}x]\n")),
        }
    }
    Ok(out.trim_end().to_string())
}

fn collect_depth_neighbors<'a>(
    adj: &'a BTreeMap<String, Vec<String>>,
    start: &str,
    max_depth: usize,
    limit: usize,
) -> Vec<(usize, &'a str)> {
    let mut out = Vec::new();
    let mut visited: HashSet<&str> = HashSet::new();
    visited.insert(start);
    let mut queue: VecDeque<(&str, usize)> = VecDeque::new();
    queue.push_back((start, 0));

    while let Some((cur, d)) = queue.pop_front() {
        if d >= max_depth || out.len() >= limit {
            break;
        }
        if let Some(nexts) = adj.get(cur) {
            for next in nexts {
                if visited.insert(next.as_str()) {
                    out.push((d + 1, next.as_str()));
                    if out.len() >= limit {
                        break;
                    }
                    if d + 1 < max_depth {
                        queue.push_back((next.as_str(), d + 1));
                    }
                }
            }
        }
    }
    out
}

fn query_neighbors(
    graph: &CodeGraph,
    root: &Path,
    file_raw: &str,
    depth: usize,
    limit: usize,
    include_cochange: bool,
) -> Result<String, String> {
    let target = resolve_node(graph, root, file_raw)?;
    let outs = collect_depth_neighbors(&graph.imports, &target, depth, limit);
    let ins = collect_depth_neighbors(&graph.imported_by, &target, depth, limit);
    let co: Vec<(&str, usize)> = if include_cochange {
        graph
            .cochanges
            .get(&target)
            .map(|v| {
                v.iter()
                    .take(limit)
                    .map(|(p, c)| (p.as_str(), *c))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let mut out = format!(
        "# fs_graph neighbors `{target}` (depth={depth}, out={}, in={}, cochange={})\n",
        outs.len(),
        ins.len(),
        co.len()
    );
    if !outs.is_empty() {
        out.push_str("[Imports ->]\n");
        for (d, n) in outs {
            if depth > 1 {
                out.push_str(&format!("  d{d} {n}\n"));
            } else {
                out.push_str(&format!("  {n}\n"));
            }
        }
    }
    if !ins.is_empty() {
        out.push_str("[Imported by <-]\n");
        for (d, n) in ins {
            if depth > 1 {
                out.push_str(&format!("  d{d} {n}\n"));
            } else {
                out.push_str(&format!("  {n}\n"));
            }
        }
    }
    if !co.is_empty() {
        out.push_str("[Co-changes ~]\n");
        for (peer, count) in co {
            out.push_str(&format!("  {peer} ({count}x)\n"));
        }
    }
    if out.lines().count() == 1 {
        out.push_str("(isolated node: no resolved imports or co-changes)");
    }
    Ok(out.trim_end().to_string())
}

/// Ejecuta una consulta estructurada sobre el grafo de código (`hubs`, `path` o `neighbors`).
#[allow(clippy::too_many_arguments)]
pub fn graph_query(
    root: &Path,
    action: &str,
    file: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
    depth: usize,
    limit: usize,
    include_cochange: bool,
) -> Result<String, String> {
    if !root.is_dir() {
        return Err(format!("Directory not found: {}", root.display()));
    }
    // Reject pathological root paths with parent traversal components.
    if root.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Invalid root path.".into());
    }
    let graph = load_or_build_graph(root);
    let act = action.trim().to_ascii_lowercase();
    let lim = limit.clamp(1, 50);
    let dep = depth.clamp(1, 2);

    match act.as_str() {
        "" | "hubs" | "god_nodes" => Ok(query_hubs(&graph, lim, include_cochange)),
        "path" | "shortest_path" => {
            let f = from
                .or(file)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Missing `from` for `fs_graph(action:\"path\")`.".to_string())?;
            let t = to
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Missing `to` for `fs_graph(action:\"path\")`.".to_string())?;
            query_path(&graph, root, f, t, include_cochange)
        }
        "neighbors" | "deps" | "neighborhood" => {
            let f = file
                .or(from)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    "Missing `file` for `fs_graph(action:\"neighbors\")`.".to_string()
                })?;
            query_neighbors(&graph, root, f, dep, lim, include_cochange)
        }
        other => Err(format!(
            "Unsupported `fs_graph` action `{other}`. Use `hubs`, `path`, or `neighbors`."
        )),
    }
}
