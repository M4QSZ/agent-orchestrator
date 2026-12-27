//! Menú interno por proyecto (`Project Hub`): vista panorámica estilo Claude Projects
//! con descripción editable, compositor rápido, todos los chats del proyecto,
//! instrucciones personalizadas, memoria persistente y acceso a contexto local y cloud.

use super::*;
use crate::i18n::{UiLanguage, tr};
use crate::readability::ui_px;
use orchestrator_runtime::memory_db;
use orchestrator_runtime::project_config::{
    ProjectCloudLink, ProjectConfig, load_project_config, save_project_config,
};

mod actions;
mod cache;
mod composer;
mod context_card;
mod context_files;
mod files;
mod header;
mod instructions_card;
mod memory_card;
mod recents;
mod tasks;
mod tasks_rows;

pub(super) use cache::{
    cached_project_config, cached_project_learned_rules, cached_project_memories,
    cached_workspace_hooks_state, invalidate_project_config_cache,
    invalidate_project_learned_rules_cache, invalidate_project_memories_cache,
    invalidate_workspace_hooks_cache,
};
pub(in crate::app) use files::ProjectFileItem;
use files::{
    detect_cloud_drive_provider, format_human_bytes, scan_project_files, thread_preview_snippet,
};

pub(super) fn memory_hint(lang: UiLanguage) -> &'static str {
    tr(lang, "Add a note…", "Añadir una nota…")
}

fn memory_counts(lang: UiLanguage, notes: usize) -> String {
    let note = if notes == 1 {
        tr(lang, "memory note", "nota de memoria")
    } else {
        tr(lang, "memory notes", "notas de memoria")
    };
    format!("{notes} {note}")
}

fn rule_counts(lang: UiLanguage, rules: usize) -> String {
    let rule = if rules == 1 {
        tr(lang, "rule", "regla")
    } else {
        tr(lang, "rules", "reglas")
    };
    format!("{rules} {rule}")
}

#[test]
fn project_memory_counts_agree_in_each_language() {
    assert_eq!(memory_counts(UiLanguage::En, 1), "1 memory note");
    assert_eq!(memory_counts(UiLanguage::Es, 1), "1 nota de memoria");
    assert_eq!(memory_counts(UiLanguage::En, 2), "2 memory notes");
    assert_eq!(memory_counts(UiLanguage::Es, 2), "2 notas de memoria");
    assert_eq!(rule_counts(UiLanguage::En, 1), "1 rule");
    assert_eq!(rule_counts(UiLanguage::Es, 2), "2 reglas");
}

#[derive(Clone, Copy)]
struct HubPalette {
    fg: gpui::Hsla,
    muted: gpui::Hsla,
    primary: gpui::Hsla,
    card_bg: gpui::Hsla,
    card_border: gpui::Rgba,
    row_hover: gpui::Rgba,
    pill_bg: gpui::Rgba,
    pill_idle_bg: gpui::Rgba,
    ok_col: gpui::Hsla,
    accent_blue: gpui::Hsla,
}

