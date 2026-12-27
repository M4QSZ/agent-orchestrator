//! Cargo workspace metadata loader and file-to-test mapper for RTS.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CargoPackage {
    pub name: String,
    pub manifest_dir: String,
    pub has_lib: bool,
    pub lib_src_dir: Option<String>,
    pub integration_tests: Vec<(String, String)>,
    pub bins: Vec<(String, String)>,
    pub examples: Vec<(String, String)>,
    pub reverse_deps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CargoWorkspace {
    pub workspace_root: PathBuf,
    pub packages: Vec<CargoPackage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CacheStamp {
    manifest_mtime: Option<SystemTime>,
    lock_mtime: Option<SystemTime>,
}

static WORKSPACE_CACHE: OnceLock<Mutex<HashMap<PathBuf, (CacheStamp, CargoWorkspace)>>> =
    OnceLock::new();

pub fn normalize_path_str(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    let stripped = trimmed
        .strip_prefix(r"\\?\")
        .or_else(|| trimmed.strip_prefix("//?/"))
        .unwrap_or(trimmed);
    let mut s = stripped.replace('\\', "/");
    while s.starts_with("./") {
        s = s[2..].to_string();
    }
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

pub fn strip_prefix_cross_platform(base: &str, target: &str) -> Option<String> {
    let b = normalize_path_str(base);
    let t = normalize_path_str(target);
    let win_like = b.as_bytes().get(1) == Some(&b':') || t.as_bytes().get(1) == Some(&b':');
    if win_like {
        let bl = b.to_ascii_lowercase();
        let tl = t.to_ascii_lowercase();
        if tl == bl {
            return Some(String::new());
        }
        let prefix = format!("{bl}/");
        if tl.starts_with(&prefix) {
            return Some(t[prefix.len()..].to_string());
        }
        None
    } else {
        if t == b {
            return Some(String::new());
        }
        let prefix = format!("{b}/");
        t.strip_prefix(&prefix).map(ToString::to_string)
    }
}

pub fn is_rust_or_cargo_file(norm: &str) -> bool {
    let n = normalize_path_str(norm);
    n.ends_with(".rs")
        || n == "Cargo.toml"
        || n.ends_with("/Cargo.toml")
        || n == "Cargo.lock"
        || n.ends_with("/Cargo.lock")
        || n == ".cargo/config.toml"
        || n.ends_with("/.cargo/config.toml")
        || n == ".cargo/config"
        || n.ends_with("/.cargo/config")
}

fn find_manifest(root: &Path) -> Option<PathBuf> {
    let mut cur = Some(root);
    while let Some(dir) = cur {
        let candidate = dir.join("Cargo.toml");
        if candidate.is_file() {
            return Some(candidate);
        }
        cur = dir.parent();
    }
    None
}

fn stamp_for(manifest_path: &Path) -> CacheStamp {
    let manifest_mtime = std::fs::metadata(manifest_path).and_then(|m| m.modified()).ok();
    let lock_mtime = manifest_path
        .parent()
        .map(|p| p.join("Cargo.lock"))
        .and_then(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    CacheStamp {
        manifest_mtime,
        lock_mtime,
    }
}

pub fn load_workspace(root: &Path) -> Option<CargoWorkspace> {
    let manifest_path = find_manifest(root)?;
    let cache_key = manifest_path.canonicalize().unwrap_or_else(|_| manifest_path.clone());
    let stamp = stamp_for(&manifest_path);
    let cache = WORKSPACE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some((cached_stamp, ws)) = guard.get(&cache_key)
        && *cached_stamp == stamp
    {
        return Some(ws.clone());
    }

    let mut cmd = Command::new("cargo");
    cmd.args(["metadata", "--no-deps", "--format-version", "1", "--manifest-path"])
        .arg(&manifest_path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let ws = parse_metadata_json(&json)?;
    if let Ok(mut guard) = cache.lock() {
        guard.insert(cache_key, (stamp, ws.clone()));
    }
    Some(ws)
}

pub fn parse_metadata_json(json: &serde_json::Value) -> Option<CargoWorkspace> {
    let ws_root_raw = json.get("workspace_root")?.as_str()?;
    let ws_root_norm = normalize_path_str(ws_root_raw);
    let pkgs_arr = json.get("packages")?.as_array()?;

    let mut member_names = BTreeSet::new();
    for p in pkgs_arr {
        if let Some(name) = p.get("name").and_then(|v| v.as_str()) {
            member_names.insert(name.to_string());
        }
    }

    let mut rdeps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut packages = Vec::with_capacity(pkgs_arr.len());

    for p in pkgs_arr {
        let Some(name) = p.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let manifest_raw = p.get("manifest_path").and_then(|v| v.as_str()).unwrap_or("");
        let manifest_rel = strip_prefix_cross_platform(&ws_root_norm, manifest_raw)
            .unwrap_or_else(|| normalize_path_str(manifest_raw));
        let manifest_dir = manifest_rel
            .strip_suffix("/Cargo.toml")
            .or_else(|| (manifest_rel == "Cargo.toml").then_some(""))
            .unwrap_or(&manifest_rel)
            .to_string();

        if let Some(deps) = p.get("dependencies").and_then(|v| v.as_array()) {
            for d in deps {
                let kind = d.get("kind").and_then(|v| v.as_str());
                if matches!(kind, None | Some("build") | Some("normal"))
                    && let Some(dep_name) = d.get("name").and_then(|v| v.as_str())
                    && member_names.contains(dep_name)
                    && dep_name != name
                {
                    rdeps.entry(dep_name.to_string()).or_default().insert(name.to_string());
                }
            }
        }

        let mut has_lib = false;
        let mut lib_src_dir = None;
        let mut integration_tests = Vec::new();
        let mut bins = Vec::new();
        let mut examples = Vec::new();

        if let Some(targets) = p.get("targets").and_then(|v| v.as_array()) {
            for t in targets {
                let tname = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let src_raw = t.get("src_path").and_then(|v| v.as_str()).unwrap_or("");
                let src_rel = strip_prefix_cross_platform(&ws_root_norm, src_raw)
                    .unwrap_or_else(|| normalize_path_str(src_raw));
                let kinds: Vec<&str> = t
                    .get("kind")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|k| k.as_str()).collect())
                    .unwrap_or_default();

                if kinds.iter().any(|k| matches!(*k, "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro")) {
                    has_lib = true;
                    if let Some((dir, _)) = src_rel.rsplit_once('/') {
                        lib_src_dir = Some(dir.to_string());
                    }
                }
                if kinds.contains(&"test") && !tname.is_empty() {
                    integration_tests.push((tname.to_string(), src_rel.clone()));
                }
                if kinds.contains(&"bin") && !tname.is_empty() {
                    bins.push((tname.to_string(), src_rel.clone()));
                }
                if kinds.contains(&"example") && !tname.is_empty() {
                    examples.push((tname.to_string(), src_rel));
                }
            }
        }

        packages.push(CargoPackage {
            name: name.to_string(),
            manifest_dir,
            has_lib,
            lib_src_dir,
            integration_tests,
            bins,
            examples,
            reverse_deps: Vec::new(),
        });
    }

    for pkg in &mut packages {
        if let Some(deps) = rdeps.remove(&pkg.name) {
            pkg.reverse_deps = deps.into_iter().collect();
        }
    }
    packages.sort_by(|a, b| b.manifest_dir.len().cmp(&a.manifest_dir.len()).then(a.name.cmp(&b.name)));

    Some(CargoWorkspace {
        workspace_root: PathBuf::from(ws_root_raw),
        packages,
    })
}

fn match_package<'a>(ws: &'a CargoWorkspace, norm: &str) -> Option<&'a CargoPackage> {
    ws.packages.iter().find(|pkg| {
        if pkg.manifest_dir.is_empty() {
            true
        } else {
            norm == pkg.manifest_dir || norm.starts_with(&format!("{}/", pkg.manifest_dir))
        }
    })
}

fn rel_in_pkg<'a>(pkg: &CargoPackage, norm: &'a str) -> &'a str {
    if pkg.manifest_dir.is_empty() {
        norm
    } else {
        norm.strip_prefix(&format!("{}/", pkg.manifest_dir)).unwrap_or(norm)
    }
}

