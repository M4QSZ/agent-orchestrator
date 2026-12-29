//! Consulta de contexto único (`fs_graph(action:"explore")`): devuelve definición, cuerpo
//! acotado, `Calls ->`, `Called by <-`, vecinos del archivo y hint de tests en 1 sola llamada.

use std::collections::{HashSet, VecDeque};
use std::path::{Component, Path};

use super::super::blast::impacted_tests_hint;
use super::sym_graph::{SymNode, SymbolGraph, load_or_build_symbol_graph};
use super::{load_or_build_graph, normalize_rel};

pub(super) fn is_test_rel(rel: &str) -> bool {
    let low = rel.to_ascii_lowercase();
    low.ends_with("/tests.rs")
        || low == "tests.rs"
        || low.contains("/tests/")
        || low.contains("_test.")
        || low.contains(".test.")
        || low.contains(".spec.")
}

fn split_qualified(raw: &str, file_hint: Option<&str>) -> (String, Option<String>, Option<String>) {
    let trimmed = raw.trim();
    if let Some((lhs, rhs)) = trimmed.rsplit_once("::") {
        let lhs = lhs.trim();
        let rhs = rhs.trim();
        if !rhs.is_empty() && (lhs.contains('/') || lhs.contains('\\') || lhs.contains('.')) {
            return (rhs.to_string(), Some(lhs.to_string()), None);
        }
        if !rhs.is_empty() && !lhs.is_empty() {
            return (rhs.to_string(), file_hint.map(str::to_string), Some(lhs.to_string()));
        }
    }
    (trimmed.to_string(), file_hint.map(str::to_string), None)
}

pub(super) fn resolve_sym_candidates(
    sg: &SymbolGraph,
    raw: &str,
    file_hint: Option<&str>,
) -> Result<Vec<usize>, String> {
    let (sym, f_hint, qualifier) = split_qualified(raw, file_hint);
    if sym.is_empty() {
        return Err("Missing `symbol` for symbol graph query.".into());
    }
    let mut ids: Vec<usize> = sg.by_name.get(&sym).cloned().unwrap_or_default();
    if ids.is_empty() {
        let low = sym.to_ascii_lowercase();
        for (name, list) in &sg.by_name {
            if name.to_ascii_lowercase() == low {
                ids.extend(list.iter().copied());
            }
        }
    }
    if ids.is_empty() {
        return Err(format!(
            "Symbol `{raw}` not found in symbol graph ({} indexed symbols).",
            sg.nodes.len()
        ));
    }
    if let Some(fh) = f_hint.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let norm = normalize_rel(fh).to_ascii_lowercase();
        let filtered: Vec<usize> = ids
            .iter()
            .copied()
            .filter(|&id| {
                let fl = sg.nodes[id].file.to_ascii_lowercase();
                fl == norm || fl.ends_with(&format!("/{norm}")) || fl.contains(&norm)
            })
            .collect();
        if !filtered.is_empty() {
            ids = filtered;
        }
    }
    if let Some(ref qual) = qualifier {
        let ql = qual.to_ascii_lowercase();
        let filtered: Vec<usize> = ids
            .iter()
            .copied()
            .filter(|&id| {
                sg.nodes[id].file.to_ascii_lowercase().contains(&ql)
                    || sg.nodes[id].signature.to_ascii_lowercase().contains(&ql)
            })
            .collect();
        if !filtered.is_empty() {
            ids = filtered;
        }
    }
    ids.sort_by(|&a, &b| {
        let na = &sg.nodes[a];
        let nb = &sg.nodes[b];
        is_test_rel(&na.file)
            .cmp(&is_test_rel(&nb.file))
            .then_with(|| {
                let da = sg.called_by[a].len() + sg.calls[a].len();
                let db = sg.called_by[b].len() + sg.calls[b].len();
                db.cmp(&da)
            })
            .then_with(|| na.file.cmp(&nb.file))
            .then_with(|| na.start_line.cmp(&nb.start_line))
    });
    ids.dedup();
    Ok(ids)
}

fn bfs_sym_neighbors(
    adj: &[Vec<usize>],
    start: usize,
    max_depth: usize,
    limit: usize,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut visited = HashSet::from([start]);
    let mut queue = VecDeque::from([(start, 0usize)]);
    while let Some((cur, d)) = queue.pop_front() {
        if d >= max_depth || out.len() >= limit {
            break;
        }
        for &next in &adj[cur] {
            if visited.insert(next) {
                out.push((d + 1, next));
                if out.len() >= limit {
                    break;
                }
                if d + 1 < max_depth {
                    queue.push_back((next, d + 1));
                }
            }
        }
    }
    out
}

fn format_sym_row(depth: usize, show_depth: bool, node: &SymNode) -> String {
    let short_sig: String = node.signature.chars().take(68).collect();
    let prefix = if show_depth { format!("d{depth} ") } else { String::new() };
    format!("  {prefix}{}  {}:L{}-L{}  {short_sig}\n", node.name, node.file, node.start_line, node.end_line)
}

