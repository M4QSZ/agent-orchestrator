use super::*;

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

pub(super) fn extract_rust_imports(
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
