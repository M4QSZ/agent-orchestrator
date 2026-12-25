//! Utilidades de clasificación de ejecutables, etiquetas compactas y alcance por workspace.

use std::path::Path;

fn cross_platform_file_name(raw: &str) -> &str {
    raw.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
}

pub(super) fn normalized_exe_stem(raw: &str) -> String {
    let fname = cross_platform_file_name(raw);
    Path::new(fname)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(fname)
        .to_ascii_lowercase()
}

pub(super) fn is_excluded_process(exe_stem: &str, cmd_line_lower: &str) -> bool {
    if cmd_line_lower.contains("--mcp-bridge")
        || cmd_line_lower.contains("--exec-hidden")
        || cmd_line_lower.contains("cockpit-mcp")
        || cmd_line_lower.contains("cockpit-shim")
        || cmd_line_lower.contains("mcp-for-blender")
        || cmd_line_lower.contains("mcp-for-unity")
        || cmd_line_lower.contains("chrome-devtools-mcp")
        || cmd_line_lower.contains("@playwright/mcp")
        || cmd_line_lower.contains("@playwright\\mcp")
        || cmd_line_lower.contains("playwright-mcp")
        || cmd_line_lower.contains("windows-mcp")
        || cmd_line_lower.contains("studiomcp")
        || cmd_line_lower.contains("mcp-server-")
        || cmd_line_lower.contains("lean-lsp-mcp")
        || cmd_line_lower.contains("reaper-mcp")
        || cmd_line_lower.contains("fl-studio-mcp")
        || cmd_line_lower.contains("ableton-mcp")
        || cmd_line_lower.contains("suno-mcp")
        || cmd_line_lower.contains("supercollider-mcp")
        || cmd_line_lower.contains("davinci-resolve-mcp")
        || cmd_line_lower.contains("cockpit-audio-studio-mcp")
        || cmd_line_lower.contains("mcp_entry.cjs")
        || cmd_line_lower.contains("mcp_entry.mjs")
        || cmd_line_lower.contains("mcp_entry.js")
        || cmd_line_lower.contains("mcp.bat")
        || cmd_line_lower.contains("agy-node.cmd")
        || cmd_line_lower.contains("sidecar_sdk")
        || cmd_line_lower.contains("node_repl")
        || ((cmd_line_lower.contains("sidecars/") || cmd_line_lower.contains("sidecars\\"))
            && cmd_line_lower.contains("mcp"))
        || (cmd_line_lower.contains("npx-cli.js") && cmd_line_lower.contains("mcp"))
    {
        return true;
    }
    matches!(
        exe_stem,
        "orchestrator-ui"
            | "cockpit-mcp"
            | "cockpit-shim"
            | "claude"
            | "codex"
            | "agy"
            | "opencode"
            | "conhost"
            | "csrss"
            | "svchost"
            | "taskkill"
            | "git"
            | "rg"
            | "rust-analyzer"
            | "esbuild"
            | "code"
            | "cursor"
            | "explorer"
            | "studiomcp"
            | "robloxstudiobeta"
            | "robloxcrashhandler"
            | "codex-computer-use"
    )
}

pub(super) fn is_workspace_script_runner(exe_stem: &str) -> bool {
    matches!(
        exe_stem,
        "python"
            | "python3"
            | "pythonw"
            | "py"
            | "pip"
            | "pip3"
            | "node"
            | "deno"
            | "bun"
            | "cargo"
            | "rustc"
            | "rustup"
            | "clippy-driver"
            | "link"
            | "lld"
            | "lld-link"
            | "rust-lld"
            | "clang"
            | "clang++"
            | "gcc"
            | "g++"
            | "cc"
            | "c++"
            | "cl"
            | "gradle"
            | "gradlew"
            | "mvn"
            | "mvnw"
            | "cmake"
            | "ninja"
            | "make"
            | "nmake"
            | "msbuild"
            | "dotnet"
            | "swift"
            | "swiftc"
            | "xcodebuild"
            | "flutter"
            | "dart"
            | "ffmpeg"
            | "ffprobe"
            | "blender"
            | "go"
            | "zig"
            | "java"
            | "javac"
            | "kotlin"
            | "ruby"
            | "bundle"
            | "rails"
            | "php"
            | "composer"
            | "elixir"
            | "mix"
            | "uv"
            | "uvicorn"
            | "gunicorn"
            | "flask"
            | "pytest"
            | "npm"
            | "pnpm"
            | "yarn"
            | "npx"
            | "vite"
            | "next"
            | "tsc"
            | "tsx"
            | "webpack"
            | "turbo"
            | "streamlit"
            | "gradio"
            | "docker"
            | "podman"
            | "kubectl"
            | "helm"
            | "terraform"
            | "gh"
            | "ssh"
            | "scp"
            | "rsync"
            | "curl"
            | "wget"
    )
}

pub(super) fn is_shell_wrapper(exe_stem: &str) -> bool {
    matches!(
        exe_stem,
        "cmd" | "powershell" | "pwsh" | "bash" | "sh" | "zsh"
    )
}

/// Genera una etiqueta compacta eliminando banderas repetitivas de shells y rutas largas.
pub(super) fn compact_command_label(exe_name: &str, args: &[String]) -> String {
    let stem = normalized_exe_stem(exe_name);
    if args.is_empty() {
        return stem;
    }
    let mut cleaned: Vec<String> = Vec::new();
    let mut skip_next = false;
    for (ix, arg) in args.iter().enumerate() {
        if ix == 0 && normalized_exe_stem(arg) == stem {
            continue;
        }
        if skip_next {
            skip_next = false;
            continue;
        }
        let lower = arg.to_ascii_lowercase();
        if is_shell_wrapper(&stem)
            && matches!(
                lower.as_str(),
                "-noprofile"
                    | "-noninteractive"
                    | "-nologo"
                    | "-command"
                    | "-c"
                    | "/c"
                    | "-executionpolicy"
                    | "-ep"
            )
        {
            if matches!(lower.as_str(), "-executionpolicy" | "-ep") {
                skip_next = true;
            }
            continue;
        }
        let compact_arg = if (arg.contains('\\') || arg.contains('/')) && arg.len() > 28 {
            let fname = cross_platform_file_name(arg);
            if fname.is_empty() {
                arg.clone()
            } else {
                fname.to_string()
            }
        } else {
            arg.clone()
        };
        cleaned.push(compact_arg);
    }
    let body = cleaned.join(" ");
    let first_line = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let raw = if first_line.is_empty() {
        stem
    } else if is_shell_wrapper(&stem) {
        first_line.to_string()
    } else {
        format!("{stem} {first_line}")
    };
    let mut out: String = raw.chars().take(72).collect();
    if raw.chars().count() > 72 {
        out.push('…');
    }
    out
}

fn normalize_path_prefix(p: &Path) -> String {
    let s = p.to_string_lossy();
    let trimmed = s.trim_start_matches(r"\\?\").trim_end_matches(['\\', '/']);
    if cfg!(windows) {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// Comprueba si `path` es igual o descendiente directo del directorio `workspace`.
pub fn path_within_workspace(path: &Path, workspace: &Path) -> bool {
    let ws = normalize_path_prefix(workspace);
    if ws.is_empty() {
        return false;
    }
    let c = normalize_path_prefix(path);
    c == ws || c.starts_with(&format!("{ws}\\")) || c.starts_with(&format!("{ws}/"))
}
