use super::*;

fn parse_cargo_package_name(toml_text: &str) -> Option<String> {
    let mut in_package = false;
    for line in toml_text.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package
            && let Some(rest) = trimmed.strip_prefix("name")
            && let Some(val) = rest.trim_start().strip_prefix('=')
        {
            let name = val.trim().trim_matches('"').trim_matches('\'').trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn parse_cargo_workspace_members(toml_text: &str) -> Vec<String> {
    let mut in_workspace = false;
    let mut collecting = false;
    let mut raw_array = String::new();

    for line in toml_text.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('[') && !collecting {
            in_workspace = trimmed == "[workspace]";
            continue;
        }
        if !in_workspace {
            continue;
        }
        if !collecting {
            if let Some(rest) = trimmed.strip_prefix("members")
                && let Some(after_eq) = rest.trim_start().strip_prefix('=')
                && let Some(bracket_pos) = after_eq.find('[')
            {
                let slice = &after_eq[bracket_pos + 1..];
                if let Some(end_pos) = slice.find(']') {
                    raw_array.push_str(&slice[..end_pos]);
                    break;
                } else {
                    raw_array.push_str(slice);
                    raw_array.push(' ');
                    collecting = true;
                }
            }
        } else if let Some(end_pos) = trimmed.find(']') {
            raw_array.push_str(&trimmed[..end_pos]);
            break;
        } else {
            raw_array.push_str(trimmed);
            raw_array.push(' ');
        }
    }

    let mut out = Vec::new();
    for item in raw_array.split(',') {
        let cleaned = item.trim().trim_matches('"').trim_matches('\'').trim();
        if !cleaned.is_empty() {
            out.push(cleaned.replace('\\', "/"));
        }
    }
    out
}

fn expand_member_pattern(root: &Path, pattern: &str, marker_file: &str) -> Vec<String> {
    let norm = pattern.trim().replace('\\', "/").trim_matches('/').to_string();
    if norm.is_empty() {
        return Vec::new();
    }
    if let Some(prefix) = norm.strip_suffix("/*") {
        let base = if prefix.is_empty() {
            root.to_path_buf()
        } else {
            root.join(prefix)
        };
        let Ok(entries) = std::fs::read_dir(&base) else {
            return Vec::new();
        };
        let mut dirs: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if !marker_file.is_empty() && !path.join(marker_file).is_file() {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.starts_with('.') {
                    continue;
                }
                let rel = if prefix.is_empty() {
                    name.to_string()
                } else {
                    format!("{prefix}/{name}")
                };
                dirs.push(rel);
            }
        }
        dirs.sort();
        return dirs;
    }
    if norm.contains('*') {
        return Vec::new();
    }
    let full = root.join(&norm);
    if full.is_dir() && (marker_file.is_empty() || full.join(marker_file).is_file()) {
        vec![norm]
    } else {
        Vec::new()
    }
}

fn parse_package_json_workspaces(val: &serde_json::Value) -> Vec<String> {
    let mut patterns = Vec::new();
    if let Some(ws) = val.get("workspaces") {
        if let Some(arr) = ws.as_array() {
            for item in arr {
                if let Some(s) = item.as_str() {
                    patterns.push(s.to_string());
                }
            }
        } else if let Some(arr) = ws.get("packages").and_then(|p| p.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str() {
                    patterns.push(s.to_string());
                }
            }
        }
    }
    patterns
}

impl WorkspaceEntityIndex {
    /// Detecta comandos nativos del repositorio leyendo `package.json`, `Cargo.toml` y `Makefile`
    /// sin lanzar ningún subproceso bloqueante (tope: 24 comandos).
    pub fn detect_repo_commands(root: &Path) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        let push_cmd = |out: &mut Vec<String>, seen: &mut HashSet<String>, cmd: String| {
            if out.len() >= MAX_REPO_COMMANDS {
                return;
            }
            let norm = cmd.trim().to_string();
            if norm.is_empty() {
                return;
            }
            if seen.insert(norm.to_ascii_lowercase()) {
                out.push(norm);
            }
        };

        // 1. package.json scripts -> `npm run <script>`
        let pkg_path = root.join("package.json");
        if let Ok(raw) = std::fs::read_to_string(&pkg_path)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
            && let Some(scripts) = val.get("scripts").and_then(|s| s.as_object())
        {
            const PRIORITY_SCRIPTS: &[&str] = &[
                "test",
                "build",
                "check",
                "lint",
                "typecheck",
                "dev",
                "start",
                "format",
            ];
            for &name in PRIORITY_SCRIPTS {
                if scripts.contains_key(name) {
                    push_cmd(&mut out, &mut seen, format!("npm run {name}"));
                }
            }
            for name in scripts.keys() {
                if out.len() >= MAX_REPO_COMMANDS {
                    break;
                }
                if !name.is_empty() && name.len() <= 40 && !name.contains(char::is_whitespace) {
                    push_cmd(&mut out, &mut seen, format!("npm run {name}"));
                }
            }
        }

