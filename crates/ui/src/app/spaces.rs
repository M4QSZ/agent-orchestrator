use super::*;
use crate::duotone_icons::{
    SPACE_CODE_DUOTONE_SVG, SPACE_CREATIVE_DUOTONE_SVG, SPACE_FINANCE_DUOTONE_SVG,
    SPACE_GAMES_DUOTONE_SVG, SPACE_GENERAL_DUOTONE_SVG, SPACE_MUSIC_DUOTONE_SVG,
    SPACE_NOTES_DUOTONE_SVG, SPACE_PERSONAL_DUOTONE_SVG, SPACE_RESEARCH_DUOTONE_SVG,
    SPACE_ROCKET_DUOTONE_SVG, SPACE_STUDY_DUOTONE_SVG, SPACE_WORK_DUOTONE_SVG,
};
use crate::readability::ui_px;
use workspace_state::spaces::{Appearance, SpaceMode, Spaces};

struct SpaceIconDef {
    key: &'static str,
    en: &'static str,
    es: &'static str,
    svg: &'static [u8],
}

const SPACE_ICONS: &[SpaceIconDef] = &[
    SpaceIconDef { key: "general", en: "General", es: "General", svg: SPACE_GENERAL_DUOTONE_SVG },
    SpaceIconDef { key: "work", en: "Work", es: "Trabajo", svg: SPACE_WORK_DUOTONE_SVG },
    SpaceIconDef { key: "study", en: "Study", es: "Estudio", svg: SPACE_STUDY_DUOTONE_SVG },
    SpaceIconDef { key: "code", en: "Code", es: "Código", svg: SPACE_CODE_DUOTONE_SVG },
    SpaceIconDef { key: "personal", en: "Personal", es: "Personal", svg: SPACE_PERSONAL_DUOTONE_SVG },
    SpaceIconDef { key: "creative", en: "Creative", es: "Creativo", svg: SPACE_CREATIVE_DUOTONE_SVG },
    SpaceIconDef { key: "research", en: "Research", es: "Investigación", svg: SPACE_RESEARCH_DUOTONE_SVG },
    SpaceIconDef { key: "finance", en: "Finance", es: "Finanzas", svg: SPACE_FINANCE_DUOTONE_SVG },
    SpaceIconDef { key: "games", en: "Games", es: "Juegos", svg: SPACE_GAMES_DUOTONE_SVG },
    SpaceIconDef { key: "music", en: "Music", es: "Música", svg: SPACE_MUSIC_DUOTONE_SVG },
    SpaceIconDef { key: "notes", en: "Notes", es: "Notas", svg: SPACE_NOTES_DUOTONE_SVG },
    SpaceIconDef { key: "rocket", en: "Projects", es: "Proyectos", svg: SPACE_ROCKET_DUOTONE_SVG },
];

const QUICK_SPACE_TEMPLATES: &[(&str, &str, &str, SpaceMode)] = &[
    ("study", "Study", "Estudio", SpaceMode::Work),
    ("personal", "Personal", "Personal", SpaceMode::SimpleChat),
    ("creative", "Creative", "Creativo", SpaceMode::Creative),
    ("research", "Research", "Investigación", SpaceMode::Work),
    ("finance", "Finance", "Finanzas", SpaceMode::Work),
];

pub(super) fn space_display_name(
    item: &workspace_state::spaces::Space,
    lang: crate::i18n::UiLanguage,
) -> String {
    let trimmed = item.name.trim();
    if item.id == 0
        && (trimmed.eq_ignore_ascii_case("General")
            || trimmed.eq_ignore_ascii_case("Code")
            || trimmed.eq_ignore_ascii_case("Código")
            || trimmed.eq_ignore_ascii_case("Codigo"))
    {
        return crate::i18n::tr(lang, "Code", "Código").to_owned();
    }
    match item.mode {
        SpaceMode::SimpleChat
            if trimmed.eq_ignore_ascii_case("Chat")
                || trimmed.eq_ignore_ascii_case("Simple chat")
                || trimmed.eq_ignore_ascii_case("Chat sencillo") =>
        {
            crate::i18n::tr(lang, "Chat", "Chat").to_owned()
        }
        SpaceMode::Work
            if trimmed.eq_ignore_ascii_case("Work")
                || trimmed.eq_ignore_ascii_case("Trabajo")
                || trimmed.eq_ignore_ascii_case("Work / Study")
                || trimmed.eq_ignore_ascii_case("Trabajo / Estudio")
                || trimmed.eq_ignore_ascii_case("Work & Study")
                || trimmed.eq_ignore_ascii_case("Trabajo y Estudio") =>
        {
            crate::i18n::tr(lang, "Work", "Trabajo").to_owned()
        }
        SpaceMode::Creative
            if trimmed.eq_ignore_ascii_case("Creative")
                || trimmed.eq_ignore_ascii_case("Creativo") =>
        {
            crate::i18n::tr(lang, "Creative", "Creativo").to_owned()
        }
        SpaceMode::Programming
            if trimmed.eq_ignore_ascii_case("Code")
                || trimmed.eq_ignore_ascii_case("Código")
                || trimmed.eq_ignore_ascii_case("Codigo") =>
        {
            crate::i18n::tr(lang, "Code", "Código").to_owned()
        }
        _ => item.name.clone(),
    }
}

fn default_icon_key_for_mode(mode: SpaceMode) -> &'static str {
    match mode {
        SpaceMode::SimpleChat => "personal",
        SpaceMode::Work => "work",
        SpaceMode::Creative => "creative",
        SpaceMode::Programming => "code",
    }
}

const ICONS: &[(&str, LucideIconName)] = &[
    ("hash", LucideIconName::Hash),
    ("sparkles", LucideIconName::Sparkles),
    ("flame", LucideIconName::Flame),
    ("zap", LucideIconName::Zap),
    ("folder", LucideIconName::FolderOpen),
    ("calendar", LucideIconName::Calendar),
    ("users", LucideIconName::Users),
    ("bell", LucideIconName::Bell),
    ("file", LucideIconName::FileText),
    ("clock", LucideIconName::Clock),
    ("dollar", LucideIconName::CircleDollarSign),
    ("headphones", LucideIconName::Headphones),
    ("list", LucideIconName::List),
    ("message", LucideIconName::MessageSquare),
    ("palette", LucideIconName::Palette),
    ("image", LucideIconName::Image),
];

pub(super) fn project_glyph(key: &str) -> Option<LucideIconName> {
    ICONS.iter().find(|(name, _)| *name == key).map(|(_, icon)| icon.clone())
}

fn space_icon_svg(key: &str) -> Option<&'static [u8]> {
    SPACE_ICONS.iter().find(|d| d.key == key).map(|d| d.svg)
}

