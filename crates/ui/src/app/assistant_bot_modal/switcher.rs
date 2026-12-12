//! Assistant selector. The pill always names the first assistant, even as
//! different chats and floating windows receive replies in the background.

use super::*;
use crate::i18n::t;
use crate::theme::controls::{ICON_GAP, ICON_PAD, NAV_ICON, ROW_H};

#[derive(Copy, Clone)]
enum Action {
    Chat,
    Edit,
    Clear,
    Desktop,
    Add,
}

impl AgentCockpitApp {
    pub(in crate::app) fn bot_switcher(&self, slot: usize, active: bool, icon_only: bool, cx: &Context<Self>) -> gpui::AnyElement {
        let first = &self.assistant_bots.primary;
        let extra = self.assistant_bots.iter().count() - 1;
        let label = if extra == 0 {
            first.display_name().to_owned()
        } else {
            format!("{} +{extra}", first.display_name())
        };
        let pal = crate::theme::current_palette();
        let target = cx.entity();
        let trigger = Button::new(("bot-switcher", slot)).ghost().rounded_full()
            .h(px(ROW_H)).px_0()
            .when(icon_only, |b| b.size(px(ROW_H.max(32.))))
            .when(!icon_only, |b| b.w_full().pl(px(if slot == 0 { ICON_PAD - 1. } else { ICON_PAD })).pr_1())
            .when(active && slot != 0, |b| b.bg(pal.row_active))
            .accessibility_label(if slot == 0 { t("Assistant options", "Opciones del asistente").to_owned() } else { label.clone() })
            .tooltip(if slot == 0 { t("Assistant options", "Opciones del asistente").to_owned() } else { label })
            .when(slot == 0, |b| b.size(px(crate::theme::controls::HEADER_CTRL_SIZE)).icon(LucideIconName::ChevronDown))
            .when(slot != 0, |b| b.child(h_flex().items_center().gap(px(ICON_GAP))
                .when(!icon_only, |r| r.w_full().min_w_0())
                .child(desktop_pet::icon(first.pet_id(), first.accent_rgb_u32(), NAV_ICON))
                .when(!icon_only, |r| r
                    .child(div().flex_1().min_w_0().truncate().text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(first.display_name().to_owned()))
                    .child(div().flex_shrink_0().text_xs().text_color(cx.theme().muted_foreground)
                        .child(format!("+{extra}")))
                    .child(Icon::new(LucideIconName::ChevronDown).size(px(13.))))));
        style_menu_popover(Popover::new(("bot-menu", slot)).anchor(Anchor::TopLeft), cx.theme().is_dark())
            .when(!icon_only, |p| p.trigger_style(gpui::StyleRefinement::default().flex_1().min_w_0()))
            .trigger(trigger)
            .content(move |_, window, menu| {
                let app = target.read(menu);
                let room = (window.viewport_size().height.as_f32() * 0.55).clamp(92., 384.);
                let width = (window.viewport_size().width.as_f32() - 36.).clamp(180., 292.);
                let button = |id: &'static str, index: usize, profile: u64, action: Action, tip: &'static str| {
                    let target = target.clone();
                    Button::new((id, index)).xsmall().ghost().rounded_full().px_0().size(px(27.))
                        .accessibility_label(tip).tooltip(tip)
                        .on_click(menu.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            target.update(cx, |this, cx| match action {
                                Action::Chat => this.open_bot_chat(profile, window, cx),
                                Action::Edit => this.open_bot_editor(Some(profile), window, cx),
                                Action::Clear => this.clear_bot_chat(profile, window, cx),
                                Action::Add => this.open_bot_editor(None, window, cx),
                                Action::Desktop => this.show_saved_pet(profile, window, cx),
                            });
                        }))
                };
                let rows = app.assistant_bots.iter().enumerate().map(|(index, bot)| {
                    let id = bot.profile_id;
                    let name = bot.display_name().to_owned();
                    let selected = active && app.active_bot().profile_id == id;
                    h_flex().flex_shrink_0().w_full().items_center().gap_0p5()
                        .rounded_full().pr_1()
                        .when(selected, |row| row.bg(pal.row_active))
                        .child(button("bot-open", index, id, Action::Chat, t("Open chat", "Abrir chat"))
                            .flex_1().min_w_0().h(px(36.)).pl_2().accessibility_label(name.clone())
                            .child(h_flex().w_full().min_w_0().items_center().gap_2()
                                .child(desktop_pet::icon(bot.pet_id(), bot.accent_rgb_u32(), 18.))
                                .child(div().flex_1().min_w_0().truncate().text_xs().child(name))
                                .when(!bot.enabled, |row| row.child(Icon::new(LucideIconName::Pause).size(px(12.))))))
                        .child(button("bot-customize", index, id, Action::Edit, t("Customize assistant", "Personalizar asistente"))
                            .icon(LucideIconName::Pencil))
                        .child(button("bot-reset", index, id, Action::Clear, t("Clear chat and keep memory and stars", "Vaciar chat y conservar memoria y destacados"))
                            .icon(LucideIconName::RefreshCw))
                        .when(bot.enabled && bot.pet_id().is_some(), |row| row
                            .child(button("bot-show", index, id, Action::Desktop, t("Show on desktop", "Mostrar en el escritorio"))
                                .icon(LucideIconName::Monitor)))
                });
                let add = t("Add assistant", "Añadir asistente");
                v_flex().w(px(width)).gap_1()
                    .child(v_flex().id("bot-list").max_h(px(room)).overflow_y_scroll().children(rows))
                    .child(button("bot-add", slot, 0, Action::Add, add)
                        .w_full().h(px(32.)).icon(LucideIconName::Plus).label(add))
            }).into_any_element()
    }
}
