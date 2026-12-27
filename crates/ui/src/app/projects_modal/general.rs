//! General tab for per-project defaults (Permissions, Default model, Effort) and shared dropdown.

use crate::readability::ui_px;
use super::*;

#[derive(Clone)]
pub(in crate::app::projects_modal) struct DropdownOption<T> {
    pub(in crate::app::projects_modal) value: T,
    pub(in crate::app::projects_modal) label: SharedString,
    pub(in crate::app::projects_modal) selected: bool,
}

/// Shared soft-pill Popover dropdown used across project settings rows.
#[allow(clippy::too_many_arguments)]
pub(in crate::app::projects_modal) fn project_dropdown_popover<T, F>(
    pop_id: &'static str,
    trigger_id: &'static str,
    row_prefix: &'static str,
    current_label: SharedString,
    options: Vec<DropdownOption<T>>,
    is_dark: bool,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
    view: gpui::Entity<AgentCockpitApp>,
    on_select: F,
) -> impl IntoElement
where
    T: Clone + 'static,
    F: Fn(&mut AgentCockpitApp, T, &mut Context<AgentCockpitApp>) + Clone + 'static,
{
    let pal = floating_palette(is_dark);
    let theme = crate::theme::current_palette();
    let trigger = Button::new(trigger_id)
        .ghost().h(ui_px(28.)).px(ui_px(12.)).rounded_full().bg(pal.pill_bg)
        .when(theme.high_contrast, |b| b.border_1().border_color(theme.border))
        .accessibility_label(current_label.clone())
        .child(
            h_flex().items_center().gap_1p5()
                .child(
                    div().max_w(ui_px(176.)).truncate().text_size(ui_px(12.))
                        .font_weight(gpui::FontWeight::MEDIUM).text_color(fg)
                        .child(current_label),
                )
                .child(
                    Icon::new(LucideIconName::ChevronDown)
                        .size(ui_px(12.)).flex_shrink_0().text_color(muted),
                ),
        );

    style_menu_popover(Popover::new(pop_id).anchor(Anchor::TopRight), is_dark)
        .trigger(trigger)
        .content(move |_, window, pop_cx| {
            let pal_now = floating_palette(pop_cx.theme().is_dark());
            let primary = crate::theme::current_palette().primary;
            let fg_now = pop_cx.theme().foreground;
            v_flex().w(clamped_popover_w(210., window)).gap(ui_px(2.)).children(
                options.iter().cloned().enumerate().map(|(ix, opt)| {
                    let (owner, cb, val) = (view.clone(), on_select.clone(), opt.value);
                    let (selected, label) = (opt.selected, opt.label);
                    cockpit_button::keyboard_button(h_flex().id((row_prefix, ix)), label.clone())
                        .w_full().h(ui_px(30.)).px_2().gap_2().items_center().justify_between()
                        .rounded(crate::theme::radius::control()).cursor_pointer()
                        .when(selected, |d| d.bg(pal_now.row_active))
                        .hover(move |s| s.bg(pal_now.row_hover))
                        .child(
                            div().flex_1().min_w_0().truncate().text_xs()
                                .font_weight(if selected {
                                    gpui::FontWeight::MEDIUM
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(fg_now).child(label),
                        )
                        .when(selected, |r| {
                            r.child(
                                Icon::new(LucideIconName::Check)
                                    .size(ui_px(13.)).flex_shrink_0().text_color(primary),
                            )
                        })
                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                            pop.dismiss(window, cx);
                            owner.update(cx, |this, cx| cb(this, val.clone(), cx));
                        }))
                }),
            )
        })
}

