//! Exact Installed Docs Grounding (`docs_lookup`, 0 LLM tokens).
//!
//! Resolves the exact installed version of a crate/package from `Cargo.lock` or `package.json`,
//! then extracts matching public API signatures and doc comments directly from local registry
//! sources (`~/.cargo/registry/src`, `node_modules/**/*.d.ts`) or `.cockpit/llms/<pkg>.txt`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocsHit {
    pub file: String,
    pub line: usize,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocsLookupResult {
    pub package: String,
    pub version: Option<String>,
    pub source_root: String,
    pub hits: Vec<DocsHit>,
}

/// Parses the exact version of `pkg` from a Cargo.lock string.
pub fn parse_cargo_lock_version(lock_text: &str, pkg: &str) -> Option<String> {
    let target = pkg.trim();
    let mut in_pkg = false;
    let mut matched = false;
    for line in lock_text.lines() {
        let t = line.trim();
        if t == "[[package]]" {
            in_pkg = true;
            matched = false;
            continue;
        }
        if !in_pkg {
            continue;
        }
        if let Some(rest) = t.strip_prefix("name = ") {
            let name = rest.trim_matches('"');
            matched = name.eq_ignore_ascii_case(target)
                || name.replace('-', "_").eq_ignore_ascii_case(&target.replace('-', "_"));
        } else if matched && let Some(rest) = t.strip_prefix("version = ") {
            return Some(rest.trim_matches('"').to_string());
        }
    }
    None
}

/// Parses a package version from `package.json` (`dependencies` or `devDependencies`).
pub fn parse_package_json_version(pkg_json: &str, pkg: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(pkg_json).ok()?;
    for section in ["dependencies", "devDependencies", "peerDependencies"] {
        if let Some(ver) = v.get(section).and_then(|s| s.get(pkg)).and_then(|s| s.as_str()) {
            return Some(ver.to_string());
        }
    }
    None
}

fn cargo_registry_src_dir() -> Option<PathBuf> {
    if let Ok(ch) = std::env::var("CARGO_HOME") {
        let p = PathBuf::from(ch).join("registry").join("src");
        if p.is_dir() {
            return Some(p);
        }
    }
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()?;
    let p = PathBuf::from(home).join(".cargo").join("registry").join("src");
    p.is_dir().then_some(p)
}

fn find_cargo_crate_dir(pkg: &str, version: Option<&str>) -> Option<PathBuf> {
    let reg = cargo_registry_src_dir()?;
    let norm_pkg = pkg.trim().to_ascii_lowercase();
    let exact_prefix = version.map(|v| format!("{norm_pkg}-{v}"));
    let mut best: Option<PathBuf> = None;

    for index_entry in std::fs::read_dir(reg).ok()?.flatten() {
        let idx_path = index_entry.path();
        if !idx_path.is_dir() {
            continue;
        }
        for crate_entry in std::fs::read_dir(&idx_path).ok().into_iter().flatten().flatten() {
            let name = crate_entry.file_name().to_string_lossy().to_ascii_lowercase();
            if let Some(ref ep) = exact_prefix
                && name == *ep
            {
                return Some(crate_entry.path());
            }
            if name.starts_with(&format!("{norm_pkg}-")) {
                best = Some(crate_entry.path());
            }
        }
    }
    best
}

fn collect_doc_files(dir: &Path, depth: usize, exts: &[&str], out: &mut Vec<PathBuf>) {
    if depth > 5 || out.len() >= 400 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if out.len() >= 400 {
            break;
        }
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if matches!(name.as_str(), "tests" | "examples" | "benches" | "node_modules" | "target") {
                continue;
            }
            collect_doc_files(&path, depth + 1, exts, out);
        } else if path.is_file() {
            let name_low = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if exts.iter().any(|e| name_low.ends_with(e)) {
                out.push(path);
            }
        }
    }
}

fn search_symbol_in_files(root: &Path, files: &[PathBuf], symbol: &str, max_hits: usize) -> Vec<DocsHit> {
    let needle = symbol.trim().to_ascii_lowercase();
    let mut hits = Vec::new();
    for file in files {
        if hits.len() >= max_hits {
            break;
        }
        let Ok(src) = std::fs::read_to_string(file) else {
            continue;
        };
        if !src.to_ascii_lowercase().contains(&needle) {
            continue;
        }
        let rel = file
            .strip_prefix(root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        let lines: Vec<&str> = src.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if hits.len() >= max_hits {
                break;
            }
            let t = line.trim();
            if t.to_ascii_lowercase().contains(&needle)
                && (t.starts_with("pub ")
                    || t.starts_with("export ")
                    || t.starts_with("fn ")
                    || t.starts_with("struct ")
                    || t.starts_with("enum ")
                    || t.starts_with("trait ")
                    || t.starts_with("interface ")
                    || t.starts_with("type ")
                    || t.starts_with("declare ")
                    || t.starts_with("# ")
                    || t.starts_with("## "))
            {
                let start = i.saturating_sub(2);
                let end = (i + 3).min(lines.len());
                let snippet: String = lines[start..end]
                    .iter()
                    .map(|l| l.trim_end())
                    .collect::<Vec<_>>()
                    .join("\n")
                    .chars()
                    .take(360)
                    .collect();
                hits.push(DocsHit {
                    file: rel.clone(),
                    line: i + 1,
                    snippet,
                });
            }
        }
    }
    hits
}

