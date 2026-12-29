use super::*;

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
            "Unsupported `fs_graph` action `{other}`. Use `hubs`, `path`, `neighbors`, `explore`, or `call_path`."
        )),
    }
}
