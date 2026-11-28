//! Detección de lenguajes LSP y resolución multiplataforma de binarios (Windows, Linux, macOS).

use std::path::{Path, PathBuf};

/// Lenguajes con soporte nativo en el cliente LSP de Cockpit (9 lenguajes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LspLanguage {
    Luau,
    Python,
    TypeScript,
    Rust,
    Swift,
    Kotlin,
    Go,
    Cpp,
    CSharp,
}

impl LspLanguage {
    /// Detecta el lenguaje LSP a partir de la extensión del archivo.
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "luau" | "lua" => Some(Self::Luau),
            "py" | "pyi" => Some(Self::Python),
            "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => Some(Self::TypeScript),
            "rs" => Some(Self::Rust),
            "swift" => Some(Self::Swift),
            "kt" | "kts" => Some(Self::Kotlin),
            "go" => Some(Self::Go),
            "c" | "cc" | "cpp" | "cxx" | "h" | "hpp" => Some(Self::Cpp),
            "cs" => Some(Self::CSharp),
            _ => None,
        }
    }

    /// Identificador `languageId` estándar esperado por `textDocument/didOpen`.
    pub fn language_id(self, path: &Path) -> &'static str {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match self {
            Self::Luau => "luau",
            Self::Python => "python",
            Self::TypeScript => match ext.as_str() {
                "tsx" => "typescriptreact",
                "jsx" => "javascriptreact",
                "js" | "mjs" | "cjs" => "javascript",
                _ => "typescript",
            },
            Self::Rust => "rust",
            Self::Swift => "swift",
            Self::Kotlin => "kotlin",
            Self::Go => "go",
            Self::Cpp => if ext == "c" { "c" } else { "cpp" },
            Self::CSharp => "csharp",
        }
    }

    /// Nombre corto del lenguaje para logs y reportes JSON.
    pub fn name(self) -> &'static str {
        match self {
            Self::Luau => "luau",
            Self::Python => "python",
            Self::TypeScript => "typescript",
            Self::Rust => "rust",
            Self::Swift => "swift",
            Self::Kotlin => "kotlin",
            Self::Go => "go",
            Self::Cpp => "cpp",
            Self::CSharp => "csharp",
        }
    }

    /// Lista ordenada de binarios y argumentos candidatos para el lenguaje.
    pub fn candidates(self) -> &'static [(&'static str, &'static [&'static str])] {
        match self {
            Self::Luau => &[("luau-lsp", &["lsp"])],
            Self::Python => &[
                ("basedpyright-langserver", &["--stdio"]),
                ("pyright-langserver", &["--stdio"]),
                ("ruff", &["server"]),
                ("pylsp", &[]),
            ],
            Self::TypeScript => &[("typescript-language-server", &["--stdio"])],
            Self::Rust => &[("rust-analyzer", &[])],
            Self::Swift => &[("sourcekit-lsp", &[])],
            Self::Kotlin => &[("kotlin-language-server", &[])],
            Self::Go => &[("gopls", &[])],
            Self::Cpp => &[("clangd", &[])],
            Self::CSharp => &[("csharp-ls", &[]), ("omnisharp", &["-lsp"])],
        }
    }

    /// Sugerencia de instalación cuando no se encuentra ningún servidor en el sistema.
    pub fn install_hint(self) -> &'static str {
        match self {
            Self::Luau => "Instala `luau-lsp` (https://github.com/JohnnyMorganz/luau-lsp/releases o `rokit add JohnnyMorganz/luau-lsp`).",
            Self::Python => "Instala `basedpyright` o `ruff` (`uv tool install basedpyright && uv tool install ruff`).",
            Self::TypeScript => "Instala `npm i -g typescript-language-server typescript`.",
            Self::Rust => "Instala `rustup component add rust-analyzer`.",
            Self::Swift => "Incluido con Xcode / Swift toolchain (`sourcekit-lsp`).",
            Self::Kotlin => "Instala `kotlin-language-server` (`brew install kotlin-language-server`).",
            Self::Go => "Instala `go install golang.org/x/tools/gopls@latest`.",
            Self::Cpp => "Instala `clangd` (LLVM / `brew install llvm` / `apt install clangd`).",
            Self::CSharp => "Instala `dotnet tool install --global csharp-ls`.",
        }
    }
}

/// Busca un binario en `PATH` y en rutas habituales de usuario (Homebrew macOS, Cargo, `~/.local/bin`).
pub(super) fn find_on_path(bin: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) {
        &["", ".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for ext in exts {
                let cand = dir.join(format!("{bin}{ext}"));
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }

    // Rutas de respaldo para apps GUI en macOS/Linux donde el PATH del entorno gráfico suele venir reducido.
    #[cfg(not(windows))]
    {
        let mut extra_dirs: Vec<PathBuf> = vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ];
        if let Ok(home) = std::env::var("HOME") {
            let home_path = PathBuf::from(home);
            extra_dirs.push(home_path.join(".cargo/bin"));
            extra_dirs.push(home_path.join(".local/bin"));
            extra_dirs.push(home_path.join(".npm-global/bin"));
        }
        for dir in extra_dirs {
            let cand = dir.join(bin);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    None
}

/// Resuelve el primer ejecutable LSP disponible para `lang`.
pub(super) fn resolve_server_command(lang: LspLanguage) -> Option<(PathBuf, &'static [&'static str])> {
    for &(bin, args) in lang.candidates() {
        if let Some(path) = find_on_path(bin) {
            return Some((path, args));
        }
    }
    None
}