fn infer_space_icon_key(name: &str) -> &'static str {
    let low = name.to_ascii_lowercase();
    if low.contains("trabaj") || low.contains("work") || low.contains("oficin") || low.contains("client") || low.contains("empres") {
        "work"
    } else if low.contains("estudi") || low.contains("study") || low.contains("uni") || low.contains("clase") || low.contains("curso") {
        "study"
    } else if low.contains("cod") || low.contains("cód") || low.contains("dev") || low.contains("prog") {
        "code"
    } else if low.contains("person") || low.contains("casa") || low.contains("home") {
        "personal"
    } else if low.contains("creativ") || low.contains("diseñ") || low.contains("design") || low.contains("art") {
        "creative"
    } else if low.contains("invest") || low.contains("research") || low.contains("lab") {
        "research"
    } else if low.contains("finan") || low.contains("diner") || low.contains("money") {
        "finance"
    } else if low.contains("jueg") || low.contains("game") || low.contains("roblox") || low.contains("unity") {
        "games"
    } else if low.contains("músic") || low.contains("music") || low.contains("audio") {
        "music"
    } else if low.contains("nota") || low.contains("note") || low.contains("doc") {
        "notes"
    } else if low.contains("proyect") || low.contains("project") {
        "rocket"
    } else {
        "general"
    }
}

fn resolved_space_icon_key<'a>(icon: &'a str, name: &str, mode: Option<SpaceMode>) -> Option<&'a str> {
    let trimmed = icon.trim();
    if trimmed.is_empty() || trimmed == "◈" {
        if let Some(m) = mode {
            let inferred = infer_space_icon_key(name);
            if inferred == "general" {
                return Some(default_icon_key_for_mode(m));
            }
            return Some(inferred);
        }
        Some(infer_space_icon_key(name))
    } else if trimmed == ":general" && mode == Some(SpaceMode::Programming)
        && (name.trim().eq_ignore_ascii_case("General")
            || name.trim().eq_ignore_ascii_case("Code")
            || name.trim().eq_ignore_ascii_case("Código")
            || name.trim().eq_ignore_ascii_case("Codigo"))
    {
        Some("code")
    } else {
        trimmed.strip_prefix(':')
    }
}

fn space_mark(
    value: &str,
    name: &str,
    mode: Option<SpaceMode>,
    size: f32,
    color: gpui::Hsla,
) -> gpui::AnyElement {
    if let Some(key) = resolved_space_icon_key(value, name, mode) {
        if let Some(svg) = space_icon_svg(key) {
            return Icon::empty()
                .data(svg)
                .size(ui_px(size))
                .text_color(color)
                .into_any_element();
        }
        if let Some(glyph) = project_glyph(key) {
            return Icon::new(glyph)
                .size(ui_px(size))
                .text_color(color)
                .into_any_element();
        }
    }
    div()
        .max_w(ui_px(28.))
        .truncate()
        .text_xs()
        .text_color(color)
        .child(value.to_owned())
        .into_any_element()
}

