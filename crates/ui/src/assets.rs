//! Registro de íconos Lucide y logotipos SVG de proveedores y puentes MCP embebidos en el binario de UI.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};
use gpui_kit::assets::{Assets as DefaultAssets, icon_assets};

icon_assets!(
    CockpitExtraAssets,
    [
        Shield,
        ShieldCheck,
        ShieldAlert,
        ShieldOff,
        Sparkles,
        Plug,
        Link,
        Trash,
        Pause,
        Settings,
        SlidersHorizontal,
        Clock,
        Wrench,
        Square,
        Database,
        Lock,
        MessageSquare,
        MessageSquarePlus,
        FolderPlus,
        QrCode,
        Zap,
        LogOut,
        LogIn,
        Monitor,
        Apple,
        Footprints,
        Mountain,
        ZoomIn,
        ZoomOut,
        Mic,
        MicOff,
        WindowMinimize,
        WindowMaximize,
        WindowRestore,
        WindowClose,
        Paperclip,
        Image,
        Flame,
        Bug,
        Copy,
        List,
        Minimize2,
        ExternalLink,
        Eye,
        Cpu,
        Pin,
        Pencil,
        Download,
        GitCompare,
        Terminal,
        Maximize2,
        Gamepad2,
        Box,
        ArrowUpRight,
        Send,
        SquareTerminal
    ]
);

/// Combina los íconos por defecto de `gpui-kit` con los íconos Lucide adicionales y los SVG
/// oficiales de proveedores de IA y puentes MCP usados en el chat, selector de modelos y catálogo.
pub(crate) struct CockpitAssets;

const PROVIDER_SVG_PATHS: &[&str] = &[
    "providers/claude.svg",
    "providers/openai.svg",
    "providers/antigravity.svg",
    "providers/gemini.svg",
    "providers/opencode.svg",
    "providers/copilot.svg",
    "providers/deepseek.svg",
    "providers/openrouter.svg",
    "providers/groq.svg",
    "providers/nvidia.svg",
    "providers/qwen.svg",
    "providers/zhipu.svg",
    "providers/meta.svg",
    "providers/mistral.svg",
    "providers/kimi.svg",
    "providers/cohere.svg",
    "providers/baidu.svg",
    "providers/gemma.svg",
    "providers/xai.svg",
];

const BRIDGE_SVG_PATHS: &[&str] = &[
    "bridges/google.svg",
    "bridges/google-cli.svg",
    "bridges/colab.svg",
    "bridges/gmail.svg",
    "bridges/excel.svg",
    "bridges/word.svg",
    "bridges/powerpoint.svg",
    "bridges/pdf.svg",
    "bridges/markitdown.svg",
    "bridges/libreoffice.svg",
    "bridges/microsoft.svg",
    "bridges/notion.svg",
    "bridges/canva.svg",
    "bridges/figma.svg",
    "bridges/chrome.svg",
    "bridges/playwright.svg",
    "bridges/godot.svg",
    "bridges/roblox.svg",
    "bridges/blender.svg",
    "bridges/unity.svg",
    "bridges/github.svg",
    "bridges/supabase.svg",
    "bridges/database.svg",
    "bridges/sqlite.svg",
    "bridges/linear.svg",
    "bridges/files.svg",
    "bridges/windows.svg",
    "bridges/davinci.svg",
    "bridges/remotion.svg",
    "bridges/reaper.svg",
    "bridges/flstudio.svg",
    "bridges/ableton.svg",
    "bridges/suno.svg",
    "bridges/supercollider.svg",
    "bridges/lean.svg",
    "bridges/pantograph.svg",
];

/// Pista circular y arco orbital (125°, r=9.5 con margen AA seguro) para `orbital_arc` en GPU.
pub(crate) const ORBITAL_TRACK_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.6"><circle cx="12" cy="12" r="9.5"/></svg>"#;
pub(crate) const ORBITAL_ARC_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.6" stroke-linecap="round"><path d="M12 2.5A9.5 9.5 0 0 1 19.78 17.45"/></svg>"#;

