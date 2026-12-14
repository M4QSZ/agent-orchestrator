//! Estado del panel Roblox Studio Explorer, vista previa de arrastre y helpers del árbol.

use crate::readability::ui_px;
use super::super::*;
use orchestrator_runtime::roblox_explorer::{
    RobloxNodeInspect, RobloxTreeNode, RobloxUiAuditReport, StudioInstanceInfo, WatchItem,
};

/// Carga útil de arrastre emitida por las filas del Explorer y aceptada por el composer.
#[derive(Clone, Debug)]
pub(in crate::app) struct DraggedRobloxNode {
    pub composer_ref: String,
}

/// Vista previa flotante mostrada mientras el usuario arrastra un archivo o nodo al composer.
pub(super) struct DraggedRobloxNodePreview {
    pub(super) name: String,
    pub(super) context: Option<String>,
    pub(super) icon: LucideIconName,
    pub(super) icon_color: gpui::Hsla,
}

impl Render for DraggedRobloxNodePreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let border = gpui::Hsla {
            alpha: if is_dark { 0.42 } else { 0.36 },
            ..cx.theme().primary
        };
        h_flex()
            .px_2p5()
            .py(ui_px(5.))
            .gap_1p5()
            .max_w(ui_px(280.))
            .rounded_full()
            .bg(pal.popover)
            .border_1()
            .border_color(border)
            .shadow(floating_card_shadow(is_dark, false))
            .items_center()
            .child(
                Icon::new(self.icon)
                    .size(ui_px(12.5))
                    .text_color(self.icon_color)
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .text_size(ui_px(11.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(fg)
                    .truncate()
                    .child(self.name.clone()),
            )
            .when_some(self.context.clone(), |row, ctx_label| {
                row.child(
                    div()
                        .text_size(ui_px(10.5))
                        .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                        .truncate()
                        .child(ctx_label),
                )
            })
    }
}

/// Modo activo del panel lateral derecho Explorer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum ExplorerMode {
    Files,
    Roblox,
}

