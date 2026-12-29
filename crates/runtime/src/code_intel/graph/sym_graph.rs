//! Grafo de llamadas/referencias a nivel de símbolo en Rust puro (`$0`) con resolución guiada
//! por imports reales (`CodeGraph`) y caché LRU + disco en el directorio de usuario.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use super::super::repomap::user_cache_root;
use super::super::symbols::{fnv1a64, symbol_ranges_for_file};
use super::sym_extract::{extract_body_idents, extract_symbol_name};
use super::{CodeGraph, parent_rel};

const SYM_GRAPH_CACHE_VERSION: &str = "v1";
const MAX_MEMORY_CACHED_SYM_GRAPHS: usize = 4;
const MAX_EDGES_PER_SYMBOL: usize = 48;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct SymNode {
    pub name: String,
    pub file: String,
    pub start_line: usize,
    pub end_line: usize,
    pub signature: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct SymbolGraph {
    pub key: String,
    pub nodes: Vec<SymNode>,
    pub by_name: BTreeMap<String, Vec<usize>>,
    pub calls: Vec<Vec<usize>>,
    pub called_by: Vec<Vec<usize>>,
}

fn sym_graph_cache_path(root: &Path) -> Option<PathBuf> {
    let canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let hash = fnv1a64(canon.to_string_lossy().as_bytes());
    Some(user_cache_root()?.join(format!("sym_graph_{hash:016x}.json")))
}

fn resolve_targets(
    caller_id: usize,
    caller_file: &str,
    caller_dir: &str,
    imported_files: &HashSet<&str>,
    ident: &str,
    candidates: &[usize],
    nodes: &[SymNode],
) -> Vec<usize> {
    let same_file: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|&id| id != caller_id && nodes[id].file == caller_file)
        .collect();
    if !same_file.is_empty() {
        return same_file;
    }

    let scoped: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|&id| {
            id != caller_id
                && (imported_files.contains(nodes[id].file.as_str())
                    || parent_rel(&nodes[id].file) == caller_dir)
        })
        .collect();
    if !scoped.is_empty() {
        return scoped;
    }

    let non_self: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|&id| id != caller_id)
        .collect();
    if non_self.len() == 1 || (non_self.len() <= 3 && ident.len() >= 5) {
        return non_self;
    }
    Vec::new()
}

fn build_symbol_graph(root: &Path, code_graph: &CodeGraph, key: String) -> SymbolGraph {
    let mut nodes: Vec<SymNode> = Vec::new();
    let mut by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut raw_refs: Vec<HashSet<String>> = Vec::new();

    for rel in &code_graph.nodes {
        let full = root.join(rel);
        let Ok(src) = std::fs::read_to_string(&full) else {
            continue;
        };
        let spans = symbol_ranges_for_file(&full, &src);
        if spans.is_empty() {
            continue;
        }
        let ext = full
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_hash = matches!(ext.as_str(), "py" | "pyi");
        let is_lua = matches!(ext.as_str(), "lua" | "luau");
        let lines: Vec<&str> = src.lines().collect();

        for span in spans {
            let Some(name) = extract_symbol_name(&span.signature) else {
                continue;
            };
            let id = nodes.len();
            let idents = extract_body_idents(&lines, span.start_line, span.end_line, is_hash, is_lua);
            by_name.entry(name.clone()).or_default().push(id);
            nodes.push(SymNode {
                name,
                file: rel.clone(),
                start_line: span.start_line,
                end_line: span.end_line,
                signature: span.signature,
            });
            raw_refs.push(idents);
        }
    }

    let n = nodes.len();
    let mut calls: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut called_by_sets: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];

    for caller_id in 0..n {
        let caller_file = nodes[caller_id].file.as_str();
        let caller_dir = parent_rel(caller_file);
        let imported: HashSet<&str> = code_graph
            .imports
            .get(caller_file)
            .map(|v| v.iter().map(String::as_str).collect())
            .unwrap_or_default();

        let mut targets = BTreeSet::new();
        let caller_name = nodes[caller_id].name.as_str();
        for ident in &raw_refs[caller_id] {
            // Never jump from a symbol's own declared/recursive name to an unrelated homonym.
            if ident == caller_name {
                continue;
            }
            let Some(cands) = by_name.get(ident) else {
                continue;
            };
            for dst in resolve_targets(
                caller_id,
                caller_file,
                caller_dir,
                &imported,
                ident,
                cands,
                &nodes,
            ) {
                targets.insert(dst);
            }
        }
        let edge_list: Vec<usize> = targets.into_iter().take(MAX_EDGES_PER_SYMBOL).collect();
        for &dst in &edge_list {
            called_by_sets[dst].insert(caller_id);
        }
        calls[caller_id] = edge_list;
    }

    let called_by: Vec<Vec<usize>> = called_by_sets
        .into_iter()
        .map(|s| s.into_iter().collect())
        .collect();

    SymbolGraph {
        key,
        nodes,
        by_name,
        calls,
        called_by,
    }
}

pub(super) fn load_or_build_symbol_graph(root: &Path, code_graph: &CodeGraph) -> Arc<SymbolGraph> {
    static MEM_CACHE: OnceLock<Mutex<HashMap<PathBuf, (u64, Arc<SymbolGraph>)>>> = OnceLock::new();
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    let canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let key = format!("{SYM_GRAPH_CACHE_VERSION}:{}", code_graph.key);
    if code_graph.key.ends_with(":nogit") {
        return Arc::new(build_symbol_graph(&canon, code_graph, key));
    }

    let mem = MEM_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = mem.lock()
        && let Some((seq, existing)) = guard.get_mut(&canon)
        && existing.key == key
    {
        *seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return Arc::clone(existing);
    }

    let cache_path = sym_graph_cache_path(&canon);
    if let Some(ref path) = cache_path
        && let Ok(raw) = std::fs::read_to_string(path)
        && let Ok(parsed) = serde_json::from_str::<SymbolGraph>(&raw)
        && parsed.key == key
    {
        let arc = Arc::new(parsed);
        insert_mem_cache(mem, &SEQ, canon, Arc::clone(&arc));
        return arc;
    }

    let built = Arc::new(build_symbol_graph(&canon, code_graph, key));
    if let Some(ref path) = cache_path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(serialized) = serde_json::to_string(&*built) {
            let _ = std::fs::write(path, serialized);
        }
    }
    insert_mem_cache(mem, &SEQ, canon, Arc::clone(&built));
    built
}

fn insert_mem_cache(
    mem: &Mutex<HashMap<PathBuf, (u64, Arc<SymbolGraph>)>>,
    seq_ctr: &std::sync::atomic::AtomicU64,
    canon: PathBuf,
    arc: Arc<SymbolGraph>,
) {
    if let Ok(mut guard) = mem.lock() {
        let seq = seq_ctr.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        guard.insert(canon.clone(), (seq, arc));
        while guard.len() > MAX_MEMORY_CACHED_SYM_GRAPHS {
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
}