impl AgentCockpitApp {
    pub(super) fn render_project_general_tab(
        &self,
        cfg: &ProjectConfig,
        is_dark: bool,
        fg: gpui::Hsla,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let pal = floating_palette(is_dark);
        let view = cx.entity().clone();
        let inherit_lbl = crate::i18n::tr(lang, "Inherit", "Heredar");

        // 1. Permissions dropdown
        let perm_now = cfg.permission_profile.as_deref();
        let perm_specs: [(Option<&'static str>, &'static str); 4] = [
            (None, inherit_lbl),
            (Some("read_only"), crate::i18n::tr(lang, "Read-only", "Lectura")),
            (Some("accept_edits"), crate::i18n::tr(lang, "Edit", "Editar")),
            (Some("full_access"), "Turbo"),
        ];
        let perm_current: SharedString = perm_specs
            .iter().find(|(v, _)| *v == perm_now).map(|(_, l)| *l).unwrap_or(inherit_lbl).into();
        let perm_options: Vec<DropdownOption<Option<String>>> = perm_specs
            .into_iter()
            .map(|(v, l)| DropdownOption { value: v.map(str::to_string), label: l.into(), selected: perm_now == v })
            .collect();
        let perm_control = project_dropdown_popover(
            "proj-perm-pop", "proj-perm-trigger", "proj-perm",
            perm_current, perm_options, is_dark, fg, muted, view.clone(),
            |this, val, cx| this.update_modal_project_config(cx, |c| c.permission_profile = val),
        );

        // 2. Default model dropdown
        let model_now = cfg.default_model.as_deref();
        let current_model_now = self.current_model();
        let current_model_id = current_model_now.id.clone();
        let current_model_label = compact_model_label(current_model_now.kind, &current_model_now.label);
        let use_current_lbl = format!(
            "{} ({})",
            crate::i18n::tr(lang, "Use current", "Usar actual"),
            current_model_label
        );
        let is_auto = model_now.is_some_and(|m| m.eq_ignore_ascii_case("auto"));
        let is_cur_model = model_now.is_some_and(|m| m.eq_ignore_ascii_case(&current_model_id));
        let model_current: SharedString = match model_now {
            None => inherit_lbl.into(),
            Some(_) if is_auto => "Auto".into(),
            Some(_) if is_cur_model => current_model_label.into(),
            Some(other) => other.to_string().into(),
        };
        let mut model_options: Vec<DropdownOption<Option<String>>> = vec![
            DropdownOption { value: None, label: inherit_lbl.into(), selected: model_now.is_none() },
            DropdownOption { value: Some("auto".into()), label: "Auto".into(), selected: is_auto },
            DropdownOption { value: Some(current_model_id), label: use_current_lbl.into(), selected: is_cur_model },
        ];
        if let Some(custom_m) = model_now.filter(|_| !is_auto && !is_cur_model) {
            model_options.push(DropdownOption {
                value: Some(custom_m.to_string()),
                label: custom_m.to_string().into(),
                selected: true,
            });
        }
        let model_control = project_dropdown_popover(
            "proj-model-pop", "proj-model-trigger", "proj-model",
            model_current, model_options, is_dark, fg, muted, view.clone(),
            |this, val, cx| this.update_modal_project_config(cx, |c| c.default_model = val),
        );

        // 3. Effort for new chats dropdown
        let eff_now = cfg.default_effort.as_deref();
        let eff_specs: [(Option<&'static str>, &'static str); 6] = [
            (None, inherit_lbl),
            (Some("auto"), "Auto"),
            (Some("low"), crate::i18n::tr(lang, "Low", "Bajo")),
            (Some("medium"), crate::i18n::tr(lang, "Medium", "Medio")),
            (Some("high"), crate::i18n::tr(lang, "High", "Alto")),
            (Some("max"), "Max"),
        ];
        let eff_current: SharedString = eff_specs
            .iter().find(|(v, _)| *v == eff_now).map(|(_, l)| *l).unwrap_or(inherit_lbl).into();
        let eff_options: Vec<DropdownOption<Option<String>>> = eff_specs
            .into_iter()
            .map(|(v, l)| DropdownOption { value: v.map(str::to_string), label: l.into(), selected: eff_now == v })
            .collect();
        let eff_control = project_dropdown_popover(
            "proj-eff-pop", "proj-eff-trigger", "proj-eff",
            eff_current, eff_options, is_dark, fg, muted, view,
            |this, val, cx| this.update_modal_project_config(cx, |c| c.default_effort = val),
        );

        v_flex()
            .w_full()
            .child(div().w_full().border_b_1().border_color(pal.hairline).child(settings_row(
                crate::i18n::tr(lang, "Permissions", "Permisos"),
                Some(crate::i18n::tr(
                    lang,
                    "Default access level for new chats.",
                    "Nivel de acceso por defecto para chats nuevos.",
                ).into()),
                perm_control.into_any_element(),
                fg,
                muted,
            )))
            .child(div().w_full().border_b_1().border_color(pal.hairline).child(settings_row(
                crate::i18n::tr(lang, "Default model", "Modelo por defecto"),
                Some(crate::i18n::tr(
                    lang,
                    "Model selected when opening a new chat.",
                    "Modelo elegido al abrir un chat nuevo.",
                ).into()),
                model_control.into_any_element(),
                fg,
                muted,
            )))
            .child(settings_row(
                crate::i18n::tr(lang, "Effort for new chats", "Esfuerzo para chats nuevos"),
                Some(crate::i18n::tr(
                    lang,
                    "Reasoning depth applied to new conversations.",
                    "Nivel de razonamiento en conversaciones nuevas.",
                ).into()),
                eff_control.into_any_element(),
                fg,
                muted,
            ))
    }
}
