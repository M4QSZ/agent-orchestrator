//! Motor ligero de Live Preview desacoplable (0 MB de Chromium/WebView embebido).
//!
//! - Auto-detecta servidores locales activos (`localhost:3000/4173/5173/8000/8080/...`),
//!   archivos HTML estáticos y ventanas de apps/juegos locales sin consumir RAM ni CPU
//!   cuando el panel está cerrado o desacoplado.
//! - Soporta desacoplado en 1 clic (`detach_preview_url` / `focus_desktop_window`) para sacar
//!   la preview a su propia ventana y liberar el panel derecho.

use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;

const COMMON_DEV_PORTS: &[u16] = &[3000, 3001, 4173, 4321, 5173, 5174, 8000, 8080, 8081, 8787, 9000];

/// Destino detectado para previsualizar en el panel derecho o desacoplar a ventana propia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewTarget {
    pub label: String,
    pub url: String,
    pub kind: PreviewKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    LocalServer,
    StaticHtml,
    DesktopWindow,
}

/// Comprueba rápidamente (timeout 35 ms por puerto) qué servidores locales, HTML estáticos
/// y ventanas desktop visibles están disponibles para previsualizar.
pub fn scan_local_preview_targets(project_root: &Path, extra_urls: &[String]) -> Vec<PreviewTarget> {
    let mut targets = Vec::new();
    for u in extra_urls {
        let clean = u.trim().trim_end_matches('/').to_string();
        if !clean.is_empty() && !targets.iter().any(|t: &PreviewTarget| t.url == clean) {
            targets.push(PreviewTarget {
                label: clean.replace("http://", "").replace("https://", ""),
                url: clean,
                kind: PreviewKind::LocalServer,
            });
        }
    }
    for &port in COMMON_DEV_PORTS {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(35)).is_ok() {
            let url = format!("http://127.0.0.1:{port}");
            let alt = format!("http://localhost:{port}");
            if !targets.iter().any(|t| t.url == url || t.url == alt) {
                targets.push(PreviewTarget {
                    label: format!("localhost:{port}"),
                    url: alt,
                    kind: PreviewKind::LocalServer,
                });
            }
        }
    }
    for rel in ["index.html", "web/index.html", "public/index.html", "dist/index.html"] {
        let candidate = project_root.join(rel);
        if candidate.is_file() {
            let url = format!("file:///{}", candidate.to_string_lossy().replace('\\', "/"));
            targets.push(PreviewTarget {
                label: rel.to_string(),
                url,
                kind: PreviewKind::StaticHtml,
            });
            break;
        }
    }
    for win in crate::pc_control::list_windows().into_iter().take(10) {
        let title = win.title.trim();
        if title.is_empty() || win.minimized || win.width < 120 || win.height < 90 {
            continue;
        }
        targets.push(PreviewTarget {
            label: title.chars().take(48).collect(),
            url: title.to_string(),
            kind: PreviewKind::DesktopWindow,
        });
    }
    targets
}

/// Captura un fotograma JPEG ligero de la ventana desktop/juego local indicada para el panel derecho.
pub fn capture_window_preview(title_query: &str) -> Result<PathBuf, String> {
    let q_low = title_query.trim().to_ascii_lowercase();
    let win = crate::pc_control::list_windows()
        .into_iter()
        .find(|w| !w.minimized && w.title.to_ascii_lowercase().contains(&q_low))
        .ok_or_else(|| format!("Ventana `{title_query}` no encontrada o minimizada."))?;
    let cap = crate::pc_control::capture_screen_opt(
        960,
        82,
        Some((win.x, win.y, win.width, win.height)),
    )?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&cap.base64_data)
        .map_err(|e| format!("Error decodificando captura: {e}"))?;
    let ext = if cap.mime_type.contains("png") { "png" } else { "jpg" };
    let dest = std::env::temp_dir().join(format!(
        "cockpit_preview_{}.{ext}",
        chrono::Utc::now().timestamp_millis()
    ));
    std::fs::write(&dest, bytes).map_err(|e| format!("No se pudo guardar preview: {e}"))?;
    Ok(dest)
}

/// Desacopla una URL o archivo HTML abriéndolo en su propia ventana de navegador (0 peso en Cockpit).
pub fn detach_preview_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("URL de preview vacía.".into());
    }
    crate::browser_open::open_url(trimmed)
}

/// Desacopla / enfoca una ventana nativa de aplicación o juego local.
pub fn focus_desktop_window(title_query: &str) -> Result<String, String> {
    crate::pc_control::focus_window(title_query)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_static_html_and_merges_terminal_urls() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("index.html"), "<h1>Hi</h1>").unwrap();
        let extra = vec!["http://localhost:5173/".to_string()];
        let list = scan_local_preview_targets(dir.path(), &extra);
        assert!(list.iter().any(|t| t.url == "http://localhost:5173" && t.kind == PreviewKind::LocalServer));
        assert!(list.iter().any(|t| t.label == "index.html" && t.kind == PreviewKind::StaticHtml));
    }
}
