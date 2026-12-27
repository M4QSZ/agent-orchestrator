use super::*;

/// Escapa un argumento para shell POSIX (`bash -lc`) usando comillas simples seguras.
pub fn sh_quote(arg: &str) -> String {
    if arg.is_empty() {
        return "''".to_string();
    }
    if arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | ':' | '=' | '@' | ','))
    {
        return arg.to_string();
    }
    format!("'{}'", arg.replace('\'', "'\"'\"'"))
}

/// Convierte una ruta de Windows (`C:\Users\alice\a.png`) al formato WSL2 (`/mnt/c/Users/alice/a.png`).
/// Deja intactas las rutas POSIX o URLs.
pub fn windows_path_to_wsl(raw: &str) -> String {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let rest = trimmed[3..].replace('\\', "/");
        return format!("/mnt/{drive}/{rest}");
    }
    trimmed.to_string()
}

/// Convierte una ruta WSL2 (`/mnt/c/Users/...`) a ruta de Windows (`C:\Users\...`).
pub fn wsl_path_to_windows(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("/mnt/") {
        let mut chars = rest.chars();
        if let Some(drive) = chars.next()
            && drive.is_ascii_alphabetic()
        {
            let tail = chars.as_str();
            if tail.is_empty() {
                return format!("{}:\\", drive.to_ascii_uppercase());
            }
            if let Some(after_slash) = tail.strip_prefix('/') {
                return format!(
                    "{}:\\{}",
                    drive.to_ascii_uppercase(),
                    after_slash.replace('/', "\\")
                );
            }
        }
    }
    trimmed.to_string()
}

/// Valida estrictamente que un endpoint de túnel Colab sea loopback local (`http://127.0.0.1:...` o `http://localhost:...`)
/// y bloquea explícitamente túneles públicos (`ngrok`, `cloudflared`, `trycloudflare`, `0.0.0.0`).
pub fn validate_local_endpoint(url: &str) -> Result<String, String> {
    let clean = url.trim().trim_end_matches('/');
    let low = clean.to_ascii_lowercase();
    for forbidden in ["ngrok", "cloudflared", "trycloudflare", "loca.lt", "serveo", "0.0.0.0"] {
        if low.contains(forbidden) {
            return Err(format!(
                "Túnel público/no-loopback prohibido por seguridad ToS ({forbidden}): usa solo 127.0.0.1."
            ));
        }
    }
    if !crate::provider_api::is_loopback_http_url(clean) {
        return Err(format!(
            "Endpoint Colab inválido (`{clean}`): solo se permite loopback local http://127.0.0.1:<puerto>."
        ));
    }
    Ok(clean.to_string())
}

/// Construye el plan de invocación de `colab` para Unix o Windows (WSL2 / `COLAB_BIN`).
pub fn build_colab_invocation(
    colab_args: &[String],
    platform: HostPlatform,
    colab_bin_env: Option<&str>,
    wsl_distro: Option<&str>,
) -> ColabCliInvocation {
    let env_bin = colab_bin_env.map(str::trim).filter(|s| !s.is_empty());

    match platform {
        HostPlatform::Unix => {
            if let Some(bin) = env_bin {
                return ColabCliInvocation {
                    program: bin.to_string(),
                    args: colab_args.to_vec(),
                    mode: "custom".into(),
                };
            }
            let resolved = resolve_unix_colab_bin().unwrap_or_else(|| "colab".into());
            ColabCliInvocation {
                program: resolved,
                args: colab_args.to_vec(),
                mode: "native".into(),
            }
        }
        HostPlatform::Windows => {
            if let Some(bin) = env_bin {
                // Si `COLAB_BIN` apunta a un binario Windows (.exe/.cmd/ruta con `:\`) ejecutar directo.
                let looks_win = bin.ends_with(".exe")
                    || bin.ends_with(".cmd")
                    || bin.ends_with(".bat")
                    || (bin.len() >= 3 && bin.as_bytes()[1] == b':');
                if looks_win {
                    return ColabCliInvocation {
                        program: bin.to_string(),
                        args: colab_args.to_vec(),
                        mode: "custom".into(),
                    };
                }
                // Si `COLAB_BIN` es una ruta POSIX (dentro de WSL2), envolver en wsl.exe.
                return build_wsl_invocation(bin, colab_args, wsl_distro, "wsl2-custom");
            }
            build_wsl_invocation(
                "$(command -v colab || echo \"$HOME/.local/bin/colab\")",
                colab_args,
                wsl_distro,
                "wsl2",
            )
        }
    }
}