impl AssetSource for CockpitAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let embedded: Option<&'static [u8]> = match path {
            "ui/orbital-track.svg" => Some(ORBITAL_TRACK_SVG),
            "ui/orbital-arc.svg" => Some(ORBITAL_ARC_SVG),
            "providers/claude.svg" => Some(include_bytes!("../assets/providers/claude.svg")),
            "providers/openai.svg" => Some(include_bytes!("../assets/providers/openai.svg")),
            "providers/antigravity.svg" => {
                Some(include_bytes!("../assets/providers/antigravity.svg"))
            }
            "providers/gemini.svg" => Some(include_bytes!("../assets/providers/gemini.svg")),
            "providers/opencode.svg" => Some(include_bytes!("../assets/providers/opencode.svg")),
            "providers/copilot.svg" => Some(include_bytes!("../assets/providers/copilot.svg")),
            "providers/deepseek.svg" => Some(include_bytes!("../assets/providers/deepseek.svg")),
            "providers/openrouter.svg" => Some(include_bytes!("../assets/providers/openrouter.svg")),
            "providers/groq.svg" => Some(include_bytes!("../assets/providers/groq.svg")),
            "providers/nvidia.svg" => Some(include_bytes!("../assets/providers/nvidia.svg")),
            "providers/qwen.svg" => Some(include_bytes!("../assets/providers/qwen.svg")),
            "providers/zhipu.svg" => Some(include_bytes!("../assets/providers/zhipu.svg")),
            "providers/meta.svg" => Some(include_bytes!("../assets/providers/meta.svg")),
            "providers/mistral.svg" => Some(include_bytes!("../assets/providers/mistral.svg")),
            "providers/kimi.svg" => Some(include_bytes!("../assets/providers/kimi.svg")),
            "providers/cohere.svg" => Some(include_bytes!("../assets/providers/cohere.svg")),
            "providers/baidu.svg" => Some(include_bytes!("../assets/providers/baidu.svg")),
            "providers/gemma.svg" => Some(include_bytes!("../assets/providers/gemma.svg")),
            "providers/xai.svg" => Some(include_bytes!("../assets/providers/xai.svg")),
            "bridges/google.svg" => Some(include_bytes!("../assets/bridges/google.svg")),
            "bridges/google-cli.svg" => Some(include_bytes!("../assets/bridges/google-cli.svg")),
            "bridges/colab.svg" => Some(include_bytes!("../assets/bridges/colab.svg")),
            "bridges/gmail.svg" => Some(include_bytes!("../assets/bridges/gmail.svg")),
            "bridges/excel.svg" => Some(include_bytes!("../assets/bridges/excel.svg")),
            "bridges/word.svg" => Some(include_bytes!("../assets/bridges/word.svg")),
            "bridges/powerpoint.svg" => Some(include_bytes!("../assets/bridges/powerpoint.svg")),
            "bridges/pdf.svg" => Some(include_bytes!("../assets/bridges/pdf.svg")),
            "bridges/markitdown.svg" => Some(include_bytes!("../assets/bridges/markitdown.svg")),
            "bridges/libreoffice.svg" => Some(include_bytes!("../assets/bridges/libreoffice.svg")),
            "bridges/microsoft.svg" => Some(include_bytes!("../assets/bridges/microsoft.svg")),
            "bridges/notion.svg" => Some(include_bytes!("../assets/bridges/notion.svg")),
            "bridges/canva.svg" => Some(include_bytes!("../assets/bridges/canva.svg")),
            "bridges/figma.svg" => Some(include_bytes!("../assets/bridges/figma.svg")),
            "bridges/chrome.svg" => Some(include_bytes!("../assets/bridges/chrome.svg")),
            "bridges/playwright.svg" => Some(include_bytes!("../assets/bridges/playwright.svg")),
            "bridges/godot.svg" => Some(include_bytes!("../assets/bridges/godot.svg")),
            "bridges/roblox.svg" => Some(include_bytes!("../assets/bridges/roblox.svg")),
            "bridges/blender.svg" => Some(include_bytes!("../assets/bridges/blender.svg")),
            "bridges/unity.svg" => Some(include_bytes!("../assets/bridges/unity.svg")),
            "bridges/github.svg" => Some(include_bytes!("../assets/bridges/github.svg")),
            "bridges/supabase.svg" => Some(include_bytes!("../assets/bridges/supabase.svg")),
            "bridges/database.svg" => Some(include_bytes!("../assets/bridges/database.svg")),
            "bridges/sqlite.svg" => Some(include_bytes!("../assets/bridges/sqlite.svg")),
            "bridges/linear.svg" => Some(include_bytes!("../assets/bridges/linear.svg")),
            "bridges/files.svg" => Some(include_bytes!("../assets/bridges/files.svg")),
            "bridges/windows.svg" => Some(include_bytes!("../assets/bridges/windows.svg")),
            "bridges/davinci.svg" => Some(include_bytes!("../assets/bridges/davinci.svg")),
            "bridges/remotion.svg" => Some(include_bytes!("../assets/bridges/remotion.svg")),
            "bridges/reaper.svg" => Some(include_bytes!("../assets/bridges/reaper.svg")),
            "bridges/flstudio.svg" => Some(include_bytes!("../assets/bridges/flstudio.svg")),
            "bridges/ableton.svg" => Some(include_bytes!("../assets/bridges/ableton.svg")),
            "bridges/suno.svg" => Some(include_bytes!("../assets/bridges/suno.svg")),
            "bridges/supercollider.svg" => {
                Some(include_bytes!("../assets/bridges/supercollider.svg"))
            }
            "bridges/lean.svg" => Some(include_bytes!("../assets/bridges/lean.svg")),
            "bridges/pantograph.svg" => Some(include_bytes!("../assets/bridges/pantograph.svg")),
            _ => None,
        };
        if let Some(bytes) = embedded {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Some(bytes) = crate::duotone_icons::load_duotone_icon(path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Ok(Some(bytes)) = CockpitExtraAssets.load(path) {
            return Ok(Some(bytes));
        }
        DefaultAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = CockpitExtraAssets.list(path)?;
        items.extend(DefaultAssets.list(path)?);
        if path.is_empty() || path == "ui" {
            items.push(SharedString::from("ui/orbital-arc.svg"));
        }
        if path.is_empty() || path == "providers" {
            items.extend(PROVIDER_SVG_PATHS.iter().map(|p| SharedString::from(*p)));
        }
        if path.is_empty() || path == "bridges" {
            items.extend(BRIDGE_SVG_PATHS.iter().map(|p| SharedString::from(*p)));
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::assets::IconName as LucideIconName;

    #[test]
    fn all_cockpit_lucide_icons_load_from_assets() {
        let icons = [
            LucideIconName::ArrowDown,
            LucideIconName::ArrowUp,
            LucideIconName::ArrowUpRight,
            LucideIconName::Bell,
            LucideIconName::Bot,
            LucideIconName::Box,
            LucideIconName::Bug,
            LucideIconName::Calendar,
            LucideIconName::Check,
            LucideIconName::ChevronDown,
            LucideIconName::ChevronLeft,
            LucideIconName::ChevronRight,
            LucideIconName::ChevronUp,
            LucideIconName::CircleDollarSign,
            LucideIconName::Clock,
            LucideIconName::Close,
            LucideIconName::Copy,
            LucideIconName::Delete,
            LucideIconName::Download,
            LucideIconName::ExternalLink,
            LucideIconName::Eye,
            LucideIconName::FileText,
            LucideIconName::Flame,
            LucideIconName::Folder,
            LucideIconName::FolderOpen,
            LucideIconName::FolderPlus,
            LucideIconName::Gamepad2,
            LucideIconName::GitCompare,
            LucideIconName::Hash,
            LucideIconName::Headphones,
            LucideIconName::Image,
            LucideIconName::Link,
            LucideIconName::List,
            LucideIconName::LogIn,
            LucideIconName::LogOut,
            LucideIconName::Maximize,
            LucideIconName::Maximize2,
            LucideIconName::MessageSquare,
            LucideIconName::MessageSquarePlus,
            LucideIconName::Mic,
            LucideIconName::MicOff,
            LucideIconName::Minimize,
            LucideIconName::Minimize2,
            LucideIconName::Monitor,
            LucideIconName::Moon,
            LucideIconName::Palette,
            LucideIconName::PanelRightOpen,
            LucideIconName::Paperclip,
            LucideIconName::Pause,
            LucideIconName::Pencil,
            LucideIconName::Pin,
            LucideIconName::Plug,
            LucideIconName::Plus,
            LucideIconName::QrCode,
            LucideIconName::RefreshCw,
            LucideIconName::Search,
            LucideIconName::Send,
            LucideIconName::Settings,
            LucideIconName::Shield,
            LucideIconName::ShieldAlert,
            LucideIconName::ShieldCheck,
            LucideIconName::ShieldOff,
            LucideIconName::SlidersHorizontal,
            LucideIconName::Sparkles,
            LucideIconName::Square,
            LucideIconName::SquareTerminal,
            LucideIconName::Sun,
            LucideIconName::Terminal,
            LucideIconName::Trash,
            LucideIconName::TriangleAlert,
            LucideIconName::User,
            LucideIconName::WindowClose,
            LucideIconName::WindowMaximize,
            LucideIconName::WindowMinimize,
            LucideIconName::WindowRestore,
            LucideIconName::Wrench,
            LucideIconName::Zap,
        ];

        for icon in icons {
            let path = icon.path();
            let loaded = CockpitAssets
                .load(path.as_ref())
                .unwrap_or_else(|e| panic!("asset load error for {icon:?} ({path}): {e}"));
            let bytes = loaded
                .unwrap_or_else(|| panic!("missing icon asset for {icon:?} ({path})"));
            assert!(
                !bytes.is_empty(),
                "empty SVG bytes for {icon:?} ({path})"
            );
            let text = std::str::from_utf8(bytes.as_ref())
                .unwrap_or_else(|e| panic!("non-UTF8 SVG for {icon:?} ({path}): {e}"));
            assert!(
                text.contains("<svg"),
                "invalid SVG payload for {icon:?} ({path})"
            );
        }

        // Also verify bundled Roblox bridge SVG loads cleanly for menu row rendering.
        let roblox = CockpitAssets
            .load("bridges/roblox.svg")
            .expect("bridges/roblox.svg load ok")
            .expect("bridges/roblox.svg present");
        assert!(!roblox.is_empty());
    }
}