/// Nodo de archivo o carpeta dentro del Explorador universal del workspace.
#[derive(Clone, Debug)]
pub(super) struct FsTreeNode {
    pub name: String,
    pub path: PathBuf,
    pub rel_path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

/// Estado reactivo completo del panel lateral Explorer (Archivos + Roblox Studio).
pub(in crate::app) struct RobloxExplorerState {
    pub mode: ExplorerMode,
    pub fs_root: PathBuf,
    pub(super) fs_children: HashMap<PathBuf, Vec<FsTreeNode>>,
    pub(super) fs_all_entries: Vec<FsTreeNode>,
    pub fs_expanded: HashSet<PathBuf>,
    pub fs_loading: bool,
    pub fs_show_hidden: bool,
    pub fs_preview: Option<(PathBuf, String, String)>,
    pub fs_scroll: ScrollHandle,
    pub studios: Vec<StudioInstanceInfo>,
    pub selected_studio_id: Option<String>,
    pub datamodel_type: String,
    pub root_nodes: Vec<RobloxTreeNode>,
    pub children_cache: HashMap<String, Vec<RobloxTreeNode>>,
    pub expanded: HashSet<String>,
    pub loading_paths: HashSet<String>,
    pub include_hidden_services: bool,
    pub filter_input: Entity<InputState>,
    pub remote_query: Option<String>,
    pub remote_results: Vec<RobloxTreeNode>,
    pub remote_searching: bool,
    pub inspecting_path: Option<String>,
    pub inspected: Option<RobloxNodeInspect>,
    pub edit_prop_name: String,
    pub edit_prop_input: Entity<InputState>,
    pub edit_attr_key_input: Entity<InputState>,
    pub edit_attr_val_input: Entity<InputState>,
    pub edit_tag_input: Entity<InputState>,
    pub edit_busy: bool,
    pub watchlist: Vec<WatchItem>,
    pub watchlist_open: bool,
    pub watchlist_busy: bool,
    pub watchlist_auto: bool,
    pub watchlist_auto_task: Option<gpui::Task<()>>,
    pub watch_edit_ix: Option<usize>,
    pub watch_edit_input: Entity<InputState>,
    pub ui_audit_busy: bool,
    pub ui_audit_report: Option<RobloxUiAuditReport>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub studio_online: bool,
    pub is_roblox_workspace: bool,
    pub tree_scroll: ScrollHandle,
    _filter_sub: gpui::Subscription,
}

impl RobloxExplorerState {
    /// Inicializa el estado del Explorer y suscribe el campo de filtro/búsqueda.
    pub fn new(
        initial_ws: &Path,
        window: &mut Window,
        cx: &mut Context<AgentCockpitApp>,
    ) -> Self {
        let filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t("Filter files or search…", "Filtrar archivos o buscar…"))
        });
        let edit_prop_input = cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::t("New value…", "Nuevo valor…")));
        let edit_attr_key_input = cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::t("Attribute", "Atributo")));
        let edit_attr_val_input = cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::t("Value", "Valor")));
        let edit_tag_input = cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::t("CollectionService tag", "Tag CollectionService")));
        let watch_edit_input = cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::t("New value (Play/Edit)…", "Nuevo valor (Play/Edit)…")));
        let filter_sub = cx.subscribe_in(
            &filter_input,
            window,
            |this, _, event: &InputEvent, _window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    if this.roblox_explorer.mode == ExplorerMode::Roblox {
                        this.roblox_explorer_run_remote_search(cx);
                    }
                }
                InputEvent::Change => {
                    let q = this.roblox_explorer.filter_input.read(cx).value().to_string();
                    if q.trim().is_empty() {
                        this.roblox_explorer.remote_query = None;
                        this.roblox_explorer.remote_results.clear();
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        let init_root = initial_ws.to_path_buf();
        let mut init_children = HashMap::new();
        let root_entries = read_fs_dir(&init_root, &init_root, false);
        init_children.insert(init_root.clone(), root_entries);
        Self {
            mode: ExplorerMode::Files,
            fs_root: init_root,
            fs_children: init_children,
            fs_all_entries: Vec::new(),
            fs_expanded: HashSet::new(),
            fs_loading: false,
            fs_show_hidden: false,
            fs_preview: None,
            fs_scroll: ScrollHandle::new(),
            studios: Vec::new(),
            selected_studio_id: None,
            datamodel_type: "Edit".into(),
            root_nodes: Vec::new(),
            children_cache: HashMap::new(),
            expanded: HashSet::new(),
            loading_paths: HashSet::new(),
            include_hidden_services: false,
            filter_input,
            remote_query: None,
            remote_results: Vec::new(),
            remote_searching: false,
            inspecting_path: None,
            inspected: None,
            edit_prop_name: "Name".into(),
            edit_prop_input,
            edit_attr_key_input,
            edit_attr_val_input,
            edit_tag_input,
            edit_busy: false,
            watchlist: Vec::new(),
            watchlist_open: false,
            watchlist_busy: false,
            watchlist_auto: false,
            watchlist_auto_task: None,
            watch_edit_ix: None,
            watch_edit_input,
            ui_audit_busy: false,
            ui_audit_report: None,
            error: None,
            notice: None,
            studio_online: false,
            is_roblox_workspace: orchestrator_runtime::roblox_loop::is_roblox_project(initial_ws),
            tree_scroll: ScrollHandle::new(),
            _filter_sub: filter_sub,
        }
    }

    /// Devuelve la instancia de Studio seleccionada o la primera disponible.
    pub fn active_studio(&self) -> Option<&StudioInstanceInfo> {
        if let Some(id) = self.selected_studio_id.as_deref()
            && let Some(found) = self.studios.iter().find(|s| s.id == id)
        {
            return Some(found);
        }
        self.studios.first()
    }

    /// Indica si el panel Explorer está disponible en el menú superior (siempre visible).
    pub fn should_show_header_pill(&self) -> bool {
        true
    }

    /// Indica si el proyecto actual es Roblox o si Roblox Studio está en línea.
    pub fn has_roblox_context(&self) -> bool {
        self.studio_online || self.is_roblox_workspace
    }
}