fn build_wsl_invocation(
    bin_expr: &str,
    colab_args: &[String],
    wsl_distro: Option<&str>,
    mode: &str,
) -> ColabCliInvocation {
    let quoted_args: Vec<String> = colab_args
        .iter()
        .map(|a| sh_quote(&windows_path_to_wsl(a)))
        .collect();
    let bin_part = if bin_expr.starts_with("$(") {
        bin_expr.to_string()
    } else {
        sh_quote(bin_expr)
    };
    let script = format!(
        "export PATH=\"$HOME/.local/bin:$PATH\"; {bin_part} {}",
        quoted_args.join(" ")
    );
    let mut args = Vec::new();
    if let Some(distro) = wsl_distro.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("-d".into());
        args.push(distro.to_string());
    }
    args.push("--".into());
    args.push("bash".into());
    args.push("-lc".into());
    args.push(script);
    ColabCliInvocation {
        program: "wsl.exe".into(),
        args,
        mode: mode.into(),
    }
}

/// Determina si una ruta de binario apunta a un ejecutable nativo de Windows.
pub fn looks_like_windows_binary(bin: &str) -> bool {
    let low = bin.trim().to_ascii_lowercase();
    low.ends_with(".exe")
        || low.ends_with(".cmd")
        || low.ends_with(".bat")
        || (bin.len() >= 3 && bin.as_bytes()[1] == b':')
}

/// Busca `colab.exe` / `colab.cmd` nativo en Windows dentro de `home` y `PATH` (función pura para tests).
pub fn resolve_windows_colab_bin_in(home: Option<&Path>, path_env: Option<&OsStr>) -> Option<String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(h) = home {
        candidates.push(h.join(".local").join("bin").join("colab.exe"));
        candidates.push(h.join(".local").join("bin").join("colab.cmd"));
        candidates.push(h.join(".cargo").join("bin").join("colab.exe"));
    }
    if let Some(paths) = path_env {
        for dir in std::env::split_paths(paths) {
            if !dir.as_os_str().is_empty() {
                candidates.push(dir.join("colab.exe"));
                candidates.push(dir.join("colab.cmd"));
            }
        }
    }
    for c in candidates {
        if c.is_file() {
            return Some(c.to_string_lossy().into_owned());
        }
    }
    None
}

fn resolve_windows_colab_bin() -> Option<String> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let path_env = std::env::var_os("PATH");
    resolve_windows_colab_bin_in(home.as_deref(), path_env.as_deref())
}

fn resolve_unix_colab_bin() -> Option<String> {
    let mut candidates = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(Path::new(&home).join(".local/bin/colab"));
        candidates.push(Path::new(&home).join(".cargo/bin/colab"));
    }
    candidates.push(Path::new("/opt/homebrew/bin/colab").to_path_buf());
    candidates.push(Path::new("/usr/local/bin/colab").to_path_buf());
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            if !dir.as_os_str().is_empty() {
                candidates.push(dir.join("colab"));
            }
        }
    }
    for c in candidates {
        if c.is_file() {
            return Some(c.to_string_lossy().into_owned());
        }
    }
    None
}

/// Resuelve el binario efectivo de `colab` para el host actual (`COLAB_BIN` -> binario nativo -> None para WSL2).
pub fn resolve_effective_colab_bin(platform: HostPlatform) -> Option<String> {
    if let Ok(env_bin) = std::env::var("COLAB_BIN") {
        let trimmed = env_bin.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    match platform {
        HostPlatform::Unix => resolve_unix_colab_bin(),
        HostPlatform::Windows => {
            // Si el usuario forzó una distro WSL2 explícita, respetar WSL2 salvo `COLAB_BIN`.
            let forced_wsl = std::env::var("COCKPIT_COLAB_WSL_DISTRO")
                .ok()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            if forced_wsl {
                None
            } else {
                resolve_windows_colab_bin()
            }
        }
    }
}

pub(super) fn resolve_current_colab_invocation(colab_args: &[String]) -> ColabCliInvocation {
    let platform = HostPlatform::current();
    let explicit_env = std::env::var("COLAB_BIN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let wsl_distro = std::env::var("COCKPIT_COLAB_WSL_DISTRO").ok();

    if explicit_env.is_some() {
        return build_colab_invocation(
            colab_args,
            platform,
            explicit_env.as_deref(),
            wsl_distro.as_deref(),
        );
    }

    if platform == HostPlatform::Windows
        && wsl_distro.as_deref().map(str::trim).unwrap_or("").is_empty()
        && let Some(native_win) = resolve_windows_colab_bin()
    {
        return ColabCliInvocation {
            program: native_win,
            args: colab_args.to_vec(),
            mode: "native".into(),
        };
    }

    build_colab_invocation(colab_args, platform, None, wsl_distro.as_deref())
}
