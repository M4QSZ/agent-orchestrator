use super::*;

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

pub(super) fn extract_js_ts_imports(rel: &str, content: &str, file_set: &HashSet<&str>) -> Vec<String> {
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

pub(super) fn extract_python_imports(rel: &str, content: &str, file_set: &HashSet<&str>) -> Vec<String> {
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

pub(super) fn extract_go_imports(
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

pub(super) fn extract_c_cpp_includes(rel: &str, content: &str, file_set: &HashSet<&str>) -> Vec<String> {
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

pub(super) fn extract_jvm_imports(rel: &str, content: &str, suffix_map: &HashMap<String, Vec<String>>) -> Vec<String> {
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

pub(super) fn extract_lua_imports(rel: &str, content: &str, file_set: &HashSet<&str>) -> Vec<String> {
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
