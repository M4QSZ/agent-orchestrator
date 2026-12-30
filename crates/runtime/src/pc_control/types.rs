//! Tipos de datos compartidos y mapeo de coordenadas de captura para `pc_control`.

use serde::{Deserialize, Serialize};

/// Captura de pantalla codificada en Base64 junto a sus dimensiones físicas y escaladas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenCapture {
    pub base64_data: String,
    pub mime_type: String,
    pub screen_x: i32,
    pub screen_y: i32,
    pub screen_width: i32,
    pub screen_height: i32,
    pub image_width: u32,
    pub image_height: u32,
}

/// Resultado de captura diferencial: sin cambios visuales (0 tokens) o imagen recortada/completa.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ScreenDiffCapture {
    Unchanged {
        changed_pct: f32,
    },
    Changed {
        capture: ScreenCapture,
        changed_pct: f32,
        cropped_diff: bool,
    },
}

/// Nodo compacto de UI Automation para inspección de controles a 0 tokens de visión.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiControlNode {
    pub id: usize,
    pub control_type: String,
    pub name: String,
    pub automation_id: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub cx: i32,
    pub cy: i32,
}

/// Instantánea del árbol de controles interactivos de una ventana.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiTreeSnapshot {
    pub window_title: String,
    pub nodes: Vec<UiControlNode>,
}

/// Metadatos de posición y estado de una ventana visible del escritorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    pub hwnd: usize,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub minimized: bool,
    pub active: bool,
}

/// Acciones de ratón soportadas sobre el escritorio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Move,
    Click,
    DoubleClick,
    RightClick,
    Drag,
    Scroll,
}

/// Convierte coordenadas de una imagen escalada a píxeles físicos del escritorio virtual.
pub fn map_image_to_screen(
    x: f64,
    y: f64,
    img_w: u32,
    img_h: u32,
    scr_x: i32,
    scr_y: i32,
    scr_w: i32,
    scr_h: i32,
) -> (i32, i32) {
    let iw = img_w.max(1) as f64;
    let ih = img_h.max(1) as f64;
    let sx = scr_x + ((x / iw) * scr_w.max(1) as f64).round() as i32;
    let sy = scr_y + ((y / ih) * scr_h.max(1) as f64).round() as i32;
    (sx, sy)
}

/// Convierte coordenadas normalizadas en grilla `0..=1000` (estándar CUA) a píxeles físicos
/// del escritorio virtual `(scr_x, scr_y, scr_w, scr_h)`.
pub fn map_normalized_1000_to_screen(
    nx: f64,
    ny: f64,
    scr_x: i32,
    scr_y: i32,
    scr_w: i32,
    scr_h: i32,
) -> (i32, i32) {
    let cx = nx.clamp(0.0, 1000.0);
    let cy = ny.clamp(0.0, 1000.0);
    map_image_to_screen(cx, cy, 1000, 1000, scr_x, scr_y, scr_w, scr_h)
}
