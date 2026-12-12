//! Barra lateral izquierda con proyectos agrupados, hilos fijados y recientes.

use super::*;

pub(super) use crate::theme::controls::{
    ACTION_CENTER, ACTION_PAD, ACTION_SIZE, BODY_INSET, ICON_GAP, ICON_PAD, NAV_ICON, ROW_H,
};
use crate::theme::controls::{
    HEADER_CTRL_SIZE as HEADER_SIZE, HEADER_HEIGHT, HEADER_INSET, PILL_H, ROW_GAP, inset, label_gap,
};

pub(super) fn sidebar_action(id: impl Into<gpui::ElementId>) -> Button {
    Button::new(id).xsmall().size(px(ACTION_SIZE)).px_0()
}

fn assistant_action(id: &'static str, icon: LucideIconName, tooltip: &'static str) -> Button {
    Button::new(id)
        .xsmall()
        .ghost()
        .size(px(22.))
        .px_0()
        .rounded(px(999.))
        .icon(icon)
        .tooltip(tooltip)
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_sidebar(
        &self,
        left_traffic_inset: bool,
        is_fullscreen: bool,
        is_overlay: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;

        let pinned_threads: Vec<&ChatThread> = self
            .threads
            .iter()
            .filter(|t| t.pinned && !t.archived && !t.is_trashed() && !t.is_assistant_bot)
            .collect();
        let cur_folder_expanded = !is_general_chat_dir(&self.working_dir)
            && !self.collapsed_folders.contains(&self.working_dir);
        // Avoid duplicating threads already shown under the currently expanded project folder
        // and keep the single personal assistant chat exclusively in the top-left assistant card.
        let recent_threads: Vec<&ChatThread> = self
            .threads
            .iter()
            .filter(|t| {
                !t.is_assistant_bot
                    && !t.archived
                    && !t.is_trashed()
                    && !t.pinned
                    && !(cur_folder_expanded && t.working_dir == self.working_dir)
            })
            .collect();
        let archived_threads: Vec<&ChatThread> = self
            .threads
            .iter()
            .filter(|t| t.archived && !t.is_trashed() && !t.is_assistant_bot)
            .collect();
        let archived_count = archived_threads.len();
        let starred_count: usize = self
            .threads
            .iter()
            .filter(|t| !t.is_trashed())
            .flat_map(|t| t.turns.iter())
            .filter(|tu| !tu.is_user && tu.starred)
            .count()
            + self.favorite_images.len();
        let todo_pending_count = self.todos.iter().filter(|i| !i.completed).count();
        let trash_count = self.threads.iter().filter(|t| t.is_trashed()).count()
            + self.trashed_projects.len();

        let mut project_folders: Vec<PathBuf> = Vec::new();
        for p in &self.open_projects {
            if !is_general_chat_dir(p) && !project_folders.contains(p) {
                project_folders.push(p.clone());
            }
        }
        if !is_general_chat_dir(&self.working_dir) && !project_folders.contains(&self.working_dir) {
            project_folders.push(self.working_dir.clone());
        }
        for t in &self.threads {
            if !t.is_assistant_bot
                && !t.archived
                && !t.is_trashed()
                && !is_general_chat_dir(&t.working_dir)
                && !project_folders.contains(&t.working_dir)
            {
                project_folders.push(t.working_dir.clone());
            }
        }
        let can_close_project = project_folders.len() > 1;

        let pal = crate::theme::current_palette();
        let row_hover_bg = pal.row_hover;
        let sidebar_card_bg = pal.glass_sidebar_bg();
        let sidebar_card_border = pal.glass_panel_border();
        let new_chat_pill_bg = pal.pill_bg;
        let new_chat_pill_hover = pal.pill_active_bg;

        let lang = self.ui_language;
        let new_chat_shortcut = if cfg!(target_os = "macos") { "⌘N" } else { "Ctrl+N" };
        let search_shortcut = if cfg!(target_os = "macos") { "⌘F" } else { "Ctrl+F" };

        let native_glass = !is_overlay
            && !is_fullscreen
            && self.window_active
            && pal.glass
            && !pal.high_contrast
            && crate::macos_glass::has_native_glass_view();
        let solid_fallback = (is_fullscreen && !cfg!(target_os = "windows"))
            || (!self.window_active && !cfg!(target_os = "windows"));
        let simulated_glass =
            !is_overlay && !native_glass && !solid_fallback && pal.glass && !pal.high_contrast;
        let effective_bg: gpui::Background = if is_overlay {
            pal.glass_surface(pal.popover, 0.94).into()
        } else if solid_fallback {
            pal.card.into()
        } else {
            sidebar_card_bg
        };
        let effective_border = if is_overlay || solid_fallback {
            pal.glass_border()
        } else {
            sidebar_card_border
        };
        let panel_radius = crate::theme::radius::panel();
        let top_sheen_color = if is_dark {
            rgba(0xffffff3a)
        } else {
            rgba(0xffffffd4)
        };
        v_flex()
            .relative()
            .size_full()
            .rounded(panel_radius)
            .when(!cfg!(target_os = "windows"), |card| card.rounded_smoothing_ios())
            .bg(effective_bg)
            .when(!native_glass, |card| {
                card.border_1().border_color(effective_border)
            })
            .when(is_overlay, |card| {
                card.shadow(floating_card_shadow(is_dark, true))
            })
            .overflow_hidden()
            .when(simulated_glass, |card| {
                // Subtle top specular bevel highlight for frosted floating cards.
                card.child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(16.))
                        .right(px(16.))
                        .h(px(1.))
                        .bg(top_sheen_color),
                )
            })
            .child(
                // Top utility row inside the floating card: in windowed macOS, traffic lights
                // sit at x=20..72 inside this 36px row; in fullscreen / no-left-lights, place
                // the Cockpit brand right here so it aligns dead-even with search, collapse,
                // and the chat header (eliminating the empty top strip).
                h_flex()
                    .id("sidebar-window-header")
                    .w_full()
                    .h(px(HEADER_HEIGHT))
                    .flex_shrink_0()
                    .pl(if left_traffic_inset { px(76.) } else { px(ACTION_CENTER - NAV_ICON / 2.) })
                    .pr(px(HEADER_INSET))
                    .gap_1p5()
                    .items_center()
                    .justify_between()
                    .when(!left_traffic_inset && !self.sidebar_menu_open, |row| {
                        row.child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(ICON_GAP))
                                .window_control_area(gpui::WindowControlArea::Drag)
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .size(px(NAV_ICON))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Icon::empty()
                                                .data(COCKPIT_LOGO_SVG)
                                                .size(px(NAV_ICON))
                                                .flex_shrink_0()
                                                .text_color(cx.theme().foreground),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(cx.theme().foreground)
                                        .child("Cockpit"),
                                ),
                        )
                    })
                    .child(
                        // Draggable strip inside top row so window movement and double-click zoom work cleanly.
                        div()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .window_control_area(gpui::WindowControlArea::Drag)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &gpui::MouseDownEvent, window, _| {
                                    if ev.click_count >= 2 {
                                        this.titlebar_drag_armed = false;
                                        if cfg!(target_os = "macos") {
                                            window.titlebar_double_click();
                                        } else {
                                            window.zoom_window();
                                        }
                                    } else {
                                        this.titlebar_drag_armed = true;
                                    }
                                }),
                            )
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, _, _| {
                                    this.titlebar_drag_armed = false;
                                }),
                            )
                            .on_mouse_up_out(
                                MouseButton::Left,
                                cx.listener(|this, _, _, _| {
                                    this.titlebar_drag_armed = false;
                                }),
                            )
                            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, window, _| {
                                if this.titlebar_drag_armed {
                                    this.titlebar_drag_armed = false;
                                    if ev.pressed_button == Some(MouseButton::Left) {
                                        window.start_window_move();
                                    }
                                }
                            })),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .when(self.sidebar_menu_open, |row| {
                                row.child(
                                    Button::new("sidebar-menu-close-btn")
                                        .xsmall().size(px(HEADER_SIZE)).px_0()
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::tr(lang, "Close menu (Esc)", "Cerrar menú (Esc)"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.sidebar_menu_open = false;
                                            cx.notify();
                                        })),
                                )
                            })
                            .when(!self.sidebar_menu_open, |row| {
                                row.child(
                                    Button::new("sidebar-search-btn")
                                        .xsmall().size(px(HEADER_SIZE)).px_0()
                                        .ghost()
                                        .icon(LucideIconName::Search)
                                        .tooltip(format!(
                                            "{} ({search_shortcut})",
                                            crate::i18n::tr(lang, "Search chats", "Buscar chats")
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.active_modal = Some(ActiveModal::QuickSearch);
                                            this.quick_search_input.update(cx, |s, cx| {
                                                s.focus(window, cx);
                                            });
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                Button::new("sidebar-collapse-btn")
                                    .xsmall().size(px(HEADER_SIZE)).px_0()
                                    .ghost()
                                    .tooltip(crate::i18n::tr(lang, "Hide chats sidebar", "Ocultar panel de chats"))
                                    .child(
                                        Icon::empty()
                                            .data(PANEL_LEFT_OPEN_SVG)
                                            .size(px(NAV_ICON))
                                            .text_color(muted),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sidebar_menu_open = false;
                                        this.sidebar_open = false;
                                        this.sidebar_auto_collapsed = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .when(self.sidebar_menu_open, |sb| {
                // Cuando se abre el menú de cuenta/ajustes, ocupa directamente la barra lateral existente
                // y oculta el pie de perfil inferior para no duplicar nombre, correo ni foto.
                sb.child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .child(self.render_sidebar_menu_panel(is_fullscreen, cx))
                        .with_spring(
                            ("sidebar-menu-in", self.sidebar_menu_anim_seq),
                            gpui::SpringAnimation::new(snappy_ui_spring()).to(1.0_f32).from(0.0_f32),
                            |el, t| {
                                let k = t.clamp(0.0, 1.0);
                                el.opacity(k).mt(px(14.0 * (1.0 - k)))
                            },
                        ),
                )
            })
            .when(!self.sidebar_menu_open, |sb| {
                sb.when(left_traffic_inset, |sb| {
                    sb.child(
                        // Brand row below traffic lights (unified 22px icon rail centered at x=34px with Assistant, New chat & To-Do).
                        h_flex()
                            .id("sidebar-brand-row")
                            .w_full()
                            .flex_shrink_0()
                            .px(px(23.))
                            .pt_1()
                            .pb_3()
                            .items_center()
                            .gap_2()
                            .window_control_area(gpui::WindowControlArea::Drag)
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(px(22.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::empty()
                                            .data(COCKPIT_LOGO_SVG)
                                            .size(px(24.))
                                            .flex_shrink_0()
                                            .text_color(cx.theme().foreground),
                                    ),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(18.5))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(cx.theme().foreground)
                                    .child("Cockpit"),
                            ),
                    )
                })
                .when(!left_traffic_inset, |sb| {
                    sb.child(div().h(px(6.)).flex_shrink_0())
                })
                .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child({
                        let bot_name = self.assistant_bot.display_name().to_string();
                        let bot_emoji = self.assistant_bot.display_emoji().to_string();
                        let bot_tagline = self.assistant_bot.role_tagline.trim().to_string();
                        let bot_accent = if self.theme_monochrome_accent { cx.theme().muted_foreground } else { gpui::rgb_to_hsla(rgb(self.assistant_bot.accent_rgb_u32())) };
                        let has_pet = self.assistant_bot.pet_id.is_some();
                        let bot_state = desktop_pet::state(self.threads.iter().find(|thread| thread.is_assistant_bot), !self.pending_approvals.is_empty());
                        let bot_active = self
                            .active_thread_ref()
                            .is_some_and(|t| t.is_assistant_bot);
                        let bot_grp: gpui::SharedString = "sb-personal-bot-row".into();
                        h_flex()
                            .w_full()
                            .px(px(BODY_INSET))
                            .pb_2()
                            .items_center()
                            .child(
                                h_flex()
                                    .id("sidebar-personal-bot-btn")
                                    .aria_label(bot_name.clone())
                                    .group(bot_grp.clone())
                                    .relative()
                                    .w_full()
                                    .flex_1()
                                    .h(px(44.))
                                    .pl(px(inset(28.) - 1.))
                                    .pr(px(ACTION_PAD - 2.))
                                    .rounded_full()
                                    .bg(if bot_active { pal.row_active } else { new_chat_pill_bg })
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .when(has_pet, |d| d
                                        .border_color(bot_accent.opacity(if bot_active { 1. } else { 0.65 })))
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .cursor_pointer()
                                    .when(!bot_active, |d| d.hover(move |s| {
                                        let s = s.bg(new_chat_pill_hover);
                                        if has_pet { s.border_color(bot_accent) } else { s }
                                    }))
                                    .tooltip({
                                        let tip = if bot_tagline.is_empty() {
                                            format!(
                                                "{bot_name} · {}",
                                                crate::i18n::tr(
                                                    lang,
                                                    "Editable personal assistant",
                                                    "Asistente personal editable",
                                                )
                                            )
                                        } else {
                                            format!("{bot_name} · {bot_tagline}")
                                        };
                                        move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx)
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_or_create_personal_bot_chat(window, cx);
                                    }))
                                    .child(
                                        h_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .items_center()
                                            .gap(px(label_gap(28.)))
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .size(px(28.))
                                                    .when(!has_pet, |d| d.rounded_full()
                                                        .bg(bot_accent.opacity(if is_dark { 0.24 } else { 0.16 })))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .text_size(px(16.))
                                                    .text_color(bot_accent)
                                                    .child(self.assistant_bot.pet_id.as_deref()
                                                        .and_then(|id| desktop_pet::button_head(id, self.theme_monochrome_accent, 28.))
                                                        .unwrap_or_else(|| desktop_pet::avatar(None, bot_emoji, bot_state, self.theme_monochrome_accent, 28.))),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(px(14.))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(cx.theme().foreground)
                                                    .child(bot_name),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .flex_shrink_0()
                                            .items_center()
                                            .gap(px(2.))
                                            .child(
                                                assistant_action("sidebar-edit-personal-bot", LucideIconName::Pencil,
                                                    crate::i18n::tr(lang, "Customize assistant", "Personalizar asistente"))
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        cx.stop_propagation();
                                                        this.open_assistant_bot_modal(window, cx);
                                                    })),
                                            )
                                            .child(
                                                assistant_action("sidebar-clear-personal-bot", LucideIconName::RefreshCw,
                                                    crate::i18n::tr(lang, "Reset chat (keep memory)", "Reiniciar chat (conservar memoria)"))
                                                    .on_click(cx.listener(|this, _, window, cx| {
                                                        cx.stop_propagation();
                                                        this.clear_personal_bot_chat(window, cx);
                                                    })),
                                            )
                                            .when(has_pet && self.assistant_bot.enabled, |actions| {
                                                actions.child(
                                                    assistant_action("sidebar-desktop-personal-bot", LucideIconName::Monitor,
                                                        crate::i18n::tr(lang, "Show on desktop", "Mostrar en el escritorio"))
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            cx.stop_propagation();
                                                            this.show_saved_pet(window, cx);
                                                        })),
                                                )
                                            }),
                                    ),
                            )
                    })
                    .child(
                        // Gemini-style pill "New chat" CTA button (exact same width as Personal Assistant pill)
                        h_flex()
                            .w_full()
                            .px(px(BODY_INSET))
                            .pb_1p5()
                            .items_center()
                            .child(
                                h_flex()
                                    .id("new-chat-btn")
                                    .w_full()
                                    .flex_1()
                                    .h(px(PILL_H))
                                    .pl(px(ICON_PAD - 1.)).pr_3()
                                    .rounded_full()
                                    .bg(new_chat_pill_bg)
                                    .border_1()
                                    .border_color(pal.hairline)
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(new_chat_pill_hover))
                                    .on_click(cx.listener(|this, _, window, cx| this.new_chat(window, cx)))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap(px(ICON_GAP))
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .size(px(NAV_ICON))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        Icon::new(LucideIconName::Plus)
                                                            .size(px(NAV_ICON))
                                                            .text_color(cx.theme().foreground),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(cx.theme().foreground)
                                                    .child(crate::i18n::tr(lang, "New chat", "Chat nuevo")),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .text_color(muted)
                                            .child(new_chat_shortcut),
                                    ),
                            ),
                    )
                    .child({
                        // To-Do row placed directly below New chat pill on the unified 22px grid.
                        let fg_now = cx.theme().foreground;
                        let count_col = gpui::Hsla { alpha: 0.65, ..muted };
                        h_flex()
                            .w_full()
                            .px(px(BODY_INSET))
                            .pb_1p5()
                            .items_center()
                            .child(
                                h_flex()
                                    .id("sidebar-todo-list-row")
                                    .w_full()
                                    .flex_1()
                                    .h(px(ROW_H))
                                    .pl(px(ICON_PAD))
                                    .pr_3()
                                    .rounded_full()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover_bg))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.todo_link_picker_for = None;
                                        this.todo_selected_chat = None;
                                        this.modal_standalone = true;
                                        this.active_modal = Some(ActiveModal::TodoList);
                                        this.todo_title_input.update(cx, |s, cx| {
                                            s.focus(window, cx);
                                        });
                                        cx.notify();
                                    }))
                                    .child(
                                        h_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .items_center()
                                            .gap(px(ICON_GAP))
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .size(px(NAV_ICON))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child({
                                                        let theme_pal = crate::theme::current_palette();
                                                        let todo_active = self.active_modal == Some(ActiveModal::TodoList)
                                                            || todo_pending_count > 0;
                                                        let todo_col = crate::duotone_icons::theme_icon_color(
                                                            &theme_pal,
                                                            crate::duotone_icons::IconRole::Todo,
                                                            todo_active,
                                                            fg_now,
                                                            muted,
                                                        );
                                                        Icon::empty()
                                                            .data(if todo_active {
                                                                todo_trash_modals::TODO_CHECK_FILLED_ICON_SVG
                                                            } else {
                                                                todo_trash_modals::TODO_CHECK_ICON_SVG
                                                            })
                                                            .size(px(NAV_ICON))
                                                            .flex_shrink_0()
                                                            .text_color(todo_col)
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(fg_now)
                                                    .child(crate::i18n::tr(lang, "To-Do", "Tareas")),
                                            ),
                                    )
                                    .when(todo_pending_count > 0, |row| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(px(10.))
                                                .text_color(count_col)
                                                .child(format!("{todo_pending_count}")),
                                        )
                                    }),
                            )
                    })
                    .child({
                        let section_label_col = muted;
                        let has_pinned = !pinned_threads.is_empty();
                        let show_projects = true;
                        let err_col = gpui::rgb_to_hsla(pal.err);
                        let warn_col = gpui::rgb_to_hsla(pal.warn);
                        let ok_col = gpui::rgb_to_hsla(pal.ok);
                        let fg_col = cx.theme().foreground;
                        let has_pending_approval = !self.pending_approvals.is_empty();

                        // Attention Inbox: solo chats que requieren acción real (Error, Permiso/Autorización o Listo).
                        // Nunca muestra chats "En curso" ni "en cola" para evitar ruido arriba.
                        let mut attention_items: Vec<(u8, ThreadId, String, String, gpui::Hsla)> = Vec::new();
                        for th in &self.threads {
                            if th.archived || th.is_trashed() {
                                continue;
                            }
                            let last_ai = th.turns.iter().rev().find(|t| !t.is_user);
                            let dismissed_cur = th.attention_dismissed_turns == Some(th.turns.len());
                            let is_err = !dismissed_cur
                                && last_ai.is_some_and(|t| {
                                    t.status == AgentStatus::Error || t.error_text.is_some()
                                });
                            let running = th.is_running();
                            let title = sidebar_rows::clean_sidebar_thread_title(&th.title, &th.working_dir);
                            if !running && is_err {
                                attention_items.push((
                                    0,
                                    th.id,
                                    title,
                                    crate::i18n::tr(lang, "Error", "Error").into(),
                                    err_col,
                                ));
                            } else if let Some(ref attn) = th.needs_attention {
                                let lower_attn = attn.to_ascii_lowercase();
                                let needs_auth = lower_attn.contains("permis")
                                    || lower_attn.contains("aprob")
                                    || lower_attn.contains("autoriz");
                                let (prio, tag, dot) = if needs_auth {
                                    (1, crate::i18n::tr(lang, "Approve", "Permiso").into(), warn_col)
                                } else {
                                    (2, crate::i18n::tr(lang, "Ready", "Listo").into(), ok_col)
                                };
                                attention_items.push((prio, th.id, title, tag, dot));
                            }
                        }
                        attention_items.sort_by_key(|x| x.0);
                        let attention_total = attention_items.len() + usize::from(has_pending_approval);
                        let show_attention = attention_total > 0;
                        let soft_pill = |c: gpui::Hsla| gpui::Hsla { alpha: if is_dark { 0.14 } else { 0.12 }, ..c };

                        div()
                            .id("threads-scroll-list")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(BODY_INSET))
                            .py_1()
                            .child(
                                v_flex()
                                    .gap(px(12.))
                                    // Section 0: Attention Inbox (misma estética limpia sin caja pesada que Fijados/Proyectos/Recientes)
                                    .when(show_attention, |col| {
                                        col.child(
                                            v_flex()
                                                .gap(px(ROW_GAP))
                                                .pb(px(4.))
                                                .border_b_1()
                                                .border_color(pal.hairline)
                                                .child(
                                                    h_flex()
                                                        .px_3()
                                                        .pb(px(1.))
                                                        .items_center()
                                                        .justify_between()
                                                        .child(
                                                            div()
                                                                .text_size(px(10.5))
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(section_label_col)
                                                                .child(format!(
                                                                    "{} ({attention_total})",
                                                                    crate::i18n::tr(lang, "Attention", "Atención")
                                                                )),
                                                        )
                                                        .child(
                                                            h_flex()
                                                                .items_center()
                                                                .gap_1()
                                                                .child(
                                                                    Button::new("sidebar-dismiss-all-attn")
                                                                        .xsmall()
                                                                        .ghost()
                                                                        .label(crate::i18n::tr(lang, "Clear", "Limpiar"))
                                                                        .tooltip(crate::i18n::tr(
                                                                            lang,
                                                                            "Dismiss all attention items",
                                                                            "Descartar todos los avisos de atención",
                                                                        ))
                                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                                            this.dismiss_all_attention(cx);
                                                                        })),
                                                                )
                                                                .child(
                                                                    Button::new("sidebar-open-triage")
                                                                        .xsmall()
                                                                        .ghost()
                                                                        .label(crate::i18n::tr(lang, "All", "Ver"))
                                                                        .tooltip(crate::i18n::tr(
                                                                            lang,
                                                                            "Open Triage Inbox",
                                                                            "Abrir Bandeja Triage",
                                                                        ))
                                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                                            this.active_modal = Some(ActiveModal::TriageInbox);
                                                                            cx.notify();
                                                                        })),
                                                                ),
                                                        ),
                                                )
                                                .when(has_pending_approval, |box_v| {
                                                    let n_appr = self.pending_approvals.len();
                                                    box_v.child(
                                                        h_flex()
                                                            .id("attn-pending-approval-row")
                                                            .h(px(ROW_H))
                                                            .px_3()
                                                            .rounded_full()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_1p5()
                                                            .cursor_pointer()
                                                            .hover(move |s| s.bg(row_hover_bg))
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                this.active_modal = None;
                                                                cx.notify();
                                                            }))
                                                            .child(
                                                                h_flex()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .items_center()
                                                                    .gap_2()
                                                                    .child(div().size(px(6.)).rounded_full().flex_shrink_0().bg(warn_col))
                                                                    .child(
                                                                        div()
                                                                            .flex_1()
                                                                            .min_w_0()
                                                                            .truncate()
                                                                            .text_size(px(12.))
                                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                                            .text_color(fg_col)
                                                                            .child(format!(
                                                                                "{} ({n_appr})",
                                                                                crate::i18n::tr(
                                                                                    lang,
                                                                                    "Pending approval",
                                                                                    "Aprobación pendiente"
                                                                                )
                                                                            )),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_shrink_0()
                                                                    .px(px(6.))
                                                                    .py(px(1.))
                                                                    .rounded_full()
                                                                    .bg(soft_pill(warn_col))
                                                                    .text_size(px(9.5))
                                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                                    .text_color(warn_col)
                                                                    .child(crate::i18n::tr(lang, "Approve", "Permiso")),
                                                            ),
                                                    )
                                                })
                                                .children(attention_items.into_iter().take(5).enumerate().map(
                                                    |(a_ix, (_prio, tid, title, tag, dot_col))| {
                                                        h_flex()
                                                            .id(("attn-inbox-row", a_ix))
                                                            .h(px(ROW_H))
                                                            .pl_3().pr(px(ACTION_PAD))
                                                            .rounded_full()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_1p5()
                                                            .cursor_pointer()
                                                            .hover(move |s| s.bg(row_hover_bg))
                                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                                this.switch_to_thread(tid, window, cx);
                                                            }))
                                                            .child(
                                                                h_flex()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .items_center()
                                                                    .gap_2()
                                                                    .child(div().size(px(6.)).rounded_full().flex_shrink_0().bg(dot_col))
                                                                    .child(
                                                                        div()
                                                                            .flex_1()
                                                                            .min_w_0()
                                                                            .truncate()
                                                                            .text_size(px(12.))
                                                                            .text_color(gpui::Hsla { alpha: 0.90, ..fg_col })
                                                                            .child(title),
                                                                    ),
                                                            )
                                                            .child(
                                                                h_flex()
                                                                    .flex_shrink_0()
                                                                    .items_center()
                                                                    .gap_1()
                                                                    .child(
                                                                        div()
                                                                            .flex_shrink_0()
                                                                            .px(px(6.))
                                                                            .py(px(1.))
                                                                            .rounded_full()
                                                                            .bg(soft_pill(dot_col))
                                                                            .text_size(px(9.5))
                                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                                            .text_color(dot_col)
                                                                            .child(tag),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .id(("attn-dismiss-btn", a_ix))
                                                                            .size(px(ACTION_SIZE))
                                                                            .rounded_full()
                                                                            .flex()
                                                                            .items_center()
                                                                            .justify_center()
                                                                            .text_size(px(11.))
                                                                            .text_color(section_label_col)
                                                                            .hover(move |s| s.bg(row_hover_bg).text_color(fg_col))
                                                                            .cursor_pointer()
                                                                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                                                cx.stop_propagation();
                                                                                this.dismiss_attention_thread(tid, cx);
                                                                            }))
                                                                            .child("×"),
                                                                    ),
                                                            )
                                                    },
                                                )),
                                        )
                                    })
                                    // Section 1: Fijados (sencillo)
                                    .when(has_pinned, |col| {
                                        col.child(
                                            v_flex()
                                                .gap(px(ROW_GAP))
                                                .child(
                                                    div()
                                                        .id("pinned-section-header-drop")
                                                        .px_3()
                                                        .py(px(2.))
                                                        .rounded_full()
                                                        .text_size(px(10.5))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(section_label_col)
                                                        .drag_over::<DraggedThread>(|style, _, _, cx| {
                                                            style
                                                                .bg(cx.theme().primary.opacity(0.16))
                                                                .border_1()
                                                                .border_color(cx.theme().primary)
                                                        })
                                                        .on_drop(cx.listener(|this, dragged: &DraggedThread, _, cx| {
                                                            cx.stop_propagation();
                                                            if let Some(pos) = this.threads.iter().position(|t| t.id == dragged.thread_id) {
                                                                if !this.threads[pos].is_assistant_bot && !this.threads[pos].is_trashed() {
                                                                    this.threads[pos].pinned = true;
                                                                    this.threads[pos].archived = false;
                                                                    let th = this.threads.remove(pos);
                                                                    this.threads.insert(0, th);
                                                                    this.save_workspace_snapshot();
                                                                    cx.notify();
                                                                }
                                                            }
                                                        }))
                                                        .child(crate::i18n::tr(lang, "Pinned", "Fijados")),
                                                )
                                                .children(pinned_threads.into_iter().map(|t| {
                                                    self.render_sidebar_thread_row(t, 0, is_dark, cx)
                                                })),
                                        )
                                    })
                                    // Section 2: Proyectos organizados por secciones editables (estilo ChatGPT / Slack)
                                    .when(show_projects, |col| {
                                        let mut assigned_paths: HashSet<String> = HashSet::new();
                                        let mut section_blocks: Vec<(usize, Vec<(usize, PathBuf)>)> = Vec::new();
                                        for (s_ix, sec) in self.project_sections.iter().enumerate() {
                                            let mut matched = Vec::new();
                                            for p_key in &sec.projects {
                                                if let Some((f_ix, folder)) = project_folders
                                                    .iter()
                                                    .enumerate()
                                                    .find(|(_, f)| f.display().to_string() == *p_key)
                                                    && assigned_paths.insert(p_key.clone())
                                                {
                                                    matched.push((f_ix, folder.clone()));
                                                }
                                            }
                                            matched.sort_by_key(|(_, folder)| {
                                                std::cmp::Reverse(self.pinned_projects.contains(folder))
                                            });
                                            section_blocks.push((s_ix, matched));
                                        }
                                        let mut pinned_unassigned: Vec<(usize, PathBuf)> = Vec::new();
                                        let mut unassigned_folders: Vec<(usize, PathBuf)> = Vec::new();
                                        for (f_ix, folder) in project_folders.iter().enumerate() {
                                            if !assigned_paths.contains(&folder.display().to_string()) {
                                                if self.pinned_projects.contains(folder) {
                                                    pinned_unassigned.push((f_ix, folder.clone()));
                                                } else {
                                                    unassigned_folders.push((f_ix, folder.clone()));
                                                }
                                            }
                                        }
                                        let pinned_unassigned_len = pinned_unassigned.len();
                                        let unassigned_len = unassigned_folders.len();
                                        let total_sections = self.project_sections.len();

                                        col.child(
                                            v_flex()
                                                .gap(px(2.))
                                                .child(
                                                    h_flex()
                                                        .id("projects-section-header-drop")
                                                        .pl(px(ICON_PAD + NAV_ICON + ICON_GAP))
                                                        .pr(px(ACTION_PAD))
                                                        .h(px(HEADER_SIZE))
                                                        .rounded_full()
                                                        .items_center()
                                                        .justify_between()
                                                        .drag_over::<DraggedProjectFolder>(|style, _, _, cx| {
                                                            style
                                                                .bg(cx.theme().primary.opacity(0.16))
                                                                .border_1()
                                                                .border_color(cx.theme().primary)
                                                        })
                                                        .on_drop(cx.listener(|this, dragged: &DraggedProjectFolder, _, cx| {
                                                            this.assign_project_to_section(&dragged.path, None, cx);
                                                        }))
                                                        .child(
                                                            div()
                                                                .text_size(px(10.5))
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(section_label_col)
                                                                .child(crate::i18n::tr(lang, "Projects", "Proyectos")),
                                                        )
                                                        .child(
                                                            h_flex()
                                                                .items_center()
                                                                .gap(px(1.))
                                                                .child(
                                                                    sidebar_action("projects-add-section")
                                                                        .ghost()
                                                                        .icon(LucideIconName::FolderPlus)
                                                                        .tooltip(crate::i18n::tr(
                                                                            lang,
                                                                            "New project section",
                                                                            "Nueva sección de proyectos",
                                                                        ))
                                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                                            this.start_new_section(window, cx);
                                                                        })),
                                                                )
                                                                .child(
                                                                    sidebar_action("projects-add-inline")
                                                                        .ghost()
                                                                        .icon(LucideIconName::Plus)
                                                                        .tooltip(crate::i18n::tr(lang, "Add project folder", "Agregar carpeta de proyecto"))
                                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                                            this.add_project_folder_dialog(window, cx);
                                                                        })),
                                                                ),
                                                        ),
                                                )
                                                .when(self.adding_section, |box_v| {
                                                    box_v.child(
                                                        h_flex()
                                                            .pl_1().pr(px(ACTION_PAD))
                                                            .py(px(2.))
                                                            .gap_1()
                                                            .items_center()
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .child(Input::new(&self.new_section_input).xsmall()),
                                                            )
                                                            .child(
                                                                sidebar_action("new-section-save")
                                                                    .ghost()
                                                                    .icon(LucideIconName::Check)
                                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                                        this.commit_new_section(cx);
                                                                    })),
                                                            )
                                                            .child(
                                                                sidebar_action("new-section-cancel")
                                                                    .ghost()
                                                                    .icon(LucideIconName::Close)
                                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                                        this.cancel_new_section(cx);
                                                                    })),
                                                            ),
                                                    )
                                                })
                                                .children(pinned_unassigned.into_iter().enumerate().map(|(p_ix, (f_ix, folder))| {
                                                    self.render_sidebar_project_folder(
                                                        f_ix,
                                                        folder,
                                                        None,
                                                        p_ix,
                                                        pinned_unassigned_len,
                                                        can_close_project,
                                                        is_dark,
                                                        row_hover_bg,
                                                        muted,
                                                        cx,
                                                    )
                                                }))
                                                .children(section_blocks.into_iter().map(|(s_ix, sec_folders)| {
                                                    self.render_sidebar_project_section(
                                                        s_ix,
                                                        total_sections,
                                                        &self.project_sections[s_ix],
                                                        sec_folders,
                                                        can_close_project,
                                                        is_dark,
                                                        row_hover_bg,
                                                        muted,
                                                        cx,
                                                    )
                                                }))
                                                .children(unassigned_folders.into_iter().enumerate().map(|(u_ix, (f_ix, folder))| {
                                                    self.render_sidebar_project_folder(
                                                        f_ix,
                                                        folder,
                                                        None,
                                                        u_ix,
                                                        unassigned_len,
                                                        can_close_project,
                                                        is_dark,
                                                        row_hover_bg,
                                                        muted,
                                                        cx,
                                                    )
                                                })),
                                        )
                                    })
                                    // Section 3: Recientes (también sirve como zona para soltar chats fuera de un proyecto)
                                    .when(!recent_threads.is_empty() || self.threads.iter().any(|t| !t.is_assistant_bot && !t.archived && !t.is_trashed()), |col| {
                                        const RECENT_VISIBLE_LIMIT: usize = 8;
                                        let total_recents = recent_threads.len();
                                        let recents_collapsed = self.recents_collapsed;
                                        let show_all_rec = self.show_all_recents;
                                        let hidden_recents = if show_all_rec {
                                            0
                                        } else {
                                            total_recents.saturating_sub(RECENT_VISIBLE_LIMIT)
                                        };
                                        let take_n = if show_all_rec {
                                            total_recents
                                        } else {
                                            RECENT_VISIBLE_LIMIT
                                        };
                                        col.child(
                                            v_flex()
                                                .id("recents-drop-zone")
                                                .gap(px(ROW_GAP))
                                                .rounded(crate::theme::radius::surface())
                                                .rounded_smoothing_ios()
                                                .drag_over::<DraggedThread>(|style, _, _, cx| {
                                                    style
                                                        .bg(cx.theme().primary.opacity(0.14))
                                                        .border_1()
                                                        .border_color(cx.theme().primary)
                                                })
                                                .on_drop(cx.listener(|this, dragged: &DraggedThread, _, cx| {
                                                    this.move_thread_to_dir(dragged.thread_id, general_chat_dir(), cx);
                                                }))
                                                .child(
                                                    h_flex()
                                                        .id("recents-section-toggle")
                                                        .h(px(HEADER_SIZE))
                                                        .px(px(ICON_PAD))
                                                        .rounded_full()
                                                        .items_center()
                                                        .gap(px(ICON_GAP))
                                                        .cursor_pointer()
                                                        .hover(move |s| s.bg(row_hover_bg))
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.recents_collapsed = !this.recents_collapsed;
                                                            cx.notify();
                                                        }))
                                                        .child(
                                                            Icon::new(if recents_collapsed {
                                                                LucideIconName::ChevronRight
                                                            } else {
                                                                LucideIconName::ChevronDown
                                                            })
                                                            .size(px(NAV_ICON))
                                                            .flex_shrink_0()
                                                            .text_color(section_label_col),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .truncate()
                                                                .text_size(px(10.5))
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(section_label_col)
                                                                .child(crate::i18n::tr(
                                                                    lang,
                                                                    "Recent · Drop here to detach",
                                                                    "Recientes · Suelta aquí para sacar de proyecto",
                                                                )),
                                                        ),
                                                )
                                                .when(!recents_collapsed, |list| {
                                                    list.child(
                                                        v_flex()
                                                            .gap(px(ROW_GAP))
                                                            .children(
                                                                recent_threads
                                                                    .into_iter()
                                                                    .take(take_n)
                                                                    .map(|t| self.render_sidebar_thread_row(t, 2, is_dark, cx)),
                                                            )
                                                            .when(total_recents > RECENT_VISIBLE_LIMIT, |inner| {
                                                                inner.child(
                                                                    div()
                                                                        .id("recents-show-more")
                                                                        .h(px(HEADER_SIZE))
                                                                        .flex()
                                                                        .items_center()
                                                                        .px_3()
                                                                        .rounded_full()
                                                                        .cursor_pointer()
                                                                        .text_size(px(10.5))
                                                                        .text_color(gpui::Hsla { alpha: 0.65, ..muted })
                                                                        .hover(move |s| s.bg(row_hover_bg))
                                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                                            this.show_all_recents = !this.show_all_recents;
                                                                            cx.notify();
                                                                        }))
                                                                        .child(if hidden_recents > 0 {
                                                                            format!(
                                                                                "{} ({total_recents})",
                                                                                crate::i18n::tr(lang, "Show all", "Ver todos")
                                                                            )
                                                                        } else {
                                                                            crate::i18n::tr(lang, "Show less", "Mostrar menos").to_string()
                                                                        }),
                                                                )
                                                            })
                                                            .with_spring(
                                                                "recents-list-reveal",
                                                                gpui::SpringAnimation::new(snappy_ui_spring()).to(1.0_f32).from(0.0_f32),
                                                                |el, t| {
                                                                    let k = t.clamp(0.0, 1.0);
                                                                    el.opacity(k).mt(px(-6.0 * (1.0 - k)))
                                                                },
                                                            ),
                                                    )
                                                }),
                                        )
                                    })
                                    // Section 4: Más / More (Archivados + Favoritos + Papelera)
                                    .child({
                                        let more_open = self.sidebar_more_open;
                                        let archived_open = self.sidebar_archived_open;
                                        let theme_pal = crate::theme::current_palette();
                                        let star_active = starred_count > 0 || self.active_modal == Some(ActiveModal::StarredOutputs);
                                        let trash_active = trash_count > 0 || self.active_modal == Some(ActiveModal::Trash);
                                        let star_accent = crate::duotone_icons::theme_icon_color(
                                            &theme_pal,
                                            crate::duotone_icons::IconRole::Star,
                                            star_active,
                                            fg_col,
                                            muted,
                                        );
                                        let inbox_accent = crate::duotone_icons::theme_icon_color(
                                            &theme_pal,
                                            crate::duotone_icons::IconRole::Inbox,
                                            archived_open,
                                            fg_col,
                                            muted,
                                        );
                                        let trash_accent = crate::duotone_icons::theme_icon_color(
                                            &theme_pal,
                                            crate::duotone_icons::IconRole::Trash,
                                            trash_active,
                                            fg_col,
                                            muted,
                                        );
                                        let row_fg = gpui::Hsla { alpha: 0.84, ..fg_col };
                                        let count_col = gpui::Hsla { alpha: 0.62, ..muted };
                                        v_flex()
                                            .gap(px(ROW_GAP))
                                            .child(
                                                h_flex()
                                                    .id("sidebar-more-toggle")
                                                    .h(px(HEADER_SIZE))
                                                    .px(px(ICON_PAD))
                                                    .rounded_full()
                                                    .items_center()
                                                    .gap(px(ICON_GAP))
                                                    .cursor_pointer()
                                                    .hover(move |s| s.bg(row_hover_bg))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.sidebar_more_open = !this.sidebar_more_open;
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        Icon::new(if more_open {
                                                            LucideIconName::ChevronDown
                                                        } else {
                                                            LucideIconName::ChevronRight
                                                        })
                                                        .size(px(NAV_ICON))
                                                        .flex_shrink_0()
                                                        .text_color(section_label_col),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_size(px(10.5))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(section_label_col)
                                                            .child(crate::i18n::tr(lang, "More", "Más")),
                                                    ),
                                            )
                                            .when(more_open, |col| {
                                                col.child(
                                                    v_flex()
                                                        .gap(px(ROW_GAP))
                                                        .child(
                                                            h_flex()
                                                                .id("sidebar-more-archived-row")
                                                                .h(px(ROW_H))
                                                                .pl(px(ICON_PAD)).pr(px(ACTION_CENTER - BODY_INSET - 5.))
                                                                .rounded_full()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap_2()
                                                                .cursor_pointer()
                                                                .hover(move |s| s.bg(row_hover_bg))
                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                    this.sidebar_archived_open = !this.sidebar_archived_open;
                                                                    cx.notify();
                                                                }))
                                                                .child(
                                                                    h_flex()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .items_center()
                                                                        .gap(px(ICON_GAP))
                                                                        .child(
                                                                            Icon::empty()
                                                                                .data(if archived_open {
                                                                                    sidebar_rows::ARCHIVE_FILLED_ICON_SVG
                                                                                } else {
                                                                                    sidebar_rows::ARCHIVE_ICON_SVG
                                                                                })
                                                                                .size(px(14.))
                                                                                .flex_shrink_0()
                                                                                .text_color(inbox_accent),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .flex_1()
                                                                                .min_w_0()
                                                                                .truncate()
                                                                                .text_size(px(12.))
                                                                                .text_color(row_fg)
                                                                                .child(crate::i18n::tr(lang, "Archived", "Archivados")),
                                                                        ),
                                                                )
                                                                .child(
                                                                    h_flex()
                                                                        .flex_shrink_0()
                                                                        .items_center()
                                                                        .gap_1()
                                                                        .when(archived_count > 0, |r| {
                                                                            r.child(
                                                                                div()
                                                                                    .text_size(px(10.))
                                                                                    .text_color(count_col)
                                                                                    .child(format!("{archived_count}")),
                                                                            )
                                                                        })
                                                                        .child(
                                                                            Icon::new(if archived_open {
                                                                                LucideIconName::ChevronDown
                                                                            } else {
                                                                                LucideIconName::ChevronRight
                                                                            })
                                                                            .size(px(10.))
                                                                            .text_color(count_col),
                                                                        ),
                                                                ),
                                                        )
                                                        .when(archived_open, |box_v| {
                                                            if archived_threads.is_empty() {
                                                                box_v.child(
                                                                    div()
                                                                        .pl(px(28.))
                                                                        .pr_3()
                                                                        .py(px(4.))
                                                                        .text_size(px(11.))
                                                                        .text_color(gpui::Hsla { alpha: 0.58, ..muted })
                                                                        .child(crate::i18n::tr(
                                                                            lang,
                                                                            "No archived chats",
                                                                            "Sin chats archivados",
                                                                        )),
                                                                )
                                                            } else {
                                                                box_v.child(
                                                                    v_flex()
                                                                        .pl(px(10.))
                                                                        .gap(px(ROW_GAP))
                                                                        .children(archived_threads.into_iter().map(|t| {
                                                                            self.render_sidebar_thread_row(t, 3, is_dark, cx)
                                                                        })),
                                                                )
                                                            }
                                                        })
                                                        .child(
                                                            h_flex()
                                                                .id("sidebar-more-starred-row")
                                                                .h(px(ROW_H))
                                                                .px(px(ICON_PAD))
                                                                .rounded_full()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap_2()
                                                                .cursor_pointer()
                                                                .hover(move |s| s.bg(row_hover_bg))
                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                    this.modal_standalone = true;
                                                                    this.active_modal = Some(ActiveModal::StarredOutputs);
                                                                    cx.notify();
                                                                }))
                                                                .child(
                                                                    h_flex()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .items_center()
                                                                        .gap(px(ICON_GAP))
                                                                        .child(
                                                                            Icon::empty()
                                                                                .data(if starred_count > 0 || self.active_modal == Some(ActiveModal::StarredOutputs) {
                                                                                    sidebar_rows::STAR_FILLED_ICON_SVG
                                                                                } else {
                                                                                    sidebar_rows::STAR_OUTLINE_ICON_SVG
                                                                                })
                                                                                .size(px(14.))
                                                                                .flex_shrink_0()
                                                                                .text_color(star_accent),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .flex_1()
                                                                                .min_w_0()
                                                                                .truncate()
                                                                                .text_size(px(12.))
                                                                                .text_color(row_fg)
                                                                                .child(crate::i18n::tr(lang, "Starred", "Favoritos")),
                                                                        ),
                                                                )
                                                                .when(starred_count > 0, |row| {
                                                                    row.child(
                                                                        div()
                                                                            .flex_shrink_0()
                                                                            .text_size(px(10.))
                                                                            .text_color(count_col)
                                                                            .child(format!("{starred_count}")),
                                                                    )
                                                                }),
                                                        )
                                                        .child(
                                                            h_flex()
                                                                .id("sidebar-more-trash-row")
                                                                .h(px(ROW_H))
                                                                .px(px(ICON_PAD))
                                                                .rounded_full()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap_2()
                                                                .cursor_pointer()
                                                                .hover(move |s| s.bg(row_hover_bg))
                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                    this.modal_standalone = true;
                                                                    this.active_modal = Some(ActiveModal::Trash);
                                                                    cx.notify();
                                                                }))
                                                                .child(
                                                                    h_flex()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .items_center()
                                                                        .gap(px(ICON_GAP))
                                                                        .child(
                                                                            Icon::empty()
                                                                                .data(if trash_count > 0 || self.active_modal == Some(ActiveModal::Trash) {
                                                                                    todo_trash_modals::TRASH_FILLED_ICON_SVG
                                                                                } else {
                                                                                    todo_trash_modals::TRASH_ICON_SVG
                                                                                })
                                                                                .size(px(14.))
                                                                                .flex_shrink_0()
                                                                                .text_color(trash_accent),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .flex_1()
                                                                                .min_w_0()
                                                                                .truncate()
                                                                                .text_size(px(12.))
                                                                                .text_color(row_fg)
                                                                                .child(crate::i18n::tr(lang, "Trash", "Papelera")),
                                                                        ),
                                                                )
                                                                .when(trash_count > 0, |row| {
                                                                    row.child(
                                                                        div()
                                                                            .flex_shrink_0()
                                                                            .text_size(px(10.))
                                                                            .text_color(count_col)
                                                                            .child(format!("{trash_count}")),
                                                                    )
                                                                }),
                                                        )
                                                        .with_spring(
                                                            "sidebar-more-reveal",
                                                            gpui::SpringAnimation::new(snappy_ui_spring()).to(1.0_f32).from(0.0_f32),
                                                            |el, t| {
                                                                let k = t.clamp(0.0, 1.0);
                                                                el.opacity(k).mt(px(-4.0 * (1.0 - k)))
                                                            },
                                                        ),
                                                )
                                            })
                                    }),
                            )
                    }),
            )
            .child(self.render_sidebar_footer(is_fullscreen, cx))
            })
    }

}
