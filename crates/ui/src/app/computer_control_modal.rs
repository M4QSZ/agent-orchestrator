// cockpit-size: La navegación de permisos comparte estado de disponibilidad y callbacks de autorización con cada panel.
//! Integrated Dive In Mode settings modal (macOS, Windows & Linux desktop only):
//! - Live theme-synced glowing rounded-arrow cursor preview (`@shot-2.png`)
//! - Custom Cockpit cursor, under-glow, destructive confirmation, and live cursor flight demo
//! - Ultra-fast Voice Dive In Control (Gemini Live direct tools + <10ms local reflexes)
//! - Integrated Browser engine (WebView vs Chrome CDP), DOM Vision `[1][2][3]` boxes, & Domain Allowlist
//! - Live macOS/Windows/Linux Accessibility & OS readiness indicators.

use std::sync::{Arc, LazyLock, Mutex};

use gpui::RenderImage;
use orchestrator_runtime::{
    browser_snapshot,
    live_voice::{self, LiveVoiceCommand},
    pc_control,
    pc_overlay::{
        self, CURSOR_CANVAS_LOGICAL, CursorRenderParams, PixelFormat, derive_glow_hex,
        render_cursor_bitmap,
    },
};

use super::*;
use crate::readability::ui_px;

static CURSOR_PREVIEW_CACHE: LazyLock<Mutex<Option<((u32, bool), Arc<RenderImage>)>>> =
    LazyLock::new(|| Mutex::new(None));

/// Builds or returns a cached BGRA `RenderImage` of the exact Cockpit glowing cursor
/// tinted to `accent_hex`, ensuring zero GPU atlas churn across redraws.
fn cached_cursor_preview(accent_hex: u32, glow_enabled: bool) -> Arc<RenderImage> {
    let key = (accent_hex & 0x00ff_ffff, glow_enabled);
    if let Ok(g) = CURSOR_PREVIEW_CACHE.lock()
        && let Some((cached_key, ref img)) = *g
        && cached_key == key
    {
        return Arc::clone(img);
    }

    let dim = CURSOR_CANVAS_LOGICAL;
    let mut buf = vec![0u8; (dim as usize) * (dim as usize) * 4];
    render_cursor_bitmap(
        &mut buf,
        dim,
        dim,
        1.0,
        CursorRenderParams {
            accent_hex: key.0,
            glow_hex: derive_glow_hex(key.0),
            phase: 0.9,
            scale: 1.15,
            tilt_rad: 0.0,
            glow_enabled,
            ripple_t: None,
            voice_pulse: 0.35,
        },
        PixelFormat::BgraPremul,
    );
    // Un-premultiply BGRA for GPUI's straight-alpha RenderImage upload.
    for px in buf.chunks_exact_mut(4) {
        let a = px[3];
        if a > 0 && a < 255 {
            let af = a as f32 / 255.0;
            px[0] = ((px[0] as f32 / af).round()).clamp(0.0, 255.0) as u8;
            px[1] = ((px[1] as f32 / af).round()).clamp(0.0, 255.0) as u8;
            px[2] = ((px[2] as f32 / af).round()).clamp(0.0, 255.0) as u8;
        }
    }
    let rgba = image::RgbaImage::from_raw(dim, dim, buf).unwrap_or_else(|| image::RgbaImage::new(dim, dim));
    let img = Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]));
    if let Ok(mut g) = CURSOR_PREVIEW_CACHE.lock() {
        if let Some((_, prev)) = g.replace((key, Arc::clone(&img))) {
            crate::thumb_cache::queue_gpu_drop(prev);
        }
    }
    img
}