        // 2. Cargo.toml workspace members -> `cargo test -p <member>`, `cargo check -p <member>`
        let cargo_path = root.join("Cargo.toml");
        if let Ok(raw) = std::fs::read_to_string(&cargo_path) {
            let member_patterns = parse_cargo_workspace_members(&raw);
            if !member_patterns.is_empty() {
                let mut member_pkgs: Vec<String> = Vec::new();
                for pat in &member_patterns {
                    for rel in expand_member_pattern(root, pat, "Cargo.toml") {
                        let member_toml = root.join(&rel).join("Cargo.toml");
                        let pkg_name = std::fs::read_to_string(&member_toml)
                            .ok()
                            .and_then(|t| parse_cargo_package_name(&t))
                            .unwrap_or_else(|| {
                                rel.rsplit('/').next().unwrap_or(rel.as_str()).to_string()
                            });
                        if !pkg_name.is_empty() {
                            member_pkgs.push(pkg_name);
                        }
                    }
                }
                for pkg in member_pkgs {
                    push_cmd(&mut out, &mut seen, format!("cargo test -p {pkg}"));
                    push_cmd(&mut out, &mut seen, format!("cargo check -p {pkg}"));
                    if out.len() >= MAX_REPO_COMMANDS {
                        break;
                    }
                }
            } else if parse_cargo_package_name(&raw).is_some() {
                push_cmd(&mut out, &mut seen, "cargo test".to_string());
                push_cmd(&mut out, &mut seen, "cargo check".to_string());
                push_cmd(&mut out, &mut seen, "cargo clippy".to_string());
            }
        }

        // 3. Makefile targets -> `make <target>`
        let makefile_path = if root.join("Makefile").is_file() {
            Some(root.join("Makefile"))
        } else if root.join("makefile").is_file() {
            Some(root.join("makefile"))
        } else {
            None
        };
        if let Some(mf) = makefile_path
            && let Ok(raw) = std::fs::read_to_string(&mf)
        {
            for line in raw.lines() {
                if out.len() >= MAX_REPO_COMMANDS {
                    break;
                }
                if line.starts_with(char::is_whitespace) || line.starts_with('#') {
                    continue;
                }
                let Some((lhs, _rhs)) = line.split_once(':') else {
                    continue;
                };
                if lhs.contains('=') || lhs.contains('$') || lhs.contains('%') {
                    continue;
                }
                for target in lhs.split_whitespace() {
                    if target.starts_with('.') || target.len() < 2 || target.len() > 36 {
                        continue;
                    }
                    if target
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                    {
                        push_cmd(&mut out, &mut seen, format!("make {target}"));
                    }
                }
            }
        }

        out.truncate(MAX_REPO_COMMANDS);
        out
    }

    /// Parsea miembros de `[workspace]` en `Cargo.toml` y `workspaces` en `package.json`
    /// como entidades `EntityKind::Repo` / `EntityKind::Directory`.
    pub fn detect_workspace_crates(root: &Path) -> Vec<MentionEntity> {
        let mut out: Vec<MentionEntity> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        // 1. Cargo.toml `[workspace] members`
        let cargo_path = root.join("Cargo.toml");
        if let Ok(raw) = std::fs::read_to_string(&cargo_path) {
            for pat in parse_cargo_workspace_members(&raw) {
                for rel in expand_member_pattern(root, &pat, "Cargo.toml") {
                    let dir_name = rel.rsplit('/').next().unwrap_or(rel.as_str()).to_string();
                    let member_toml = root.join(&rel).join("Cargo.toml");
                    let pkg_name = std::fs::read_to_string(&member_toml)
                        .ok()
                        .and_then(|t| parse_cargo_package_name(&t))
                        .unwrap_or_else(|| dir_name.clone());
                    let key = format!("cargo:{}", pkg_name.to_ascii_lowercase());
                    if !seen.insert(key) {
                        continue;
                    }
                    let mut aliases = Vec::new();
                    if !dir_name.eq_ignore_ascii_case(&pkg_name) {
                        aliases.push(dir_name);
                    }
                    if !rel.eq_ignore_ascii_case(&pkg_name) {
                        aliases.push(rel.clone());
                    }
                    out.push(MentionEntity {
                        kind: EntityKind::Repo,
                        id: pkg_name.clone(),
                        label: pkg_name,
                        detail: format!("crate · {rel}"),
                        path_or_ref: rel,
                        aliases,
                        boost: 16,
                    });
                }
            }
        }

        // 2. package.json `workspaces`
        let pkg_path = root.join("package.json");
        if let Ok(raw) = std::fs::read_to_string(&pkg_path)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
        {
            for pat in parse_package_json_workspaces(&val) {
                for rel in expand_member_pattern(root, &pat, "") {
                    let dir_name = rel.rsplit('/').next().unwrap_or(rel.as_str()).to_string();
                    let sub_pkg = root.join(&rel).join("package.json");
                    let pkg_name = std::fs::read_to_string(&sub_pkg)
                        .ok()
                        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_string));

                    let (kind, id, detail) = match pkg_name {
                        Some(name) if !name.trim().is_empty() => (
                            EntityKind::Repo,
                            name.trim().to_string(),
                            format!("workspace · {rel}"),
                        ),
                        _ => (
                            EntityKind::Directory,
                            dir_name.clone(),
                            format!("dir · {rel}"),
                        ),
                    };

                    let key = format!("js:{}", id.to_ascii_lowercase());
                    if !seen.insert(key) {
                        continue;
                    }
                    let mut aliases = Vec::new();
                    if !dir_name.eq_ignore_ascii_case(&id) {
                        aliases.push(dir_name);
                    }
                    if !rel.eq_ignore_ascii_case(&id) {
                        aliases.push(rel.clone());
                    }
                    out.push(MentionEntity {
                        kind,
                        id: id.clone(),
                        label: id,
                        detail,
                        path_or_ref: rel,
                        aliases,
                        boost: 14,
                    });
                }
            }
        }

        out
    }
}
