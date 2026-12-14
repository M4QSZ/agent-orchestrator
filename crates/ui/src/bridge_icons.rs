//! Iconografía oficial de alta resolución (HiDPI) para los 35 puentes MCP del catálogo.
//!
//! Los logotipos policromáticos se rasterizan 1:1 en píxeles físicos mediante `gpui::SvgRenderer`
//! con caché por hilo (igual que `gemini_four_color_mark` en `usage_ring/branding.rs`), preservando
//! todos sus colores y degradados oficiales. Las marcas estrictamente monocromáticas (`github`,
//! `unity`, `ableton`, `supercollider`) se renderizan con `gpui::svg()` adaptándose al tema activo.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{AnyElement, IntoElement, Styled, rgb};

/// Metadatos visuales de un puente MCP: clave de ícono, color de acento hex, etiqueta corta y si es monocromo.
#[derive(Clone, Copy)]
pub(crate) struct BridgeVisual {
    pub(crate) icon_key: &'static str,
    pub(crate) accent_hex: u32,
    pub(crate) tag: &'static str,
    pub(crate) mono: bool,
}

/// Resuelve los metadatos visuales y de marca para un puente del catálogo.
pub(crate) fn bridge_visual_meta(id: &str) -> BridgeVisual {
    match id {
        "google-workspace" => BridgeVisual { icon_key: "google", accent_hex: 0x4285F4, tag: "OAuth", mono: false },
        "google-cli" => BridgeVisual { icon_key: "google-cli", accent_hex: 0x34A853, tag: "Oficial", mono: false },
        "colab" | "google-colab" => BridgeVisual { icon_key: "colab", accent_hex: 0xF9AB00, tag: "GPU", mono: false },
        "gmail-autoauth" => BridgeVisual { icon_key: "gmail", accent_hex: 0xEA4335, tag: "OAuth", mono: false },
        "excel" => BridgeVisual { icon_key: "excel", accent_hex: 0x1D6F42, tag: "Local", mono: false },
        "word" => BridgeVisual { icon_key: "word", accent_hex: 0x2B579A, tag: "Local", mono: false },
        "powerpoint" => BridgeVisual { icon_key: "powerpoint", accent_hex: 0xD24726, tag: "Local", mono: false },
        "pdf-mcp" => BridgeVisual { icon_key: "pdf", accent_hex: 0xFA0F00, tag: "Local", mono: false },
        "markitdown" => BridgeVisual { icon_key: "markitdown", accent_hex: 0x00A4EF, tag: "Oficial", mono: false },
        "libreoffice" => BridgeVisual { icon_key: "libreoffice", accent_hex: 0x18A303, tag: "Local", mono: false },
        "ms365" => BridgeVisual { icon_key: "microsoft", accent_hex: 0x0078D4, tag: "OAuth", mono: false },
        "notion" => BridgeVisual { icon_key: "notion", accent_hex: 0x9CA3AF, tag: "Remoto", mono: false },
        "canva" => BridgeVisual { icon_key: "canva", accent_hex: 0x00C4CC, tag: "Remoto", mono: false },
        "figma" => BridgeVisual { icon_key: "figma", accent_hex: 0xA259FF, tag: "Remoto", mono: false },
        "chrome-devtools" => BridgeVisual { icon_key: "chrome", accent_hex: 0x4285F4, tag: "Sin popups", mono: false },
        "playwright" => BridgeVisual { icon_key: "playwright", accent_hex: 0x2EAD33, tag: "Persistente", mono: false },
        "godot-mcp" => BridgeVisual { icon_key: "godot", accent_hex: 0x478CBF, tag: "Editor", mono: false },
        "roblox-studio" => BridgeVisual { icon_key: "roblox", accent_hex: 0x00A2FF, tag: "Studio", mono: false },
        "blender" => BridgeVisual { icon_key: "blender", accent_hex: 0xEA7600, tag: "3D", mono: false },
        "unity-mcp" => BridgeVisual { icon_key: "unity", accent_hex: 0x94A3B8, tag: "Editor", mono: true },
        "github" => BridgeVisual { icon_key: "github", accent_hex: 0xA1A1AA, tag: "Remoto", mono: true },
        "supabase" => BridgeVisual { icon_key: "supabase", accent_hex: 0x3ECF8E, tag: "Remoto", mono: false },
        "database" => BridgeVisual { icon_key: "database", accent_hex: 0x336791, tag: "SQL", mono: false },
        "sqlite" => BridgeVisual { icon_key: "sqlite", accent_hex: 0x0F80CC, tag: "Local", mono: false },
        "linear" => BridgeVisual { icon_key: "linear", accent_hex: 0x5E6AD2, tag: "Remoto", mono: false },
        "context7" => BridgeVisual { icon_key: "context7", accent_hex: 0x10B981, tag: "Remoto", mono: false },
        "sentry" => BridgeVisual { icon_key: "sentry", accent_hex: 0x7553FF, tag: "Remoto", mono: false },
        "vercel" => BridgeVisual { icon_key: "vercel", accent_hex: 0xA1A1AA, tag: "Remoto", mono: true },
        "cloudflare" => BridgeVisual { icon_key: "cloudflare", accent_hex: 0xF38020, tag: "Remoto", mono: false },
        "stripe" => BridgeVisual { icon_key: "stripe", accent_hex: 0x635BFF, tag: "Remoto", mono: false },
        "atlassian" => BridgeVisual { icon_key: "atlassian", accent_hex: 0x2684FF, tag: "Remoto", mono: false },
        "slack" => BridgeVisual { icon_key: "slack", accent_hex: 0xE01E5A, tag: "Remoto", mono: false },
        "filesystem" => BridgeVisual { icon_key: "files", accent_hex: 0xF59E0B, tag: "Local", mono: false },
        "windows" => BridgeVisual { icon_key: "windows", accent_hex: 0x0078D4, tag: "Win", mono: false },
        "scarlet" => BridgeVisual { icon_key: "scarlet", accent_hex: 0xE11D48, tag: "Video IA", mono: false },
        "davinci-resolve-mcp" => BridgeVisual { icon_key: "davinci", accent_hex: 0x38BDF8, tag: "Video", mono: false },
        "remotion-mcp" => BridgeVisual { icon_key: "remotion", accent_hex: 0x0B84F3, tag: "Video", mono: false },
        "reaper-mcp" => BridgeVisual { icon_key: "reaper", accent_hex: 0x22C55E, tag: "DAW", mono: false },
        "fl-studio-mcp" => BridgeVisual { icon_key: "flstudio", accent_hex: 0xFF6B00, tag: "DAW", mono: false },
        "ableton-mcp" => BridgeVisual { icon_key: "ableton", accent_hex: 0xD4D4D8, tag: "DAW", mono: true },
        "suno-mcp" => BridgeVisual { icon_key: "suno", accent_hex: 0xEC4899, tag: "Música", mono: false },
        "supercollider-mcp" => BridgeVisual { icon_key: "supercollider", accent_hex: 0xA855F7, tag: "DSP", mono: true },
        "lean-lsp-mcp" => BridgeVisual { icon_key: "lean", accent_hex: 0x60A5FA, tag: "Math", mono: false },
        "pantograph-lean" => BridgeVisual { icon_key: "pantograph", accent_hex: 0x818CF8, tag: "Math", mono: false },
        _ => BridgeVisual { icon_key: "files", accent_hex: 0x8B5CF6, tag: "MCP", mono: false },
    }
}