/// Directorios de compilación o caché omitidos por defecto en el Explorador de archivos.
const IGNORED_FS_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".next",
    ".nuxt",
    "dist",
    "build",
    "out",
    "__pycache__",
    ".venv",
    "venv",
    ".idea",
    ".vs",
    ".gradle",
    "Pods",
];

fn should_skip_fs_entry(name: &str, is_dir: bool, show_hidden: bool) -> bool {
    if name.is_empty() {
        return true;
    }
    if show_hidden {
        return name == ".git";
    }
    if name.starts_with('.') {
        return true;
    }
    is_dir && IGNORED_FS_DIRS.iter().any(|d| d.eq_ignore_ascii_case(name))
}

fn rel_display_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.to_string_lossy().replace('\\', "/")
}

/// Lee los hijos directos de `dir`, ordenados carpetas primero y luego alfabéticamente.
pub(super) fn read_fs_dir(root: &Path, dir: &Path, show_hidden: bool) -> Vec<FsTreeNode> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let is_dir = ft.is_dir();
        if should_skip_fs_entry(&name, is_dir, show_hidden) {
            continue;
        }
        let path = entry.path();
        let size_bytes = if is_dir {
            0
        } else {
            entry.metadata().map(|m| m.len()).unwrap_or(0)
        };
        let rel_path = rel_display_path(root, &path);
        items.push(FsTreeNode {
            name,
            path,
            rel_path,
            is_dir,
            size_bytes,
        });
        if items.len() >= 300 {
            break;
        }
    }
    items.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    items
}

/// Construye un índice plano acotado (hasta 1500 rutas, profundidad 6) para búsqueda instantánea `$0`.
pub(super) fn collect_fs_index(root: &Path, show_hidden: bool) -> Vec<FsTreeNode> {
    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if out.len() >= 1500 || depth > 6 {
            continue;
        }
        let entries = read_fs_dir(root, &dir, show_hidden);
        let mut subdirs = Vec::new();
        for node in entries {
            if node.is_dir && depth < 6 {
                subdirs.push((node.path.clone(), depth + 1));
            }
            out.push(node);
            if out.len() >= 1500 {
                break;
            }
        }
        for sub in subdirs.into_iter().rev() {
            stack.push(sub);
        }
    }
    out
}

/// Aplana las carpetas expandidas del Explorador de archivos en orden visual.
pub(super) fn flatten_fs_tree(
    dir: &Path,
    depth: usize,
    expanded: &HashSet<PathBuf>,
    cache: &HashMap<PathBuf, Vec<FsTreeNode>>,
    out: &mut Vec<(usize, FsTreeNode)>,
) {
    let Some(items) = cache.get(dir) else {
        return;
    };
    for node in items {
        out.push((depth, node.clone()));
        if node.is_dir && expanded.contains(&node.path) && depth < 10 {
            flatten_fs_tree(&node.path, depth + 1, expanded, cache, out);
        }
    }
}

