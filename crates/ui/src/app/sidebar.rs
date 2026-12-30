//! Barra lateral izquierda con proyectos agrupados, hilos fijados y recientes.
// cockpit-size: Main sidebar view shares scroll handles, hover state, drag targets, and collapsible section renderers.

use crate::readability::ui_px;
use super::*;

pub(super) use crate::theme::controls::{
    ACTION_CENTER, ACTION_PAD, ACTION_SIZE, BODY_INSET, ICON_GAP, ICON_PAD, NAV_ICON, ROW_H,
};
use crate::theme::controls::{
    HEADER_CTRL_SIZE as HEADER_SIZE, HEADER_HEIGHT, HEADER_INSET, PILL_ACTION_PAD, PILL_ICON_PAD,
    PILL_GAP, ROW_GAP, sidebar_pill,
};

pub(super) fn sidebar_action(id: impl Into<gpui::ElementId>) -> Button {
    Button::new(id).xsmall().size(ui_px(ACTION_SIZE)).px_0()
}

impl AgentCockpitApp {
    fn drafts_shortcut(&self, compact: bool, cx: &Context<Self>) -> impl IntoElement {
        let count = self.draft_count();
        let label = crate::i18n::t("Drafts", "Borradores");
        let active = self.active_modal == Some(ActiveModal::Drafts);
        let accent = if count > 0 || active { cx.theme().primary } else { cx.theme().muted_foreground };
        let tip = format!("{label} ({count})");
        let side = crate::theme::controls::PILL_H;
        cockpit_button::keyboard_button(sidebar_pill(active).id("sidebar-drafts"), tip.clone())
            .cursor_pointer()
            .flex_shrink_0()
            .gap_1()
            .when(compact, |r| r.w(ui_px(if count == 0 { side } else { side + 24. })).justify_center())
            .when(!compact, |r| r.flex_1().pl(ui_px(PILL_ICON_PAD)).pr_3().gap(ui_px(ICON_GAP)))
            .when(compact && self.active_modal.is_none(), |r| r.tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.modal_standalone = true;
                this.active_modal = Some(ActiveModal::Drafts);
                cx.notify();
            }))
            .child(Icon::new(LucideIconName::Pencil).size(ui_px(NAV_ICON)).text_color(accent))
            .when(!compact, |r| r.child(div().flex_1().min_w_0().truncate().text_xs().child(label)))
            .when(count > 0, |r| r.child(div().text_size(ui_px(11.)).text_color(accent)
                .child(if count > 99 { "99+".to_owned() } else { count.to_string() })))
    }

    pub(in crate::app) fn render_sidebar(
        &self,
        left_traffic_inset: bool,
        is_fullscreen: bool,
        is_overlay: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let pal = crate::theme::current_palette();
        let lang = self.ui_language;
        let sidebar_proj = self.sidebar_projection();
        let todo_pending_count = sidebar_proj.todo_pending_count;

        let row_hover_bg = pal.row_hover;
        let sidebar_card_bg = pal.glass_sidebar_bg();
        let sidebar_card_border = pal.glass_panel_border();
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
        let panel_inner = crate::theme::radius::panel_inner();
        v_flex()
            .relative()
            .size_full()
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                crate::chat_clipboard::suppress_text_selection(cx);
            })
            .rounded(panel_radius)
            .when(!cfg!(target_os = "windows") && (native_glass || solid_fallback), |card| {
                card.rounded_smoothing_ios()
            })
            .bg(effective_bg)
            .when(!native_glass, |card| {
                card.border_1().border_color(effective_border)
            })
            .when(is_overlay, |card| {
                card.shadow(floating_card_shadow(is_dark, true))
            })
            .when(simulated_glass && !cfg!(target_os = "windows"), |card| {
                card.shadow(floating_card_shadow(is_dark, false))
            })
            .overflow_hidden()
            .when(simulated_glass, |card| {
                card.child(crate::theme::controls::liquid_glass_specular_sheen(
                    is_dark,
                    panel_inner,
                ))
            })
            .child(
                // Top utility row inside the floating card: in windowed macOS, traffic lights
                // sit at x=20..72 inside this 36px row; in fullscreen / no-left-lights, place
                // the Cockpit brand right here so it aligns dead-even with search, collapse,
                // and the chat header (eliminating the empty top strip).
                h_flex()
                    .id("sidebar-window-header")
                    .w_full()
                    .h(ui_px(HEADER_HEIGHT))
                    .flex_shrink_0()
                    .pl(if left_traffic_inset { px(88.).max(ui_px(88.)) } else { ui_px(ACTION_CENTER - NAV_ICON / 2.) })
                    .pr(ui_px(HEADER_INSET))
                    .gap_1p5()
                    .items_center()
                    .justify_between()
                    .when(!left_traffic_inset, |row| {
                        row.child(
                            h_flex()
                                .min_w_0()
                                .items_center()
                                .child(self.render_brand_space_switcher(0, false, cx)),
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
                                cx.listener(|this, ev: &gpui::MouseDownEvent, window, cx| {
                                    crate::chat_clipboard::suppress_text_selection(cx);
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
                            .child(
                                Button::new("sidebar-search-btn")
                                    .xsmall().size(ui_px(HEADER_SIZE)).px_0()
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
                            .when(self.sidebar_open, |row| {
                                row.children(self.simple_clear_chat_button("sidebar-clear-chat", cx))
                            })
                            .child(
                                Button::new("sidebar-collapse-btn")
                                    .xsmall().size(ui_px(HEADER_SIZE)).px_0()
                                    .ghost()
                                    .tooltip(crate::i18n::tr(lang, "Hide chats sidebar", "Ocultar panel de chats"))
                                    .child(
                                        Icon::empty()
                                            .data(PANEL_LEFT_OPEN_SVG)
                                            .size(ui_px(NAV_ICON))
                                            .text_color(muted),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.sidebar_open = false;
                                        this.sidebar_auto_collapsed = false;
                                        orchestrator_runtime::ui_sounds::play(
                                            orchestrator_runtime::ui_sounds::SoundCue::PanelClose,
                                        );
                                        this.save_workspace_snapshot();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .when(left_traffic_inset, |sb| {
                sb.child(
                    // #5: Align Cockpit brand dropdown cleanly with sidebar icon/label columns.
                    h_flex()
                        .id("sidebar-brand-row")
                        .w_full()
                        .flex_shrink_0()
                        .pl(ui_px(BODY_INSET))
                        .pr(ui_px(BODY_INSET))
                        .pt_1()
                        .pb_2p5()
                        .items_center()
                        .window_control_area(gpui::WindowControlArea::Drag)
                        .child(self.render_brand_space_switcher(1, true, cx)),
                )
            })
            .when(!left_traffic_inset, |sb| {
                sb.child(div().h(ui_px(6.)).flex_shrink_0())
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(
                        // New chat
                        h_flex()
                            .w_full()
                            .px(ui_px(BODY_INSET))
                            .pb(ui_px(PILL_GAP))
                            .items_center()
                            .child(
                                cockpit_button::keyboard_button(
                                    sidebar_pill(false).id("new-chat-btn"),
                                    crate::i18n::tr(lang, "New chat", "Chat nuevo"),
                                )
                                    .child(crate::pet_surfaces::edge("new-chat-btn"))
                                    .flex_1()
                                    .pl(ui_px(PILL_ICON_PAD)).pr_3()
                                    .justify_between()
                                    .gap_2()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| this.new_chat(window, cx)))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap(ui_px(ICON_GAP))
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .size(ui_px(NAV_ICON))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        Icon::new(LucideIconName::Plus)
                                                            .size(ui_px(NAV_ICON))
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
                                            .font_family(crate::theme::SHORTCUT_FONT)
                                            .text_size(ui_px(10.))
                                            .text_color(muted)
                                            .child(new_chat_shortcut),
                                    ),
                            )
                            .gap_1p5()
                            .child(self.drafts_shortcut(true, cx)),
                    )
                    .child({
                        let current_bot = self.active_bot();
                        let profile = current_bot.profile_id;
                        let bot_name = current_bot.display_name().to_string();
                        let bot_tagline = current_bot.role_tagline.trim().to_string();
                        let bot_active = self
                            .active_thread_ref()
                            .is_some_and(|t| t.is_assistant_bot);
                        h_flex()
                            .w_full()
                            .px(ui_px(BODY_INSET))
                            .pb(ui_px(PILL_GAP))
                            .child(
                                sidebar_pill(bot_active)
                                    .id("sidebar-assistant-row")
                                    .child(crate::pet_surfaces::edge("sidebar-assistant-row"))
                                    .flex_shrink_0()
                                    .gap(ui_px(ROW_GAP))
                                    .pr(ui_px(PILL_ACTION_PAD))
                                    .child(
                                        h_flex()
                                            .id("sidebar-personal-bot-btn")
                                            .aria_label(bot_name.clone())
                                            .relative()
                                            .w_full()
                                            .flex_1()
                                            .h_full()
                                            .pl(ui_px(PILL_ICON_PAD))
                                            .min_w_0()
                                            .rounded_full()
                                            .role(gpui::Role::Button)
                                            .focusable()
                                            .tab_stop(true)
                                            .focus_visible(move |s| s.bg(pal.pill_active_bg))
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .cursor_pointer()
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
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_bot_chat(profile, window, cx);
                                            }))
                                            .child(
                                                h_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .items_center()
                                                    .gap(ui_px(ICON_GAP))
                                                    .child(desktop_pet::icon(
                                                        current_bot.pet_id.as_deref(),
                                                        current_bot.accent_rgb_u32(),
                                                        NAV_ICON,
                                                    ))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_xs()
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(cx.theme().foreground)
                                                            .child(bot_name),
                                                    ),
                                            )
                                    )
                                    .child(self.bot_switcher(0, bot_active, true, cx))
                            )
                    })
                    .child({
                        // To-Do row (global/project tasks) shares the same icon and text columns.
                        let fg_now = cx.theme().foreground;
                        let count_col = gpui::Hsla { alpha: 0.65, ..muted };
                        h_flex()
                            .w_full()
                            .px(ui_px(BODY_INSET))
                            .pb_1p5()
                            .items_center()
                            .child(
                                h_flex()
                                    .id("sidebar-todo-list-row")
                                    .w_full()
                                    .flex_1()
                                    .h(ui_px(ROW_H))
                                    .pl(ui_px(ICON_PAD))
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
                                            .gap(ui_px(ICON_GAP))
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .size(ui_px(NAV_ICON))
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
                                                            .size(ui_px(NAV_ICON))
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
                                                .text_size(ui_px(10.))
                                                .text_color(count_col)
                                                .child(format!("{todo_pending_count}")),
                                        )
                                    }),
                            )
                    })
                    .child({
                        let view = cx.entity().clone();
                        let proj_for_list = std::sync::Arc::clone(&sidebar_proj);
                        let list_state = self.sidebar_cache.list_state.clone();
                        div()
                            .id("threads-scroll-list")
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(
                                gpui::list(list_state.clone(), move |ix, _window, cx| {
                                    let Some(item) = proj_for_list.items.get(ix) else {
                                        return div().into_any_element();
                                    };
                                    view.update(cx, |this, cx| {
                                        this.render_sidebar_virtual_item(item, is_dark, cx)
                                    })
                                })
                                .size_full()
                                .pt_1(),
                            )
                            .child(
                                Scrollbar::vertical(&list_state)
                                    .id("sidebar-threads-scrollbar")
                                    .mode(ScrollbarMode::Hover),
                            )
                            .when(!native_glass && !simulated_glass, |area| {
                                let fade_base: gpui::Hsla = if is_overlay {
                                    gpui::rgb_to_hsla(pal.popover)
                                } else {
                                    gpui::rgb_to_hsla(pal.card)
                                };
                                area.child(main_chat::chat_scrim(fade_base, 0.98, 28., false))
                            })
                    }),
            )
            .child(self.view_islands.sidebar_footer(
                view_islands::SidebarFooterIslandProps { is_fullscreen },
                cx,
            ))
    }

}