/// Looks up exact installed API definitions/docs for `pkg` and `symbol` in `project_root`.
pub fn lookup_installed_docs(
    project_root: &Path,
    pkg: &str,
    symbol: &str,
    max_hits: usize,
) -> Result<DocsLookupResult, String> {
    let pkg_clean = pkg.trim();
    let sym_clean = symbol.trim();
    if pkg_clean.is_empty() || sym_clean.is_empty() {
        return Err("Both `package` and `symbol` are required for `cockpit_docs_lookup`.".into());
    }
    let cap = max_hits.clamp(1, 20);

    // 1. Check local `.cockpit/llms/<pkg>.txt` or `<root>/llms.txt` cache first.
    let llms_candidate = project_root
        .join(".cockpit")
        .join("llms")
        .join(format!("{pkg_clean}.txt"));
    if llms_candidate.is_file() {
        let hits = search_symbol_in_files(project_root, &[llms_candidate.clone()], sym_clean, cap);
        if !hits.is_empty() {
            return Ok(DocsLookupResult {
                package: pkg_clean.to_string(),
                version: Some("llms.txt".into()),
                source_root: llms_candidate.to_string_lossy().into_owned(),
                hits,
            });
        }
    }

    // 2. Rust: Cargo.lock exact version -> local ~/.cargo/registry/src/<pkg>-<ver>/src
    let cargo_lock = project_root.join("Cargo.lock");
    let cargo_ver = std::fs::read_to_string(&cargo_lock)
        .ok()
        .and_then(|txt| parse_cargo_lock_version(&txt, pkg_clean));
    if let Some(crate_dir) = find_cargo_crate_dir(pkg_clean, cargo_ver.as_deref()) {
        let src_dir = if crate_dir.join("src").is_dir() {
            crate_dir.join("src")
        } else {
            crate_dir.clone()
        };
        let mut files = Vec::new();
        collect_doc_files(&src_dir, 0, &[".rs"], &mut files);
        let hits = search_symbol_in_files(&crate_dir, &files, sym_clean, cap);
        return Ok(DocsLookupResult {
            package: pkg_clean.to_string(),
            version: cargo_ver,
            source_root: crate_dir.to_string_lossy().into_owned(),
            hits,
        });
    }

    // 3. Node/TS: package.json + node_modules/<pkg>/**/*.d.ts
    let nm_dir = project_root.join("node_modules").join(pkg_clean);
    if nm_dir.is_dir() {
        let pkg_ver = std::fs::read_to_string(project_root.join("package.json"))
            .ok()
            .and_then(|txt| parse_package_json_version(&txt, pkg_clean));
        let mut files = Vec::new();
        collect_doc_files(&nm_dir, 0, &[".d.ts", ".md"], &mut files);
        let hits = search_symbol_in_files(&nm_dir, &files, sym_clean, cap);
        return Ok(DocsLookupResult {
            package: pkg_clean.to_string(),
            version: pkg_ver,
            source_root: nm_dir.to_string_lossy().into_owned(),
            hits,
        });
    }

    Err(format!(
        "No local installed docs/sources found for `{pkg_clean}` in Cargo registry, node_modules, or .cockpit/llms/."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cargo_lock_and_package_json_versions_and_searches_llms_cache() {
        let lock = "[[package]]\nname = \"gpui-ce\"\nversion = \"0.3.0\"\n";
        assert_eq!(parse_cargo_lock_version(lock, "gpui-ce").as_deref(), Some("0.3.0"));
        assert_eq!(parse_cargo_lock_version(lock, "gpui_ce").as_deref(), Some("0.3.0"));

        let pkg = r#"{"dependencies":{"zod":"^3.24.0"}}"#;
        assert_eq!(parse_package_json_version(pkg, "zod").as_deref(), Some("^3.24.0"));

        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join(".cockpit/llms")).unwrap();
        std::fs::write(
            dir.path().join(".cockpit/llms/gpui-ce.txt"),
            "## Window::defer\npub fn defer(&mut self, f: impl FnOnce())\n",
        )
        .unwrap();
        let res = lookup_installed_docs(dir.path(), "gpui-ce", "defer", 5).expect("lookup");
        assert!(!res.hits.is_empty());
        assert!(res.hits.iter().any(|h| h.snippet.contains("pub fn defer")));
    }
}
