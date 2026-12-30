//! Tablas léxicas O(1) para el firewall de idioma ES/EN (`lang_guard`): préstamos técnicos,
//! homógrafos exactos bilingües y vocabulario inequívoco de prosa en inglés y español.

use std::collections::HashSet;
use std::sync::OnceLock;

/// Homógrafos exactos de uso frecuente en ambos idiomas (ES y EN).
/// Nunca deben clasificarse como exclusivos de un idioma ni provocar flips falsos (`has `, `he `, `help me `, `no `).
const BILINGUAL_HOMOGRAPHS: &[&str] = &[
    "a", "me", "no", "he", "has", "ha", "sin", "son", "fin", "par", "red", "pan", "plan", "pie",
    "sal", "bar", "gas", "bus", "van", "come", "dice", "once", "echo", "solo", "base", "error",
    "control", "color", "motor", "favor", "normal", "general", "simple", "actual", "real",
    "local", "total", "final", "original", "personal", "central", "global", "social", "natural",
    "idea", "area", "auto", "extra", "video", "audio", "radio", "studio", "editor", "cursor",
    "monitor", "vector", "factor", "sector", "actor", "doctor", "honor", "metal", "canal",
    "capital", "digital", "manual", "visual", "virtual", "material", "terminal", "minimal",
    "optimal", "vertical", "horizontal", "legal", "moral", "vital", "fatal", "mental", "neutral",
    "cultural", "temporal", "probable", "visible", "flexible", "compatible", "cable", "variable",
    "triple",
];

/// Préstamos técnicos reales que desarrolladores hispanohablantes escriben normalmente en frases en español.
/// Excluye intencionalmente prosa inglesa común (`files`, `changes`, `check`, `review`, `fix`, `working`, `please`, etc.).
const SHARED_DEV_LOANWORDS: &[&str] = &[
    "ai", "alpha", "android", "api", "app", "arg", "args", "async", "await", "backend", "backfill",
    "backoff", "badge", "banner", "beam", "benchmark", "beta", "binary", "blender", "branch",
    "buffer", "bug", "bugs", "build", "builder", "cache", "canary", "canva", "canvas", "card",
    "cargo", "cd", "cdp", "chat", "checkbox", "checker", "checkpoint", "chip", "chips", "chunk",
    "chunks", "ci", "cli", "click", "client", "clippy", "clone", "cockpit", "commit", "composer",
    "corpus", "cpp", "cpu", "crate", "crates", "crash", "cs", "css", "csv", "cursor", "custom",
    "daemon", "debounce", "debug", "deploy", "dev", "diff", "directx", "discover", "dock",
    "docker", "dom", "drag", "drawer", "drop", "dropdown", "dx12", "edge", "edges", "endpoint",
    "enum", "env", "event", "events", "fallback", "figma", "flag", "flags", "fmt", "fn", "focus",
    "footer", "fork", "fps", "frontend", "fuzzy", "ghost", "git", "github", "gitlab", "go",
    "godot", "gpu", "gpui", "gradle", "graph", "handler", "harness", "header", "helper",
    "highlight", "hook", "hooks", "hotfix", "hotkey", "hover", "html", "http", "https", "ia", "id",
    "impl", "index", "inertia", "ios", "ipc", "issue", "issues", "jpg", "js", "json", "jsx",
    "jwt", "kepler", "kt", "lag", "lan", "layout", "let", "lexer", "lint", "linux", "llm",
    "loader", "lock", "locks", "log", "logs", "lsp", "lua", "luau", "lune", "macos", "manager",
    "markdown", "matcher", "mcp", "md", "merge", "mesh", "metal", "metric", "metrics", "midi",
    "mod", "modal", "monorepo", "mp4", "mut", "mutex", "navbar", "ngram", "ngrams", "nightly",
    "node", "nodes", "npm", "ok", "onnx", "opengl", "orbit", "ota", "overlay", "pane", "panel",
    "parser", "patch", "payload", "pdf", "picker", "ping", "pipeline", "plugin", "plugins", "png",
    "pnpm", "polling", "popover", "port", "pr", "prefix", "preset", "presets", "prod", "profile",
    "prompt", "prompts", "proxy", "pub", "pull", "push", "pwa", "py", "pytest", "python", "queue",
    "ram", "rebase", "regex", "relay", "release", "render", "repo", "repos", "resize", "retry",
    "roblox", "rojo", "rollback", "router", "rpc", "rs", "runner", "runtime", "rust", "sandbox",
    "scanner", "schema", "score", "script", "scripts", "scroll", "scrollbar", "sdk", "server",
    "shader", "shaders", "shortcut", "sidebar", "slider", "slm", "slot", "slots", "snapshot",
    "snippet", "snippets", "socket", "split", "sql", "staging", "stash", "state", "statusbar",
    "stdio", "store", "str", "stream", "streaming", "struct", "submodule", "suffix", "supabase",
    "svg", "swift", "sync", "tab", "tabs", "tag", "tags", "task", "tasks", "tess", "test", "tests",
    "theme", "throttle", "tier", "timeout", "titlebar", "toast", "toggle", "token", "tokens",
    "toml", "toolbar", "tooltip", "topbar", "tracker", "trait", "tree", "ts", "tsx", "tunnel",
    "ui", "url", "urls", "use", "uv", "ux", "vec", "viewer", "viewport", "vocab", "vpn", "vulkan",
    "watcher", "wav", "web", "webhook", "webp", "websocket", "wgpu", "wgsl", "widget", "widgets",
    "wifi", "window", "windows", "worker", "worktree", "wrapper", "xcode", "xcodebuild", "xml",
    "yaml", "yarn", "yml", "zoom", "serde", "leptos", "axum", "tokio", "ratatui", "tauri",
    "wasm", "vite", "biome", "eslint", "prettier", "prisma", "drizzle", "redis", "postgres",
    "sqlite", "graphql", "grpc", "protobuf", "react", "vue", "svelte", "tailwind", "bevy", "egui",
    "iced", "slint", "deno", "rustc", "rustup", "nextest", "sqlx", "clap", "tracing", "anyhow",
    "thiserror", "rayon", "reqwest", "hyper", "actix", "rocket", "dioxus", "yew", "fastapi",
    "django", "flask", "pytorch", "numpy", "pandas", "pydantic", "ruff", "mypy",
];

