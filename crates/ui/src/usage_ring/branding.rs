//! Iconografía SVG de proveedores de IA, rasterización HiDPI del ícono Gemini y colores de marca.

use crate::readability::ui_px;
use gpui::{IntoElement, Styled, rgb};
use orchestrator_core::AgentKind;

const OFFICIAL_GEMINI_SVG: &[u8] = include_bytes!("../../assets/providers/gemini-color.svg");
const OFFICIAL_ANTIGRAVITY_SVG: &[u8] =
    include_bytes!("../../assets/providers/antigravity-color.svg");

/// Rasteriza un SVG oficial policromático (Gemini / Antigravity) a píxeles físicos exactos con caché por hilo.
fn rasterize_official_brand_svg(
    renderer: &gpui::SvgRenderer,
    key: &'static str,
    svg_bytes: &'static [u8],
    phys_px: i32,
) -> Result<std::sync::Arc<gpui::RenderImage>, gpui::ImageCacheError> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;

    struct BrandRasterCache {
        parsed: HashMap<&'static str, gpui::ParsedSvg>,
        by_px: HashMap<(&'static str, i32), Arc<gpui::RenderImage>>,
    }

    thread_local! {
        static CACHE: RefCell<BrandRasterCache> = RefCell::new(BrandRasterCache {
            parsed: HashMap::new(),
            by_px: HashMap::new(),
        });
    }

    let clamped = phys_px.clamp(8, 256);
    CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(hit) = cache.by_px.get(&(key, clamped)) {
            return Ok(hit.clone());
        }
        if !cache.parsed.contains_key(key) {
            let parsed = renderer
                .parse_svg(svg_bytes)
                .map_err(|e| gpui::ImageCacheError::Other(Arc::new(anyhow::anyhow!("{e}"))))?;
            cache.parsed.insert(key, parsed);
        }
        let parsed = cache.parsed.get(key).expect("parsed svg initialized");
        let target = gpui::Size::new(gpui::DevicePixels(clamped), gpui::DevicePixels(clamped));
        let rendered = renderer
            .render_parsed(parsed, gpui::SvgSize::ExactSize(target))
            .map_err(|e| gpui::ImageCacheError::Other(Arc::new(anyhow::anyhow!("{e}"))))?;
        cache.by_px.insert((key, clamped), rendered.clone());
        Ok(rendered)
    })
}

/// Rasteriza el SVG oficial policromático de Gemini a píxeles físicos exactos con caché por hilo.
pub(super) fn rasterize_official_gemini(
    renderer: &gpui::SvgRenderer,
    phys_px: i32,
) -> Result<std::sync::Arc<gpui::RenderImage>, gpui::ImageCacheError> {
    rasterize_official_brand_svg(renderer, "gemini", OFFICIAL_GEMINI_SVG, phys_px)
}

/// Rasteriza el SVG oficial policromático de Google Antigravity a píxeles físicos exactos.
pub(super) fn rasterize_official_antigravity(
    renderer: &gpui::SvgRenderer,
    phys_px: i32,
) -> Result<std::sync::Arc<gpui::RenderImage>, gpui::ImageCacheError> {
    rasterize_official_brand_svg(renderer, "antigravity", OFFICIAL_ANTIGRAVITY_SVG, phys_px)
}

/// Ícono oficial de 4 colores de Google Gemini rasterizado 1:1 con el factor DPI de la ventana.
pub fn gemini_four_color_mark(size: f32) -> gpui::AnyElement {
    gpui::img(move |window: &mut gpui::Window, cx: &mut gpui::App| {
        let phys_px = (size * window.scale_factor()).round().max(8.0) as i32;
        Some(rasterize_official_gemini(&cx.svg_renderer(), phys_px))
    })
    .flex_shrink_0()
    .size(ui_px(size))
    .into_any_element()
}

/// Ícono oficial de 4 colores de Google Antigravity rasterizado 1:1 con el factor DPI de la ventana.
pub fn antigravity_four_color_mark(size: f32) -> gpui::AnyElement {
    gpui::img(move |window: &mut gpui::Window, cx: &mut gpui::App| {
        let phys_px = (size * window.scale_factor()).round().max(8.0) as i32;
        Some(rasterize_official_antigravity(&cx.svg_renderer(), phys_px))
    })
    .flex_shrink_0()
    .size(ui_px(size))
    .into_any_element()
}

/// Devuelve el ícono SVG del motor `kind` sin pista específica de modelo.
pub fn provider_mark(kind: AgentKind, color: gpui::Rgba, size: f32) -> gpui::AnyElement {
    provider_mark_for_model(kind, "", color, size)
}

