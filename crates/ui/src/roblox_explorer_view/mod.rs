//! Panel lateral derecho de Explorador universal de archivos (+ Roblox Studio Explorer en vivo `$0`).
//!
//! Se divide en:
//! - `state`: estado reactivo de archivos y Studio, carga de arrastre y utilidades de iconos/filtrado.
//! - `actions`: acciones asíncronas sobre `AgentCockpitApp` (árbol de archivos, vista previa, Studio).
//! - `render_header`: barra superior del panel seleccionado, controles y buscador.
//! - `render_files`: árbol de carpetas/archivos del proyecto activo y vista previa rápida.
//! - `render_tree`: árbol de Roblox Studio y ensamblaje principal del panel.
//! - `render_inspect`: tarjeta inferior compacta de propiedades y atributos inspeccionados en Studio.

mod actions;
mod render_banners;
mod render_cards;
mod render_options;
mod render_files;
mod render_header;
mod render_inspect;
mod render_tree;
mod state;

pub(super) use state::{DraggedRobloxNode, ExplorerMode, RobloxExplorerState};