/// Bytes SVG embebidos para cada clave de ícono de puente.
pub(crate) fn bridge_svg_bytes(icon_key: &'static str) -> &'static [u8] {
    match icon_key {
        "google" => include_bytes!("../assets/bridges/google.svg"),
        "google-cli" => include_bytes!("../assets/bridges/google-cli.svg"),
        "colab" => include_bytes!("../assets/bridges/colab.svg"),
        "gmail" => include_bytes!("../assets/bridges/gmail.svg"),
        "excel" => include_bytes!("../assets/bridges/excel.svg"),
        "word" => include_bytes!("../assets/bridges/word.svg"),
        "powerpoint" => include_bytes!("../assets/bridges/powerpoint.svg"),
        "pdf" => include_bytes!("../assets/bridges/pdf.svg"),
        "markitdown" => include_bytes!("../assets/bridges/markitdown.svg"),
        "libreoffice" => include_bytes!("../assets/bridges/libreoffice.svg"),
        "microsoft" => include_bytes!("../assets/bridges/microsoft.svg"),
        "notion" => include_bytes!("../assets/bridges/notion.svg"),
        "canva" => include_bytes!("../assets/bridges/canva.svg"),
        "figma" => include_bytes!("../assets/bridges/figma.svg"),
        "chrome" => include_bytes!("../assets/bridges/chrome.svg"),
        "playwright" => include_bytes!("../assets/bridges/playwright.svg"),
        "godot" => include_bytes!("../assets/bridges/godot.svg"),
        "roblox" => include_bytes!("../assets/bridges/roblox.svg"),
        "blender" => include_bytes!("../assets/bridges/blender.svg"),
        "unity" => include_bytes!("../assets/bridges/unity.svg"),
        "github" => include_bytes!("../assets/bridges/github.svg"),
        "supabase" => include_bytes!("../assets/bridges/supabase.svg"),
        "database" => include_bytes!("../assets/bridges/database.svg"),
        "sqlite" => include_bytes!("../assets/bridges/sqlite.svg"),
        "linear" => include_bytes!("../assets/bridges/linear.svg"),
        "context7" => include_bytes!("../assets/bridges/context7.svg"),
        "sentry" => include_bytes!("../assets/bridges/sentry.svg"),
        "vercel" => include_bytes!("../assets/bridges/vercel.svg"),
        "cloudflare" => include_bytes!("../assets/bridges/cloudflare.svg"),
        "stripe" => include_bytes!("../assets/bridges/stripe.svg"),
        "atlassian" => include_bytes!("../assets/bridges/atlassian.svg"),
        "slack" => include_bytes!("../assets/bridges/slack.svg"),
        "files" => include_bytes!("../assets/bridges/files.svg"),
        "windows" => include_bytes!("../assets/bridges/windows.svg"),
        "scarlet" => include_bytes!("../assets/bridges/scarlet.svg"),
        "davinci" => include_bytes!("../assets/bridges/davinci.svg"),
        "remotion" => include_bytes!("../assets/bridges/remotion.svg"),
        "reaper" => include_bytes!("../assets/bridges/reaper.svg"),
        "flstudio" => include_bytes!("../assets/bridges/flstudio.svg"),
        "ableton" => include_bytes!("../assets/bridges/ableton.svg"),
        "suno" => include_bytes!("../assets/bridges/suno.svg"),
        "supercollider" => include_bytes!("../assets/bridges/supercollider.svg"),
        "lean" => include_bytes!("../assets/bridges/lean.svg"),
        "pantograph" => include_bytes!("../assets/bridges/pantograph.svg"),
        _ => include_bytes!("../assets/bridges/files.svg"),
    }
}

/// Rasteriza un SVG policromático de puente a píxeles físicos exactos con caché por hilo.
fn rasterize_color_bridge_svg(
    renderer: &gpui::SvgRenderer,
    icon_key: &'static str,
    phys_px: i32,
) -> Result<Arc<gpui::RenderImage>, gpui::ImageCacheError> {
    struct BridgeRasterCache {
        parsed: HashMap<&'static str, gpui::ParsedSvg>,
        by_key_px: HashMap<(&'static str, i32), Arc<gpui::RenderImage>>,
    }

    thread_local! {
        static CACHE: RefCell<BridgeRasterCache> = RefCell::new(BridgeRasterCache {
            parsed: HashMap::new(),
            by_key_px: HashMap::new(),
        });
    }

    let clamped = phys_px.clamp(12, 256);
    CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(hit) = cache.by_key_px.get(&(icon_key, clamped)) {
            return Ok(hit.clone());
        }
        if !cache.parsed.contains_key(icon_key) {
            let parsed = renderer
                .parse_svg(bridge_svg_bytes(icon_key))
                .map_err(|e| gpui::ImageCacheError::Other(Arc::new(anyhow::anyhow!("{e}"))))?;
            cache.parsed.insert(icon_key, parsed);
        }
        let parsed = cache.parsed.get(icon_key).expect("parsed bridge svg cached");
        let target = gpui::Size::new(gpui::DevicePixels(clamped), gpui::DevicePixels(clamped));
        let rendered = renderer
            .render_parsed(parsed, gpui::SvgSize::ExactSize(target))
            .map_err(|e| gpui::ImageCacheError::Other(Arc::new(anyhow::anyhow!("{e}"))))?;
        cache.by_key_px.insert((icon_key, clamped), rendered.clone());
        Ok(rendered)
    })
}

