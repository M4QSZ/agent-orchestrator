use super::*;

/// Resuelve en Windows `cmd.exe /c npx ...`, `npx.cmd` o `node.exe .../npx-cli.js ...`
/// directamente al script JS en caché (`chrome-devtools-mcp`, `@playwright/mcp`) o a `node.exe <npx-cli.js>` sin consola.
#[cfg(windows)]
pub(in crate::bridges) fn resolve_windows_npx_command(
    command: &str,
    args: &[String],
) -> Option<(String, Vec<String>)> {
    let cmd = command.trim().to_ascii_lowercase();
    let (npx_args, already_node_npx) =
        if cmd == "npx" || cmd == "npx.cmd" || cmd.ends_with("\\npx.cmd") {
            (args.to_vec(), false)
        } else if (cmd == "cmd" || cmd == "cmd.exe")
            && args.len() >= 2
            && args[0].eq_ignore_ascii_case("/c")
            && (args[1].eq_ignore_ascii_case("npx") || args[1].eq_ignore_ascii_case("npx.cmd"))
        {
            (args[2..].to_vec(), false)
        } else if (cmd == "node" || cmd == "node.exe" || cmd.ends_with("\\node.exe"))
            && args
                .first()
                .is_some_and(|a| a.to_ascii_lowercase().ends_with("npx-cli.js"))
        {
            (args[1..].to_vec(), true)
        } else {
            return None;
        };

    let (node_exe, npx_cli) = find_windows_node_and_npx()?;
    let node_str = node_exe.to_string_lossy().to_string();
    if let Some((direct_js, extra_flags)) = resolve_cached_npx_mcp_js(&npx_args) {
        let mut new_args = vec![direct_js.to_string_lossy().to_string()];
        new_args.extend(extra_flags);
        Some((node_str, new_args))
    } else if already_node_npx {
        None
    } else {
        let mut new_args = vec![npx_cli.to_string_lossy().to_string()];
        new_args.extend(npx_args);
        Some((node_str, new_args))
    }
}

#[cfg(windows)]
pub(in crate::bridges) fn find_windows_node_and_npx() -> Option<(PathBuf, PathBuf)> {
    let mut dirs = Vec::<PathBuf>::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path_var));
    }
    dirs.push(PathBuf::from(r"C:\Program Files\nodejs"));
    for dir in dirs {
        let node = dir.join("node.exe");
        let npx_cli = dir.join("node_modules").join("npm").join("bin").join("npx-cli.js");
        if node.is_file() && npx_cli.is_file() {
            return Some((node, npx_cli));
        }
    }
    None
}

/// Busca el entrypoint JS directo en `%LOCALAPPDATA%\npm-cache\_npx` para paquetes MCP frecuentes
/// (`chrome-devtools-mcp`, `@playwright/mcp`) evitando el overhead y subprocesos huérfanos de `npx-cli.js`.
#[cfg(windows)]
fn resolve_cached_npx_mcp_js(npx_args: &[String]) -> Option<(PathBuf, Vec<String>)> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let npx_root = PathBuf::from(local).join("npm-cache").join("_npx");

    if let Some(pkg_ix) = npx_args.iter().position(|a| a.starts_with("chrome-devtools-mcp")) {
        let extra_flags = npx_args[pkg_ix + 1..].to_vec();
        let rd = std::fs::read_dir(&npx_root).ok()?;
        for entry in rd.flatten() {
            let candidate = entry
                .path()
                .join("node_modules")
                .join("chrome-devtools-mcp")
                .join("out")
                .join("Default")
                .join("gen")
                .join("src")
                .join("bin")
                .join("chrome-devtools-mcp.js");
            if candidate.is_file() {
                return Some((candidate, extra_flags));
            }
        }
    }

    if let Some(pkg_ix) = npx_args.iter().position(|a| a.starts_with("@playwright/mcp")) {
        let extra_flags = npx_args[pkg_ix + 1..].to_vec();
        let rd = std::fs::read_dir(&npx_root).ok()?;
        for entry in rd.flatten() {
            let candidate = entry
                .path()
                .join("node_modules")
                .join("@playwright")
                .join("mcp")
                .join("cli.js");
            if candidate.is_file() {
                return Some((candidate, extra_flags));
            }
        }
    }

    None
}

/// En macOS/Linux, resuelve `npx [-y] <paquete-mcp> ...` directamente al entrypoint JS
/// ya cacheado en `~/.npm/_npx` ejecutado con `node`, eliminando los procesos padre `npm exec`
/// (~100 MB de RAM desperdiciada por cada servidor MCP y arranque 1-2s más rápido).
#[cfg(not(windows))]
pub(in crate::bridges) fn resolve_unix_npx_command(
    command: &str,
    args: &[String],
) -> Option<(String, Vec<String>)> {
    let trimmed = command.trim();
    let is_npx = trimmed == "npx"
        || std::path::Path::new(trimmed)
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "npx");
    if !is_npx {
        return None;
    }
    let node_exe = find_unix_node_exe()?;
    let (direct_js, extra_flags) = resolve_cached_unix_npx_mcp_js(args)?;
    let mut new_args = Vec::with_capacity(extra_flags.len() + 1);
    new_args.push(direct_js.to_string_lossy().to_string());
    new_args.extend(extra_flags);
    Some((node_exe.to_string_lossy().to_string(), new_args))
}

#[cfg(not(windows))]
fn find_unix_node_exe() -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join("node");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    for fallback in [
        "/opt/homebrew/bin/node",
        "/usr/local/bin/node",
        "/usr/bin/node",
    ] {
        let p = PathBuf::from(fallback);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[cfg(not(windows))]
fn resolve_cached_unix_npx_mcp_js(npx_args: &[String]) -> Option<(PathBuf, Vec<String>)> {
    let home = std::env::var_os("HOME")?;
    let npx_root = PathBuf::from(home).join(".npm").join("_npx");
    let rd_entries: Vec<PathBuf> = std::fs::read_dir(&npx_root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();

    const KNOWN_PKGS: &[(&str, &[&str])] = &[
        (
            "chrome-devtools-mcp",
            &[
                "node_modules",
                "chrome-devtools-mcp",
                "out",
                "Default",
                "gen",
                "src",
                "bin",
                "chrome-devtools-mcp.js",
            ],
        ),
        (
            "@playwright/mcp",
            &["node_modules", "@playwright", "mcp", "cli.js"],
        ),
        (
            "@googleworkspace/cli",
            &["node_modules", "@googleworkspace", "cli", "run.js"],
        ),
        (
            "@gongrzhe/server-gmail-autoauth-mcp",
            &[
                "node_modules",
                "@gongrzhe",
                "server-gmail-autoauth-mcp",
                "dist",
                "index.js",
            ],
        ),
    ];

    for (pkg_prefix, rel_parts) in KNOWN_PKGS {
        if let Some(pkg_ix) = npx_args.iter().position(|a| a.starts_with(pkg_prefix)) {
            let extra_flags = npx_args[pkg_ix + 1..].to_vec();
            for dir in &rd_entries {
                let mut candidate = dir.clone();
                for part in *rel_parts {
                    candidate.push(part);
                }
                if candidate.is_file() {
                    return Some((candidate, extra_flags));
                }
            }
        }
    }
    None
}