pub fn plan_cargo_files(ws: &CargoWorkspace, files: &[String]) -> BTreeSet<String> {
    let mut cmds = BTreeSet::new();
    let mut tested_pkgs = BTreeSet::new();
    let mut checked_pkgs = BTreeSet::new();
    let mut need_workspace_check = false;
    let mut saw_rust_file = false;

    for raw in files {
        let norm = normalize_path_str(raw);
        if norm.is_empty() {
            continue;
        }
        let is_ws_root_config = matches!(
            norm.as_str(),
            "Cargo.toml" | "Cargo.lock" | ".cargo/config.toml" | ".cargo/config"
        );
        if is_ws_root_config {
            saw_rust_file = true;
            need_workspace_check = true;
            continue;
        }

        let pkg_opt = match_package(ws, &norm);
        let is_pkg_shader = pkg_opt.is_some() && norm.ends_with(".wgsl");
        if !is_rust_or_cargo_file(&norm) && !is_pkg_shader {
            continue;
        }
        saw_rust_file = true;

        let Some(pkg) = pkg_opt else {
            need_workspace_check = true;
            continue;
        };

        let rel = rel_in_pkg(pkg, &norm);
        if let Some((tname, _)) = pkg.integration_tests.iter().find(|(_, p)| *p == norm) {
            cmds.insert(format!("cargo test -p {} --test {tname}", pkg.name));
            tested_pkgs.insert(pkg.name.clone());
            continue;
        }
        if let Some(rest) = rel.strip_prefix("tests/") && norm.ends_with(".rs") {
            let stem = rest.split('/').next().unwrap_or(rest).trim_end_matches(".rs");
            if pkg.integration_tests.iter().any(|(n, _)| n == stem) {
                cmds.insert(format!("cargo test -p {} --test {stem}", pkg.name));
            } else {
                cmds.insert(format!("cargo test -p {} --tests", pkg.name));
            }
            tested_pkgs.insert(pkg.name.clone());
            continue;
        }
        if let Some((bname, _)) = pkg.bins.iter().find(|(_, p)| *p == norm) {
            cmds.insert(format!("cargo check -p {} --bin {bname}", pkg.name));
            continue;
        }
        if let Some((ename, _)) = pkg.examples.iter().find(|(_, p)| *p == norm) {
            cmds.insert(format!("cargo check -p {} --example {ename}", pkg.name));
            continue;
        }
        if rel == "Cargo.toml" || rel == "build.rs" {
            if pkg.has_lib {
                cmds.insert(format!("cargo test -p {} --lib", pkg.name));
                tested_pkgs.insert(pkg.name.clone());
            } else {
                checked_pkgs.insert(pkg.name.clone());
            }
            checked_pkgs.extend(pkg.reverse_deps.iter().cloned());
            continue;
        }
        if let Some(ref lib_dir) = pkg.lib_src_dir
            && let Some(rest) = norm.strip_prefix(&format!("{lib_dir}/"))
            && let Some(stem) = rest.strip_suffix(".rs")
        {
            let mod_name = stem.split('/').next().unwrap_or(stem);
            if pkg.has_lib {
                if matches!(mod_name, "lib" | "main" | "mod") {
                    cmds.insert(format!("cargo test -p {} --lib", pkg.name));
                } else {
                    cmds.insert(format!("cargo test -p {} --lib {mod_name}", pkg.name));
                }
                tested_pkgs.insert(pkg.name.clone());
            } else {
                checked_pkgs.insert(pkg.name.clone());
            }
            checked_pkgs.extend(pkg.reverse_deps.iter().cloned());
            continue;
        }

        // Unmapped Rust/shader file inside a known package -> check package and direct dependents.
        checked_pkgs.insert(pkg.name.clone());
        checked_pkgs.extend(pkg.reverse_deps.iter().cloned());
    }

    for pkg in &tested_pkgs {
        checked_pkgs.remove(pkg);
    }

    if need_workspace_check {
        cmds.insert("cargo check --workspace".to_string());
    } else if !checked_pkgs.is_empty() {
        let flags = checked_pkgs
            .iter()
            .map(|p| format!("-p {p}"))
            .collect::<Vec<_>>()
            .join(" ");
        cmds.insert(format!("cargo check {flags}"));
    }

    if saw_rust_file && cmds.is_empty() {
        cmds.insert("cargo check --workspace".to_string());
    }
    cmds
}
