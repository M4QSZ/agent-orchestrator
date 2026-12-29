//! Búsqueda paralela multi-consulta de contexto rápido (`fs_fast_context`) a cero tokens.

use super::*;

fn extract_fast_context_query(v: &Value) -> Option<&str> {
    if let Some(s) = v.as_str() {
        return Some(s);
    }
    if let Some(obj) = v.as_object() {
        for key in ["query", "pattern", "symbol", "text", "q"] {
            if let Some(s) = obj.get(key).and_then(Value::as_str) {
                return Some(s);
            }
        }
    }
    None
}

pub(super) fn handle_fs_fast_context(args: &Value) -> Value {
    let mut queries: Vec<String> = ["queries", "symbols", "patterns", "terms"]
        .iter()
        .find_map(|key| args.get(*key).and_then(Value::as_array))
        .map(|arr| {
            arr.iter()
                .filter_map(extract_fast_context_query)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .take(16)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if queries.is_empty() {
        for key in ["queries", "query", "pattern", "symbol", "symbols"] {
            if let Some(single) = args.get(key).and_then(extract_fast_context_query) {
                let trimmed = single.trim();
                if !trimmed.is_empty() {
                    queries.push(trimmed.to_string());
                    break;
                }
            }
        }
    }
    if queries.is_empty() {
        return err_text(
            "Missing non-empty `queries` array for `fs_fast_context` (expected e.g. `queries: [\"fn_name\", \"MyStruct\"]`).".into(),
        );
    }
    let root = resolve_fs_path(args.get("path").and_then(Value::as_str));
    if !root.exists() {
        return err_text(format!("Path does not exist: `{}`", root.display()));
    }
    let exts: Vec<String> = args
        .get("extensions")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let max_matches = args
        .get("max_matches")
        .and_then(Value::as_u64)
        .unwrap_or(32)
        .clamp(4, 80) as usize;
    let with_skeleton = args
        .get("with_skeleton")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    // Collect candidate files once so worker threads read each file at most once.
    let mut files = Vec::<std::path::PathBuf>::new();
    collect_fast_context_files(&root, 0, &exts, &mut files);

    let lowered_queries: Vec<(String, String)> = queries
        .iter()
        .map(|q| (q.clone(), q.to_ascii_lowercase()))
        .collect();
    let n_workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(files.len().max(1));
    let chunk_size = files.len().div_ceil(n_workers).max(1);

    let per_chunk: Vec<Vec<(String, usize, String, String)>> = std::thread::scope(|s| {
        let handles: Vec<_> = files
            .chunks(chunk_size)
            .map(|chunk| {
                let q_ref = &lowered_queries;
                let root_ref = &root;
                s.spawn(move || {
                    let mut hits = Vec::new();
                    for f in chunk {
                        if hits.len() >= max_matches {
                            break;
                        }
                        let Ok(content) = std::fs::read_to_string(f) else {
                            continue;
                        };
                        let rel = f
                            .strip_prefix(root_ref)
                            .unwrap_or(f)
                            .to_string_lossy()
                            .replace('\\', "/");
                        for (idx, line) in content.lines().enumerate() {
                            let line_low = line.to_ascii_lowercase();
                            for (orig_q, q_low) in q_ref {
                                if line_low.contains(q_low.as_str()) {
                                    let snip: String = line.trim().chars().take(96).collect();
                                    hits.push((rel.clone(), idx + 1, orig_q.clone(), snip));
                                    break;
                                }
                            }
                            if hits.len() >= max_matches {
                                break;
                            }
                        }
                    }
                    hits
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });

    let mut seen = std::collections::HashSet::<(String, usize)>::new();
    let mut file_hits = BTreeMap::<String, usize>::new();
    let mut rows = Vec::<Vec<String>>::new();
    for batch in per_chunk {
        for (rel, lno, q, snip) in batch {
            if rows.len() >= max_matches {
                break;
            }
            if seen.insert((rel.clone(), lno)) {
                *file_hits.entry(rel.clone()).or_insert(0) += 1;
                rows.push(vec![rel, lno.to_string(), q, snip]);
            }
        }
    }

    // Rank top files & warm PASTE speculative skeleton cache in background (#33).
    let mut top_files: Vec<(String, usize)> = file_hits.into_iter().collect();
    top_files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let warm_paths: Vec<std::path::PathBuf> = top_files
        .iter()
        .take(5)
        .map(|(rel, _)| root.join(rel))
        .collect();
    crate::speculative_cache::prefetch_skeletons(warm_paths.clone());

    let table = crate::toon::encode_table("fast_context", &["file", "line", "query", "snippet"], &rows);
    let mut out = format!(
        "# fs_fast_context ({} queries, {} hits across {} files)\n{table}",
        queries.len(),
        rows.len(),
        top_files.len()
    );
    if with_skeleton {
        for (rel, _) in top_files.iter().take(3) {
            let full = root.join(rel);
            if let Ok(src) = std::fs::read_to_string(&full) {
                let skel = crate::code_intel::extract_skeleton(&full, &src, false, Some(24));
                if !skel.trim().is_empty() {
                    out.push_str(&format!("\n\n## skeleton `{rel}`\n{skel}"));
                }
            }
        }
    }
    ok_text(out)
}

pub(super) fn collect_fast_context_files(
    dir: &std::path::Path,
    depth: usize,
    exts: &[String],
    out: &mut Vec<std::path::PathBuf>,
) {
    if depth > 6 || out.len() >= 1_500 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if out.len() >= 1_500 {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(
            name.as_str(),
            ".git"
                | "target"
                | "node_modules"
                | "__pycache__"
                | ".venv"
                | "dist"
                | "build"
                | ".cockpit"
                | ".cockpit-worktrees"
        ) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            if path.join(".git").is_dir() {
                continue;
            }
            collect_fast_context_files(&path, depth + 1, exts, out);
        } else if path.is_file() && !crate::hooks::is_sensitive_path(&path) {
            if exts.is_empty() && should_skip_fs_search_file(&path) {
                continue;
            }
            let size = entry.metadata().map_or(0, |m| m.len());
            if size == 0 || size > 450_000 {
                continue;
            }
            if !exts.is_empty() {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !exts.iter().any(|allowed| allowed == &ext) {
                    continue;
                }
            }
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_symbols_alias_for_queries() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.rs");
        std::fs::write(&file, "pub fn unique_kitsu_marker() -> usize { 42 }\n").unwrap();
        let res = handle_fs_fast_context(&json!({
            "path": dir.path().to_string_lossy(),
            "symbols": ["unique_kitsu_marker"]
        }));
        assert_ne!(res.get("isError").and_then(Value::as_bool), Some(true));
        let text = res["content"][0]["text"].as_str().unwrap_or("");
        assert!(text.contains("unique_kitsu_marker"), "unexpected output: {text}");
    }

    #[test]
    fn skips_nested_standalone_git_repos_so_parent_files_are_not_starved() {
        let dir = tempfile::tempdir().unwrap();
        let nested_repo = dir.path().join("AAA_nested_repo");
        std::fs::create_dir_all(nested_repo.join(".git")).unwrap();
        std::fs::write(nested_repo.join("inner.rs"), "pub fn parent_target_sym() {}\n").unwrap();
        std::fs::write(dir.path().join("zzz_parent.rs"), "pub fn parent_target_sym() {}\n").unwrap();

        let res = handle_fs_fast_context(&json!({
            "path": dir.path().to_string_lossy(),
            "queries": ["parent_target_sym"]
        }));
        let text = res["content"][0]["text"].as_str().unwrap_or("");
        assert!(text.contains("zzz_parent.rs"), "parent file missing: {text}");
        assert!(!text.contains("AAA_nested_repo"), "nested git repo should be skipped: {text}");
    }
}

