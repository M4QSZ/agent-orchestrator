//! Vista dedicada de Ayuda, Atajos de teclado y Comandos /slash dentro de Configuración.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_help_shortcuts_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let tile_bg = modal_tile_bg(is_dark);
        let mac = cfg!(target_os = "macos");

        let mod_key = if mac { "⌘" } else { "Ctrl+" };
        let alt_key = if mac { "⌥" } else { "Alt+" };

        let shortcuts_general: Vec<(String, &'static str)> = vec![
            (format!("{mod_key}K"), crate::i18n::tr(lang, "Open Command Palette", "Abrir Paleta de comandos")),
            (format!("{mod_key}F"), crate::i18n::tr(lang, "Global chat search", "Búsqueda global en chats")),
            (format!("{mod_key}N"), crate::i18n::tr(lang, "New chat", "Nuevo chat")),
            (format!("{mod_key}B"), crate::i18n::tr(lang, "Toggle sidebar", "Mostrar u ocultar barra lateral")),
            (format!("{mod_key}Shift+E"), crate::i18n::tr(lang, "Open Errors & bugs", "Abrir Errores y bugs")),
            ("F11".into(), crate::i18n::tr(lang, "Toggle fullscreen", "Pantalla completa")),
            ("Esc".into(), crate::i18n::tr(lang, "Close modal / cancel", "Cerrar ventana / cancelar")),
        ];

        let shortcuts_spaces: Vec<(String, &'static str)> = vec![
            (format!("{alt_key}1–9"), crate::i18n::tr(lang, "Switch space directly", "Cambiar de espacio directamente")),
            (format!("{alt_key}PgUp / PgDn"), crate::i18n::tr(lang, "Cycle previous / next space", "Ciclar espacio anterior / siguiente")),
            ("Enter".into(), crate::i18n::tr(lang, "Send message", "Enviar mensaje")),
            ("Shift+Enter".into(), crate::i18n::tr(lang, "Insert new line", "Insertar salto de línea")),
        ];

        let slash_cmds: &[(&str, &str, &str)] = &[
            ("/compact", "Compact conversation context safely", "Compactar contexto de forma segura"),
            ("/undo", "Revert last workspace edit", "Deshacer la última edición"),
            ("/fork [N]", "Branch chat from turn N", "Bifurcar chat desde el turno N"),
            ("/radar", "Inspect risky diff hunks ($0)", "Inspeccionar cambios riesgosos ($0)"),
            ("/juego", "Toggle Game Mode · remote AI", "Activar/desactivar Modo Juego · IA remota"),
            ("/offload <task>", "Send a heavy task to a paired PC", "Enviar tarea pesada a un equipo emparejado"),
            ("/spec <feature>", "Generate a structured spec before coding", "Generar especificación antes de programar"),
            ("/verify-play", "Run interactive verification loop", "Ejecutar bucle de verificación"),
            ("/learn <rule>", "Save a persistent rule for this project", "Guardar una regla persistente"),
            ("/diagnostico", "Run instant local diagnostics", "Ejecutar diagnóstico local"),
        ];

        let shortcut_row = |ix: usize, key: String, desc: &'static str| {
            h_flex()
                .w_full()
                .py(ui_px(7.))
                .when(ix > 0, |r| r.border_t_1().border_color(pal.hairline))
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(ui_px(12.5))
                        .text_color(fg)
                        .child(desc),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px_2p5()
                        .py(px(2.5))
                        .rounded(crate::theme::radius::compact())
                        .bg(pal.pill_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .font_family(crate::theme::SHORTCUT_FONT)
                        .text_size(ui_px(11.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(key),
                )
        };

        v_flex()
            .w_full()
            .gap_3p5()
            // Quick help actions
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "QUICK ACTIONS", "ACCESOS RÁPIDOS"),
                        muted,
                    ))
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                settings_soft_button(
                                    "help-open-palette",
                                    crate::i18n::tr(lang, "Command Palette", "Paleta de comandos"),
                                    is_dark,
                                    fg,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.active_modal = Some(ActiveModal::CommandPalette);
                                    cx.notify();
                                })),
                            )
                            .child(
                                settings_soft_button(
                                    "help-open-onboarding",
                                    crate::i18n::tr(lang, "Setup wizard", "Asistente inicial"),
                                    is_dark,
                                    fg,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.onboarding_notice = None;
                                    this.active_modal = Some(ActiveModal::Onboarding);
                                    this.refresh_all_accounts_telemetry(cx);
                                    cx.notify();
                                })),
                            )
                            .child(
                                settings_soft_button(
                                    "help-open-bugs",
                                    crate::i18n::tr(lang, "Errors & bugs", "Errores y bugs"),
                                    is_dark,
                                    fg,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_bug_detector(cx);
                                    this.modal_standalone = false;
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            // General shortcuts
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_1()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "KEYBOARD SHORTCUTS", "ATAJOS DE TECLADO"),
                        muted,
                    ))
                    .children(
                        shortcuts_general
                            .into_iter()
                            .enumerate()
                            .map(|(ix, (k, d))| shortcut_row(ix, k, d)),
                    ),
            )
            // Navigation & Composer shortcuts
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_1()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "SPACES & COMPOSER", "ESPACIOS Y COMPOSITOR"),
                        muted,
                    ))
                    .children(
                        shortcuts_spaces
                            .into_iter()
                            .enumerate()
                            .map(|(ix, (k, d))| shortcut_row(ix, k, d)),
                    ),
            )
            // Slash commands
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_1()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|g| settings_section(g, tile_bg, pal.hairline))
                    .child(modal_section_label(
                        crate::i18n::tr(lang, "SLASH COMMANDS", "COMANDOS /SLASH"),
                        muted,
                    ))
                    .children(slash_cmds.iter().enumerate().map(|(ix, (cmd, en, es))| {
                        h_flex()
                            .w_full()
                            .py(ui_px(7.))
                            .when(ix > 0, |r| r.border_t_1().border_color(pal.hairline))
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .font_family(crate::theme::MONO_FONT)
                                    .text_size(ui_px(12.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(*cmd),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_right()
                                    .text_size(ui_px(11.5))
                                    .text_color(muted)
                                    .truncate()
                                    .child(crate::i18n::tr(lang, en, es)),
                            )
                    })),
            )
    }
}