/// Devuelve los bytes SVG monocromáticos para un `slug` de proveedor.
pub(super) fn provider_svg_bytes_by_slug(slug: &str) -> &'static [u8] {
    match slug {
        "claude" | "anthropic" => include_bytes!("../../assets/providers/claude.svg"),
        "openai" | "codex" | "chatgpt" => include_bytes!("../../assets/providers/openai.svg"),
        "antigravity" => include_bytes!("../../assets/providers/antigravity.svg"),
        "opencode" => include_bytes!("../../assets/providers/opencode.svg"),
        "openrouter" => include_bytes!("../../assets/providers/openrouter.svg"),
        "groq" => include_bytes!("../../assets/providers/groq.svg"),
        "copilot" | "github-copilot" => include_bytes!("../../assets/providers/copilot.svg"),
        "gemini" | "google" => include_bytes!("../../assets/providers/gemini.svg"),
        "deepseek" => include_bytes!("../../assets/providers/deepseek.svg"),
        "qwen" => include_bytes!("../../assets/providers/qwen.svg"),
        "zhipu" | "glm" => include_bytes!("../../assets/providers/zhipu.svg"),
        "nvidia" => include_bytes!("../../assets/providers/nvidia.svg"),
        "meta" | "llama" => include_bytes!("../../assets/providers/meta.svg"),
        "mistral" => include_bytes!("../../assets/providers/mistral.svg"),
        "kimi" | "moonshot" => include_bytes!("../../assets/providers/kimi.svg"),
        "cohere" => include_bytes!("../../assets/providers/cohere.svg"),
        "baidu" => include_bytes!("../../assets/providers/baidu.svg"),
        "gemma" => include_bytes!("../../assets/providers/gemma.svg"),
        "xai" | "grok" => include_bytes!("../../assets/providers/xai.svg"),
        _ => include_bytes!("../../assets/providers/opencode.svg"),
    }
}

/// Devuelve el ícono oficial del proveedor por `slug` (4 colores para Gemini/Antigravity, SVG tintado para el resto).
pub fn provider_mark_by_slug(slug: &str, color: gpui::Rgba, size: f32) -> gpui::AnyElement {
    match slug {
        "gemini" | "google" => gemini_four_color_mark(size),
        "antigravity" => antigravity_four_color_mark(size),
        _ => gpui::svg()
            .data(provider_svg_bytes_by_slug(slug))
            .size(ui_px(size))
            .flex_shrink_0()
            .text_color(color)
            .into_any_element(),
    }
}

/// Devuelve el ícono SVG monocromático correspondiente al `slug` del proveedor.
#[allow(dead_code)]
pub fn provider_icon_by_slug(slug: &str, color: gpui::Rgba, size: f32) -> gpui::Svg {
    gpui::svg()
        .data(provider_svg_bytes_by_slug(slug))
        .size(ui_px(size))
        .flex_shrink_0()
        .text_color(color)
}

/// Resuelve el color de acento oficial para un motor y modelo dados según el tema claro/oscuro.
pub fn brand_accent_for_model(kind: AgentKind, model_hint: &str, is_dark: bool) -> gpui::Rgba {
    let lower = model_hint.to_ascii_lowercase();
    let mono_fg = if is_dark { rgb(0xf4f4f5) } else { rgb(0x18181b) };
    let mono_soft = if is_dark { rgb(0xe4e4e7) } else { rgb(0x27272a) };

    if lower.contains("copilot") || lower.contains("kimi") || lower.contains("moonshot") {
        return mono_fg;
    }
    if lower.contains("claude")
        || lower.contains("anthropic")
        || lower.contains("haiku")
        || lower.contains("sonnet")
        || lower.contains("opus")
        || lower.contains("fable")
    {
        return if is_dark { rgb(0xd97757) } else { rgb(0xc6613f) };
    }
    if lower.contains("deepseek") {
        return if is_dark { rgb(0x4d6bfe) } else { rgb(0x3b5bdb) };
    }
    if lower.contains("qwen") || lower.contains("qwq") {
        return if is_dark { rgb(0x615ced) } else { rgb(0x4f46e5) };
    }
    if lower.contains("glm")
        || lower.contains("zhipu")
        || lower.contains("z-ai")
        || lower.contains("chatglm")
    {
        return if is_dark { rgb(0x4c6ef5) } else { rgb(0x2541d8) };
    }
    if lower.contains("nemotron") || lower.contains("nvidia") {
        return if is_dark { rgb(0x76b900) } else { rgb(0x5a8f00) };
    }
    if lower.contains("groq") {
        return if is_dark { rgb(0xf55036) } else { rgb(0xd63b22) };
    }
    if lower.contains("llama") || lower.contains("meta/") || lower.contains("meta-") {
        return if is_dark { rgb(0x1877f2) } else { rgb(0x0668e1) };
    }
    if lower.contains("mistral")
        || lower.contains("codestral")
        || lower.contains("devstral")
        || lower.contains("mixtral")
    {
        return if is_dark { rgb(0xfa520f) } else { rgb(0xd94308) };
    }
    if lower.contains("cohere") || lower.contains("command-") || lower.contains("north-") {
        return if is_dark { rgb(0x68b594) } else { rgb(0x39594d) };
    }
    if lower.contains("ernie") || lower.contains("baidu") {
        return if is_dark { rgb(0x5b6cff) } else { rgb(0x2932e1) };
    }
    if lower.contains("gemma") || lower.contains("gemini") || lower == "google" {
        return if is_dark { rgb(0x4285f4) } else { rgb(0x1a73e8) };
    }
    if lower.contains("grok") || lower.contains("xai") || lower.contains("x-ai") {
        return mono_fg;
    }
    if lower.contains("gpt")
        || lower.contains("openai")
        || lower.contains("codex")
        || lower.starts_with("o1")
        || lower.starts_with("o3")
        || lower.starts_with("o4")
    {
        return mono_fg;
    }
    if lower.contains("openrouter") {
        return mono_soft;
    }
    match kind {
        AgentKind::ClaudeCode => if is_dark { rgb(0xd97757) } else { rgb(0xc6613f) },
        AgentKind::CodexCli => mono_fg,
        AgentKind::Antigravity => if is_dark { rgb(0xe8eaed) } else { rgb(0x202124) },
        AgentKind::OpenCode => mono_soft,
    }
}