/// Paquete de contexto único estilo `spannercg_explore` (1 llamada, `$0`, Rust puro).
#[allow(clippy::too_many_arguments)]
pub fn graph_explore(
    root: &Path,
    symbol: &str,
    file: Option<&str>,
    depth: usize,
    limit: usize,
    max_lines: usize,
    include_cochange: bool,
) -> Result<String, String> {
    if !root.is_dir() {
        return Err(format!("Directory not found: {}", root.display()));
    }
    if root.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Invalid root path.".into());
    }
    let code_graph = load_or_build_graph(root);
    let sym_graph = load_or_build_symbol_graph(root, &code_graph);
    let cands = resolve_sym_candidates(&sym_graph, symbol, file)?;
    let primary_id = cands[0];
    let primary = &sym_graph.nodes[primary_id];
    let dep = depth.clamp(1, 2);
    let lim = limit.clamp(1, 40);
    let src_cap = max_lines.min(160);

    let callees = bfs_sym_neighbors(&sym_graph.calls, primary_id, dep, lim);
    let callers = bfs_sym_neighbors(&sym_graph.called_by, primary_id, dep, lim);

    let mut out = format!(
        "# fs_graph explore `{}` -> {}:L{}-L{} ({} def, {} calls, {} callers)\n",
        primary.name,
        primary.file,
        primary.start_line,
        primary.end_line,
        cands.len(),
        callees.len(),
        callers.len()
    );
    if cands.len() > 1 {
        out.push_str("[Other definitions]\n");
        for &id in cands.iter().skip(1).take(5) {
            let n = &sym_graph.nodes[id];
            out.push_str(&format!("  {}:L{}-L{}  {}\n", n.file, n.start_line, n.end_line, n.signature));
        }
    }

    let primary_full = root.join(&primary.file);
    let mut avoided_bytes = primary_full.metadata().map_or(0, |m| m.len() as usize);
    if src_cap > 0
        && let Ok(text) = std::fs::read_to_string(&primary_full)
    {
        let lines: Vec<&str> = text.lines().collect();
        let s = primary.start_line.saturating_sub(1).min(lines.len());
        let e = primary.end_line.min(lines.len());
        if s < e {
            let span_len = e - s;
            let show = span_len.min(src_cap);
            out.push_str(&format!("[Source {}:L{}-L{}]\n", primary.file, primary.start_line, primary.start_line + show - 1));
            for (offset, line) in lines[s..s + show].iter().enumerate() {
                out.push_str(&format!("{}| {line}\n", primary.start_line + offset));
            }
            if span_len > show {
                out.push_str(&format!("... (+{} lines; use fs_read_range)\n", span_len - show));
            }
        }
    }

    if !callees.is_empty() {
        out.push_str("[Calls ->]\n");
        for &(d, id) in &callees {
            out.push_str(&format_sym_row(d, dep > 1, &sym_graph.nodes[id]));
        }
    }
    if !callers.is_empty() {
        out.push_str("[Called by <-]\n");
        for &(d, id) in &callers {
            out.push_str(&format_sym_row(d, dep > 1, &sym_graph.nodes[id]));
        }
    }

    let mut peer_files: HashSet<&str> = HashSet::new();
    for &(_, id) in callees.iter().chain(callers.iter()).take(10) {
        let f = sym_graph.nodes[id].file.as_str();
        if f != primary.file && peer_files.insert(f) {
            avoided_bytes = avoided_bytes
                .saturating_add(root.join(f).metadata().map_or(0, |m| m.len() as usize));
        }
    }

    let mut file_bits = Vec::new();
    if let Some(imps) = code_graph.imports.get(&primary.file)
        && !imps.is_empty()
    {
        let preview: Vec<&str> = imps.iter().take(5).map(String::as_str).collect();
        file_bits.push(format!("imports({})={}", imps.len(), preview.join(", ")));
    }
    if let Some(deps) = code_graph.imported_by.get(&primary.file)
        && !deps.is_empty()
    {
        let preview: Vec<&str> = deps.iter().take(5).map(String::as_str).collect();
        file_bits.push(format!("imported_by({})={}", deps.len(), preview.join(", ")));
    }
    if include_cochange
        && let Some(co) = code_graph.cochanges.get(&primary.file)
        && !co.is_empty()
    {
        let preview: Vec<String> = co.iter().take(4).map(|(p, c)| format!("{p}({c}x)")).collect();
        file_bits.push(format!("cochange={}", preview.join(", ")));
    }
    if let Some(hint) = impacted_tests_hint(root, &primary_full) {
        file_bits.push(format!("test=`{hint}`"));
    }
    if !file_bits.is_empty() {
        out.push_str("[File graph]\n  ");
        out.push_str(&file_bits.join(" | "));
        out.push('\n');
    }

    let trimmed = out.trim_end().to_string();
    if avoided_bytes > trimmed.len() {
        crate::telemetry::record_token_saving("fs_explore", avoided_bytes, trimmed.len(), &primary.file);
    }
    Ok(trimmed)
}
