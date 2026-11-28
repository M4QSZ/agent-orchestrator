//! Tabla estática de modelos predefinidos para Claude Code, Codex CLI, Antigravity y OpenCode.

use orchestrator_core::AgentKind;

use super::types::ModelChoice;

/// Lista ordenada de modelos disponibles por defecto antes de fusionar descubrimientos live.
pub const MODELS: &[ModelChoice] = &[
    // --- Claude Code ---
    ModelChoice { kind: AgentKind::ClaudeCode, id: "claude-opus-5-5", label: "Opus 5.5", hint: "Razonamiento top", efforts: &["low", "medium", "high", "max"] },
    ModelChoice { kind: AgentKind::ClaudeCode, id: "claude-fable-5-2[1m]", label: "Fable 5.2 (1M)", hint: "Plan largo · 1M ctx", efforts: &["low", "medium", "high", "max"] },
    ModelChoice { kind: AgentKind::ClaudeCode, id: "claude-sonnet-5-5", label: "Sonnet 5.5", hint: "Equilibrado diario", efforts: &["low", "medium", "high", "max"] },
    ModelChoice { kind: AgentKind::ClaudeCode, id: "claude-haiku-5-5", label: "Haiku 5.5", hint: "Ultra rápido", efforts: &["low", "medium", "high", "max"] },
    ModelChoice { kind: AgentKind::ClaudeCode, id: "claude-opus-4-8", label: "Opus 4.8", hint: "Clásico", efforts: &["low", "medium", "high", "max"] },
    ModelChoice { kind: AgentKind::ClaudeCode, id: "", label: "Claude Auto", hint: "Por defecto del CLI", efforts: &["low", "medium", "high", "max"] },
    // --- Codex CLI ---
    ModelChoice { kind: AgentKind::CodexCli, id: "gpt-6.2-sol", label: "GPT-6.2 Sol", hint: "Principal Codex (más reciente)", efforts: &["low", "medium", "high", "xhigh", "max"] },
    ModelChoice { kind: AgentKind::CodexCli, id: "gpt-6.2-astra", label: "GPT-6.2 Astra", hint: "3D / Math / Ingeniería extrema", efforts: &["low", "medium", "high", "xhigh", "max"] },
    ModelChoice { kind: AgentKind::CodexCli, id: "gpt-6.1-terra", label: "GPT-6.1 Terra", hint: "Visión / UI S+", efforts: &["low", "medium", "high", "xhigh", "max"] },
    ModelChoice { kind: AgentKind::CodexCli, id: "codex-auto-review", label: "Codex Auto Review", hint: "Auditoría y revisión de PR/diffs", efforts: &["low", "medium", "high", "xhigh"] },
    ModelChoice { kind: AgentKind::CodexCli, id: "gpt-reserve", label: "GPT-Reserve", hint: "Reserva Codex", efforts: &["low", "medium", "high", "xhigh"] },
    ModelChoice { kind: AgentKind::CodexCli, id: "gpt-6-luna", label: "GPT-6 Luna", hint: "Rápido", efforts: &["low", "medium", "high", "xhigh", "max"] },
    ModelChoice { kind: AgentKind::CodexCli, id: "gpt-5.6-sol", label: "GPT-5.6 Sol", hint: "Ligero", efforts: &["low", "medium", "high", "xhigh", "max"] },
    ModelChoice { kind: AgentKind::CodexCli, id: "", label: "Codex Auto", hint: "Por defecto del CLI", efforts: &["low", "medium", "high", "xhigh", "max"] },
    // --- Antigravity ---
    ModelChoice { kind: AgentKind::Antigravity, id: "gemini-4-neon", label: "Gemini 4 Neon", hint: "Razonamiento avanzado", efforts: &["low", "medium", "high", "xhigh"] },
    ModelChoice { kind: AgentKind::Antigravity, id: "gemini-4-hydrogen", label: "Gemini 4 Hydrogen", hint: "Más capaz", efforts: &["low", "medium", "high", "xhigh"] },
    ModelChoice { kind: AgentKind::Antigravity, id: "gemini-4-argon", label: "Gemini 4 Argon", hint: "Razonamiento pesado 1M", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::Antigravity, id: "gemini-pro-orchestrator-neon", label: "Orchestrator (Neon)", hint: "Orquestador nativo AGY", efforts: &[] },
    ModelChoice { kind: AgentKind::Antigravity, id: "gemini-pro-orchestrator-g1-pro", label: "Orchestrator (Argon)", hint: "Orquestador largo AGY", efforts: &[] },
    ModelChoice { kind: AgentKind::Antigravity, id: "gemini-3.8-flash", label: "Gemini 3.8 Flash", hint: "Ultra rápido", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::Antigravity, id: "claude-opus-5-5", label: "Opus 5.5 (AGY)", hint: "Vía Antigravity", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::Antigravity, id: "claude-sonnet-5-5", label: "Sonnet 5.5 (AGY)", hint: "Vía Antigravity", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::Antigravity, id: "gpt-oss-120b", label: "GPT-OSS 120B", hint: "Abierto", efforts: &["medium"] },
    ModelChoice { kind: AgentKind::Antigravity, id: "", label: "Antigravity Auto", hint: "Por defecto del CLI", efforts: &["low", "medium", "high", "xhigh"] },
    // --- OpenCode ($0 Zen Free, Go, Copilot, OpenRouter, Google, Groq) ---
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/deepseek-v4.1-flash-free", label: "DeepSeek V4.1 Flash Free", hint: "Gratis $0 · Lectura y búsqueda", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/tidepool-alpha-free", label: "Tidepool Alpha Free", hint: "Gratis $0 · Nuevo Zen", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/nemotron-3.5-lightning-free", label: "Nemotron 3.5 Lightning Free", hint: "Gratis $0 · Ultra rápido NVIDIA", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/longcat-2.5-free", label: "LongCat 2.5 Free", hint: "Gratis $0 · Lectura larga", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/beam-free", label: "Beam Free", hint: "Gratis $0 · Respuestas rápidas", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/iceman-free", label: "Iceman Free", hint: "Gratis $0 · Zen", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/hy4-flash-free", label: "HY4 Flash Free", hint: "Gratis $0 · 1M + Visión", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/big-pickle", label: "Big Pickle Free", hint: "Gratis $0 · Texto", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/mimo-v2.6-flash-free", label: "MiMo V2.6 Flash Free", hint: "Gratis $0 · Visión rápida", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/nemotron-3.5-super-vl-free", label: "Nemotron 3.5 Super VL Free", hint: "Gratis · Visión/Audio", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode/flint-40b-free", label: "Flint 40B Free", hint: "Gratis OpenCode", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode-go/deepseek-v4-pro", label: "DeepSeek V4 Pro", hint: "OpenCode Go", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode-go/glm-5.2", label: "GLM 5.2", hint: "OpenCode Go", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode-go/kimi-k3", label: "Kimi K3", hint: "OpenCode Go", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode-go/qwen3.7-max", label: "Qwen 3.7 Max", hint: "OpenCode Go", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "github-copilot/gpt-5-mini", label: "GPT-5 Mini (Copilot)", hint: "Copilot Free (0x · 200/mes)", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "github-copilot/gpt-4.1", label: "GPT-4.1 (Copilot)", hint: "Copilot Free (0x base)", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "github-copilot/gpt-5.4-nano", label: "GPT-5.4 Nano (Copilot)", hint: "Copilot Free rápido", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "openrouter/openrouter/free", label: "OpenRouter Auto Free", hint: "Gratis · Ya conectado", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "openrouter/nvidia/nemotron-3-ultra-550b-a55b:free", label: "Nemotron 3 Ultra 550B", hint: "Gratis OpenRouter", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "opencode-go/grok-4.7", label: "Grok 4.7 (OpenCode Go)", hint: "xAI · Requiere Go activo", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "google/gemini-3-flash-preview", label: "Gemini 3 Flash (Chat)", hint: "Gemini Chat API (no AGY)", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "google/gemini-2.5-pro", label: "Gemini 2.5 Pro (Chat)", hint: "Gemini Chat API (no AGY)", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "google/gemini-3.1-flash-image", label: "Gemini 3.1 Flash Image", hint: "Genera + lee imágenes", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "groq/openai/gpt-oss-120b", label: "GPT-OSS 120B (Groq)", hint: "Gratis Groq (VPN si da 403)", efforts: &["low", "medium", "high"] },
    ModelChoice { kind: AgentKind::OpenCode, id: "", label: "OpenCode Auto", hint: "Por defecto del CLI", efforts: &["low", "medium", "high"] },
];