impl HubPalette {
    fn from_cx(cx: &Context<AgentCockpitApp>) -> Self {
        let pal = crate::theme::current_palette();
        Self {
            fg: cx.theme().foreground,
            muted: cx.theme().muted_foreground,
            primary: cx.theme().primary,
            card_bg: gpui::rgb_to_hsla(pal.glass_hub_card_bg()),
            card_border: pal.glass_border(),
            row_hover: pal.row_hover,
            pill_bg: pal.pill_active_bg,
            pill_idle_bg: pal.pill_bg,
            ok_col: gpui::rgb_to_hsla(pal.ok),
            accent_blue: gpui::rgb_to_hsla(pal.sel),
        }
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn render_project_hub(
        &self,
        dir: PathBuf,
        chat_area_width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let hp = HubPalette::from_cx(cx);

        let project_name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| dir.display().to_string());
        let cfg = cached_project_config(&dir);
        let cloud_drive_provider = detect_cloud_drive_provider(&dir);

        let is_wide = chat_area_width >= 840.0;
        let outer_w = chat_area_width.min(1160.0);
        let side_pad = if chat_area_width < 640.0 { 40.0 } else { 48.0 };
        let left_col_w = if is_wide {
            (outer_w - side_pad - 340.0 - 24.0).max(260.0)
        } else {
            (outer_w - side_pad).max(260.0)
        };
        let has_active_chat = self.active_thread.is_some();
        let dir_for_projects_crumb = dir.clone();

        // ---- LEFT COLUMN ----
        let left_column = v_flex()
            .flex_1()
            .min_w_0()
            .gap_5()
            // 1. Title + Description block
            .child(self.render_hub_header(
                &dir,
                &project_name,
                cloud_drive_provider,
                &cfg,
                hp,
                cx,
            ))
            // 2. Quick-start Composer card (100% visual parity with main chat Gemini composer)
            .child(self.render_hub_composer(left_col_w, hp, cx))
            // 3. Project Tasks (grouped by chat subtasks + unlinked project tasks)
            .child(self.render_project_hub_tasks_card(&dir, cx))
            // 4. Recents / All chats in this project
            .child(self.render_hub_recents(&dir, hp, cx));

        // ---- RIGHT COLUMN ----
        let right_column = v_flex()
            .min_w_0()
            .when(is_wide, |c| c.w(ui_px(340.)).flex_shrink_0())
            .when(!is_wide, |c| c.w_full())
            .gap_3()
            // Card 1: Project instructions & rules (separate from Memory)
            .child(self.render_hub_instructions_card(&dir, &cfg, hp, cx))
            // Card 2: Memory (purely chat & project context notes, never mixed with rules)
            .child(self.render_hub_memory_card(&dir, hp, cx))
            // Card 3: Context (Local + Cloud storage)
            .child(self.render_hub_context_card(&dir, &cfg, hp, cx));

        // ---- ROOT CONTAINER ----
        div()
            .id("project-hub-scroll")
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .overflow_x_hidden()
            .when(
                cx.theme().background.alpha >= 0.999 && !self.has_wallpaper(),
                |d| d.bg(cx.theme().background),
            )
            .child(
                v_flex()
                    .w_full()
                    .max_w(ui_px(1160.))
                    .mx_auto()
                    .pt(ui_px(62.))
                    .pb(ui_px(56.))
                    .px(ui_px(if chat_area_width < 640.0 { 20. } else { 24. }))
                    .gap_5()
                    // Breadcrumb row: Projects / <Name> + Back to chat
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .pb_1()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .text_size(ui_px(12.))
                                    .child(
                                        div()
                                            .id("hub-crumb-projects")
                                            .cursor_pointer()
                                            .text_color(hp.muted)
                                            .hover(move |s| s.text_color(hp.fg))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_projects_modal(
                                                    Some(dir_for_projects_crumb.clone()),
                                                    window,
                                                    cx,
                                                );
                                            }))
                                            .child(crate::i18n::tr(lang, "Projects", "Proyectos")),
                                    )
                                    .child(
                                        div()
                                            .text_color(gpui::Hsla {
                                                alpha: 0.45,
                                                ..hp.muted
                                            })
                                            .child("/"),
                                    )
                                    .child(
                                        div()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(hp.fg)
                                            .child(project_name),
                                    ),
                            )
                            .when(has_active_chat, |row| {
                                row.child(
                                    Button::new("hub-back-to-chat")
                                        .xsmall()
                                        .rounded_full()
                                        .ghost()
                                        .icon(LucideIconName::ChevronLeft)
                                        .label(crate::i18n::tr(
                                            lang,
                                            "Back to chat",
                                            "Volver al chat",
                                        ))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.project_hub_dir = None;
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    // Main responsive 2-column body
                    .child(if is_wide {
                        h_flex()
                            .w_full()
                            .items_start()
                            .gap_6()
                            .child(left_column)
                            .child(right_column)
                            .into_any_element()
                    } else {
                        v_flex()
                            .w_full()
                            .gap_5()
                            .child(left_column)
                            .child(right_column)
                            .into_any_element()
                    }),
            )
    }
}
