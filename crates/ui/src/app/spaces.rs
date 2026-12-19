use super::*;
use crate::duotone_icons::{
    SPACE_CODE_DUOTONE_SVG, SPACE_CREATIVE_DUOTONE_SVG, SPACE_FINANCE_DUOTONE_SVG,
    SPACE_GAMES_DUOTONE_SVG, SPACE_GENERAL_DUOTONE_SVG, SPACE_MUSIC_DUOTONE_SVG,
    SPACE_NOTES_DUOTONE_SVG, SPACE_PERSONAL_DUOTONE_SVG, SPACE_RESEARCH_DUOTONE_SVG,
    SPACE_ROCKET_DUOTONE_SVG, SPACE_STUDY_DUOTONE_SVG, SPACE_WORK_DUOTONE_SVG,
};
use crate::readability::ui_px;
use workspace_state::spaces::{Appearance, Spaces};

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

const QUICK_SPACE_TEMPLATES: &[(&str, &str, &str)] = &[
    ("work", "Work", "Trabajo"),
    ("study", "Study", "Estudio"),
    ("code", "Code", "Código"),
    ("personal", "Personal", "Personal"),
];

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

fn resolved_space_icon_key<'a>(icon: &'a str, name: &str) -> Option<&'a str> {
    let trimmed = icon.trim();
    if trimmed.is_empty() || trimmed == "◈" {
        Some(infer_space_icon_key(name))
    } else {
        trimmed.strip_prefix(':')
    }
}