pub(super) fn space_shortcut_label(index: usize) -> Option<String> {
    if index >= 9 {
        return None;
    }
    if cfg!(target_os = "macos") {
        Some(format!("⌥{}", index + 1))
    } else {
        Some(format!("Alt+{}", index + 1))
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn space_display(
        &self,
    ) -> workspace_state::spaces::ResolvedSpaceDisplay {
        self.spaces.current().resolved_display()
    }

    pub(super) fn in_space(&self, path: &Path) -> bool {
        self.spaces.owner(path) == self.spaces.active
    }

    pub(super) fn visible_chat(&self, th: &ChatThread) -> bool {
        th.is_assistant_bot || self.in_space(&th.working_dir)
    }

    fn loose_dir(&mut self, id: u64) -> PathBuf {
        if id == 0 {
            return general_chat_dir();
        }
        let dir = general_chat_dir().join(format!("space-{id}"));
        let _ = std::fs::create_dir_all(&dir);
        self.spaces.assign(&dir, id);
        dir
    }

    pub(super) fn space_chat_dir(&mut self) -> PathBuf {
        self.loose_dir(self.spaces.active)
    }

    pub(super) fn space_snapshot(&self) -> Spaces {
        let mut spaces = self.spaces.clone();
        let current = spaces.current_mut();
        current.theme = Some(Appearance {
            preset: self.theme_preset.id().into(),
            mono: self.theme_monochrome_accent,
            contrast: self.theme_high_contrast,
            glass: self.theme_glass,
            opacity: self.theme_glass_opacity_pct,
        });
        if self.in_space(&self.working_dir)
            && !self.active_thread_ref().is_some_and(|t| t.is_assistant_bot)
        {
            current.last_chat = self.active_thread.map(|id| id.to_string());
            current.last_dir = Some(self.working_dir.display().to_string());
        }
        spaces
    }

    pub(super) fn load_space_fields(&self, window: &mut Window, cx: &mut Context<Self>) {
        let space = self.spaces.current();
        let display = space_display_name(space, self.ui_language);
        self.space_name
            .update(cx, |i, cx| i.set_value(display, window, cx));
        let icon_val = resolved_space_icon_key(&space.icon, &space.name, Some(space.mode))
            .map(|k| format!(":{k}"))
            .unwrap_or_else(|| space.icon.clone());
        self.space_icon
            .update(cx, |i, cx| i.set_value(icon_val, window, cx));
        self.space_rules
            .update(cx, |i, cx| i.set_value(space.rules.clone(), window, cx));
    }

    pub(in crate::app) fn open_spaces_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_space_fields(window, cx);
        self.spaces_modal_tab = SpacesModalTab::Modes;
        self.modal_standalone = false;
        self.active_modal = Some(ActiveModal::Spaces);
        cx.notify();
    }

    pub(super) fn activate_or_create_space_mode(
        &mut self,
        mode: SpaceMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target_id = if let Some(id) = self.spaces.items.iter().find(|s| s.mode == mode).map(|s| s.id) {
            id
        } else {
            let (name, icon, default_perm) = match mode {
                SpaceMode::SimpleChat => (
                    "Chat",
                    ":personal",
                    Some(orchestrator_core::PermissionProfile::SafeReadOnly),
                ),
                SpaceMode::Work => (
                    "Work",
                    ":work",
                    Some(orchestrator_core::PermissionProfile::AcceptEdits),
                ),
                SpaceMode::Creative => (
                    "Creative",
                    ":creative",
                    Some(orchestrator_core::PermissionProfile::AcceptEdits),
                ),
                SpaceMode::Programming => ("Code", ":code", None),
            };
            self.spaces
                .create_with_mode(name.into(), icon.into(), mode, default_perm)
        };
        if target_id != self.spaces.active {
            self.change_space_internal(target_id, false, true, window, cx);
        }
        self.set_simple_mode(mode.is_simple(), cx);
    }

    fn save_space_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.spaces.current_mut();
        let name = self
            .space_name
            .read(cx)
            .value()
            .trim()
            .chars()
            .take(48)
            .collect::<String>();
        if !name.is_empty() {
            s.name = name;
        }
        let icon = self
            .space_icon
            .read(cx)
            .value()
            .trim()
            .chars()
            .take(12)
            .collect::<String>();
        let fallback_icon = format!(":{}", default_icon_key_for_mode(s.mode));
        s.icon = if icon.is_empty() { fallback_icon } else { icon };
        s.rules = self.space_rules.read(cx).value().trim().to_owned();
        self.load_space_fields(window, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(super) fn change_space(
        &mut self,
        id: u64,
        take_current: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_space_internal(id, take_current, false, window, cx);
    }

    fn change_space_internal(
        &mut self,
        id: u64,
        take_current: bool,
        keep_modal: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if id == self.spaces.active || self.spaces.get(id).is_none() {
            return;
        }
        self.spaces = self.space_snapshot();
        let dest = self.spaces.get(id).unwrap().clone();
        if take_current {
            if self
                .active_thread_ref()
                .is_some_and(|th| th.is_assistant_bot)
            {
                return;
            }
            if is_general_chat_dir(&self.working_dir) {
                let Some(tid) = self.active_thread else {
                    return;
                };
                if self.active_thread_ref().is_some_and(|t| t.is_running()) {
                    return;
                }
                let dir = self.loose_dir(id);
                self.move_thread_to_dir(tid, dir, cx);
            } else {
                self.spaces.assign(&self.working_dir, id);
                for th in self.threads.iter_mut().filter(|t| !t.is_assistant_bot && t.working_dir == self.working_dir) {
                    th.cli_sessions = [None, None, None, None];
                    th.compact_pending = !th.turns.is_empty();
                }
            }
        }
        self.spaces.active = id;
        self.project_hub_dir = None;
        if !keep_modal {
            self.active_modal = None;
        }
        self.simple_mode = dest.mode.is_simple();
        if !dest.mode.is_programming() {
            self.model_picker_options = false;
        }
        if let Some(perm) = dest.default_permission {
            self.default_access = perm;
        }
        if !take_current {
            let last = dest
                .last_chat
                .as_deref()
                .and_then(AgentId::from_uuid_str)
                .filter(|tid| {
                    self.threads.iter().any(|t| {
                        t.id == *tid
                            && !t.is_trashed()
                            && !t.archived
                            && self.in_space(&t.working_dir)
                    })
                });
            if let Some(tid) = last {
                if dest.mode.is_simple() {
                    let fallback = self.space_chat_dir();
                    if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid)
                        && !usable_working_dir(&th.working_dir)
                    {
                        th.working_dir = fallback;
                    }
                }
                self.switch_to_thread(tid, window, cx);
            } else {
                let dir = if dest.mode.is_simple() {
                    self.space_chat_dir()
                } else {
                    dest.last_dir
                        .map(PathBuf::from)
                        .filter(|p| self.in_space(p) && usable_working_dir(p))
                        .or_else(|| {
                            self.open_projects
                                .iter()
                                .find(|p| self.in_space(p) && usable_working_dir(p))
                                .cloned()
                        })
                        .unwrap_or_else(|| self.space_chat_dir())
                };
                self.new_chat_in_folder(dir, window, cx);
            }
        }
        if let Some(theme) = dest.theme {
            self.set_theme_full(
                crate::theme::ThemePreset::from_id(&theme.preset),
                theme.mono,
                theme.contrast,
                theme.glass,
                theme.opacity,
                window,
                cx,
            );
        }
        self.load_space_fields(window, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(super) fn switch_space_by_index(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.spaces.items.get(index).map(|s| s.id) else {
            return false;
        };
        if id != self.spaces.active {
            self.change_space(id, false, window, cx);
        }
        true
    }

    pub(super) fn cycle_space(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let len = self.spaces.items.len();
        if len <= 1 {
            return false;
        }
        let active_ix = self
            .spaces
            .items
            .iter()
            .position(|s| s.id == self.spaces.active)
            .unwrap_or(0);
        let next_ix = (active_ix as isize + delta).rem_euclid(len as isize) as usize;
        self.switch_space_by_index(next_ix, window, cx)
    }

    /// Brand-integrated space & mode dropdown (`[logo] Cockpit Chat ⌄`, ChatGPT / Codex style).
    /// Opens a clear menu to switch between Chat, Trabajo, Código, or any custom space,
    /// plus a button to add/manage spaces.
    pub(super) fn render_brand_space_switcher(
        &self,
        slot: usize,
        large_brand: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use crate::theme::controls::{HEADER_CTRL_SIZE, ICON_GAP, NAV_ICON};

        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let current = self.spaces.current().clone();
        let current_label = space_display_name(&current, lang);
        let view = cx.entity().clone();
        let logo_size = if large_brand { 21. } else { NAV_ICON };
        let brand_font = if large_brand { 17. } else { 13.5 };
        let space_font = if large_brand { 14.5 } else { 12.5 };
        let trigger_h = if large_brand { 32. } else { HEADER_CTRL_SIZE };
        let trigger_tip = format!(
            "Cockpit · {current_label}\n{}",
            crate::i18n::tr(
                lang,
                "Switch between Chat, Work, Creative, Code, or add a space",
                "Cambiar entre Chat, Trabajo, Creativo, Código o agregar un espacio",
            ),
        );

        let trigger = Button::new(("brand-space-switcher", slot))
            .ghost()
            .rounded_full()
            .h(ui_px(trigger_h))
            .px_1p5()
            .accessibility_label(format!("Cockpit {current_label}"))
            .tooltip(trigger_tip)
            .child(
                h_flex()
                    .min_w_0()
                    .items_center()
                    .gap(ui_px(if large_brand { 8. } else { ICON_GAP }))
                    .child(
                        div()
                            .flex_shrink_0()
                            .size(ui_px(logo_size))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::empty()
                                    .data(COCKPIT_LOGO_SVG)
                                    .size(ui_px(logo_size))
                                    .flex_shrink_0()
                                    .text_color(fg),
                            ),
                    )
                    .child(
                        h_flex()
                            .min_w_0()
                            .items_center()
                            .gap(ui_px(4.5))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(ui_px(brand_font))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(fg)
                                    .child("Cockpit"),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(ui_px(space_font))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(current_label),
                            ),
                    )
                    .child(
                        Icon::new(LucideIconName::ChevronDown)
                            .size(ui_px(if large_brand { 14. } else { 12.5 }))
                            .flex_shrink_0()
                            .text_color(muted),
                    ),
            );

        style_menu_popover(
            Popover::new(("brand-space-popover", slot)).anchor(Anchor::TopLeft),
            is_dark,
        )
        .trigger_style(gpui::StyleRefinement::default().min_w_0())
        .trigger(trigger)
        .content(move |_, window, pop_cx| {
            let (items, active_id, lang) = {
                let app = view.read(pop_cx);
                (app.spaces.items.clone(), app.spaces.active, app.ui_language)
            };
            let pal = crate::theme::current_palette();
            let fg = pop_cx.theme().foreground;
            let muted = pop_cx.theme().muted_foreground;
            let primary = pop_cx.theme().primary;
            let hover = pal.row_hover;
            let pop_w = clamped_popover_w(268.0, window);
            let pop_max_h = (crate::readability::logical(window.viewport_size().height.as_f32()) * 0.55)
                .clamp(120., 360.);
            let mode_sub = |m: SpaceMode| -> &'static str {
                match m {
                    SpaceMode::SimpleChat => crate::i18n::tr(
                        lang,
                        "Clean chat without projects",
                        "Chat limpio sin proyectos",
                    ),
                    SpaceMode::Work => crate::i18n::tr(
                        lang,
                        "Projects, docs & daily work",
                        "Proyectos, documentos y tareas",
                    ),
                    SpaceMode::Creative => crate::i18n::tr(
                        lang,
                        "Design, 3D, media & visual studio",
                        "Diseño, 3D, media y estudio creativo",
                    ),
                    SpaceMode::Programming => crate::i18n::tr(
                        lang,
                        "Code, terminal & coordinator",
                        "Código, terminal y coordinador",
                    ),
                }
            };
            let view_add = view.clone();
            v_flex()
                .w(pop_w)
                .gap_1()
                .child(
                    div()
                        .px_2()
                        .pt_0p5()
                        .child(menu_section_header(
                            crate::i18n::tr(lang, "MODE / SPACE", "MODO / ESPACIO"),
                            muted,
                        )),
                )
                .child(
                    v_flex()
                        .id(("space-switcher-list", slot))
                        .max_h(ui_px(pop_max_h))
                        .overflow_y_scroll()
                        .gap(ui_px(2.))
                        .children(items.into_iter().enumerate().map(|(ix, item)| {
                            let id = item.id;
                            let is_active = id == active_id;
                            let label = space_display_name(&item, lang);
                            let sub = mode_sub(item.mode);
                            let shortcut = space_shortcut_label(ix);
                            let icon_col = if is_active { primary } else { muted };
                            let target = view.clone();
                            h_flex()
                                .id(("space-dropdown-item", ix))
                                .w_full()
                                .px_2()
                                .py_1p5()
                                .gap_2()
                                .items_center()
                                .rounded(crate::theme::radius::control())
                                .cursor_pointer()
                                .when(is_active, |r| {
                                    r.bg(pal.row_active)
                                        .border_1()
                                        .border_color(pal.row_active_border)
                                })
                                .when(!is_active, |r| {
                                    r.border_1().border_color(rgba(0x00000000))
                                })
                                .hover(move |s| s.bg(hover))
                                .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                    pop.dismiss(window, cx);
                                    target.update(cx, |this, cx| {
                                        this.change_space(id, false, window, cx);
                                    });
                                }))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .size(ui_px(26.))
                                        .rounded(ui_px(7.))
                                        .bg(if is_active {
                                            gpui::Background::from(primary.opacity(0.16))
                                        } else {
                                            gpui::Background::from(pal.pill_bg)
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(space_mark(
                                            &item.icon,
                                            &item.name,
                                            Some(item.mode),
                                            14.,
                                            icon_col,
                                        )),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_xs()
                                                .font_weight(if is_active {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::MEDIUM
                                                })
                                                .text_color(fg)
                                                .child(label),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(sub),
                                        ),
                                )
                                .when_some(shortcut, |r, key| {
                                    r.child(
                                        div()
                                            .flex_shrink_0()
                                            .font_family(crate::theme::SHORTCUT_FONT)
                                            .text_size(ui_px(10.))
                                            .text_color(if is_active {
                                                primary
                                            } else {
                                                muted
                                            })
                                            .child(key),
                                    )
                                })
                                .when(is_active, |r| {
                                    r.child(
                                        Icon::new(LucideIconName::Check)
                                            .size(ui_px(13.))
                                            .flex_shrink_0()
                                            .text_color(primary),
                                    )
                                })
                        })),
                )
                .child(div().w_full().h(ui_px(1.)).my_0p5().bg(pal.hairline))
                .child(
                    h_flex()
                        .id(("space-dropdown-add", slot))
                        .w_full()
                        .h(ui_px(30.))
                        .px_2p5()
                        .gap_2()
                        .items_center()
                        .rounded(crate::theme::radius::control())
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            view_add.update(cx, |this, cx| {
                                this.open_spaces_modal(window, cx);
                            });
                        }))
                        .child(
                            Icon::new(LucideIconName::Plus)
                                .size(ui_px(13.))
                                .flex_shrink_0()
                                .text_color(muted),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(fg)
                                .child(crate::i18n::tr(
                                    lang,
                                    "Add or manage spaces…",
                                    "Agregar o gestionar espacios…",
                                )),
                        ),
                )
        })
    }

    /// Internal settings page (`ActiveModal::Spaces`) for configuring what appears in the
    /// sidebar slider (visibility, order, add/delete) and each space's mode, default permissions,
    /// icon, project icon, and rules.
    pub(in crate::app) fn render_spaces_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let hover = floating_palette(is_dark).row_hover;
        let card_bg = pal.pill_bg;
        let card_border = pal.hairline;

        let active = self.spaces.active;
        let items = self.spaces.items.clone();
        let visible_count = items.iter().filter(|s| s.show_in_slider).count();
        let current = self.spaces.current().clone();
        let current_name = space_display_name(&current, lang);
        let general = is_general_chat_dir(&self.working_dir);
        let movable = !self.active_thread_ref().is_some_and(|t| t.is_assistant_bot)
            && (!general || self.active_thread_ref().is_some_and(|t| !t.is_running()));
        let (name_field, icon_field, rules_field) = (
            self.space_name.clone(),
            self.space_icon.clone(),
            self.space_rules.clone(),
        );
        let project = self.working_dir.to_string_lossy().into_owned();
        let shortcut_hint = if cfg!(target_os = "macos") {
            crate::i18n::tr(
                lang,
                "⌥1–9 switch · ⌥PgUp/PgDn cycle",
                "⌥1–9 cambiar · ⌥RePág/AvPág ciclar",
            )
        } else {
            crate::i18n::tr(
                lang,
                "Alt+1–9 switch · Alt+PgUp/PgDn cycle",
                "Alt+1–9 cambiar · Alt+RePág/AvPág ciclar",
            )
        };

        let mode_label = |m: SpaceMode| -> &'static str {
            match m {
                SpaceMode::SimpleChat => crate::i18n::tr(lang, "Chat", "Chat"),
                SpaceMode::Work => crate::i18n::tr(lang, "Work", "Trabajo"),
                SpaceMode::Creative => crate::i18n::tr(lang, "Creative", "Creativo"),
                SpaceMode::Programming => crate::i18n::tr(lang, "Code", "Código"),
            }
        };
        let mode_desc = |m: SpaceMode| -> &'static str {
            match m {
                SpaceMode::SimpleChat => crate::i18n::tr(
                    lang,
                    "Clean everyday chat without projects, terminal, or coordinator clutter.",
                    "Interfaz limpia para conversar sin proyectos, terminal ni coordinador.",
                ),
                SpaceMode::Work => crate::i18n::tr(
                    lang,
                    "Focused workspace for projects, documents, and daily workflows.",
                    "Entorno enfocado en proyectos, documentos y tareas diarias.",
                ),
                SpaceMode::Creative => crate::i18n::tr(
                    lang,
                    "Visual studio for Canva, Blender 3D, Roblox, and media without code clutter.",
                    "Estudio visual para Canva, Blender 3D, Roblox y media sin ruido de código.",
                ),
                SpaceMode::Programming => crate::i18n::tr(
                    lang,
                    "Full developer environment with Coordinator, terminal, diffs, Git, and MCP tools.",
                    "Entorno completo de desarrollo con Coordinador, terminal, diffs, Git y herramientas MCP.",
                ),
            }
        };

        let space_selected = resolved_space_icon_key(
            &icon_field.read(cx).value(),
            &current.name,
            Some(current.mode),
        )
        .unwrap_or("")
        .to_owned();
        let space_picker = h_flex().flex_wrap().gap_1p5().children(
            SPACE_ICONS.iter().enumerate().map(|(i, def)| {
                let key = def.key;
                let field = icon_field.clone();
                let picked = space_selected == key;
                let tip = crate::i18n::tr(lang, def.en, def.es);
                let choice_bg: gpui::Background = if picked {
                    primary.opacity(0.16).into()
                } else {
                    hover.into()
                };
                div()
                    .id(("space-icon-choice", i))
                    .size(ui_px(30.))
                    .rounded(ui_px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(choice_bg)
                    .border_1()
                    .border_color(if picked { primary } else { muted.opacity(0.18) })
                    .text_color(if picked { primary } else { muted })
                    .cursor_pointer()
                    .tooltip(move |window, cx| make_wrapped_tooltip(tip.into(), window, cx))
                    .hover(move |s| s.border_color(primary).text_color(primary))
                    .child(Icon::empty().data(def.svg).size(ui_px(16.)))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        let value = format!(":{key}");
                        field.update(cx, |inp, cx| inp.set_value(value.clone(), w, cx));
                        this.spaces.current_mut().icon = value;
                        this.save_workspace_snapshot();
                        cx.notify();
                    }))
            }),
        );

        let project_selected = self
            .spaces
            .project_icons
            .get(&project)
            .cloned()
            .unwrap_or_default();
        let project_picker = h_flex().flex_wrap().gap_1p5().children(
            ICONS.iter().enumerate().map(|(i, (key, glyph))| {
                let key = *key;
                let path = project.clone();
                let picked = project_selected == key;
                div()
                    .id(("icon-choice", i + 16))
                    .size(ui_px(30.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hover)
                    .border_1()
                    .border_color(if picked { primary } else { muted.opacity(0.18) })
                    .text_color(if picked { primary } else { muted })
                    .cursor_pointer()
                    .hover(move |s| s.border_color(primary).text_color(primary))
                    .child(Icon::new(glyph.clone()).size(ui_px(15.)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this
                            .spaces
                            .project_icons
                            .get(&path)
                            .is_some_and(|value| value == key)
                        {
                            this.spaces.project_icons.remove(&path);
                        } else {
                            this.spaces.project_icons.insert(path.clone(), key.into());
                        }
                        this.save_workspace_snapshot();
                        cx.notify();
                    }))
            }),
        );

        let missing_templates: Vec<(&'static str, &'static str, &'static str, SpaceMode)> =
            QUICK_SPACE_TEMPLATES
                .iter()
                .copied()
                .filter(|(_, en, es, _)| {
                    !items.iter().any(|s| {
                        s.name.eq_ignore_ascii_case(en) || s.name.eq_ignore_ascii_case(es)
                    })
                })
                .collect();

        let active_mode = current.mode;
        let active_perm = current.default_permission;
        let active_display_prefs = current.display.clone();
        let active_display = current.resolved_display();
        let has_display_overrides = active_display_prefs.has_overrides();
        let can_delete_active = active != 0;
        let active_tab = self.spaces_modal_tab;

        let tab_bar = h_flex()
            .w_full()
            .p_1()
            .gap_1()
            .rounded_full()
            .bg(card_bg)
            .border_1()
            .border_color(card_border)
            .children(SpacesModalTab::ALL.into_iter().enumerate().map(|(ix, tab)| {
                let selected = active_tab == tab;
                h_flex()
                    .id(("spaces-modal-tab", ix))
                    .flex_1()
                    .h(ui_px(28.))
                    .px_3()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(if selected {
                        gpui::Background::from(primary.opacity(0.16))
                    } else {
                        gpui::Background::from(rgba(0x00000000))
                    })
                    .border_1()
                    .border_color(if selected {
                        primary.opacity(0.45)
                    } else {
                        primary.opacity(0.0)
                    })
                    .text_xs()
                    .font_weight(if selected {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::MEDIUM
                    })
                    .text_color(if selected { primary } else { muted })
                    .hover(move |s| s.text_color(fg))
                    .child(tab.label(lang))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.spaces_modal_tab = tab;
                        cx.notify();
                    }))
            }));

        let mode_card = |ix: usize,
                         m: SpaceMode,
                         svg: &'static [u8],
                         cx: &mut Context<Self>| {
            let picked = active_mode == m;
            let lbl = mode_label(m);
            let desc = mode_desc(m);
            v_flex()
                .id(("space-mode-choice", ix))
                .flex_1()
                .min_w_0()
                .p_2p5()
                .gap_1()
                .rounded(crate::theme::radius::control())
                .bg(if picked {
                    gpui::Background::from(primary.opacity(0.14))
                } else {
                    gpui::Background::from(hover)
                })
                .border_1()
                .border_color(if picked { primary } else { muted.opacity(0.18) })
                .cursor_pointer()
                .hover(move |s| s.border_color(primary))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.spaces.current_mut().mode = m;
                    this.simple_mode = m.is_simple();
                    if !m.is_programming() {
                        this.model_picker_options = false;
                    }
                    if m.is_simple() && this.active_thread.is_none() {
                        this.working_dir = this.space_chat_dir();
                    }
                    this.save_workspace_snapshot();
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Icon::empty()
                                        .data(svg)
                                        .size(ui_px(14.))
                                        .text_color(if picked { primary } else { muted }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(if picked {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::MEDIUM
                                        })
                                        .text_color(if picked { primary } else { fg })
                                        .child(lbl),
                                ),
                        )
                        .when(picked, |r| {
                            r.child(
                                Icon::new(LucideIconName::Check)
                                    .size(ui_px(12.))
                                    .text_color(primary),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(ui_px(10.5))
                        .text_color(muted)
                        .whitespace_normal()
                        .child(desc),
                )
        };
        let mode_picker = v_flex()
            .w_full()
            .gap_1p5()
            .child(
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .child(mode_card(0, SpaceMode::SimpleChat, SPACE_PERSONAL_DUOTONE_SVG, cx))
                    .child(mode_card(1, SpaceMode::Work, SPACE_WORK_DUOTONE_SVG, cx)),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .child(mode_card(2, SpaceMode::Creative, SPACE_CREATIVE_DUOTONE_SVG, cx))
                    .child(mode_card(3, SpaceMode::Programming, SPACE_CODE_DUOTONE_SVG, cx)),
            );

        let perm_picker = h_flex().gap_1p5().children(
            [
                (None, crate::i18n::tr(lang, "Global", "Global")),
                (
                    Some(orchestrator_core::PermissionProfile::SafeReadOnly),
                    crate::i18n::tr(lang, "Ask", "Preguntar"),
                ),
                (
                    Some(orchestrator_core::PermissionProfile::AcceptEdits),
                    crate::i18n::tr(lang, "Edit", "Editar"),
                ),
                (Some(orchestrator_core::PermissionProfile::FullAutoBypass), "Turbo"),
            ]
            .into_iter()
            .enumerate()
            .map(|(ix, (p, lbl))| {
                let picked = active_perm == p;
                h_flex()
                    .id(("space-perm-choice", ix))
                    .flex_1()
                    .h(ui_px(28.))
                    .px_2()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(if picked {
                        gpui::Background::from(primary.opacity(0.16))
                    } else {
                        gpui::Background::from(hover)
                    })
                    .border_1()
                    .border_color(if picked { primary } else { muted.opacity(0.18) })
                    .text_size(ui_px(11.))
                    .font_weight(if picked {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::MEDIUM
                    })
                    .text_color(if picked { primary } else { muted })
                    .cursor_pointer()
                    .hover(move |s| s.border_color(primary).text_color(fg))
                    .child(lbl)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.spaces.current_mut().default_permission = p;
                        if let Some(profile) = p {
                            this.default_access = profile;
                        }
                        this.save_workspace_snapshot();
                        cx.notify();
                    }))
            }),
        );

        let item_count = items.len();
        let active_mode_lbl = mode_label(active_mode);
        v_flex()
            .w_full()
            .gap_3p5()
            .child(tab_bar)
            .child(match active_tab {
                SpacesModalTab::Modes => v_flex()
                    .w_full()
                    .gap_3p5()
                    .child(
                        v_flex()
                            .w_full()
                            .p_3()
                            .gap_2p5()
                            .rounded(crate::theme::radius::surface())
                            .bg(card_bg)
                            .border_1()
                            .border_color(card_border)
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(menu_section_header(
                                        &format!(
                                            "{}: {current_name}",
                                            crate::i18n::tr(lang, "ACTIVE SPACE", "ESPACIO ACTIVO")
                                        ),
                                        muted,
                                    ))
                                    .child(
                                        Button::new("spaces-go-edit")
                                            .xsmall()
                                            .ghost()
                                            .rounded_full()
                                            .label(crate::i18n::tr(
                                                lang,
                                                "Edit details…",
                                                "Editar detalles…",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.spaces_modal_tab = SpacesModalTab::Edit;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(menu_section_header(
                                crate::i18n::tr(lang, "Interface mode", "Modo de interfaz"),
                                muted,
                            ))
                            .child(mode_picker)
                            .child(menu_section_header(
                                crate::i18n::tr(
                                    lang,
                                    "Default permissions",
                                    "Permisos por defecto",
                                ),
                                muted,
                            ))
                            .child(perm_picker),
                    )
                    // Sidebar slider items (visibility, order, switch, create)
                    .child(
                        v_flex()
                            .w_full()
                            .p_3()
                            .gap_2p5()
                            .rounded(crate::theme::radius::surface())
                            .bg(card_bg)
                            .border_1()
                            .border_color(card_border)
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(menu_section_header(
                                        crate::i18n::tr(
                                            lang,
                                            "SIDEBAR SLIDER & SPACES",
                                            "SELECTOR LATERAL Y ESPACIOS",
                                        ),
                                        muted,
                                    ))
                            .child(
                                Button::new("add-space")
                                    .small()
                                    .ghost()
                                    .rounded_full()
                                    .icon(LucideIconName::Plus)
                                    .label(crate::i18n::tr(lang, "New space", "Nuevo espacio"))
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        let name = format!(
                                            "{} {}",
                                            crate::i18n::tr(this.ui_language, "Space", "Espacio"),
                                            this.spaces.items.len() + 1
                                        );
                                        let id = this.spaces.create(name);
                                        if let Some(sp) =
                                            this.spaces.items.iter_mut().find(|s| s.id == id)
                                        {
                                            sp.icon = ":rocket".into();
                                        }
                                        this.change_space_internal(id, false, true, w, cx);
                                    })),
                            ),
                    )
                    .child(
                        v_flex()
                            .w_full()
                            .gap_1()
                            .children(items.into_iter().enumerate().map(|(ix, item)| {
                                let id = item.id;
                                let is_active = active == id;
                                let shown = item.show_in_slider;
                                let can_hide = !shown || visible_count > 1;
                                let label = space_display_name(&item, lang);
                                let shortcut = space_shortcut_label(ix);
                                let row_icon_color = if is_active { primary } else { muted };
                                let mode_lbl = mode_label(item.mode);
                                let toggle_tip = if !can_hide {
                                    crate::i18n::tr(
                                        lang,
                                        "At least one space must stay visible in the slider",
                                        "Debe quedar al menos un espacio visible en el selector",
                                    )
                                } else if shown {
                                    crate::i18n::tr(
                                        lang,
                                        "Hide from sidebar slider",
                                        "Ocultar del selector lateral",
                                    )
                                } else {
                                    crate::i18n::tr(
                                        lang,
                                        "Show in sidebar slider",
                                        "Mostrar en el selector lateral",
                                    )
                                };
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        h_flex()
                                            .id(("switch-space", ix))
                                            .flex_1()
                                            .min_w_0()
                                            .px_2p5()
                                            .py_1p5()
                                            .gap_2()
                                            .items_center()
                                            .rounded(crate::theme::radius::control())
                                            .cursor_pointer()
                                            .when(is_active, |r| {
                                                r.bg(primary.opacity(0.12))
                                                    .border_1()
                                                    .border_color(primary.opacity(0.32))
                                            })
                                            .when(!is_active, |r| {
                                                r.border_1().border_color(rgba(0x00000000))
                                            })
                                            .hover(move |s| s.bg(hover))
                                            .text_xs()
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .size(ui_px(26.))
                                                    .rounded(ui_px(7.))
                                                    .bg(if is_active {
                                                        gpui::Background::from(primary.opacity(0.16))
                                                    } else {
                                                        gpui::Background::from(hover)
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(space_mark(
                                                        &item.icon,
                                                        &item.name,
                                                        Some(item.mode),
                                                        14.5,
                                                        row_icon_color,
                                                    )),
                                            )
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .truncate()
                                                            .font_weight(if is_active {
                                                                gpui::FontWeight::SEMIBOLD
                                                            } else {
                                                                gpui::FontWeight::MEDIUM
                                                            })
                                                            .text_color(fg)
                                                            .child(label),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(10.))
                                                            .text_color(muted)
                                                            .child(mode_lbl),
                                                    ),
                                            )
                                            .when_some(shortcut, |r, key| {
                                                r.child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .font_family(crate::theme::SHORTCUT_FONT)
                                                        .text_size(ui_px(10.))
                                                        .text_color(if is_active {
                                                            primary
                                                        } else {
                                                            muted
                                                        })
                                                        .child(key),
                                                )
                                            })
                                            .when(is_active, |r| {
                                                r.child(
                                                    Icon::new(LucideIconName::Check)
                                                        .xsmall()
                                                        .text_color(primary),
                                                )
                                            })
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                this.change_space_internal(id, false, true, w, cx);
                                            })),
                                    )
                                    .when(item_count > 1, |r| {
                                        r.child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap(ui_px(2.))
                                                .child(
                                                    Button::new(("space-up", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .rounded_full()
                                                        .size(ui_px(24.))
                                                        .px_0()
                                                        .disabled(ix == 0)
                                                        .icon(LucideIconName::ChevronUp)
                                                        .tooltip(crate::i18n::tr(
                                                            lang,
                                                            "Move left in slider",
                                                            "Mover antes en el selector",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            if this.spaces.move_item(id, -1) {
                                                                this.save_workspace_snapshot();
                                                                cx.notify();
                                                            }
                                                        })),
                                                )
                                                .child(
                                                    Button::new(("space-down", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .rounded_full()
                                                        .size(ui_px(24.))
                                                        .px_0()
                                                        .disabled(ix + 1 >= item_count)
                                                        .icon(LucideIconName::ChevronDown)
                                                        .tooltip(crate::i18n::tr(
                                                            lang,
                                                            "Move right in slider",
                                                            "Mover después en el selector",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            if this.spaces.move_item(id, 1) {
                                                                this.save_workspace_snapshot();
                                                                cx.notify();
                                                            }
                                                        })),
                                                ),
                                        )
                                    })
                                    .child(
                                        h_flex()
                                            .id(("space-slider-vis", ix))
                                            .flex_shrink_0()
                                            .h(ui_px(24.))
                                            .px_2()
                                            .gap_1()
                                            .items_center()
                                            .rounded_full()
                                            .bg(if shown {
                                                gpui::Background::from(primary.opacity(0.14))
                                            } else {
                                                gpui::Background::from(hover)
                                            })
                                            .border_1()
                                            .border_color(if shown {
                                                primary.opacity(0.45)
                                            } else {
                                                muted.opacity(0.22)
                                            })
                                            .when(can_hide, |el| {
                                                el.cursor_pointer()
                                                    .hover(move |s| s.border_color(primary))
                                            })
                                            .when(!can_hide, |el| el.opacity(0.55))
                                            .tooltip(move |w, cx| {
                                                make_wrapped_tooltip(toggle_tip.into(), w, cx)
                                            })
                                            .child(
                                                Icon::new(LucideIconName::Eye)
                                                    .size(ui_px(11.5))
                                                    .text_color(if shown { primary } else { muted }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(if shown { primary } else { muted })
                                                    .child(if shown {
                                                        crate::i18n::tr(lang, "Shown", "En barra")
                                                    } else {
                                                        crate::i18n::tr(lang, "Hidden", "Oculto")
                                                    }),
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if this.spaces.set_show_in_slider(id, !shown) {
                                                    this.save_workspace_snapshot();
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .when(movable && !is_active, |r| {
                                        r.child(
                                            Button::new(("move-space", ix))
                                                .xsmall()
                                                .ghost()
                                                .rounded_full()
                                                .label(if general {
                                                    crate::i18n::tr(lang, "Move chat", "Mover chat")
                                                } else {
                                                    crate::i18n::tr(
                                                        lang,
                                                        "Move project",
                                                        "Mover proyecto",
                                                    )
                                                })
                                                .on_click(cx.listener(move |this, _, w, cx| {
                                                    this.change_space_internal(
                                                        id, true, true, w, cx,
                                                    );
                                                })),
                                        )
                                    })
                            })),
                    )
                    .when(!missing_templates.is_empty(), |v| {
                        v.child(
                            h_flex()
                                .flex_wrap()
                                .gap_1p5()
                                .pt_1()
                                .children(missing_templates.into_iter().enumerate().map(
                                    |(ix, (key, en, es, tpl_mode))| {
                                        let label = crate::i18n::tr(lang, en, es);
                                        let svg =
                                            space_icon_svg(key).unwrap_or(SPACE_GENERAL_DUOTONE_SVG);
                                        h_flex()
                                            .id(("quick-space-tpl", ix))
                                            .px_2p5()
                                            .py_1()
                                            .gap_1()
                                            .items_center()
                                            .rounded_full()
                                            .border_1()
                                            .border_color(muted.opacity(0.22))
                                            .cursor_pointer()
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .hover(move |s| {
                                                s.bg(hover).border_color(primary).text_color(fg)
                                            })
                                            .child(
                                                Icon::empty()
                                                    .data(svg)
                                                    .size(ui_px(13.))
                                                    .text_color(primary),
                                            )
                                            .child(format!("+ {label}"))
                                            .on_click(cx.listener(move |this, _, w, cx| {
                                                let id = this.spaces.create_with_mode(
                                                    label.to_string(),
                                                    format!(":{key}"),
                                                    tpl_mode,
                                                    None,
                                                );
                                        this.change_space_internal(id, false, true, w, cx);
                                    }))
                            },
                        )),
                )
            }),
            )
            .into_any_element(),
                SpacesModalTab::Edit => v_flex()
                    .w_full()
                    .p_3()
                    .gap_2p5()
                    .rounded(crate::theme::radius::surface())
                    .bg(card_bg)
                    .border_1()
                    .border_color(card_border)
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(menu_section_header(
                                &format!(
                                    "{}: {current_name}",
                                    crate::i18n::tr(lang, "ACTIVE SPACE", "ESPACIO ACTIVO")
                                ),
                                muted,
                            ))
                            .child(
                                div()
                                    .px_2()
                                    .py(ui_px(1.5))
                                    .rounded_full()
                                    .bg(gpui::Background::from(primary.opacity(0.14)))
                                    .border_1()
                                    .border_color(primary.opacity(0.35))
                                    .text_size(ui_px(10.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(primary)
                                    .child(active_mode_lbl),
                            ),
                    )
                    .child(menu_section_header(
                        crate::i18n::tr(lang, "Icon & name", "Icono y nombre"),
                        muted,
                    ))
                    .child(space_picker)
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().w(ui_px(96.)).child(Input::new(&icon_field).small()))
                            .child(div().flex_1().child(Input::new(&name_field).small())),
                    )
                    .when(!general && movable, |v| {
                        v.child(menu_section_header(
                            crate::i18n::tr(
                                lang,
                                "Project icon · click again to reset",
                                "Icono del proyecto · repite para quitar",
                            ),
                            muted,
                        ))
                        .child(project_picker)
                    })
                    .child(menu_section_header(
                        crate::i18n::tr(lang, "Space rules", "Reglas del espacio"),
                        muted,
                    ))
                    .child(
                        div()
                            .w_full()
                            .h(ui_px(90.))
                            .child(Textarea::new(&rules_field).w_full().h_full()),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(menu_section_header(
                                crate::i18n::tr(
                                    lang,
                                    "Visible elements in this mode",
                                    "Qué mostrar en este modo",
                                ),
                                muted,
                            ))
                            .when(has_display_overrides, |row| {
                                row.child(
                                    Button::new("reset-space-display")
                                        .xsmall()
                                        .ghost()
                                        .rounded_full()
                                        .label(crate::i18n::tr(
                                            lang,
                                            "Reset defaults",
                                            "Restaurar por defecto",
                                        ))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.spaces.current_mut().display.reset();
                                            this.save_workspace_snapshot();
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    .child(
                        v_flex().w_full().gap_1().children(
                            [
                                (
                                    0usize,
                                    active_display.advanced_model_picker,
                                    active_display_prefs.advanced_model_picker.is_some(),
                                    crate::i18n::tr(
                                        lang,
                                        "Advanced model selector (Auto / effort)",
                                        "Selector avanzado de modelo (Auto / esfuerzo)",
                                    ),
                                ),
                                (
                                    1usize,
                                    active_display.permissions_and_skills,
                                    active_display_prefs.permissions_and_skills.is_some(),
                                    crate::i18n::tr(
                                        lang,
                                        "Permissions & Skills in composer",
                                        "Permisos y Skills en el composer",
                                    ),
                                ),
                                (
                                    2usize,
                                    active_display.tool_activity_and_subagents,
                                    active_display_prefs.tool_activity_and_subagents.is_some(),
                                    crate::i18n::tr(
                                        lang,
                                        "Tool activity & subagents in turns",
                                        "Actividad de herramientas y subagentes",
                                    ),
                                ),
                                (
                                    3usize,
                                    active_display.analyzed_and_diffs,
                                    active_display_prefs.analyzed_and_diffs.is_some(),
                                    crate::i18n::tr(
                                        lang,
                                        "Analyzed files & edited file badges",
                                        "Archivos analizados y editados",
                                    ),
                                ),
                                (
                                    4usize,
                                    active_display.raw_console_and_tech_errors,
                                    active_display_prefs.raw_console_and_tech_errors.is_some(),
                                    crate::i18n::tr(
                                        lang,
                                        "RAW console, process logs & technical error details",
                                        "Consola RAW, logs y detalles técnicos de error",
                                    ),
                                ),
                                (
                                    5usize,
                                    active_display.dev_panels_and_bugs,
                                    active_display_prefs.dev_panels_and_bugs.is_some(),
                                    crate::i18n::tr(
                                        lang,
                                        "Dev panels & tools (Terminal, Diff, Git, Bugs, Worktree)",
                                        "Paneles dev (Terminal, Diff, Git, Bugs, Worktree)",
                                    ),
                                ),
                                (
                                    6usize,
                                    active_display.timeline_and_projects,
                                    active_display_prefs.timeline_and_projects.is_some(),
                                    crate::i18n::tr(
                                        lang,
                                        "Side timeline & project header breadcrumb",
                                        "Línea temporal lateral y cabecera de proyecto",
                                    ),
                                ),
                            ]
                            .into_iter()
                            .map(|(ix, enabled_now, is_custom, lbl)| {
                                h_flex()
                                    .id(("space-disp-toggle", ix))
                                    .w_full()
                                    .px_2()
                                    .py_1()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .rounded(crate::theme::radius::control())
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let next = !enabled_now;
                                        let d = &mut this.spaces.current_mut().display;
                                        match ix {
                                            0 => d.advanced_model_picker = Some(next),
                                            1 => d.permissions_and_skills = Some(next),
                                            2 => d.tool_activity_and_subagents = Some(next),
                                            3 => d.analyzed_and_diffs = Some(next),
                                            4 => d.raw_console_and_tech_errors = Some(next),
                                            5 => d.dev_panels_and_bugs = Some(next),
                                            _ => d.timeline_and_projects = Some(next),
                                        }
                                        this.save_workspace_snapshot();
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(ui_px(11.5))
                                            .text_color(if enabled_now { fg } else { muted })
                                            .child(lbl),
                                    )
                                    .child(
                                        h_flex()
                                            .flex_shrink_0()
                                            .items_center()
                                            .gap_1()
                                            .when(is_custom, |r| {
                                                r.child(
                                                    div()
                                                        .text_size(ui_px(9.5))
                                                        .text_color(primary)
                                                        .child("•"),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .px_2()
                                                    .py(ui_px(1.5))
                                                    .rounded_full()
                                                    .text_size(ui_px(10.))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .bg(if enabled_now {
                                                        gpui::Background::from(primary.opacity(0.16))
                                                    } else {
                                                        gpui::Background::from(hover)
                                                    })
                                                    .border_1()
                                                    .border_color(if enabled_now {
                                                        primary.opacity(0.45)
                                                    } else {
                                                        muted.opacity(0.22)
                                                    })
                                                    .text_color(if enabled_now {
                                                        primary
                                                    } else {
                                                        muted
                                                    })
                                                    .child(if enabled_now { "ON" } else { "OFF" }),
                                            ),
                                    )
                            }),
                        ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .whitespace_normal()
                            .child(format!(
                                "{shortcut_hint} · {}",
                                crate::i18n::tr(
                                    lang,
                                    "Theme & rules stay per space. Assistants are shared.",
                                    "Tema y reglas se guardan por espacio. Los asistentes son globales."
                                )
                            )),
                    )
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .pt_1()
                            .child(div().when(can_delete_active, |slot| {
                                slot.child(
                                    Button::new("delete-space")
                                        .small()
                                        .ghost()
                                        .rounded_full()
                                        .label(crate::i18n::tr(lang, "Delete space", "Eliminar espacio"))
                                        .on_click(cx.listener(|this, _, w, cx| {
                                            let del_id = this.spaces.active;
                                            if this.spaces.delete(del_id) {
                                                let cur = this.spaces.current().clone();
                                                this.simple_mode = cur.mode.is_simple();
                                                if let Some(p) = cur.default_permission {
                                                    this.default_access = p;
                                                }
                                                this.load_space_fields(w, cx);
                                                this.save_workspace_snapshot();
                                                cx.notify();
                                            }
                                        })),
                                )
                            }))
                            .child(
                                Button::new("save-space")
                                    .small()
                                    .primary()
                                    .rounded_full()
                                    .label(crate::i18n::tr(lang, "Save", "Guardar"))
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        this.save_space_fields(w, cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
            })
    }
}