impl AgentCockpitApp {
    pub(in crate::app) fn open_computer_control_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sec = browser_snapshot::load_security_config();
        let allow_csv = sec.domain_allowlist.join(", ");
        self.browser_allowlist_input.update(cx, |input, cx| {
            input.set_value(allow_csv, window, cx);
        });
        self.computer_control_notice = None;
        self.active_modal = Some(ActiveModal::ComputerControl);
        cx.notify();
    }

    pub(in crate::app) fn run_glowing_cursor_demo(&mut self, cx: &mut Context<Self>) {
        let pal = crate::theme::current_palette();
        pc_overlay::set_theme_colors(pal.primary_hex, pal.is_dark);
        let (_, _, sw, sh) = pc_control::screen_bounds();
        let cx0 = (sw / 2).max(260);
        let cy0 = (sh / 2).max(220);
        let waypoints = [
            (cx0.saturating_sub(180), cy0.saturating_sub(60), "Dive In · Gliding"),
            (cx0 + 160, cy0.saturating_sub(30), "Dive In · Ready"),
            (cx0, cy0 + 40, "Dive In · Theme Glow"),
        ];
        self.computer_control_notice = Some(
            crate::i18n::tr(
                self.ui_language,
                "Running glowing cursor demo (press Esc anytime to stop).",
                "Mostrando demo del cursor iluminado (pulsa Esc en cualquier momento para detener).",
            )
            .into(),
        );
        cx.notify();
        cx.spawn(async move |_weak, cx| {
            for (x, y, lbl) in waypoints {
                pc_overlay::trigger_cursor_demo(x, y, lbl);
                cx.background_executor()
                    .timer(Duration::from_millis(650))
                    .await;
                if pc_overlay::check_not_aborted().is_err() {
                    return;
                }
            }
            cx.background_executor()
                .timer(Duration::from_millis(900))
                .await;
            pc_overlay::notify_stop_pc_control(false);
        })
        .detach();
    }

    pub(in crate::app) fn save_browser_allowlist(&mut self, cx: &mut Context<Self>) {
        let raw = self.browser_allowlist_input.read(cx).value().to_string();
        let mut sec = browser_snapshot::load_security_config();
        sec.domain_allowlist = browser_snapshot::parse_allowlist_csv(&raw);
        let count = sec.domain_allowlist.len();
        match browser_snapshot::save_security_config(&sec) {
            Ok(()) => {
                self.computer_control_notice = Some(if count == 0 {
                    crate::i18n::tr(
                        self.ui_language,
                        "Allowlist cleared: all HTTPS & localhost sites are allowed.",
                        "Lista blanca vacía: todos los sitios HTTPS y localhost están permitidos.",
                    )
                    .into()
                } else {
                    format!(
                        "{}: {}",
                        crate::i18n::tr(self.ui_language, "Allowed domains saved", "Dominios permitidos guardados"),
                        sec.domain_allowlist.join(", ")
                    )
                });
            }
            Err(e) => {
                self.computer_control_notice = Some(e);
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn render_computer_control_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let tile_bg = modal_tile_bg(is_dark);

        let ov = pc_overlay::load_state();
        let sec = browser_snapshot::load_security_config();
        let pc_on = self.pc_control;
        let custom_cursor_on = ov.custom_cursor_enabled;
        let glow_on = ov.cursor_glow_enabled;
        let confirm_dest_on = ov.confirm_destructive;
        let speed_preset = ov.speed_preset;
        let voice_pc_on = self.live_voice.config.voice_computer_control;
        let voice_reflex_on = self.live_voice.config.voice_fast_reflexes;
        let vision_on = self.live_voice.config.screen_vision_enabled;
        let guide_on = self.live_voice.config.guide_only || ov.guide_only;
        let live_voice_on = self.live_voice.is_active();
        let boxes_on = sec.show_bounding_boxes;
        let pause_auth_on = sec.pause_on_auth_or_payment;
        let prefer_cdp = sec.prefer_chrome_cdp;
        let ax_trusted = pc_control::is_accessibility_trusted();
        let screen_granted = pc_control::is_screen_capture_granted();

        let cursor_preview = cached_cursor_preview(theme_pal.primary_hex, glow_on);
        let theme_name = self.theme_preset.spec().short_name;
        let active_tab = self.dive_in_modal_tab;

        v_flex()
            .w_full()
            .gap_3()
            // --- Compact Hero: Master Toggle + Live Theme-Synced Glowing Cursor Preview ---
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .map(|group| settings_section(group, tile_bg, pal.hairline))
                    .child(
                        div()
                            .size(ui_px(64.))
                            .flex_shrink_0()
                            .rounded(crate::theme::radius::control())
                            .bg(if is_dark { rgba(0x0b0e14cc) } else { rgba(0xeef2f8ff) })
                            .border_1()
                            .border_color(pal.hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                gpui::img(cursor_preview)
                                    .size(ui_px(62.))
                                    .object_fit(gpui::ObjectFit::Contain),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(ui_px(220.))
                            .gap_1()
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Cockpit Dive In Mode",
                                                "Modo Dive In de Cockpit",
                                            )),
                                    )
                                    .child(
                                        settings_switch(
                                            "cc-master-toggle",
                                            pc_on,
                                            crate::i18n::tr(
                                                lang,
                                                "Cockpit Dive In Mode",
                                                "Modo Dive In de Cockpit",
                                            ),
                                            is_dark,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.pc_control = !this.pc_control;
                                            this.persist_bridges();
                                            this.sync_live_voice_context(cx);
                                            this.save_workspace_snapshot();
                                            cx.notify();
                                        })),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .whitespace_normal()
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Accessibility-first desktop control with a theme-synced glowing cursor.",
                                        "Control de escritorio por Accesibilidad con cursor iluminado sincronizado al tema.",
                                    )),
                            )
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        settings_soft_button(
                                            "cc-test-cursor",
                                            crate::i18n::tr(
                                                lang,
                                                "Preview Cursor",
                                                "Probar cursor",
                                            ),
                                            is_dark,
                                            fg,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.run_glowing_cursor_demo(cx);
                                        })),
                                    )
                                    .child(
                                        settings_danger_button(
                                            "cc-stop-now",
                                            crate::i18n::tr(
                                                lang,
                                                "Kill Switch (Esc)",
                                                "Freno (Esc)",
                                            ),
                                            is_dark,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            pc_overlay::abort_pc_control("Detenido desde Ajustes");
                                            this.computer_control_notice = Some(
                                                crate::i18n::tr(
                                                    this.ui_language,
                                                    "Dive In Mode stopped and overlay hidden.",
                                                    "Modo Dive In detenido y overlay ocultado.",
                                                )
                                                .into(),
                                            );
                                            cx.notify();
                                        })),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .text_color(muted)
                                            .child(format!(
                                                "{}: {theme_name}",
                                                crate::i18n::tr(lang, "Theme", "Tema")
                                            )),
                                    ),
                            ),
                    ),
            )
            // --- 3-Tab Segmented Bar: Cursor & Voice | Browser DOM | Security & Permissions ---
            .child(
                settings_segmented_shell(is_dark)
                    .w_full()
                    .children(DiveInModalTab::ALL.into_iter().enumerate().map(|(tix, tab)| {
                        let selected = active_tab == tab;
                        let lbl = tab.label(lang);
                        settings_segment(
                            ("dive-in-modal-tab", tix),
                            selected,
                            lbl,
                            is_dark,
                            fg,
                            muted,
                        )
                        .flex_1()
                        .child(div().truncate().child(lbl))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.dive_in_modal_tab = tab;
                            cx.notify();
                        }))
                    })),
            )
            // --- Tab Body ---
            .child(match active_tab {
                DiveInModalTab::CursorVoice => v_flex()
                    .w_full()
                    .gap_3()
                    // Cursor Appearance
                    .child(
                        v_flex()
                            .p_3()
                            .gap_1()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .map(|group| settings_section(group, tile_bg, pal.hairline))
                            .child(modal_section_label(
                                crate::i18n::tr(lang, "CURSOR APPEARANCE", "APARIENCIA DEL CURSOR"),
                                muted,
                            ))
                            .child(settings_row(
                                crate::i18n::tr(lang, "Custom Cursor", "Cursor propio"),
                                None,
                                settings_switch(
                                    "cc-toggle-cursor",
                                    custom_cursor_on,
                                    crate::i18n::tr(lang, "Custom Cursor", "Cursor propio"),
                                    is_dark,
                                )
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    pc_overlay::set_cursor_preferences(
                                        !custom_cursor_on,
                                        glow_on,
                                        confirm_dest_on,
                                    );
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            ))
                            .child(settings_row(
                                crate::i18n::tr(lang, "Theme Under-Glow", "Resplandor de tema"),
                                None,
                                settings_switch(
                                    "cc-toggle-glow",
                                    glow_on,
                                    crate::i18n::tr(lang, "Theme Under-Glow", "Resplandor de tema"),
                                    is_dark,
                                )
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    pc_overlay::set_cursor_preferences(
                                        custom_cursor_on,
                                        !glow_on,
                                        confirm_dest_on,
                                    );
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            ))
                            .child(settings_row(
                                crate::i18n::tr(lang, "Cursor Speed", "Velocidad del cursor"),
                                None,
                                settings_segmented_shell(is_dark)
                                    .children([
                                        (0u8, crate::i18n::tr(lang, "Precise", "Precisa")),
                                        (1u8, crate::i18n::tr(lang, "Default", "Normal")),
                                        (2u8, crate::i18n::tr(lang, "Fastest", "Máxima")),
                                    ].into_iter().map(|(val, lbl)| {
                                        settings_segment(
                                            ("cc-speed-preset", val as usize),
                                            speed_preset == val,
                                            lbl,
                                            is_dark,
                                            fg,
                                            muted,
                                        )
                                        .child(lbl)
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            pc_overlay::set_speed_preset(val);
                                            cx.notify();
                                        }))
                                    }))
                                    .into_any_element(),
                                fg,
                                muted,
                            ))
                            .child(settings_row(
                                crate::i18n::tr(lang, "Guide Only Mode", "Modo Solo Guía"),
                                Some(
                                    crate::i18n::tr(
                                        lang,
                                        "Highlight targets without clicking autonomously.",
                                        "Señala objetivos sin hacer clic automáticamente.",
                                    )
                                    .into(),
                                ),
                                settings_switch(
                                    "cc-guide-mode",
                                    guide_on,
                                    crate::i18n::tr(lang, "Guide Only Mode", "Modo Solo Guía"),
                                    is_dark,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let next = !guide_on;
                                    this.live_voice.config.guide_only = next;
                                    let _ = live_voice::save_config(&this.live_voice.config);
                                    pc_overlay::set_guide_only(next);
                                    if let Some(ref h) = this.live_voice.handle {
                                        h.send(LiveVoiceCommand::SetGuideOnly(next));
                                    }
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            )),
                    )
                    // Fast Voice Dive In Control
                    .child(
                        v_flex()
                            .p_3()
                            .gap_1()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .map(|group| settings_section(group, tile_bg, pal.hairline))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .pb_1()
                                    .child(modal_section_label(
                                        crate::i18n::tr(
                                            lang,
                                            "FAST VOICE CONTROL · DIVE IN",
                                            "CONTROL POR VOZ · DIVE IN",
                                        ),
                                        muted,
                                    ))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(if live_voice_on && self.live_voice.dive_in_active {
                                                settings_danger_button(
                                                    "cc-start-voice",
                                                    crate::i18n::tr(
                                                        lang,
                                                        "Stop Dive In",
                                                        "Detener Dive In",
                                                    ),
                                                    is_dark,
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    let _ = this.toggle_dive_in_for_thread(None, cx);
                                                }))
                                                .into_any_element()
                                            } else {
                                                Button::new("cc-start-voice")
                                                    .small()
                                                    .h(ui_px(28.))
                                                    .rounded_full()
                                                    .primary()
                                                    .icon(LucideIconName::Mic)
                                                    .label(crate::i18n::tr(
                                                        lang,
                                                        "Start Dive In",
                                                        "Iniciar Dive In",
                                                    ))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        let _ = this.toggle_dive_in_for_thread(None, cx);
                                                    }))
                                                    .into_any_element()
                                            })
                                            .child(
                                                settings_soft_button(
                                                    "cc-open-voice-cfg",
                                                    crate::i18n::tr(
                                                        lang,
                                                        "Voice Settings",
                                                        "Ajustes Voz",
                                                    ),
                                                    is_dark,
                                                    fg,
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.open_live_voice_modal(cx);
                                                })),
                                            ),
                                    ),
                            )
                            .child(settings_row(
                                crate::i18n::tr(lang, "Direct Voice Tools", "Herramientas PC por voz"),
                                Some(
                                    crate::i18n::tr(
                                        lang,
                                        "Click, open apps, scroll, and steer Browser by voice.",
                                        "Clicar, abrir apps, desplazarse y controlar el navegador por voz.",
                                    )
                                    .into(),
                                ),
                                settings_switch(
                                    "cc-voice-pc-toggle",
                                    voice_pc_on,
                                    crate::i18n::tr(lang, "Direct Voice Tools", "Herramientas PC por voz"),
                                    is_dark,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let next = !this.live_voice.config.voice_computer_control;
                                    this.live_voice.config.voice_computer_control = next;
                                    let _ = live_voice::save_config(&this.live_voice.config);
                                    if let Some(ref h) = this.live_voice.handle {
                                        h.send(LiveVoiceCommand::SetComputerControl(
                                            next && this.pc_control && this.live_voice.dive_in_active,
                                        ));
                                    }
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            ))
                            .child(settings_row(
                                crate::i18n::tr(lang, "Instant Reflexes (<10ms)", "Reflejos instantáneos (<10ms)"),
                                None,
                                settings_switch(
                                    "cc-voice-reflex-toggle",
                                    voice_reflex_on,
                                    crate::i18n::tr(lang, "Instant Reflexes", "Reflejos instantáneos"),
                                    is_dark,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let next = !this.live_voice.config.voice_fast_reflexes;
                                    this.live_voice.config.voice_fast_reflexes = next;
                                    let _ = live_voice::save_config(&this.live_voice.config);
                                    if let Some(ref h) = this.live_voice.handle {
                                        h.send(LiveVoiceCommand::SetFastReflexes(next));
                                    }
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            ))
                            .child(settings_row(
                                crate::i18n::tr(lang, "Adaptive Screen Vision", "Visión adaptativa"),
                                None,
                                settings_switch(
                                    "cc-voice-vision-toggle",
                                    vision_on,
                                    crate::i18n::tr(lang, "Adaptive Screen Vision", "Visión adaptativa"),
                                    is_dark,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let next = !this.live_voice.config.screen_vision_enabled;
                                    this.live_voice.config.screen_vision_enabled = next;
                                    let _ = live_voice::save_config(&this.live_voice.config);
                                    if let Some(ref h) = this.live_voice.handle {
                                        h.send(LiveVoiceCommand::SetScreenVision(next));
                                    }
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            ))
                            .child(self.render_dive_in_extra_rows(fg, muted, is_dark, cx)),
                    )
                    .into_any_element(),
                DiveInModalTab::BrowserDom => v_flex()
                    .w_full()
                    .gap_3()
                    .child(
                        v_flex()
                            .p_3()
                            .gap_2()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .map(|group| settings_section(group, tile_bg, pal.hairline))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(modal_section_label(
                                        crate::i18n::tr(
                                            lang,
                                            "INTEGRATED BROWSER · AUTH & DOM VISION",
                                            "NAVEGADOR INTEGRADO · AUTH Y VISIÓN DOM",
                                        ),
                                        muted,
                                    ))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                settings_soft_button(
                                                    "cc-open-browser",
                                                    crate::i18n::tr(
                                                        lang,
                                                        "Open Browser",
                                                        "Abrir navegador",
                                                    ),
                                                    is_dark,
                                                    fg,
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.active_modal = None;
                                                    this.open_preview_panel(cx);
                                                })),
                                            )
                                            .child(
                                                settings_soft_button(
                                                    "cc-open-work-chrome",
                                                    crate::i18n::tr(
                                                        lang,
                                                        "Work Chrome :9223",
                                                        "Chrome Trabajo :9223",
                                                    ),
                                                    is_dark,
                                                    fg,
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.computer_control_notice = Some(
                                                        match orchestrator_runtime::bridges::launch_chrome_work_profile() {
                                                            Ok(m) | Err(m) => m,
                                                        },
                                                    );
                                                    cx.notify();
                                                })),
                                            ),
                                    ),
                            )
                            .child(settings_row(
                                crate::i18n::tr(lang, "Default Engine", "Motor por defecto"),
                                None,
                                settings_segmented_shell(is_dark)
                                    .child(
                                        settings_segment(
                                            "cc-browser-engine-cdp",
                                            prefer_cdp,
                                            "Chrome CDP",
                                            is_dark,
                                            fg,
                                            muted,
                                        )
                                        .child("Chrome CDP")
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            let mut cfg = browser_snapshot::load_security_config();
                                            cfg.prefer_chrome_cdp = true;
                                            let _ = browser_snapshot::save_security_config(&cfg);
                                            cx.notify();
                                        })),
                                    )
                                    .child(
                                        settings_segment(
                                            "cc-browser-engine-wv",
                                            !prefer_cdp,
                                            "WebView",
                                            is_dark,
                                            fg,
                                            muted,
                                        )
                                        .child("WebView")
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            let mut cfg = browser_snapshot::load_security_config();
                                            cfg.prefer_chrome_cdp = false;
                                            let _ = browser_snapshot::save_security_config(&cfg);
                                            cx.notify();
                                        })),
                                    )
                                    .into_any_element(),
                                fg,
                                muted,
                            ))
                            .child(settings_row(
                                crate::i18n::tr(lang, "DOM Bounding Boxes [1][2]", "Cajas DOM [1][2]"),
                                None,
                                settings_switch(
                                    "cc-browser-boxes",
                                    boxes_on,
                                    crate::i18n::tr(lang, "DOM Bounding Boxes", "Cajas DOM"),
                                    is_dark,
                                )
                                .on_click(cx.listener(|_, _, _, cx| {
                                    let mut cfg = browser_snapshot::load_security_config();
                                    cfg.show_bounding_boxes = !cfg.show_bounding_boxes;
                                    let _ = browser_snapshot::save_security_config(&cfg);
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            ))
                            .child(
                                v_flex()
                                    .w_full()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_size(ui_px(10.5))
                                            .text_color(muted)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Domain Allowlist (comma-separated; blank = all HTTPS & localhost):",
                                                "Lista blanca de dominios (comas; vacío = todo HTTPS y localhost):",
                                            )),
                                    )
                                    .child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .child(Input::new(&self.browser_allowlist_input).small()),
                                            )
                                            .child(
                                                Button::new("cc-save-allowlist")
                                                    .small()
                                                    .h(ui_px(28.))
                                                    .primary()
                                                    .rounded_full()
                                                    .label(crate::i18n::tr(lang, "Save", "Guardar"))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.save_browser_allowlist(cx);
                                                    })),
                                            ),
                                    ),
                            ),
                    )
                    .into_any_element(),
                DiveInModalTab::SecurityPermissions => v_flex()
                    .w_full()
                    .gap_3()
                    // Safety Guardrails
                    .child(
                        v_flex()
                            .p_3()
                            .gap_1()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .map(|group| settings_section(group, tile_bg, pal.hairline))
                            .child(modal_section_label(
                                crate::i18n::tr(lang, "SAFETY GUARDRAILS", "GUARDARRAÍLES DE SEGURIDAD"),
                                muted,
                            ))
                            .child(settings_row(
                                crate::i18n::tr(
                                    lang,
                                    "Confirm Destructive & Payments",
                                    "Confirmar borrados y pagos",
                                ),
                                None,
                                settings_switch(
                                    "cc-toggle-confirm",
                                    confirm_dest_on,
                                    crate::i18n::tr(
                                        lang,
                                        "Confirm Destructive & Payments",
                                        "Confirmar borrados y pagos",
                                    ),
                                    is_dark,
                                )
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    pc_overlay::set_cursor_preferences(
                                        custom_cursor_on,
                                        glow_on,
                                        !confirm_dest_on,
                                    );
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            ))
                            .child(settings_row(
                                crate::i18n::tr(lang, "Pause on Login / Payment", "Pausar en Login / Pago"),
                                None,
                                settings_switch(
                                    "cc-browser-auth-pause",
                                    pause_auth_on,
                                    crate::i18n::tr(
                                        lang,
                                        "Pause on Login / Payment",
                                        "Pausar en Login / Pago",
                                    ),
                                    is_dark,
                                )
                                .on_click(cx.listener(|_, _, _, cx| {
                                    let mut cfg = browser_snapshot::load_security_config();
                                    cfg.pause_on_auth_or_payment = !cfg.pause_on_auth_or_payment;
                                    let _ = browser_snapshot::save_security_config(&cfg);
                                    cx.notify();
                                }))
                                .into_any_element(),
                                fg,
                                muted,
                            )),
                    )
                    // OS Permissions Status
                    .child(
                        v_flex()
                            .p_3()
                            .gap_2()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .map(|group| settings_section(group, tile_bg, pal.hairline))
                            .child(modal_section_label(
                                crate::i18n::tr(lang, "OS PERMISSIONS", "PERMISOS DEL SISTEMA"),
                                muted,
                            ))
                            .child(
                                h_flex()
                                    .w_full()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(settings_status_text(
                                        if cfg!(target_os = "windows") {
                                            crate::i18n::tr(
                                                lang,
                                                "Windows UI Automation & Overlay: Ready",
                                                "UI Automation de Windows y Overlay: Listo",
                                            )
                                        } else if cfg!(target_os = "linux") {
                                            crate::i18n::tr(
                                                lang,
                                                "Linux AT-SPI2 / X11-Wayland & Overlay: Ready",
                                                "Linux AT-SPI2 / X11-Wayland y Overlay: Listo",
                                            )
                                        } else if ax_trusted {
                                            crate::i18n::tr(
                                                lang,
                                                "Accessibility Control: Ready",
                                                "Control por Accesibilidad: Listo",
                                            )
                                        } else {
                                            crate::i18n::tr(
                                                lang,
                                                "Accessibility Control: Needs macOS permission",
                                                "Control por Accesibilidad: Requiere permiso en macOS",
                                            )
                                        },
                                        if ax_trusted { theme_pal.ok } else { theme_pal.warn },
                                        fg,
                                    ))
                                    .when(cfg!(target_os = "macos"), |row| {
                                        row.child(
                                            settings_soft_button(
                                                "cc-open-ax-settings",
                                                crate::i18n::tr(
                                                    lang,
                                                    "Open Accessibility",
                                                    "Abrir Accesibilidad",
                                                ),
                                                is_dark,
                                                fg,
                                            )
                                            .on_click(cx.listener(|_, _, _, _| {
                                                let _ = orchestrator_runtime::browser_open::open_url(
                                                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                                                );
                                            })),
                                        )
                                    }),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(settings_status_text(
                                        if screen_granted {
                                            crate::i18n::tr(
                                                lang,
                                                "Screen Recording (optional fallback): Granted",
                                                "Grabación de pantalla (fallback opcional): Concedido",
                                            )
                                        } else {
                                            crate::i18n::tr(
                                                lang,
                                                "Screen Recording (optional): Off",
                                                "Grabación de pantalla (opcional): Desactivado",
                                            )
                                        },
                                        if screen_granted { theme_pal.ok } else { theme_pal.warn },
                                        muted,
                                    ))
                                    .when(cfg!(target_os = "macos"), |row| {
                                        row.child(
                                            settings_soft_button(
                                                "cc-open-screen-settings",
                                                crate::i18n::tr(
                                                    lang,
                                                    "Screen Settings",
                                                    "Ajustes Pantalla",
                                                ),
                                                is_dark,
                                                fg,
                                            )
                                            .on_click(cx.listener(|_, _, _, _| {
                                                let _ = orchestrator_runtime::browser_open::open_url(
                                                    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
                                                );
                                            })),
                                        )
                                    }),
                            ),
                    )
                    .into_any_element(),
            })
            .when_some(self.computer_control_notice.clone(), |col, note| {
                col.child(
                    div()
                        .text_size(ui_px(11.))
                        .text_color(gpui::Hsla { alpha: 0.85, ..fg })
                        .whitespace_normal()
                        .child(note),
                )
            })
    }
}