/// Clave canónica de la marca real del modelo/agente (no del distribuidor/CLI).
pub fn provider_brand_key(kind: AgentKind, model_hint: &str) -> &'static str {
    let lower = model_hint.to_ascii_lowercase();
    if lower.contains("gemini")
        || lower == "google"
        || (kind == AgentKind::Antigravity
            && (lower.contains("neon")
                || lower.contains("hydrogen")
                || lower.contains("argon")
                || lower.contains("carbon")
                || lower.contains("flash")))
    {
        return "gemini";
    }
    if lower.contains("copilot") {
        "copilot"
    } else if lower.contains("deepseek") {
        "deepseek"
    } else if lower.contains("kimi") || lower.contains("moonshot") {
        "kimi"
    } else if lower.contains("qwen") || lower.contains("qwq") {
        "qwen"
    } else if lower.contains("glm")
        || lower.contains("zhipu")
        || lower.contains("z-ai")
        || lower.contains("chatglm")
    {
        "zhipu"
    } else if lower.contains("nemotron") || lower.contains("nvidia") {
        "nvidia"
    } else if lower.contains("claude")
        || lower.contains("anthropic")
        || lower.contains("haiku")
        || lower.contains("sonnet")
        || lower.contains("opus")
        || lower.contains("fable")
    {
        "claude"
    } else if lower.contains("gemma") {
        "gemma"
    } else if lower.contains("llama") || lower.contains("meta/") || lower.contains("meta-") {
        "meta"
    } else if lower.contains("mistral")
        || lower.contains("codestral")
        || lower.contains("devstral")
        || lower.contains("mixtral")
    {
        "mistral"
    } else if lower.contains("cohere") || lower.contains("command-") || lower.contains("north-") {
        "cohere"
    } else if lower.contains("ernie") || lower.contains("baidu") {
        "baidu"
    } else if lower.contains("gpt")
        || lower.contains("openai")
        || lower.contains("codex")
        || lower.starts_with("o1")
        || lower.starts_with("o3")
        || lower.starts_with("o4")
    {
        "openai"
    } else if lower.contains("grok") || lower.contains("xai") || lower.contains("x-ai") {
        "xai"
    } else if lower.contains("groq") {
        "groq"
    } else if lower.contains("openrouter") {
        "openrouter"
    } else {
        match kind {
            AgentKind::ClaudeCode => "claude",
            AgentKind::CodexCli => "openai",
            AgentKind::Antigravity => "antigravity",
            AgentKind::OpenCode => "opencode",
        }
    }
}

/// Resuelve el elemento visual de marca para una combinación específica de motor y modelo.
pub fn provider_mark_for_model(
    kind: AgentKind,
    model_hint: &str,
    color: gpui::Rgba,
    size: f32,
) -> gpui::AnyElement {
    let bytes: &'static [u8] = match provider_brand_key(kind, model_hint) {
        "gemini" => return gemini_four_color_mark(size),
        "antigravity" => return antigravity_four_color_mark(size),
        "copilot" => include_bytes!("../../assets/providers/copilot.svg"),
        "deepseek" => include_bytes!("../../assets/providers/deepseek.svg"),
        "kimi" => include_bytes!("../../assets/providers/kimi.svg"),
        "qwen" => include_bytes!("../../assets/providers/qwen.svg"),
        "zhipu" => include_bytes!("../../assets/providers/zhipu.svg"),
        "nvidia" => include_bytes!("../../assets/providers/nvidia.svg"),
        "claude" => include_bytes!("../../assets/providers/claude.svg"),
        "gemma" => include_bytes!("../../assets/providers/gemma.svg"),
        "meta" => include_bytes!("../../assets/providers/meta.svg"),
        "mistral" => include_bytes!("../../assets/providers/mistral.svg"),
        "cohere" => include_bytes!("../../assets/providers/cohere.svg"),
        "baidu" => include_bytes!("../../assets/providers/baidu.svg"),
        "openai" => include_bytes!("../../assets/providers/openai.svg"),
        "xai" => include_bytes!("../../assets/providers/xai.svg"),
        "groq" => include_bytes!("../../assets/providers/groq.svg"),
        "openrouter" => include_bytes!("../../assets/providers/openrouter.svg"),
        _ => include_bytes!("../../assets/providers/opencode.svg"),
    };
    gpui::svg()
        .data(bytes)
        .size(ui_px(size))
        .flex_shrink_0()
        .text_color(color)
        .into_any_element()
}
