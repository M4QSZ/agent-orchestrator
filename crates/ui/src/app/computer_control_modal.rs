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
        let row_hover = pal.row_hover;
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
                    .bg(tile_bg)
                    .border_1()
                    .border_color(pal.hairline)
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
                                        Button::new("cc-master-toggle")
                                            .xsmall()
                                            .rounded_full()
                                            .when(pc_on, |b| b.primary())
                                            .when(!pc_on, |b| b.outline())
                                            .label(if pc_on {
                                                crate::i18n::tr(lang, "Enabled", "Activado")
                                            } else {
                                                crate::i18n::tr(lang, "Disabled", "Desactivado")
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.pc_control = !this.pc_control;
                                                this.persist_bridges();
                                                this.sync_live_voice_context();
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
                                        Button::new("cc-test-cursor")
                                            .xsmall()
                                            .rounded_full()
                                            .outline()
                                            .label(crate::i18n::tr(
                                                lang,
                                                "Preview Cursor",
                                                "Probar cursor",
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.run_glowing_cursor_demo(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("cc-stop-now")
                                            .xsmall()
                                            .rounded_full()
                                            .ghost()
                                            .label(crate::i18n::tr(
                                                lang,
                                                "Kill Switch (Esc)",
                                                "Freno (Esc)",
                                            ))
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
                h_flex()
                    .w_full()
                    .p(ui_px(3.))
                    .gap(ui_px(2.))
                    .items_center()
                    .rounded(crate::theme::radius::control())
                    .bg(pal.pill_bg)
                    .border_1()
                    .border_color(pal.hairline)
                    .children(DiveInModalTab::ALL.into_iter().enumerate().map(|(tix, tab)| {
                        let selected = active_tab == tab;
                        div()
                            .id(("dive-in-modal-tab", tix))
                            .flex_1()
                            .px_2()
                            .py(ui_px(5.))
                            .rounded(crate::theme::radius::control())
                            .cursor_pointer()
                            .border_1()
                            .border_color(if selected {
                                pal.row_active_border
                            } else {
                                rgba(0x00000000)
                            })
                            .when(selected, |d| {
                                d.bg(pal.pill_active_bg)
                                    .text_color(fg)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                            })
                            .when(!selected, |d| {
                                d.text_color(muted)
                                    .hover(move |s| s.bg(row_hover).text_color(fg))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.dive_in_modal_tab = tab;
                                cx.notify();
                            }))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_center()
                                    .text_size(ui_px(11.5))
                                    .truncate()
                                    .child(tab.label(lang)),
                            )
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
                            .gap_2()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(modal_section_label(
                                crate::i18n::tr(lang, "CURSOR APPEARANCE", "APARIENCIA DEL CURSOR"),
                                muted,
                            ))
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new("cc-toggle-cursor")
                                            .xsmall()
                                            .rounded_full()
                                            .when(custom_cursor_on, |b| b.primary())
                                            .when(!custom_cursor_on, |b| b.ghost())
                                            .label(if custom_cursor_on {
                                                crate::i18n::tr(lang, "Custom Cursor: ON", "Cursor propio: ON")
                                            } else {
                                                crate::i18n::tr(lang, "Custom Cursor: OFF", "Cursor propio: OFF")
                                            })
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                pc_overlay::set_cursor_preferences(
                                                    !custom_cursor_on,
                                                    glow_on,
                                                    confirm_dest_on,
                                                );
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("cc-toggle-glow")
                                            .xsmall()
                                            .rounded_full()
                                            .when(glow_on, |b| b.primary())
                                            .when(!glow_on, |b| b.ghost())
                                            .label(if glow_on {
                                                crate::i18n::tr(lang, "Theme Under-Glow: ON", "Resplandor de tema: ON")
                                            } else {
                                                crate::i18n::tr(lang, "Theme Under-Glow: OFF", "Resplandor de tema: OFF")
                                            })
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                pc_overlay::set_cursor_preferences(
                                                    custom_cursor_on,
                                                    !glow_on,
                                                    confirm_dest_on,
                                                );
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("cc-speed-preset")
                                            .xsmall()
                                            .rounded_full()
                                            .outline()
                                            .label(match speed_preset {
                                                0 => crate::i18n::tr(lang, "Speed: Precise", "Velocidad: Precisa"),
                                                2 => crate::i18n::tr(lang, "Speed: Fastest", "Velocidad: Máxima"),
                                                _ => crate::i18n::tr(lang, "Speed: Default", "Velocidad: Normal"),
                                            })
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                pc_overlay::set_speed_preset((speed_preset + 1) % 3);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("cc-guide-mode")
                                            .xsmall()
                                            .rounded_full()
                                            .when(guide_on, |b| b.primary())
                                            .when(!guide_on, |b| b.ghost())
                                            .label(if guide_on {
                                                crate::i18n::tr(lang, "Guide Only: ON", "Solo Guía: ON")
                                            } else {
                                                crate::i18n::tr(lang, "Autonomous", "Autónomo")
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let next = !guide_on;
                                                this.live_voice.config.guide_only = next;
                                                let _ = live_voice::save_config(&this.live_voice.config);
                                                pc_overlay::set_guide_only(next);
                                                if let Some(ref h) = this.live_voice.handle {
                                                    h.send(LiveVoiceCommand::SetGuideOnly(next));
                                                }
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    // Fast Voice Dive In Control
                    .child(
                        v_flex()
                            .p_3()
                            .gap_2()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .child(modal_section_label(
                                        crate::i18n::tr(
                                            lang,
                                            "FAST VOICE CONTROL · DIVE IN",
                                            "CONTROL POR VOZ ULTRA-RÁPIDO · DIVE IN",
                                        ),
                                        muted,
                                    ))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                Button::new("cc-start-voice")
                                                    .xsmall()
                                                    .rounded_full()
                                                    .when(live_voice_on, |b| b.primary())
                                                    .when(!live_voice_on, |b| b.outline())
                                                    .icon(LucideIconName::Mic)
                                                    .label(if live_voice_on {
                                                        crate::i18n::tr(
                                                            lang,
                                                            "Stop Live Voice",
                                                            "Detener Voz en Vivo",
                                                        )
                                                    } else {
                                                        crate::i18n::tr(
                                                            lang,
                                                            "Start Live Voice",
                                                            "Iniciar Voz en Vivo",
                                                        )
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.toggle_live_voice(cx);
                                                    })),
                                            )
                                            .child(
                                                Button::new("cc-open-voice-cfg")
                                                    .xsmall()
                                                    .rounded_full()
                                                    .ghost()
                                                    .label(crate::i18n::tr(
                                                        lang,
                                                        "Voice Settings",
                                                        "Ajustes Voz",
                                                    ))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.open_live_voice_modal(cx);
                                                    })),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .whitespace_normal()
                                    .child(crate::i18n::tr(
                                        lang,
                                        "Talk to click buttons, open apps, scroll, or steer Cockpit Browser in milliseconds — instant local reflexes fire in <10ms and Gemini Live drives multi-step actions directly.",
                                        "Habla para hacer clic, abrir apps, desplazarte o controlar el navegador de Cockpit en milisegundos: los reflejos locales responden en <10ms y Voz en Vivo controla el PC directamente.",
                                    )),
                            )
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new("cc-voice-pc-toggle")
                                            .xsmall()
                                            .rounded_full()
                                            .when(voice_pc_on, |b| b.primary())
                                            .when(!voice_pc_on, |b| b.ghost())
                                            .label(if voice_pc_on {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Direct Voice Tools: ON",
                                                    "Herramientas PC por voz: ON",
                                                )
                                            } else {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Direct Voice Tools: OFF",
                                                    "Herramientas PC por voz: OFF",
                                                )
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let next = !this.live_voice.config.voice_computer_control;
                                                this.live_voice.config.voice_computer_control = next;
                                                let _ = live_voice::save_config(&this.live_voice.config);
                                                if let Some(ref h) = this.live_voice.handle {
                                                    h.send(LiveVoiceCommand::SetComputerControl(
                                                        next && this.pc_control,
                                                    ));
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("cc-voice-reflex-toggle")
                                            .xsmall()
                                            .rounded_full()
                                            .when(voice_reflex_on, |b| b.outline())
                                            .when(!voice_reflex_on, |b| b.ghost())
                                            .label(if voice_reflex_on {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Instant Reflexes (<10ms): ON",
                                                    "Reflejos instantáneos (<10ms): ON",
                                                )
                                            } else {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Instant Reflexes (<10ms): OFF",
                                                    "Reflejos instantáneos (<10ms): OFF",
                                                )
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.live_voice.config.voice_fast_reflexes =
                                                    !this.live_voice.config.voice_fast_reflexes;
                                                let _ = live_voice::save_config(&this.live_voice.config);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("cc-voice-vision-toggle")
                                            .xsmall()
                                            .rounded_full()
                                            .when(vision_on, |b| b.primary())
                                            .when(!vision_on, |b| b.ghost())
                                            .label(if vision_on {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Adaptive Screen Vision: ON",
                                                    "Visión adaptativa: ON",
                                                )
                                            } else {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Adaptive Screen Vision: OFF",
                                                    "Visión adaptativa: OFF",
                                                )
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let next = !this.live_voice.config.screen_vision_enabled;
                                                this.live_voice.config.screen_vision_enabled = next;
                                                let _ = live_voice::save_config(&this.live_voice.config);
                                                if let Some(ref h) = this.live_voice.handle {
                                                    h.send(LiveVoiceCommand::SetScreenVision(next));
                                                }
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .into_any_element(),
                DiveInModalTab::BrowserDom => v_flex()
                    .w_full()
                    .gap_3()
                    .child(
                        v_flex()
                            .p_3()
                            .gap_2p5()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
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
                                            .gap_1()
                                            .child(
                                                Button::new("cc-open-browser")
                                                    .xsmall()
                                                    .rounded_full()
                                                    .outline()
                                                    .label(crate::i18n::tr(
                                                        lang,
                                                        "Open Browser",
                                                        "Abrir navegador",
                                                    ))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.active_modal = None;
                                                        this.open_preview_panel(cx);
                                                    })),
                                            )
                                            .child(
                                                Button::new("cc-open-work-chrome")
                                                    .xsmall()
                                                    .rounded_full()
                                                    .ghost()
                                                    .label(crate::i18n::tr(
                                                        lang,
                                                        "Work Chrome :9223",
                                                        "Chrome Trabajo :9223",
                                                    ))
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
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new("cc-browser-engine")
                                            .xsmall()
                                            .rounded_full()
                                            .outline()
                                            .label(if prefer_cdp {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Default Engine: Chrome CDP (Real Auth)",
                                                    "Motor por defecto: Chrome CDP (Auth real)",
                                                )
                                            } else {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Default Engine: Native WebView (Isolated)",
                                                    "Motor por defecto: WebView nativo (Aislado)",
                                                )
                                            })
                                            .on_click(cx.listener(|_, _, _, cx| {
                                                let mut cfg = browser_snapshot::load_security_config();
                                                cfg.prefer_chrome_cdp = !cfg.prefer_chrome_cdp;
                                                let _ = browser_snapshot::save_security_config(&cfg);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("cc-browser-boxes")
                                            .xsmall()
                                            .rounded_full()
                                            .when(boxes_on, |b| b.primary())
                                            .when(!boxes_on, |b| b.ghost())
                                            .label(if boxes_on {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Bounding Boxes [1][2]: ON",
                                                    "Cajas DOM [1][2]: ON",
                                                )
                                            } else {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Bounding Boxes [1][2]: OFF",
                                                    "Cajas DOM [1][2]: OFF",
                                                )
                                            })
                                            .on_click(cx.listener(|_, _, _, cx| {
                                                let mut cfg = browser_snapshot::load_security_config();
                                                cfg.show_bounding_boxes = !cfg.show_bounding_boxes;
                                                let _ = browser_snapshot::save_security_config(&cfg);
                                                cx.notify();
                                            })),
                                    ),
                            )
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
                                                "Domain Allowlist (comma-separated, leave blank to allow all HTTPS & localhost):",
                                                "Lista blanca de dominios (separados por comas; vacío = permitir todo HTTPS y localhost):",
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
                                                    .xsmall()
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
                            .gap_2()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
                            .child(modal_section_label(
                                crate::i18n::tr(lang, "SAFETY GUARDRAILS", "GUARDARRAÍLES DE SEGURIDAD"),
                                muted,
                            ))
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new("cc-toggle-confirm")
                                            .xsmall()
                                            .rounded_full()
                                            .when(confirm_dest_on, |b| b.outline())
                                            .when(!confirm_dest_on, |b| b.ghost())
                                            .label(if confirm_dest_on {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Confirm Destructive/Payments: ON",
                                                    "Confirmar borrados/pagos: ON",
                                                )
                                            } else {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Confirm Destructive/Payments: OFF",
                                                    "Confirmar borrados/pagos: OFF",
                                                )
                                            })
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                pc_overlay::set_cursor_preferences(
                                                    custom_cursor_on,
                                                    glow_on,
                                                    !confirm_dest_on,
                                                );
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("cc-browser-auth-pause")
                                            .xsmall()
                                            .rounded_full()
                                            .when(pause_auth_on, |b| b.outline())
                                            .when(!pause_auth_on, |b| b.ghost())
                                            .label(if pause_auth_on {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Pause on Login/Pay: ON",
                                                    "Pausar en Login/Pago: ON",
                                                )
                                            } else {
                                                crate::i18n::tr(
                                                    lang,
                                                    "Pause on Login/Pay: OFF",
                                                    "Pausar en Login/Pago: OFF",
                                                )
                                            })
                                            .on_click(cx.listener(|_, _, _, cx| {
                                                let mut cfg = browser_snapshot::load_security_config();
                                                cfg.pause_on_auth_or_payment =
                                                    !cfg.pause_on_auth_or_payment;
                                                let _ = browser_snapshot::save_security_config(&cfg);
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    // OS Permissions Status
                    .child(
                        v_flex()
                            .p_3()
                            .gap_2()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .bg(tile_bg)
                            .border_1()
                            .border_color(pal.hairline)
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
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(status_dot(if ax_trusted {
                                                theme_pal.ok
                                            } else {
                                                theme_pal.warn
                                            }))
                                            .child(
                                                div()
                                                    .text_size(ui_px(11.))
                                                    .text_color(fg)
                                                    .child(if cfg!(target_os = "windows") {
                                                        crate::i18n::tr(
                                                            lang,
                                                            "Windows UI Automation & Native Overlay: Ready (0-screenshot fast mode)",
                                                            "UI Automation de Windows y Overlay nativo: Listo (modo rápido sin capturas)",
                                                        )
                                                    } else if cfg!(target_os = "linux") {
                                                        crate::i18n::tr(
                                                            lang,
                                                            "Linux AT-SPI2 / X11-Wayland Input & Overlay: Ready (0-screenshot fast mode)",
                                                            "Linux AT-SPI2 / Entrada X11-Wayland y Overlay: Listo (modo rápido sin capturas)",
                                                        )
                                                    } else if ax_trusted {
                                                        crate::i18n::tr(
                                                            lang,
                                                            "Accessibility Control: Ready (0-screenshot fast mode)",
                                                            "Control por Accesibilidad: Listo (modo rápido sin capturas)",
                                                        )
                                                    } else {
                                                        crate::i18n::tr(
                                                            lang,
                                                            "Accessibility Control: Needs macOS permission",
                                                            "Control por Accesibilidad: Requiere permiso en macOS",
                                                        )
                                                    }),
                                            ),
                                    )
                                    .when(cfg!(target_os = "macos"), |row| {
                                        row.child(
                                            Button::new("cc-open-ax-settings")
                                                .xsmall()
                                                .ghost()
                                                .rounded_full()
                                                .icon(LucideIconName::ExternalLink)
                                                .label(crate::i18n::tr(
                                                    lang,
                                                    "Open Accessibility",
                                                    "Abrir Accesibilidad",
                                                ))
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
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .child(status_dot(if screen_granted {
                                                theme_pal.ok
                                            } else {
                                                theme_pal.warn
                                            }))
                                            .child(
                                                div()
                                                    .text_size(ui_px(11.))
                                                    .text_color(muted)
                                                    .child(if screen_granted {
                                                        crate::i18n::tr(
                                                            lang,
                                                            "Screen Recording (optional canvas fallback): Granted",
                                                            "Grabación de pantalla (fallback opcional): Concedido",
                                                        )
                                                    } else {
                                                        crate::i18n::tr(
                                                            lang,
                                                            "Screen Recording (optional): Off — Accessibility-first mode works without it",
                                                            "Grabación de pantalla (opcional): Desactivado — Accesibilidad funciona sin esto",
                                                        )
                                                    }),
                                            ),
                                    )
                                    .when(cfg!(target_os = "macos"), |row| {
                                        row.child(
                                            Button::new("cc-open-screen-settings")
                                                .xsmall()
                                                .ghost()
                                                .rounded_full()
                                                .icon(LucideIconName::ExternalLink)
                                                .label(crate::i18n::tr(
                                                    lang,
                                                    "Screen Settings",
                                                    "Ajustes Pantalla",
                                                ))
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
