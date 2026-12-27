use super::*;
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

/// Cargo resolves -p relative to the current workspace, even for unique package names.
/// Keep the original file's base directory until each path has been made absolute.
pub(super) fn plan(cwd: &Path, root: &Path, files: &[String]) -> Vec<(PathBuf, Vec<String>)> {
    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.to_owned());
    let mut groups = BTreeMap::<PathBuf, Vec<String>>::new();
    for file in files.iter().filter(|file| file.ends_with(".rs")) {
        let path = cwd.join(file);
        let Some(parent) = path.parent() else {
            continue;
        };
        let dir = parent.canonicalize().unwrap_or_else(|_| parent.to_owned());
        let base = if dir.starts_with(&canonical_root) {
            &canonical_root
        } else if dir.starts_with(root)
            && !dir
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            root
        } else {
            continue;
        };
        let workspace = dir
            .ancestors()
            .take_while(|ancestor| *ancestor != base)
            .find(|ancestor| {
                std::fs::read_to_string(ancestor.join("Cargo.toml")).is_ok_and(|raw| {
                    raw.lines().any(|line| {
                        line.split('#').next().unwrap_or_default().trim() == "[workspace]"
                    })
                })
            })
            .unwrap_or(base);
        let Some(filename) = path.file_name() else {
            continue;
        };
        let absolute = dir.join(filename);
        groups
            .entry(workspace.to_owned())
            .or_default()
            .push(absolute.to_string_lossy().into_owned());
    }
    if groups.is_empty() {
        groups.insert(root.to_owned(), Vec::new());
    }
    groups
        .into_iter()
        .map(|(workspace, paths)| {
            let mut args = vec!["check".to_owned()];
            for name in detect_workspace_cargo_packages(&workspace, &paths) {
                args.push("-p".to_owned());
                args.push(name);
            }
            args.extend(["-q".into(), "-j".into(), "2".into()]);
            (workspace, args)
        })
        .collect()
}

fn path_is_within_root(path: &Path, root: &Path, canon_root: Option<&Path>) -> bool {
    if path.starts_with(root) {
        return true;
    }
    if let (Some(croot), Ok(cpath)) = (canon_root, std::fs::canonicalize(path)) {
        return cpath.starts_with(croot);
    }
    false
}

pub(super) fn detect_workspace_cargo_packages(cwd: &Path, files: &[String]) -> Vec<String> {
    let mut pkgs = std::collections::BTreeSet::new();
    let canon_cwd = std::fs::canonicalize(cwd).ok();
    for f in files {
        let norm = f.replace('\\', "/");
        if !norm.ends_with(".rs") {
            continue;
        }
        let abs = if Path::new(f).is_absolute() {
            PathBuf::from(f)
        } else {
            cwd.join(f)
        };
        if !path_is_within_root(&abs, cwd, canon_cwd.as_deref()) {
            continue;
        }
        for dir in abs.ancestors().skip(1) {
            let manifest = dir.join("Cargo.toml");
            if manifest.is_file() {
                if let Ok(raw) = std::fs::read_to_string(&manifest) {
                    let mut in_pkg = false;
                    for line in raw.lines() {
                        let t = line.trim();
                        if t.starts_with('[') {
                            in_pkg = t == "[package]";
                            continue;
                        }
                        if in_pkg
                            && let Some(rest) = t.strip_prefix("name")
                            && let Some((_, val)) = rest.split_once('=')
                        {
                            let clean = val.trim().trim_matches(['"', '\'']);
                            if !clean.is_empty() {
                                pkgs.insert(clean.to_string());
                            }
                            break;
                        }
                    }
                }
                break;
            }
            if dir == cwd {
                break;
            }
        }
    }
    pkgs.into_iter().collect()
}
