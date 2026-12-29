//! Camino de llamadas más corto entre 2 símbolos (`fs_graph(action:"call_path")`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Component, Path};

use super::load_or_build_graph;
use super::sym_explore::resolve_sym_candidates;
use super::sym_graph::{SymbolGraph, load_or_build_symbol_graph};

#[derive(Clone, Copy)]
enum CallEdge {
    Calls,
    CalledBy,
}

fn bfs_call_path(
    sg: &SymbolGraph,
    starts: &[usize],
    goals: &HashSet<usize>,
    allow_reverse: bool,
) -> Option<Vec<(usize, CallEdge, usize)>> {
    let mut visited: HashSet<usize> = HashSet::new();
    let mut parent: HashMap<usize, (usize, CallEdge)> = HashMap::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    for &s in starts {
        if goals.contains(&s) {
            return Some(Vec::new());
        }
        if visited.insert(s) {
            queue.push_back(s);
        }
    }

    while let Some(cur) = queue.pop_front() {
        for &next in &sg.calls[cur] {
            if visited.insert(next) {
                parent.insert(next, (cur, CallEdge::Calls));
                if goals.contains(&next) {
                    return Some(reconstruct_call_path(next, &parent));
                }
                queue.push_back(next);
            }
        }
        if allow_reverse {
            for &next in &sg.called_by[cur] {
                if visited.insert(next) {
                    parent.insert(next, (cur, CallEdge::CalledBy));
                    if goals.contains(&next) {
                        return Some(reconstruct_call_path(next, &parent));
                    }
                    queue.push_back(next);
                }
            }
        }
    }
    None
}

fn reconstruct_call_path(
    goal: usize,
    parent: &HashMap<usize, (usize, CallEdge)>,
) -> Vec<(usize, CallEdge, usize)> {
    let mut hops = Vec::new();
    let mut cur = goal;
    while let Some(&(prev, edge)) = parent.get(&cur) {
        hops.push((prev, edge, cur));
        cur = prev;
    }
    hops.reverse();
    hops
}

/// Busca el camino de llamadas más corto entre `from` y `to` en el grafo de símbolos.
pub fn graph_call_path(
    root: &Path,
    from: &str,
    to: &str,
    file_hint: Option<&str>,
) -> Result<String, String> {
    if !root.is_dir() {
        return Err(format!("Directory not found: {}", root.display()));
    }
    if root.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Invalid root path.".into());
    }
    let code_graph = load_or_build_graph(root);
    let sym_graph = load_or_build_symbol_graph(root, &code_graph);
    let starts = resolve_sym_candidates(&sym_graph, from, file_hint)?;
    let ends = resolve_sym_candidates(&sym_graph, to, None)?;
    let goal_set: HashSet<usize> = ends.iter().copied().collect();

    let (mode, hops) = if let Some(h) = bfs_call_path(&sym_graph, &starts, &goal_set, false) {
        ("directed calls", h)
    } else if let Some(h) = bfs_call_path(&sym_graph, &starts, &goal_set, true) {
        ("undirected call graph", h)
    } else {
        return Ok(format!(
            "# fs_graph call_path: no call connection found between `{from}` and `{to}`."
        ));
    };

    if hops.is_empty() {
        let n = &sym_graph.nodes[starts[0]];
        return Ok(format!(
            "# fs_graph call_path (0 hops)\n  {} ({}:L{})",
            n.name, n.file, n.start_line
        ));
    }

    let mut out = format!("# fs_graph call_path ({} hops, {mode})\n", hops.len());
    for (src, edge, dst) in hops {
        let a = &sym_graph.nodes[src];
        let b = &sym_graph.nodes[dst];
        match edge {
            CallEdge::Calls => out.push_str(&format!(
                "  {} ({}:L{}) -> {} ({}:L{}) [calls]\n",
                a.name, a.file, a.start_line, b.name, b.file, b.start_line
            )),
            CallEdge::CalledBy => out.push_str(&format!(
                "  {} ({}:L{}) <- {} ({}:L{}) [called_by]\n",
                a.name, a.file, a.start_line, b.name, b.file, b.start_line
            )),
        }
    }
    Ok(out.trim_end().to_string())
}
