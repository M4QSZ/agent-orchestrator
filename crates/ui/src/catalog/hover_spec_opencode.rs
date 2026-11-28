//! Tarjetas de referencia (hover specs) para modelos OpenCode, gratuitos y APIs externas.

use orchestrator_core::AgentKind;

pub(super) fn opencode_hover_tuple(
    kind: AgentKind,
    lower: &str,
) -> (&'static str, &'static str, &'static str, &'static str, &'static str) {
    match lower {
        "opencode/deepseek-v4.1-flash-free" => (
            "Tier C Código · Valor A ($0 solo lectura/búsqueda)",
            "200K ctx · $0 Zen Free",
            "No",
            "No",
            "NO es DeepSeek V4 Pro. Excelente a $0 para leer archivos, buscar y resumir; no para código complejo ni 3D.",
        ),
        "opencode/tidepool-alpha-free" => (
            "Tier C · Gratis $0 (Nuevo Zen Alpha)",
            "$0 Zen Free",
            "No",
            "No",
            "Modelo gratuito nuevo en OpenCode Zen para lectura, resúmenes y pruebas ligeras.",
        ),
        "opencode/nemotron-3.5-lightning-free" => (
            "Tier C · Gratis $0 Ultra rápido (NVIDIA)",
            "$0 Zen Free",
            "No",
            "No",
            "Inferencia ultra rápida a $0 para búsquedas y resúmenes cortos.",
        ),
        "opencode/longcat-2.5-free" => (
            "Tier C · Gratis $0 (Lectura larga)",
            "$0 Zen Free",
            "No",
            "No",
            "Modelo gratuito para lectura de documentos y resúmenes sin gastar cuota.",
        ),
        "opencode/beam-free" | "opencode/iceman-free" => (
            "Tier C · Gratis $0 (Zen rápido)",
            "$0 Zen Free",
            "No",
            "No",
            "Modelo ligero gratuito de OpenCode Zen para consultas y lectura.",
        ),
        "opencode/glm-5.3-flash-free" => (
            "Tier C · Gratis (Zhipu)",
            "200K ctx · 32K out",
            "Sí",
            "No",
            "Visión y chat rápido $0 en OpenCode Free.",
        ),
        "opencode/hy4-flash-free" => (
            "Tier C · Gratis 1M (Tencent)",
            "1M ctx · 65K out",
            "Sí",
            "No",
            "Contexto 1M gratis para lectura e imágenes.",
        ),
        "opencode/big-pickle" => (
            "Tier C · Gratis OpenCode",
            "200K ctx · 32K out",
            "No",
            "No",
            "Lectura y tareas simples $0 solo texto.",
        ),
        "opencode/mimo-v2.6-flash-free" => (
            "Tier C · Gratis (Xiaomi)",
            "200K ctx · 32K out",
            "Sí",
            "No",
            "Respuestas rápidas con visión $0 en OpenCode Free.",
        ),
        "opencode/nemotron-3.5-super-vl-free" => (
            "Tier C · Gratis 1M (NVIDIA VL)",
            "1M ctx · 131K out",
            "Sí",
            "No",
            "Lectura visual/documentos largos $0 hasta 1M tokens.",
        ),
        "opencode/flint-40b-free" => (
            "Tier C · Gratis 40B",
            "262K ctx · 65K out",
            "No",
            "No",
            "Lectura y texto rápido $0.",
        ),
        s if s.contains("nemotron-3-ultra-550b") => (
            "Tier B Razonamiento · D interactivo (429 OpenRouter)",
            "262K ctx · Sin visión",
            "No",
            "No",
            "Buen razonamiento $0 pero sufre 429 constantes en OpenRouter; solo útil en cola sin prisa.",
        ),
        "groq/openai/gpt-oss-120b" => (
            "Tier A · Gratis Groq 120B",
            "131K ctx · 65K out",
            "No",
            "No",
            "Razonamiento rápido en Groq (activa Proton VPN Solo App si da 403 regional).",
        ),
        s if s.starts_with("groq/") => (
            "Tier F · Evitar (tope 7,000 ITPM)",
            "Límite 7K ITPM",
            "No",
            "No",
            "Falla con tool prompts de Cockpit por límite de tokens por minuto.",
        ),
        "opencode-go/grok-4.7" => (
            "Tier S · OpenCode Go (xAI Grok 4.7)",
            "Contexto amplio",
            "Sí",
            "No",
            "xAI no da API gratis permanente; requiere clave activa en OpenCode Go / OpenRouter.",
        ),
        s if s.starts_with("opencode-go/") => (
            "Tier F · Suscripción OpenCode Go inactiva",
            "Requiere plan Go",
            "No",
            "No",
            "No usar mientras OpenCode Go esté inactivo.",
        ),
        "github-copilot/gpt-5-mini" => (
            "Tier B (con login) · F sin auth · Copilot Free 0x",
            "200 chat + 2,000 compl./mes gratis",
            "Sí",
            "No",
            "Gratis 0x para tareas simples al conectar GitHub Copilot en Cuentas -> OpenCode.",
        ),
        "github-copilot/gpt-4.1" => (
            "Tier A · GitHub Copilot Free (0x)",
            "Incluido base en Copilot Free",
            "Sí",
            "No",
            "Modelo base 0x de GitHub Copilot para código y chat diario gratis.",
        ),
        "github-copilot/gpt-5.4-nano" => (
            "Tier A · GitHub Copilot Free",
            "Ultra rápido · Ligero",
            "No",
            "No",
            "Consultas rápidas dentro de tu cuota Copilot Free.",
        ),
        "openrouter/openrouter/free" => (
            "Tier A · Gratis (OpenRouter Router)",
            "Selector automático gratuito",
            "Según modelo",
            "No",
            "Elige automáticamente el mejor modelo `:free` disponible en tu OpenRouter.",
        ),
        "google/gemini-3-flash-preview" => (
            "Tier A+ · Gemini API",
            "1M ctx · 65K out",
            "Sí",
            "No",
            "Capa gratuita diaria en Google AI Studio con visión.",
        ),
        "google/gemini-2.5-pro" => (
            "Tier S · Gemini API",
            "1M ctx · 65K out",
            "Sí",
            "No",
            "Razonamiento y código vía Google AI Studio.",
        ),
        "google/gemini-3.1-flash-image" => (
            "Tier A · Imagen Google API",
            "131K ctx · 32K out",
            "Sí",
            "Sí",
            "Único aquí con generación nativa de imágenes + lectura visual.",
        ),
        _ => (
            match kind {
                AgentKind::ClaudeCode | AgentKind::CodexCli | AgentKind::Antigravity => {
                    "Automático / Personalizado"
                }
                AgentKind::OpenCode => "Modelo OpenCode",
            },
            "Según proveedor",
            "Depende del modelo",
            "No (CLI texto)",
            "Usa la configuración activa o modelo personalizado.",
        ),
    }
}