/// Filtra entradas del workspace por nombre o ruta relativa.
pub(super) fn filter_fs_entries(
    all_entries: &[FsTreeNode],
    cache: &HashMap<PathBuf, Vec<FsTreeNode>>,
    query_low: &str,
) -> Vec<FsTreeNode> {
    let mut seen = HashSet::<PathBuf>::new();
    let mut out = Vec::new();
    let mut push_match = |n: &FsTreeNode| {
        if (n.name.to_ascii_lowercase().contains(query_low)
            || n.rel_path.to_ascii_lowercase().contains(query_low))
            && seen.insert(n.path.clone())
        {
            out.push(n.clone());
        }
    };
    if !all_entries.is_empty() {
        for n in all_entries {
            push_match(n);
        }
    } else {
        for list in cache.values() {
            for n in list {
                push_match(n);
            }
        }
    }
    out.sort_by(|a, b| {
        let a_name = a.name.to_ascii_lowercase().contains(query_low);
        let b_name = b.name.to_ascii_lowercase().contains(query_low);
        b_name
            .cmp(&a_name)
            .then_with(|| b.is_dir.cmp(&a.is_dir))
            .then_with(|| {
                a.rel_path
                    .to_ascii_lowercase()
                    .cmp(&b.rel_path.to_ascii_lowercase())
            })
    });
    out.truncate(150);
    out
}

/// Icono Lucide para un archivo o carpeta del workspace.
pub(super) fn fs_entry_icon(name: &str, is_dir: bool, is_expanded: bool) -> LucideIconName {
    if is_dir {
        return if is_expanded {
            LucideIconName::FolderOpen
        } else {
            LucideIconName::Folder
        };
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "bmp" => LucideIconName::Image,
        "sh" | "ps1" | "bat" | "cmd" => LucideIconName::Terminal,
        "toml" | "yaml" | "yml" | "json" | "jsonc" | "env" | "ini" | "cfg" => {
            LucideIconName::Settings
        }
        _ => LucideIconName::FileText,
    }
}

/// Color semántico sobrio para distinguir carpetas y lenguajes clave.
pub(super) fn fs_entry_color(
    name: &str,
    is_dir: bool,
    is_dark: bool,
    muted: gpui::Hsla,
) -> gpui::Hsla {
    if is_dir {
        return gpui::rgb_to_hsla(if is_dark { rgb(0x93c5fd) } else { rgb(0x2563eb) });
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "rs" => gpui::rgb_to_hsla(if is_dark { rgb(0xfdba74) } else { rgb(0xc2410c) }),
        "ts" | "tsx" => gpui::rgb_to_hsla(if is_dark { rgb(0x60a5fa) } else { rgb(0x1d4ed8) }),
        "js" | "jsx" | "mjs" | "cjs" => {
            gpui::rgb_to_hsla(if is_dark { rgb(0xfacc15) } else { rgb(0xa16207) })
        }
        "py" => gpui::rgb_to_hsla(if is_dark { rgb(0x4ade80) } else { rgb(0x15803d) }),
        "lua" | "luau" | "rbxl" | "rbxlx" => {
            gpui::rgb_to_hsla(if is_dark { rgb(0x38bdf8) } else { rgb(0x0369a1) })
        }
        "swift" | "kt" | "kts" => {
            gpui::rgb_to_hsla(if is_dark { rgb(0xf472b6) } else { rgb(0xbe185d) })
        }
        "json" | "jsonc" | "toml" | "yaml" | "yml" => {
            gpui::rgb_to_hsla(if is_dark { rgb(0xc084fc) } else { rgb(0x7e22ce) })
        }
        "md" | "txt" => gpui::rgb_to_hsla(if is_dark { rgb(0x94a3b8) } else { rgb(0x475569) }),
        _ => muted,
    }
}

