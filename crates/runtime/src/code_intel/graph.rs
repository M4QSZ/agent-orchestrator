//! Grafo de código ligero en Rust puro (`$0`, multiplataforma Windows/macOS/Linux):
//! resolución real de imports/módulos (Rust, TS/JS, Python, Go, Kotlin/Java, C/C++, Luau)
//! + aristas `cochange` desde Git, persistido en caché de usuario (nunca ensucia el repo).
//!
//! Expone 5 consultas compactas de alto ROI para `fs_graph`:
//! - `hubs`: archivos columna vertebral por fan-in/fan-out real + co-cambios.
//! - `path(from, to)`: camino estructural más corto entre 2 archivos/módulos.
//! - `neighbors(file, depth: 1..=2)`: dependencias salientes, entrantes y co-cambios.
//! - `explore(symbol, depth: 1..=2)`: paquete único (definición + fuente + calls + callers + grafo).
//! - `call_path(from, to)`: cadena de llamadas más corta entre 2 símbolos.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use super::repomap::{
    dirty_workspace_paths, git_short_output, read_git_head_fast, user_cache_root,
    workspace_cache_key_with_head,
};
use super::symbols::fnv1a64;

mod imports;
mod queries;
mod rust_imports;
mod sym_call_path;
mod sym_explore;
mod sym_extract;
mod sym_graph;
#[cfg(test)]
mod sym_tests;

use imports::{
    extract_c_cpp_includes,
    extract_go_imports,
    extract_js_ts_imports,
    extract_jvm_imports,
    extract_lua_imports,
    extract_python_imports,
};
pub use queries::graph_query;
use rust_imports::extract_rust_imports;
pub use sym_call_path::graph_call_path;
pub use sym_explore::graph_explore;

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
    let Some(head) = read_git_head_fast(&canon) else {
        // Non-git workspaces skip persistent cache so newly edited files are never stale.
        return Arc::new(build_code_graph(&canon, format!("{GRAPH_CACHE_VERSION}:nogit")));
    };
    let dirty = dirty_workspace_paths(&canon);
    let raw_key = workspace_cache_key_with_head(&canon, Some(head.as_str()), &dirty);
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