/// Renderiza el ícono oficial del puente MCP: policromático HiDPI (1:1) o monocromático adaptable al tema.
pub(crate) fn render_bridge_icon(meta: BridgeVisual, size: f32, is_dark: bool) -> AnyElement {
    if meta.mono {
        let col = if meta.icon_key == "supercollider" {
            if is_dark { rgb(0xC084FC) } else { rgb(0x7E22CE) }
        } else if is_dark {
            rgb(0xF4F4F5)
        } else {
            rgb(0x18181B)
        };
        return gpui::svg()
            .data(bridge_svg_bytes(meta.icon_key))
            .size(crate::readability::ui_px(size))
            .flex_shrink_0()
            .text_color(col)
            .into_any_element();
    }

    let key = meta.icon_key;
    gpui::img(move |window: &mut gpui::Window, cx: &mut gpui::App| {
        let phys_px = (size * window.scale_factor()).round().max(12.0) as i32;
        Some(rasterize_color_bridge_svg(&cx.svg_renderer(), key, phys_px))
    })
    .flex_shrink_0()
    .size(crate::readability::ui_px(size))
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_catalog_bridge_icons_rasterize_cleanly_in_gpui() {
        let renderer = gpui::SvgRenderer::new(Arc::new(gpui::AssetRegistry::default()));
        let mut rendered_tiles: Vec<(&str, Vec<u8>, bool)> = Vec::new();

        for b in orchestrator_runtime::bridges::CATALOG {
            let meta = bridge_visual_meta(b.id);
            let img = rasterize_color_bridge_svg(&renderer, meta.icon_key, 48)
                .unwrap_or_else(|e| panic!("failed to rasterize bridge `{}` (`{}`): {e:?}", b.id, meta.icon_key));
            assert_eq!(
                img.size(0),
                gpui::Size::new(gpui::DevicePixels(48), gpui::DevicePixels(48)),
                "unexpected size for {}",
                b.id
            );
            let bytes = img.as_bytes(0).expect("frame 0 bytes");
            assert_eq!(bytes.len(), 48 * 48 * 4);
            let visible_px = bytes.chunks_exact(4).filter(|px| px[3] > 20).count();
            let total_px = 48 * 48;
            assert!(
                visible_px >= total_px / 25,
                "bridge `{}` (`{}`) rasterized nearly empty ({visible_px}/{total_px} px)",
                b.id,
                meta.icon_key
            );
            assert!(
                visible_px < total_px,
                "bridge `{}` (`{}`) unexpectedly filled 100% of bounding box without margin",
                b.id,
                meta.icon_key
            );
            if !meta.mono {
                let non_black_rgb = bytes
                    .chunks_exact(4)
                    .filter(|px| px[3] > 40 && (px[0] > 18 || px[1] > 18 || px[2] > 18))
                    .count();
                assert!(
                    non_black_rgb >= visible_px / 5,
                    "color bridge `{}` (`{}`) rasterized mostly solid black ({non_black_rgb}/{visible_px})",
                    b.id,
                    meta.icon_key
                );
            }
            rendered_tiles.push((b.id, bytes.to_vec(), meta.mono));
        }

        if let Ok(dump_path) = std::env::var("COCKPIT_DUMP_BRIDGE_SHEET") {
            write_contact_sheet_bmp(&dump_path, &rendered_tiles);
        }
    }

    fn write_contact_sheet_bmp(path: &str, tiles: &[(&str, Vec<u8>, bool)]) {
        let cols = 7usize;
        let rows = tiles.len().div_ceil(cols);
        let tile_box = 72usize;
        let pad = 12usize;
        let width = cols * tile_box + (cols + 1) * pad;
        let height = rows * tile_box + (rows + 1) * pad;
        let mut rgb_buf = vec![0u8; width * height * 3];
        // Dark Cockpit background (#18181f)
        for px in rgb_buf.chunks_exact_mut(3) {
            px[0] = 0x1f;
            px[1] = 0x18;
            px[2] = 0x18;
        }
        for (idx, (_id, bgra, is_mono)) in tiles.iter().enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            let bx = pad + col * (tile_box + pad);
            let by = pad + row * (tile_box + pad);
            // Draw elevated tile card (#252530)
            for ty in 0..tile_box {
                for tx in 0..tile_box {
                    let i = ((by + ty) * width + (bx + tx)) * 3;
                    rgb_buf[i] = 0x30;
                    rgb_buf[i + 1] = 0x25;
                    rgb_buf[i + 2] = 0x25;
                }
            }
            // Composite 48x48 icon centered inside 72x72 tile
            let ox = bx + (tile_box - 48) / 2;
            let oy = by + (tile_box - 48) / 2;
            for iy in 0..48 {
                for ix in 0..48 {
                    let si = (iy * 48 + ix) * 4;
                    let a = bgra[si + 3] as f32 / 255.0;
                    if a <= 0.001 {
                        continue;
                    }
                    let (sb, sg, sr) = if *is_mono {
                        (0xf5 as f32, 0xf4 as f32, 0xf4 as f32)
                    } else {
                        (bgra[si] as f32, bgra[si + 1] as f32, bgra[si + 2] as f32)
                    };
                    let di = ((oy + iy) * width + (ox + ix)) * 3;
                    rgb_buf[di] = (sb * a + rgb_buf[di] as f32 * (1.0 - a)).round() as u8;
                    rgb_buf[di + 1] = (sg * a + rgb_buf[di + 1] as f32 * (1.0 - a)).round() as u8;
                    rgb_buf[di + 2] = (sr * a + rgb_buf[di + 2] as f32 * (1.0 - a)).round() as u8;
                }
            }
        }
        // Write 24-bit uncompressed BMP (bottom-up rows padded to 4 bytes)
        let row_stride = (width * 3).div_ceil(4) * 4;
        let img_size = row_stride * height;
        let file_size = 54 + img_size;
        let mut out = Vec::with_capacity(file_size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(file_size as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(width as i32).to_le_bytes());
        out.extend_from_slice(&(height as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(img_size as u32).to_le_bytes());
        out.extend_from_slice(&2835i32.to_le_bytes());
        out.extend_from_slice(&2835i32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        let pad_bytes = row_stride - width * 3;
        for y in (0..height).rev() {
            let start = y * width * 3;
            out.extend_from_slice(&rgb_buf[start..start + width * 3]);
            out.resize(out.len() + pad_bytes, 0);
        }
        std::fs::write(path, out).expect("write bridge contact sheet bmp");
    }

    #[test]
    fn colab_brand_svg_rasterizes_cleanly_in_gpui() {
        let renderer = gpui::SvgRenderer::new(Arc::new(gpui::AssetRegistry::default()));
        let meta = bridge_visual_meta("colab");
        assert_eq!(meta.icon_key, "colab");
        let img = rasterize_color_bridge_svg(&renderer, meta.icon_key, 48)
            .expect("colab svg should rasterize cleanly");
        assert_eq!(img.size(0).width.0, 48);
        assert_eq!(img.size(0).height.0, 48);
    }
}
