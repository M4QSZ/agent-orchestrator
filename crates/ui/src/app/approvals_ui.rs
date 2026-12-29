//! Banner interactivo de aprobación por comando (PC de escritorio + sincronizado con móvil 4G).

use crate::readability::ui_px;
use orchestrator_runtime::approvals::{self, ApprovalDecision, CommandRisk};

use super::*;

impl AgentCockpitApp {
    /// Refresca las solicitudes pendientes de aprobación de comandos sin bloquear el hilo UI.
    pub(in crate::app) fn tick_pending_approvals(&mut self, cx: &mut Context<Self>) {
        let fresh = approvals::list_pending_approvals();
        self.apply_pending_approvals(fresh, cx);
    }

    pub(in crate::app) fn apply_pending_approvals(
        &mut self,
        fresh: Vec<approvals::PendingApproval>,
        cx: &mut Context<Self>,
    ) {
        if fresh != self.pending_approvals {
            let has_new = fresh
                .iter()
                .any(|item| !self.pending_approvals.iter().any(|old| old.id == item.id));
            self.pending_approvals = fresh;
            if has_new {
                let focused_and_active = self.window_active && !crate::tray::is_hidden_in_tray();
                if let Some(profile_id) = self.active_pet_profile_for_approval() {
                    orchestrator_runtime::ui_sounds::play_pet_for_event(
                        orchestrator_runtime::ui_sounds::SoundCue::PetNeedsAttention,
                        profile_id,
                        focused_and_active,
                    );
                } else {
                    orchestrator_runtime::ui_sounds::play_for_event(
                        orchestrator_runtime::ui_sounds::SoundCue::ApprovalRequired,
                        focused_and_active,
                    );
                }
            }
            cx.notify();
        }
    }

    pub(in crate::app) fn resolve_pending_approval(
        &mut self,
        id: String,
        decision: ApprovalDecision,
        cx: &mut Context<Self>,
    ) {
        let _ = approvals::decide_approval(&id, decision, "PC (Cockpit)");
        if decision == ApprovalDecision::AllowAllForever {
            self.pending_approvals.clear();
        } else {
            self.pending_approvals.retain(|it| it.id != id);
        }
        cx.notify();
    }

    pub(in crate::app) fn render_pending_approvals_banner(
        &self,
        has_content_behind: bool,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let req = self.pending_approvals.first()?.clone();
        let total = self.pending_approvals.len();
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let is_high = req.risk == CommandRisk::High;
        let accent = if is_high { pal.err } else { pal.warn };
        let id_once = req.id.clone();
        let id_forever = req.id.clone();
        let id_all = req.id.clone();
        let id_deny = req.id.clone();

        let meta_line = if req.working_dir.is_empty() {
            format!("{} · {}", req.engine, req.reason)
        } else {
            format!(
                "{} · {} · {}",
                req.engine,
                short_file_label(&req.working_dir),
                req.reason
            )
        };

        let card_bg_normal = pal.glass_composer_bg();
        let card_bg_scrolled = pal.glass_composer_scrolled_bg();
        let scroll_backdrop_target = if has_content_behind { 1.0_f32 } else { 0.0_f32 };

        Some(
            v_flex()
                .w_full()
                .mb_2()
                .p_3()
                .gap_2()
                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .border_1()
                .border_color(accent)
                .occlude()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .min_w_0()
                                .child(
                                    Icon::new(LucideIconName::ShieldAlert)
                                        .size(ui_px(14.))
                                        .text_color(accent),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(if total > 1 {
                                            if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                format!("Approval required ({total} pending)")
                                            } else {
                                                format!("Aprobación requerida ({total} pendientes)")
                                            }
                                        } else {
                                            crate::i18n::t("Approval required", "Aprobación requerida").to_string()
                                        }),
                                )
                                .child(menu_pill_badge(
                                    req.risk.label(),
                                    is_high,
                                    false,
                                    pal.is_dark,
                                    fg,
                                    muted,
                                )),
                        )
                        .child(
                            div()
                                .text_size(ui_px(10.5))
                                .text_color(muted)
                                .truncate()
                                .child(meta_line),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .px_2p5()
                        .py_1p5()
                        .rounded(crate::theme::radius::control())
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .font_family(crate::theme::MONO_FONT)
                        .text_size(ui_px(11.))
                        .text_color(fg)
                        .whitespace_normal()
                        .child(clip_chars(&req.command, 320)),
                )
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_size(ui_px(10.5))
                                .text_color(muted)
                                .child(crate::i18n::t(
                                    "You can also approve from your phone (Wi-Fi / 4G).",
                                    "También puedes aprobar desde tu móvil (Wi-Fi / 4G).",
                                )),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("approval-deny-btn")
                                        .xsmall()
                                        .ghost()
                                        .label(crate::i18n::t("Deny", "Denegar"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.resolve_pending_approval(
                                                id_deny.clone(),
                                                ApprovalDecision::Deny,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("approval-allow-btn")
                                        .xsmall()
                                        .outline()
                                        .label(crate::i18n::t("Allow once", "Permitir una vez"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.resolve_pending_approval(
                                                id_once.clone(),
                                                ApprovalDecision::AllowOnce,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("approval-forever-btn")
                                        .xsmall()
                                        .outline()
                                        .label(crate::i18n::t("Always allow", "Permitir siempre"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.resolve_pending_approval(
                                                id_forever.clone(),
                                                ApprovalDecision::AllowForever,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("approval-all-forever-btn")
                                        .xsmall()
                                        .primary()
                                        .label(crate::i18n::t("Allow all forever", "Permitir todo siempre"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.resolve_pending_approval(
                                                id_all.clone(),
                                                ApprovalDecision::AllowAllForever,
                                                cx,
                                            );
                                        })),
                                ),
                        ),
                )
                .with_spring(
                    "approvals-scroll-backdrop",
                    gpui::SpringAnimation::new(snappy_ui_spring()).to(scroll_backdrop_target),
                    move |card, t| {
                        let k = t.clamp(0.0, 1.0);
                        let bg = gpui::Rgba::new(
                            card_bg_normal.red + (card_bg_scrolled.red - card_bg_normal.red) * k,
                            card_bg_normal.green + (card_bg_scrolled.green - card_bg_normal.green) * k,
                            card_bg_normal.blue + (card_bg_scrolled.blue - card_bg_normal.blue) * k,
                            card_bg_normal.alpha + (card_bg_scrolled.alpha - card_bg_normal.alpha) * k,
                        );
                        card.bg(bg)
                    },
                )
                .into_any_element(),
        )
    }
}