/// Palabras inequívocamente inglesas (prosa / verbos / funcionales) que nunca deben sugerirse en español.
const STRONG_EN_PROSE: &[&str] = &[
    "the", "and", "for", "with", "this", "that", "these", "those", "from", "into", "about",
    "please", "would", "could", "should", "which", "where", "when", "what", "why", "how", "have",
    "been", "were", "will", "does", "did", "their", "there", "here", "your", "our", "they", "only",
    "just", "also", "still", "already", "without", "because", "before", "after", "between", "not",
    "but", "are", "was", "yes", "don't", "doesn't", "didn't", "isn't", "aren't", "wasn't",
    "weren't", "haven't", "hasn't", "hadn't", "wouldn't", "couldn't", "shouldn't", "can't",
    "won't", "it's", "i'm", "let's", "we're", "you're", "they're", "that's", "there's", "here's",
    "what's", "who's", "i've", "i'll", "i'd", "you've", "you'll", "we've", "we'll", "hello", "hi",
    "thanks", "sorry", "told", "guy", "lot", "being", "came", "days", "wonder", "instead",
    "ahead", "changes", "change", "files", "file", "working", "failing",
    "running", "passing", "missing", "broken", "check", "checks", "review", "fix", "fixes", "add",
    "remove", "delete", "update", "create", "verify", "apply", "revert", "adjust", "explain",
    "summarize", "continue", "finish", "remaining", "option", "options", "step", "steps", "both",
    "another", "approach", "root", "cause", "happened", "again", "shorter", "cleaner", "faster",
    "better", "deeper", "concrete", "example", "summary", "want", "need", "make", "sure", "give",
    "show", "try", "solving", "works", "folder", "project", "code", "implementation",
    "performance", "configuration", "prediction", "predictive", "keyboard", "language", "words",
    "word", "phrase", "phrases", "go", "points", "key", "next", "direct", "using", "trying",
    "getting", "looking", "going", "think", "know", "see", "take", "put", "looks", "seems",
    "although", "while", "always", "never", "under", "over", "every", "other", "small", "short",
    "long", "least",
];

/// Palabras inequívocamente españolas (funcionales y verbos/sustantivos frecuentes).
const STRONG_ES_PROSE: &[&str] = &[
    "el", "la", "los", "las", "del", "una", "uno", "que", "con", "por", "para", "como", "donde",
    "cuando", "cual", "esto", "esta", "estos", "estas", "ese", "esa", "eso", "pero", "muy", "todo",
    "todos", "toda", "todas", "bien", "mal", "algo", "nada", "poco", "mucho", "mejor", "peor",
    "entonces", "vale", "bueno", "buenos", "buenas", "hola", "gracias", "perfecto", "claro",
    "genial", "oye", "porfa", "casa", "noche", "mundo", "tambien", "porque", "todavia", "ahora",
    "antes", "despues", "siempre", "nunca", "tampoco", "aunque", "mientras", "desde", "hasta",
    "sobre", "entre", "cada", "otro", "otra", "otros", "otras", "mismo", "misma", "nuevo",
    "nueva", "nuevos", "nuevas", "quien", "quienes", "nadie", "alguien", "casi", "luego",
    "ademas", "aqui", "alli", "ahi", "soy", "era", "lee", "baja", "pasa", "quiero", "necesito",
    "puedes", "puedo", "puede", "pueden", "tengo", "tiene", "tienen", "estoy", "hace", "hacen",
    "hacer", "vamos", "voy", "revisa", "revisar", "arregla", "arreglar", "corrige", "corregir",
    "verifica", "verificar", "cambia", "cambiar", "mejora", "mejorar", "explica", "explicar",
    "archivo", "archivos", "cambios", "pruebas", "prueba", "fallo", "falla", "codigo", "paso",
    "pasos", "opcion", "opciones", "hazlo", "aplica", "aplicar", "sube", "subir", "corre",
    "correr", "compila", "compilar", "muestrame", "dame", "dime", "ayudame", "adelante",
    "pendientes", "cambiamos", "funciona", "funcione",
];

fn set_from(slice: &'static [&'static str]) -> HashSet<&'static str> {
    slice.iter().copied().collect()
}

#[inline]
pub(super) fn is_bilingual_homograph(low: &str) -> bool {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| set_from(BILINGUAL_HOMOGRAPHS)).contains(low)
}

#[inline]
pub(super) fn is_shared_dev_loanword_set(low: &str) -> bool {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| set_from(SHARED_DEV_LOANWORDS)).contains(low)
}

#[inline]
pub(super) fn is_strong_en_prose(low: &str) -> bool {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| set_from(STRONG_EN_PROSE)).contains(low)
}

#[inline]
pub(super) fn is_strong_es_prose(low: &str) -> bool {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| set_from(STRONG_ES_PROSE)).contains(low)
}