fn space_mark(value: &str, name: &str, size: f32, color: gpui::Hsla) -> gpui::AnyElement {
    if let Some(key) = resolved_space_icon_key(value, name) {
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
        self.space_name
            .update(cx, |i, cx| i.set_value(space.name.clone(), window, cx));
        self.space_icon
            .update(cx, |i, cx| i.set_value(space.icon.clone(), window, cx));
        self.space_rules
            .update(cx, |i, cx| i.set_value(space.rules.clone(), window, cx));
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
        s.icon = if icon.is_empty() { ":general".into() } else { icon };
        s.rules = self.space_rules.read(cx).value().trim().to_owned();
        self.load_space_fields(window, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    fn change_space(
        &mut self,
        id: u64,
        take_current: bool,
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
        self.active_modal = None;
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
                self.switch_to_thread(tid, window, cx);
            } else {
                let dir = dest
                    .last_dir
                    .map(PathBuf::from)
                    .filter(|p| self.in_space(p) && usable_working_dir(p))
                    .or_else(|| {
                        self.open_projects
                            .iter()
                            .find(|p| self.in_space(p) && usable_working_dir(p))
                            .cloned()
                    })
                    .unwrap_or_else(|| self.space_chat_dir());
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

    pub(super) fn render_space_switcher(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().clone();
        let lang = self.ui_language;
        let label = crate::i18n::tr(lang, "Spaces", "Espacios");
        let current = self.spaces.current();
        let active_ix = self
            .spaces
            .items
            .iter()
            .position(|s| s.id == self.spaces.active)
            .unwrap_or(0);
        let current_shortcut = space_shortcut_label(active_ix).unwrap_or_default();
        let is_custom_space = self.spaces.active != 0;
        let title = current.name.clone();
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let icon_color = if is_custom_space { primary } else { fg };
        let shortcut_hint = if cfg!(target_os = "macos") {
            crate::i18n::tr(lang, "⌥1–9 switch · ⌥PgUp/PgDn cycle", "⌥1–9 cambiar · ⌥RePág/AvPág ciclar")
        } else {
            crate::i18n::tr(lang, "Alt+1–9 switch · Alt+PgUp/PgDn cycle", "Alt+1–9 cambiar · Alt+RePág/AvPág ciclar")
        };
        let tip = if self.spaces.items.len() > 1 {
            format!("{label}: {title} · {shortcut_hint}")
        } else {
            format!("{label}: {title} · {}", crate::i18n::tr(lang, "Organize Work, Study & Projects", "Organiza Trabajo, Estudio y Proyectos"))
        };
        let pill_bg: gpui::Background = if is_custom_space {
            primary.opacity(0.11).into()
        } else {
            cx.theme().secondary.opacity(0.42).into()
        };
        let pill_border: gpui::Hsla = if is_custom_space {
            primary.opacity(0.28)
        } else {
            cx.theme().border.opacity(0.7)
        };
        let badge_bg: gpui::Background = if is_custom_space {
            primary.opacity(0.16).into()
        } else {
            pal.row_hover.into()
        };

        style_menu_popover(Popover::new("spaces").anchor(Anchor::TopLeft), cx.theme().is_dark())
            .trigger_style(gpui::StyleRefinement::default().w_full().min_w_0())
            .trigger(
                Button::new("spaces-toggle")
                    .w_full()
                    .h(ui_px(crate::theme::controls::PILL_H))
                    .px_0()
                    .ghost()
                    .rounded(crate::theme::radius::control())
                    .accessibility_label(tip.clone())
                    .tooltip(tip)
                    .child(
                        h_flex()
                            .w_full()
                            .h_full()
                            .min_w_0()
                            .pl(ui_px(crate::theme::controls::PILL_ICON_PAD - 2.))
                            .pr(ui_px(10.))
                            .gap_2()
                            .items_center()
                            .justify_between()
                            .rounded(crate::theme::radius::control())
                            .bg(pill_bg)
                            .border_1()
                            .border_color(pill_border)
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap(ui_px(crate::theme::controls::ICON_GAP))
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .size(ui_px(22.))
                                            .rounded(ui_px(6.))
                                            .bg(badge_bg)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(space_mark(&current.icon, &current.name, 14.5, icon_color)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(title),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .when(!current_shortcut.is_empty(), |r| {
                                        r.child(
                                            div()
                                                .font_family(crate::theme::SHORTCUT_FONT)
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(current_shortcut),
                                        )
                                    })
                                    .child(
                                        Icon::new(LucideIconName::ChevronDown)
                                            .size(ui_px(13.))
                                            .text_color(muted),
                                    ),
                            ),
                    ),
            )
            .content(move |_, window, pop_cx| {
                let muted = pop_cx.theme().muted_foreground;
                let fg = pop_cx.theme().foreground;
                let primary = pop_cx.theme().primary;
                let hover = floating_palette(pop_cx.theme().is_dark()).row_hover;
                let app = view.read(pop_cx);
                let active = app.spaces.active;
                let items = app.spaces.items.clone();
                let general = is_general_chat_dir(&app.working_dir);
                let movable = !app.active_thread_ref().is_some_and(|t| t.is_assistant_bot)
                    && (!general || app.active_thread_ref().is_some_and(|t| !t.is_running()));
                let (name, icon, rules) = (app.space_name.clone(), app.space_icon.clone(), app.space_rules.clone());
                let project = app.working_dir.to_string_lossy().into_owned();

                let space_selected = resolved_space_icon_key(
                    &icon.read(pop_cx).value(),
                    &app.spaces.current().name,
                )
                .unwrap_or("")
                .to_owned();
                let space_picker = h_flex().flex_wrap().gap_1p5().children(
                    SPACE_ICONS.iter().enumerate().map(|(i, def)| {
                        let key = def.key;
                        let update = view.clone();
                        let field = icon.clone();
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
                            .on_click(move |_, w, cx| {
                                update.update(cx, |a, cx| {
                                    let value = format!(":{key}");
                                    field.update(cx, |i, cx| i.set_value(value.clone(), w, cx));
                                    a.spaces.current_mut().icon = value;
                                    a.save_workspace_snapshot();
                                    cx.notify();
                                });
                            })
                    }),
                );

                let project_selected = app.spaces.project_icons.get(&project).cloned().unwrap_or_default();
                let project_picker = h_flex().flex_wrap().gap_1p5().children(
                    ICONS.iter().enumerate().map(|(i, (key, glyph))| {
                        let key = *key;
                        let update = view.clone();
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
                            .on_click(move |_, _, cx| {
                                update.update(cx, |a, cx| {
                                    if a.spaces.project_icons.get(&path).is_some_and(|value| value == key) {
                                        a.spaces.project_icons.remove(&path);
                                    } else {
                                        a.spaces.project_icons.insert(path.clone(), key.into());
                                    }
                                    a.save_workspace_snapshot();
                                    cx.notify();
                                });
                            })
                    }),
                );

                let missing_templates: Vec<(&'static str, &'static str, &'static str)> = QUICK_SPACE_TEMPLATES
                    .iter()
                    .copied()
                    .filter(|(_, en, es)| {
                        !items.iter().any(|s| {
                            s.name.eq_ignore_ascii_case(en) || s.name.eq_ignore_ascii_case(es)
                        })
                    })
                    .collect();

                let create = view.clone();
                let save = view.clone();
                v_flex()
                    .id("spaces-scroll")
                    .w(clamped_popover_w(348., window))
                    .max_h(clamped_popover_max_h(560., window))
                    .overflow_y_scroll()
                    .p_2()
                    .gap_2()
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(menu_section_header(label, muted))
                            .child(
                                Button::new("add-space")
                                    .small()
                                    .ghost()
                                    .icon(LucideIconName::Plus)
                                    .label(crate::i18n::tr(lang, "New space", "Nuevo espacio"))
                                    .on_click(pop_cx.listener(move |pop, _, w, cx| {
                                        create.update(cx, |a, cx| {
                                            let name = format!(
                                                "{} {}",
                                                crate::i18n::tr(lang, "Space", "Espacio"),
                                                a.spaces.items.len() + 1
                                            );
                                            let id = a.spaces.create(name);
                                            if let Some(sp) = a.spaces.items.iter_mut().find(|s| s.id == id) {
                                                sp.icon = ":rocket".into();
                                            }
                                            a.change_space(id, false, w, cx);
                                        });
                                        pop.dismiss(w, cx);
                                    })),
                            ),
                    )
                    .children(items.into_iter().enumerate().map(|(ix, item)| {
                        let id = item.id;
                        let is_active = active == id;
                        let select = view.clone();
                        let transfer = view.clone();
                        let shortcut = space_shortcut_label(ix);
                        let row_icon_color = if is_active { primary } else { muted };
                        h_flex()
                            .items_center()
                            .gap_1()
                            .w_full()
                            .child(
                                h_flex()
                                    .id(("switch-space", ix))
                                    .flex_1()
                                    .min_w_0()
                                    .px_2()
                                    .py_1p5()
                                    .gap_2()
                                    .items_center()
                                    .rounded(crate::theme::radius::control())
                                    .cursor_pointer()
                                    .when(is_active, |r| r.bg(primary.opacity(0.11)))
                                    .hover(move |s| s.bg(hover))
                                    .text_xs()
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .size(ui_px(24.))
                                            .rounded(ui_px(6.))
                                            .bg(if is_active {
                                                gpui::Background::from(primary.opacity(0.16))
                                            } else {
                                                gpui::Background::from(hover)
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(space_mark(&item.icon, &item.name, 14.5, row_icon_color)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .font_weight(if is_active {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(fg)
                                            .child(item.name),
                                    )
                                    .when_some(shortcut, |r, key| {
                                        r.child(
                                            div()
                                                .flex_shrink_0()
                                                .font_family(crate::theme::SHORTCUT_FONT)
                                                .text_size(ui_px(10.))
                                                .text_color(if is_active { primary } else { muted })
                                                .child(key),
                                        )
                                    })
                                    .when(is_active, |r| {
                                        r.child(Icon::new(LucideIconName::Check).xsmall().text_color(primary))
                                    })
                                    .on_click(pop_cx.listener(move |pop, _, w, cx| {
                                        select.update(cx, |a, cx| a.change_space(id, false, w, cx));
                                        pop.dismiss(w, cx);
                                    })),
                            )
                            .when(movable && !is_active, |r| {
                                r.child(
                                    Button::new(("move-space", ix))
                                        .xsmall()
                                        .ghost()
                                        .label(if general {
                                            crate::i18n::tr(lang, "Move chat", "Mover chat")
                                        } else {
                                            crate::i18n::tr(lang, "Move project", "Mover proyecto")
                                        })
                                        .on_click(pop_cx.listener(move |pop, _, w, cx| {
                                            transfer.update(cx, |a, cx| a.change_space(id, true, w, cx));
                                            pop.dismiss(w, cx);
                                        })),
                                )
                            })
                    }))
                    .when(!missing_templates.is_empty(), |v| {
                        v.child(
                            h_flex()
                                .flex_wrap()
                                .gap_1()
                                .pt_0p5()
                                .children(missing_templates.into_iter().enumerate().map(|(ix, (key, en, es))| {
                                    let quick_create = view.clone();
                                    let label = crate::i18n::tr(lang, en, es);
                                    let svg = space_icon_svg(key).unwrap_or(SPACE_GENERAL_DUOTONE_SVG);
                                    h_flex()
                                        .id(("quick-space-tpl", ix))
                                        .px_2()
                                        .py_1()
                                        .gap_1()
                                        .items_center()
                                        .rounded_full()
                                        .border_1()
                                        .border_color(muted.opacity(0.22))
                                        .cursor_pointer()
                                        .text_size(ui_px(11.))
                                        .text_color(muted)
                                        .hover(move |s| s.bg(hover).border_color(primary).text_color(fg))
                                        .child(Icon::empty().data(svg).size(ui_px(13.)).text_color(primary))
                                        .child(format!("+ {label}"))
                                        .on_click(pop_cx.listener(move |pop, _, w, cx| {
                                            quick_create.update(cx, |a, cx| {
                                                let id = a.spaces.create(label.to_string());
                                                if let Some(sp) = a.spaces.items.iter_mut().find(|s| s.id == id) {
                                                    sp.icon = format!(":{key}");
                                                }
                                                a.change_space(id, false, w, cx);
                                            });
                                            pop.dismiss(w, cx);
                                        }))
                                })),
                        )
                    })
                    .child(menu_section_header(
                        crate::i18n::tr(lang, "Current space", "Espacio actual"),
                        muted,
                    ))
                    .child(space_picker)
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().w(ui_px(90.)).child(Input::new(&icon).small()))
                            .child(div().flex_1().child(Input::new(&name).small())),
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
                    .child(div().w_full().h(ui_px(82.)).child(Textarea::new(&rules).w_full().h_full()))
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
                                    "Tema y reglas se guardan aquí. Asistentes globales."
                                )
                            )),
                    )
                    .child(
                        h_flex()
                            .justify_end()
                            .items_center()
                            .child(
                                Button::new("save-space")
                                    .small()
                                    .primary()
                                    .label(crate::i18n::tr(lang, "Save", "Guardar"))
                                    .on_click(pop_cx.listener(move |pop, _, w, cx| {
                                        save.update(cx, |a, cx| a.save_space_fields(w, cx));
                                        pop.dismiss(w, cx);
                                    })),
                            ),
                    )
            })
    }
}