/// Formatea un tamaño de archivo de forma compacta (`420 B`, `12.4 KB`, `1.8 MB`).
pub(super) fn fmt_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Selecciona un icono Lucide representativo para cada clase de instancia de Roblox.
pub(super) fn class_icon(class_name: &str, is_expanded: bool) -> LucideIconName {
    match class_name {
        "Folder" | "Workspace" | "ReplicatedStorage" | "ServerScriptService"
        | "ServerStorage" | "StarterGui" | "StarterPack" | "StarterPlayer" | "Lighting"
        | "Players" | "Teams" | "SoundService" | "MaterialService" | "ReplicatedFirst"
        | "TextChatService" => {
            if is_expanded {
                LucideIconName::FolderOpen
            } else {
                LucideIconName::Folder
            }
        }
        "ModuleScript" | "Script" | "LocalScript" => LucideIconName::FileText,
        "RemoteEvent" | "RemoteFunction" | "BindableEvent" | "BindableFunction" => {
            LucideIconName::Zap
        }
        "ScreenGui" | "Frame" | "ScrollingFrame" | "TextLabel" | "TextButton" | "ImageLabel"
        | "ImageButton" => LucideIconName::Monitor,
        "Tool" => LucideIconName::Wrench,
        _ => LucideIconName::Square,
    }
}

/// Color de acento del icono según el tipo de instancia y el tema activo.
pub(super) fn class_accent_color(class_name: &str, is_dark: bool, muted: gpui::Hsla) -> gpui::Hsla {
    match class_name {
        "ModuleScript" => gpui::rgb_to_hsla(if is_dark { rgb(0xc084fc) } else { rgb(0x7e22ce) }),
        "Script" => gpui::rgb_to_hsla(if is_dark { rgb(0x4ade80) } else { rgb(0x15803d) }),
        "LocalScript" => gpui::rgb_to_hsla(if is_dark { rgb(0x60a5fa) } else { rgb(0x1d4ed8) }),
        "RemoteEvent" | "RemoteFunction" | "BindableEvent" | "BindableFunction" => {
            gpui::rgb_to_hsla(if is_dark { rgb(0xfbbf24) } else { rgb(0xb45309) })
        }
        "Model" | "MeshPart" | "Part" | "UnionOperation" => {
            gpui::rgb_to_hsla(if is_dark { rgb(0x38bdf8) } else { rgb(0x0369a1) })
        }
        _ => muted,
    }
}

/// Aplana en orden de recorrido los nodos actualmente expandidos hasta profundidad 12.
pub(super) fn flatten_visible_tree(
    nodes: &[RobloxTreeNode],
    depth: usize,
    expanded: &HashSet<String>,
    children_cache: &HashMap<String, Vec<RobloxTreeNode>>,
    out: &mut Vec<(usize, RobloxTreeNode)>,
) {
    for node in nodes {
        out.push((depth, node.clone()));
        if expanded.contains(&node.full_path)
            && let Some(kids) = children_cache.get(&node.full_path)
            && depth < 12
        {
            flatten_visible_tree(kids, depth + 1, expanded, children_cache, out);
        }
    }
}

/// Busca coincidencias locales instantáneas entre los nodos ya cargados en memoria.
pub(super) fn collect_local_matches(
    root: &[RobloxTreeNode],
    children_cache: &HashMap<String, Vec<RobloxTreeNode>>,
    query_low: &str,
) -> Vec<RobloxTreeNode> {
    let mut seen = HashSet::<String>::new();
    let mut matches = Vec::<RobloxTreeNode>::new();
    let mut visit = |node: &RobloxTreeNode| {
        if (node.name.to_ascii_lowercase().contains(query_low)
            || node.full_path.to_ascii_lowercase().contains(query_low)
            || node.class_name.to_ascii_lowercase().contains(query_low))
            && seen.insert(node.full_path.clone())
        {
            matches.push(node.clone());
        }
    };
    for n in root {
        visit(n);
    }
    for kids in children_cache.values() {
        for n in kids {
            visit(n);
        }
    }
    matches.sort_by(|a, b| {
        let a_name = a.name.to_ascii_lowercase().contains(query_low);
        let b_name = b.name.to_ascii_lowercase().contains(query_low);
        b_name.cmp(&a_name).then_with(|| {
            a.full_path
                .to_ascii_lowercase()
                .cmp(&b.full_path.to_ascii_lowercase())
        })
    });
    matches.truncate(150);
    matches
}
