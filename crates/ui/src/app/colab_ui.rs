//! Interfaz nativa y acciones asíncronas de Google Colab GPU en Cockpit:
//! - Pill de estado en cabecera (con logo oficial de Colab cuando hay VM activa).
//! - Tarjeta interactiva + guía paso a paso ("¿Cómo funciona?") en `Usos`.
//! - Intérprete de `/colab start | run 3d | run audio | status | stop | idle`.

use crate::readability::ui_px;
use super::*;
use crate::bridge_icons::{bridge_visual_meta, render_bridge_icon};
use orchestrator_runtime::colab_runner::{
    self, Colab3dJobRequest, Colab3dModel, ColabAudioJobRequest, ColabAudioModel, ColabAudioTask,
    ColabGpu, ColabLlmSize, Glm53Tier,
};

pub(super) fn colab_brand_icon(size: f32, is_dark: bool) -> gpui::AnyElement {
    render_bridge_icon(bridge_visual_meta("colab"), size, is_dark)
}

fn format_remaining_countdown(secs: u64) -> String {
    let mins = secs / 60;
    let rem = secs % 60;
    if mins > 0 {
        format!("{mins}m {rem:02}s")
    } else {
        format!("{rem}s")
    }
}

fn colab_install_copy_cmd() -> &'static str {
    "uv tool install google-colab-cli && colab usage"
}

impl AgentCockpitApp {
    /// Refresca en segundo plano sesiones vivas y `CU/hr` de Google Colab sin bloquear el hilo UI.
    pub(in crate::app) fn refresh_colab_status_async(&mut self, cx: &mut Context<Self>) {
        if self.colab_busy {
            return;
        }
        self.colab_busy = true;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let snap = cx
                .background_executor()
                .spawn(async { colab_runner::refresh_status_snapshot() })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.colab_busy = false;
                this.colab_status = snap;
                cx.notify();
            });
        })
        .detach();
    }

    /// Inicia un perfil LLM adaptativo en Colab (`Auto` o tamaño elegido) y recarga modelos personalizados.
    pub(in crate::app) fn start_colab_llm_async(
        &mut self,
        size: ColabLlmSize,
        tier: Glm53Tier,
        gpu_override: Option<ColabGpu>,
        ctx_override: Option<u32>,
        announce_in_chat: bool,
        cx: &mut Context<Self>,
    ) {
        if self.colab_busy {
            self.colab_notice = Some(
                crate::i18n::t(
                    "A Google Colab operation is already in progress…",
                    "Ya hay una operación de Google Colab en curso…",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        let preview_plan = size.resolve_for(
            &self.colab_status.usage.eligible_gpus,
            &self.colab_status.usage.ineligible_gpus,
            self.colab_status.usage.remaining_cu,
            tier,
            gpu_override,
            ctx_override,
        );
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let target_desc = match &preview_plan {
            Ok(p) => {
                if is_en {
                    format!(
                        "{} · {} (0 GB on your PC; {})",
                        p.gpu.label(),
                        p.display_label,
                        if p.uses_maya {
                            "cold start ~10–20 min"
                        } else {
                            "startup ~1–3 min"
                        }
                    )
                } else {
                    format!(
                        "{} · {} (0 GB en tu PC; {})",
                        p.gpu.label(),
                        p.display_label,
                        if p.uses_maya {
                            "cold start ~10–20 min"
                        } else {
                            "arranque ~1–3 min"
                        }
                    )
                }
            }
            Err(_) => {
                if is_en {
                    format!("{} (adapting to your account)", size.detail_label())
                } else {
                    format!("{} (adaptando a tu cuenta)", size.detail_label())
                }
            }
        };
        self.colab_busy = true;
        self.colab_notice = Some(if is_en {
            format!("Provisioning Google Colab: {target_desc}…")
        } else {
            format!("Provisionando Google Colab: {target_desc}…")
        });
        if announce_in_chat {
            self.command_result(
                if is_en {
                    format!(
                        "Starting Google Colab LLM (`{target_desc}`)… Everything runs in cloud `/content` (0 GB on your PC). Local tunnel: `http://{}:{}`.", std::net::Ipv4Addr::LOCALHOST, colab_runner::DEFAULT_COLAB_LLM_PORT
                    )
                } else {
                    format!(
                        "Iniciando Google Colab LLM (`{target_desc}`)… Todo corre en `/content` de la nube (0 GB en tu PC). Túnel local: `http://{}:{}`.", std::net::Ipv4Addr::LOCALHOST, colab_runner::DEFAULT_COLAB_LLM_PORT
                    )
                },
                cx,
            );
        }
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    colab_runner::start_llm_adaptive(size, tier, gpu_override, ctx_override, None)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.colab_busy = false;
                this.custom_models = models::load_custom_models();
                match res {
                    Ok(snap) => {
                        let model = snap
                            .state
                            .model_id
                            .clone()
                            .unwrap_or_else(|| size.model_id(tier));
                        let gpu_lbl = snap.active_gpu_label();
                        let msg = if crate::i18n::current() == crate::i18n::UiLanguage::En {
                            format!(
                                "Google Colab ({gpu_lbl}) ready: model `{model}` registered in selector (127.0.0.1:{} · auto-stop {} min).",
                                snap.state.local_port, snap.state.idle_timeout_mins
                            )
                        } else {
                            format!(
                                "Google Colab ({gpu_lbl}) listo: modelo `{model}` registrado en el selector (127.0.0.1:{} · auto-stop {} min).",
                                snap.state.local_port, snap.state.idle_timeout_mins
                            )
                        };
                        this.colab_status = snap;
                        this.colab_notice = Some(msg.clone());
                        if announce_in_chat {
                            this.command_result(msg, cx);
                        }
                    }
                    Err(e) => {
                        this.colab_status = colab_runner::cached_status_snapshot();
                        this.colab_notice = Some(crate::i18n::format_text!("Colab error. {e}", "Colab error: {e}"));
                        if announce_in_chat {
                            let err_msg = if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                format!("Could not start Colab LLM: {e}")
                            } else {
                                format!("No se pudo iniciar Colab LLM: {e}")
                            };
                            this.command_result(err_msg, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Cambia el tamaño LLM preferido (`Auto`, `Small`, `Medium`, `Large`, `Ultra`) y lo persiste.
    pub(in crate::app) fn set_colab_llm_preference(
        &mut self,
        size: ColabLlmSize,
        tier: Option<Glm53Tier>,
        cx: &mut Context<Self>,
    ) {
        match colab_runner::set_preferred_llm_size(size, tier) {
            Ok(st) => {
                self.colab_status.state = st;
                let supported = size.is_supported_by(
                    &self.colab_status.usage.eligible_gpus,
                    &self.colab_status.usage.ineligible_gpus,
                );
                let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
                self.colab_notice = if supported {
                    Some(if is_en {
                        format!("Selected Colab size: {}.", size.detail_label())
                    } else {
                        format!("Tamaño Colab seleccionado: {}.", size.detail_label())
                    })
                } else if is_en {
                    Some(format!(
                        "{} is not enabled on your current account (enabled: {}). Use `Auto` or `Light · T4`.",
                        size.short_label(),
                        self.colab_status.usage.eligible_gpus_summary()
                    ))
                } else {
                    Some(format!(
                        "{} no está habilitado en tu cuenta actual (habilitadas: {}). Usa `Auto` o `Ligero · T4`.",
                        size.short_label(),
                        self.colab_status.usage.eligible_gpus_summary()
                    ))
                };
            }
            Err(e) => {
                self.colab_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                    format!("Could not save Colab size: {e}")
                } else {
                    format!("No se pudo guardar tamaño Colab: {e}")
                });
            }
        }
        cx.notify();
    }

    /// Parada forzada de sesiones Colab con verificación estricta `0.00 CU/hr`.
    pub(in crate::app) fn stop_colab_async(
        &mut self,
        session_id: Option<String>,
        announce_in_chat: bool,
        cx: &mut Context<Self>,
    ) {
        self.colab_busy = true;
        self.colab_notice = Some(
            crate::i18n::t(
                "Stopping Colab tunnels & VM (verifying 0.00 CU/hr)…",
                "Deteniendo túneles y VM Colab (verificando 0.00 CU/hr)…",
            )
            .into(),
        );
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    colab_runner::stop_session(session_id.as_deref())
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.colab_busy = false;
                this.custom_models = models::load_custom_models();
                match res {
                    Ok(snap) => {
                        let verified = if snap.zero_burn_verified {
                            crate::i18n::t(
                                "Verified: 0.00 CU/hr (0 active sessions).",
                                "Verificado: 0.00 CU/hr (0 sesiones activas).",
                            )
                        } else {
                            crate::i18n::t(
                                "Warning: `colab usage` still shows active consumption.",
                                "Atención: `colab usage` aún muestra consumo activo.",
                            )
                        };
                        let msg = if crate::i18n::current() == crate::i18n::UiLanguage::En {
                            format!("Google Colab stopped. {verified}")
                        } else {
                            format!("Google Colab detenido. {verified}")
                        };
                        this.colab_status = snap;
                        this.colab_notice = Some(msg.clone());
                        if announce_in_chat {
                            this.command_result(msg, cx);
                        }
                    }
                    Err(e) => {
                        this.colab_status = colab_runner::cached_status_snapshot();
                        let msg = if crate::i18n::current() == crate::i18n::UiLanguage::En {
                            format!("Notice while stopping Colab: {e}")
                        } else {
                            format!("Aviso al detener Colab: {e}")
                        };
                        this.colab_notice = Some(msg.clone());
                        if announce_in_chat {
                            this.command_result(msg, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Cambia el timeout de auto-stop por inactividad (5..120 min).
    pub(in crate::app) fn set_colab_idle_timeout(&mut self, mins: u32, cx: &mut Context<Self>) {
        match colab_runner::set_idle_timeout_mins(mins) {
            Ok(st) => {
                self.colab_status.state = st;
                self.colab_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                    format!(
                        "Colab auto-stop set to {} min of inactivity.",
                        self.colab_status.state.idle_timeout_mins
                    )
                } else {
                    format!(
                        "Auto-stop de Colab configurado en {} min sin actividad.",
                        self.colab_status.state.idle_timeout_mins
                    )
                });
            }
            Err(e) => {
                self.colab_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                    format!("Could not save auto-stop: {e}")
                } else {
                    format!("No se pudo guardar auto-stop: {e}")
                });
            }
        }
        cx.notify();
    }

    /// Intérprete del comando de chat `/colab ...`.
    pub(in crate::app) fn execute_colab_slash(&mut self, args: &str, cx: &mut Context<Self>) {
        let trimmed = args.trim();
        if trimmed.is_empty() {
            self.modal_standalone = true;
            self.active_modal = Some(ActiveModal::Colab);
            self.refresh_colab_status_async(cx);
            cx.notify();
            return;
        }
        let Some(parts) = colab_words(trimmed) else {
            self.command_result(crate::i18n::t("Close the quote in the file path.", "Cierra las comillas de la ruta.").into(), cx);
            return;
        };
        let sub = parts.first().copied().unwrap_or("help").to_ascii_lowercase();
        let ws = self.current_project().display().to_string();

        match sub.as_str() {
            "" | "help" | "ayuda" | "guia" | "guía" => {
                let help = colab_runner::format_help_markdown(&self.colab_status);
                self.command_result(help, cx);
                self.refresh_colab_status_async(cx);
            }
            "status" | "estado" => {
                self.command_result("Consultando `colab sessions` y `colab usage`…".into(), cx);
                self.colab_busy = true;
                cx.notify();
                cx.spawn(async move |weak, cx| {
                    let snap = cx
                        .background_executor()
                        .spawn(async { colab_runner::refresh_status_snapshot() })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        this.colab_busy = false;
                        let summary = format_colab_status_report(&snap);
                        this.colab_status = snap;
                        this.command_result(summary, cx);
                        cx.notify();
                    });
                })
                .detach();
            }
            "start" | "iniciar" => {
                let mut size = self.colab_status.state.preferred_llm_size;
                let mut tier = self.colab_status.state.preferred_glm53_tier;
                let mut gpu_override: Option<ColabGpu> = None;
                let rest = parts.get(1..).unwrap_or(&[]);
                let mut i = 0;
                while i < rest.len() {
                    if rest[i] == "--gpu" && i + 1 < rest.len() {
                        gpu_override = ColabGpu::parse(rest[i + 1]);
                        i += 2;
                        continue;
                    }
                    if let Some(s) = ColabLlmSize::parse(rest[i]) {
                        size = s;
                    } else if let Some(t) = Glm53Tier::parse(rest[i]) {
                        tier = t;
                    } else if let Some(g) = ColabGpu::parse(rest[i]) {
                        gpu_override = Some(g);
                    }
                    i += 1;
                }
                self.start_colab_llm_async(size, tier, gpu_override, None, true, cx);
            }
            "stop" | "detener" | "parar" => {
                let sid = parts.get(1).map(|s| (*s).to_string());
                self.stop_colab_async(sid, true, cx);
            }
            "idle" | "timeout" | "autostop" => {
                let Some(mins) = parts.get(1).and_then(|s| s.parse::<u32>().ok()) else {
                    self.command_result(
                        format!(
                            "Auto-stop actual: **{} min**. Cambia con `/colab idle 15` (rango 5–120 min).",
                            self.colab_status.state.idle_timeout_mins
                        ),
                        cx,
                    );
                    return;
                };
                self.set_colab_idle_timeout(mins, cx);
                self.command_result(
                    format!(
                        "Auto-stop de Google Colab actualizado a **{} min** sin actividad.",
                        self.colab_status.state.idle_timeout_mins
                    ),
                    cx,
                );
            }
            "run" => {
                let Some(kind) = parts.get(1).map(|s| s.to_ascii_lowercase()) else {
                    self.command_result(
                        "Usa `/colab run media <upscale|cutout|transcribe|video> archivo`, `/colab run 3d foto.png` o `/colab run audio stems mezcla.wav`.".into(),
                        cx,
                    );
                    return;
                };
                let rest = parts.get(2..).unwrap_or(&[]);
                if kind == "3d" {
                    if rest.is_empty() {
                        self.command_result(
                            "Uso: `/colab run 3d <imagen.png|prompt> [salida.glb] [--model hunyuan3d2|trellis|triposg] [--gpu auto|t4|l4|a100|h100|g4]`".into(),
                            cx,
                        );
                        return;
                    }
                    let req = parse_slash_3d_args(rest, ws);
                    let gpu_label = req.gpu.map(|g| g.label()).unwrap_or("Auto");
                    self.command_result(
                        format!(
                            "Lanzando job 3D efímero en Colab ({} · {}) -> `{}`. La VM se apagará sola al terminar.",
                            req.model.label(),
                            gpu_label,
                            req.output_path
                        ),
                        cx,
                    );
                    self.colab_busy = true;
                    cx.notify();
                    cx.spawn(async move |weak, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move { colab_runner::run_3d_job(req) })
                            .await;
                        let _ = weak.update(cx, |this, cx| {
                            this.colab_busy = false;
                            this.colab_status = colab_runner::cached_status_snapshot();
                            match res {
                                Ok(r) => this.command_result(r.summary, cx),
                                Err(e) => this.command_result(format!("Error en Colab 3D: {e}"), cx),
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                } else if kind == "media" {
                    if !(2..=3).contains(&rest.len()) {
                        self.command_result("/colab run media <upscale|cutout|transcribe|video> input [output]".into(), cx);
                        return;
                    }
                    let task = rest[0].to_ascii_lowercase();
                    let input = rest[1].to_owned();
                    let output = rest.get(2).map(|s| s.to_string());
                    self.colab_busy = true;
                    cx.notify();
                    cx.spawn(async move |weak, cx| {
                        let res = cx.background_executor().spawn(async move {
                            colab_runner::run_media_job(&task, &input, output.as_deref(), None, Some(&ws))
                        }).await;
                        let _ = weak.update(cx, |this, cx| {
                            this.colab_busy = false;
                            this.colab_status = colab_runner::cached_status_snapshot();
                            this.command_result(match res {
                                Ok(job) => job.summary,
                                Err(e) => format!("Colab: {e}"),
                            }, cx);
                            cx.notify();
                        });
                    }).detach();
                } else if kind == "audio" {
                    if rest.len() < 2 {
                        self.command_result(
                            "Uso: `/colab run audio <sfx|music|tts|stems> <prompt o ruta> [salida.wav]`".into(),
                            cx,
                        );
                        return;
                    }
                    let req = parse_slash_audio_args(rest, ws);
                    let gpu_label = req.gpu.map(|g| g.label()).unwrap_or("Auto");
                    self.command_result(
                        format!(
                            "Lanzando job Audio efímero en Colab ({:?} · {}) -> `{}`. La VM se apagará sola al terminar.",
                            req.task,
                            gpu_label,
                            req.output_path
                        ),
                        cx,
                    );
                    self.colab_busy = true;
                    cx.notify();
                    cx.spawn(async move |weak, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move { colab_runner::run_audio_job(req) })
                            .await;
                        let _ = weak.update(cx, |this, cx| {
                            this.colab_busy = false;
                            this.colab_status = colab_runner::cached_status_snapshot();
                            match res {
                                Ok(r) => this.command_result(r.summary, cx),
                                Err(e) => {
                                    this.command_result(format!("Error en Colab Audio: {e}"), cx)
                                }
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                } else {
                    self.command_result(
                        format!(
                            "Perfil `{kind}` no reconocido en `/colab run`. Usa `3d`, `audio` o `media`."
                        ),
                        cx,
                    );
                }
            }
            _ => {
                let help = colab_runner::format_help_markdown(&self.colab_status);
                self.command_result(help, cx);
            }
        }
    }

    /// Pill compacto en la cabecera cuando hay una VM Colab GPU encendida o consumiendo Compute Units.
    pub(in crate::app) fn render_colab_header_pill(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.colab_status.has_live_gpu() {
            return None;
        }
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let gpu_lbl = self.colab_status.active_gpu_label();
        let rate = self.colab_status.usage.cu_per_hour;
        let label = if rate > 0.001 {
            format!("{gpu_lbl} · {rate:.2}/hr")
        } else {
            format!("{gpu_lbl} · {}", self.colab_status.state.phase.label_es())
        };
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let idle_note = self
            .colab_status
            .idle_remaining_secs
            .map(|s| {
                if is_en {
                    format!("\nAuto-stop in {}", format_remaining_countdown(s))
                } else {
                    format!("\nAuto-stop en {}", format_remaining_countdown(s))
                }
            })
            .unwrap_or_default();
        let tip = if is_en {
            format!(
                "Google Colab GPU active ({gpu_lbl} · {rate:.2} CU/hr){idle_note}\nClick to view details or stop in 1 click (0.00 CU/hr)"
            )
        } else {
            format!(
                "Google Colab GPU activa ({gpu_lbl} · {rate:.2} CU/hr){idle_note}\nClic para ver detalles o detener en 1 clic (0.00 CU/hr)"
            )
        };
        let row_hover = pal.row_hover;

        Some(
            h_flex()
                .id("header-colab-gpu-pill")
                .flex_shrink_0()
                .h(ui_px(crate::theme::controls::HEADER_CTRL_SIZE))
                .px_1p5()
                .gap_1p5()
                .rounded_full()
                .items_center()
                .cursor_pointer()
                .hover(move |s| s.bg(row_hover))
                .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.modal_standalone = true;
                    this.active_modal = Some(ActiveModal::Colab);
                    this.refresh_colab_status_async(cx);
                    cx.notify();
                }))
                .child(colab_brand_icon(13.5, is_dark))
                .child(
                    div()
                        .text_size(ui_px(10.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child(label),
                )
                .into_any_element(),
        )
    }

    /// Tarjeta nativa de Google Colab GPU dentro de `Usos` (logo oficial, métricas, controles y guía clara).
    pub(in crate::app) fn render_colab_usage_card(
        &self,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pal = floating_palette(is_dark);
        let theme_pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let surface = modal_surface_bg(is_dark);
        let tile_bg = modal_tile_bg(is_dark);
        let row_hover = pal.row_hover;

        let snap = &self.colab_status;
        let live = snap.has_live_gpu();
        let accent_bg = if is_dark {
            rgba(0xF9AB0018)
        } else {
            rgba(0xF9AB0022)
        };
        let accent_border = if live {
            if is_dark {
                rgba(0xF9AB0066)
            } else {
                rgba(0xE8710A77)
            }
        } else {
            pal.hairline
        };
        let status_col = if live {
            theme_pal.warn
        } else if snap.zero_burn_verified {
            theme_pal.ok
        } else {
            rgb(0x94a3b8)
        };
        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let status_label = if live {
            format!(
                "{} · {} · {:.2} CU/hr",
                snap.state.phase.label_es(),
                snap.active_gpu_label(),
                snap.usage.cu_per_hour
            )
        } else {
            crate::i18n::t("Off · 0.00 CU/hr", "Apagada · 0.00 CU/hr").into()
        };
        let session_text = snap
            .sessions
            .first()
            .map(|s| s.id.clone())
            .or_else(|| snap.state.session_id.clone())
            .unwrap_or_else(|| crate::i18n::t("None", "Ninguna").into());
        let remaining_cu_text = snap
            .usage
            .remaining_cu
            .map(|cu| format!("{cu:.1} CU"))
            .unwrap_or_else(|| "—".into());
        let idle_text = if let Some(rem) = snap.idle_remaining_secs {
            if is_en {
                format!("In {}", format_remaining_countdown(rem))
            } else {
                format!("En {}", format_remaining_countdown(rem))
            }
        } else {
            format!("{} min", snap.state.idle_timeout_mins)
        };
        let cli_badge = if snap.cli_available {
            if is_en {
                format!("CLI ready ({})", snap.cli_mode)
            } else {
                format!("CLI listo ({})", snap.cli_mode)
            }
        } else {
            crate::i18n::t("Install colab CLI", "Instalar colab CLI").into()
        };
        let show_guide = self.colab_guide_open || (!snap.cli_available && !live);
        let current_idle = snap.state.idle_timeout_mins;
        let selected_size = snap.state.preferred_llm_size;
        let selected_tier = snap.state.preferred_glm53_tier;
        let eligible_summary = snap.usage.eligible_gpus_summary();
        let resolved_plan = selected_size.resolve_for(
            &snap.usage.eligible_gpus,
            &snap.usage.ineligible_gpus,
            snap.usage.remaining_cu,
            selected_tier,
            None,
            None,
        );
        let (start_label, start_tooltip, start_enabled) = match &resolved_plan {
            Ok(plan) => {
                let model_tag = match plan.effective_size {
                    ColabLlmSize::Small | ColabLlmSize::Auto => "7B",
                    ColabLlmSize::Medium => "14B",
                    ColabLlmSize::Large => "32B",
                    ColabLlmSize::Ultra => "GLM-5.3",
                };
                (
                    if is_en {
                        format!("Start ({} · {})", plan.gpu.short_label(), model_tag)
                    } else {
                        format!("Iniciar ({} · {})", plan.gpu.short_label(), model_tag)
                    },
                    if is_en {
                        format!(
                            "Provisions Colab {} ({}, {}K ctx), opens local tunnel 127.0.0.1:{}, and registers it in the model picker",
                            plan.gpu.label(),
                            plan.display_label,
                            plan.ctx / 1024,
                            snap.state.local_port
                        )
                    } else {
                        format!(
                            "Provisiona Colab {} ({}, {}K ctx), abre túnel local 127.0.0.1:{} y lo registra en el selector",
                            plan.gpu.label(),
                            plan.display_label,
                            plan.ctx / 1024,
                            snap.state.local_port
                        )
                    },
                    true,
                )
            }
            Err(reason) => (
                if is_en {
                    format!("Unavailable ({})", selected_size.short_label())
                } else {
                    format!("No disponible ({})", selected_size.short_label())
                },
                reason.clone(),
                false,
            ),
        };
        let show_ultra_tiers = matches!(selected_size, ColabLlmSize::Ultra)
            || resolved_plan
                .as_ref()
                .is_ok_and(|p| p.effective_size == ColabLlmSize::Ultra);
        let install_cmd = colab_install_copy_cmd().to_string();

        v_flex()
            .w_full()
            .p_3p5()
            .gap_2p5()
            .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(surface)
            .border_1()
            .border_color(accent_border)
            // ── Cabecera con logo Google Colab + estado + botones 1-clic ──
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                div()
                                    .size(ui_px(34.))
                                    .rounded(crate::theme::radius::control())
                                    .bg(accent_bg)
                                    .border_1()
                                    .border_color(rgba(0xF9AB0044))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_shrink_0()
                                    .child(colab_brand_icon(22.0, is_dark)),
                            )
                            .child(
                                v_flex()
                                    .gap_0p5()
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap_1p5()
                                            .flex_wrap()
                                            .child(
                                                div()
                                                    .text_size(ui_px(13.))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child("Google Colab GPU"),
                                            )
                                            .child(
                                                h_flex()
                                                    .px_1p5()
                                                    .py(ui_px(1.5))
                                                    .gap_1()
                                                    .items_center()
                                                    .rounded_full()
                                                    .bg(tile_bg)
                                                    .border_1()
                                                    .border_color(pal.hairline)
                                                    .child(status_dot(status_col))
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(10.))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(fg)
                                                            .child(status_label),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .px_1p5()
                                                    .py(ui_px(1.5))
                                                    .rounded_full()
                                                    .bg(accent_bg)
                                                    .text_size(ui_px(9.5))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(if is_dark {
                                                        rgb(0xFBBF24)
                                                    } else {
                                                        rgb(0xB45309)
                                                    })
                                                    .child(crate::i18n::t("0 GB on your PC", "0 GB en tu PC")),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(11.))
                                            .text_color(muted)
                                            .child(crate::i18n::t(
                                                "Cloud GPU adaptive to your account (free T4, Pro L4/A100, or Pro+ G4) for LLM, 3D (.glb), and ephemeral Audio.",
                                                "GPU en la nube adaptable a tu cuenta (T4 gratis, L4/A100 Pro o G4 Pro+) para LLM, 3D (.glb) y Audio efímero.",
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .flex_wrap()
                            .child(
                                Button::new("colab-card-guide-toggle")
                                    .xsmall()
                                    .ghost()
                                    .label(if show_guide {
                                        crate::i18n::t("Hide guide", "Ocultar guía")
                                    } else {
                                        crate::i18n::t("How does it work?", "¿Cómo funciona?")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.colab_guide_open = !this.colab_guide_open;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("colab-card-refresh")
                                    .xsmall()
                                    .outline()
                                    .icon(LucideIconName::RefreshCw)
                                    .label(crate::i18n::t("Refresh", "Actualizar"))
                                    .disabled(self.colab_busy)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_colab_status_async(cx);
                                    })),
                            )
                            .when(!live, |row| {
                                row.child(
                                    Button::new("colab-card-start-llm")
                                        .xsmall()
                                        .primary()
                                        .label(start_label.clone())
                                        .disabled(self.colab_busy || !start_enabled)
                                        .tooltip(start_tooltip.clone())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.start_colab_llm_async(
                                                selected_size,
                                                selected_tier,
                                                None,
                                                None,
                                                false,
                                                cx,
                                            );
                                        })),
                                )
                            })
                            .child(
                                Button::new("colab-card-stop-all")
                                    .xsmall()
                                    .outline()
                                    .label(crate::i18n::t("Stop (0.00/hr)", "Detener (0.00/hr)"))
                                    .disabled(self.colab_busy)
                                    .tooltip(crate::i18n::t(
                                        "Stops the Cockpit session and checks Colab usage",
                                        "Detiene la sesión de Cockpit y consulta el consumo de Colab",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.stop_colab_async(None, false, cx);
                                    })),
                            ),
                    ),
            )
            // ── Fila de telemetría rápida + selector de Auto-stop ──
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(colab_metric_chip(crate::i18n::t("SESSION", "SESIÓN"), &session_text, tile_bg, pal.hairline, fg, muted))
                    .child(colab_metric_chip(
                        "GPU",
                        &snap.active_gpu_label(),
                        tile_bg,
                        pal.hairline,
                        fg,
                        muted,
                    ))
                    .child(colab_metric_chip(
                        crate::i18n::t("ELIGIBLE", "HABILITADAS"),
                        &eligible_summary,
                        tile_bg,
                        pal.hairline,
                        fg,
                        muted,
                    ))
                    .child(colab_metric_chip(
                        crate::i18n::t("BURN", "CONSUMO"),
                        &format!("{:.2} CU/hr", snap.usage.cu_per_hour),
                        tile_bg,
                        pal.hairline,
                        fg,
                        muted,
                    ))
                    .child(colab_metric_chip(
                        "BALANCE",
                        &remaining_cu_text,
                        tile_bg,
                        pal.hairline,
                        fg,
                        muted,
                    ))
                    .child(colab_metric_chip(
                        "AUTO-STOP",
                        &idle_text,
                        tile_bg,
                        pal.hairline,
                        fg,
                        muted,
                    ))
                    .child(
                        h_flex()
                            .ml_auto()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .text_color(muted)
                                    .child(crate::i18n::t("Idle:", "Inactividad:")),
                            )
                            .children([15u32, 20u32, 30u32].into_iter().map(|mins| {
                                let selected = current_idle == mins;
                                div()
                                    .id(("colab-idle-preset", mins as usize))
                                    .px_1p5()
                                    .py(ui_px(2.))
                                    .rounded(crate::theme::radius::compact())
                                    .cursor_pointer()
                                    .text_size(ui_px(10.))
                                    .border_1()
                                    .border_color(if selected {
                                        pal.row_active_border
                                    } else {
                                        pal.hairline
                                    })
                                    .when(selected, |d| {
                                        d.bg(pal.pill_active_bg)
                                            .text_color(fg)
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                    })
                                    .when(!selected, |d| {
                                        d.bg(tile_bg)
                                            .text_color(muted)
                                            .hover(move |s| s.bg(row_hover).text_color(fg))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_colab_idle_timeout(mins, cx);
                                    }))
                                    .child(format!("{mins}m"))
                            })),
                    ),
            )
            // ── Selector de tamaño LLM adaptativo (Auto / T4 / L4 / A100 / G4) ──
            .child(
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .flex_wrap()
                    .items_center()
                    .child(
                        div()
                            .text_size(ui_px(10.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(crate::i18n::t("LLM Size:", "Tamaño LLM:")),
                    )
                    .children(ColabLlmSize::SELECTABLE.iter().copied().enumerate().map(
                        |(ix, size)| {
                            let is_selected = selected_size == size;
                            let supported = size.is_supported_by(
                                &snap.usage.eligible_gpus,
                                &snap.usage.ineligible_gpus,
                            );
                            let tip = if supported {
                                size.detail_label().to_string()
                            } else if is_en {
                                format!(
                                    "{} · Not enabled on your account (available: {})",
                                    size.detail_label(),
                                    eligible_summary
                                )
                            } else {
                                format!(
                                    "{} · No habilitado en tu cuenta (disponible: {})",
                                    size.detail_label(),
                                    eligible_summary
                                )
                            };
                            div()
                                .id(("colab-size-preset", ix))
                                .px_2()
                                .py(ui_px(2.5))
                                .rounded(crate::theme::radius::compact())
                                .cursor_pointer()
                                .text_size(ui_px(10.))
                                .border_1()
                                .border_color(if is_selected {
                                    pal.row_active_border
                                } else {
                                    pal.hairline
                                })
                                .when(is_selected, |d| {
                                    d.bg(pal.pill_active_bg)
                                        .text_color(fg)
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                })
                                .when(!is_selected && supported, |d| {
                                    d.bg(tile_bg)
                                        .text_color(muted)
                                        .hover(move |s| s.bg(row_hover).text_color(fg))
                                })
                                .when(!is_selected && !supported, |d| {
                                    d.bg(tile_bg).text_color(muted).opacity(0.45)
                                })
                                .tooltip(move |w, cx| make_wrapped_tooltip(tip.clone(), w, cx))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_colab_llm_preference(size, None, cx);
                                }))
                                .child(size.short_label())
                        },
                    ))
                    .when(show_ultra_tiers, |row| {
                        row.child(
                            h_flex()
                                .ml_auto()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(ui_px(10.))
                                        .text_color(muted)
                                        .child("GLM-5.3:"),
                                )
                                .children(
                                    [Glm53Tier::T251, Glm53Tier::T305, Glm53Tier::T405]
                                        .into_iter()
                                        .enumerate()
                                        .map(|(ix, tier)| {
                                            let active = selected_tier == tier;
                                            div()
                                                .id(("colab-ultra-tier", ix))
                                                .px_1p5()
                                                .py(ui_px(2.))
                                                .rounded(crate::theme::radius::compact())
                                                .cursor_pointer()
                                                .text_size(ui_px(10.))
                                                .border_1()
                                                .border_color(if active {
                                                    pal.row_active_border
                                                } else {
                                                    pal.hairline
                                                })
                                                .when(active, |d| {
                                                    d.bg(pal.pill_active_bg)
                                                        .text_color(fg)
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                })
                                                .when(!active, |d| {
                                                    d.bg(tile_bg)
                                                        .text_color(muted)
                                                        .hover(move |s| {
                                                            s.bg(row_hover).text_color(fg)
                                                        })
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.set_colab_llm_preference(
                                                        selected_size,
                                                        Some(tier),
                                                        cx,
                                                    );
                                                }))
                                                .child(tier.code())
                                        }),
                                ),
                        )
                    }),
            )
            // ── Aviso vivo limpio (solo acciones activas de esta sesión; nunca errores crudos persistidos) ──
            .when_some(self.colab_notice.clone(), |col, raw_notice| {
                let low = raw_notice.to_ascii_lowercase();
                let clean_notice = if low.contains("http 503")
                    || low.contains("colab new")
                    || low.contains("while allocating")
                {
                    crate::i18n::t(
                        "Google Colab GPU is temporarily unavailable. Try again in a moment or pick another GPU size.",
                        "La GPU de Google Colab no está disponible en este momento. Intenta de nuevo en unos minutos o elige otro tamaño.",
                    )
                    .to_string()
                } else {
                    raw_notice
                };
                col.child(
                    h_flex()
                        .w_full()
                        .px_2p5()
                        .py_1p5()
                        .gap_2()
                        .items_center()
                        .justify_between()
                        .rounded(crate::theme::radius::control())
                        .bg(tile_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(ui_px(11.))
                                .text_color(fg)
                                .child(clean_notice),
                        )
                        .child(
                            div()
                                .id("colab-notice-dismiss")
                                .flex_shrink_0()
                                .size(ui_px(18.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(row_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.colab_notice = None;
                                    cx.notify();
                                }))
                                .child(Icon::new(LucideIconName::Close).size(ui_px(10.)).text_color(muted)),
                        ),
                )
            })
            // ── Guía explicativa clara ("¿Cómo funciona?") ──
            .when(show_guide, |col| {
                col.child(
                    v_flex()
                        .w_full()
                        .p_2p5()
                        .gap_2()
                        .rounded(crate::theme::radius::control())
                        .bg(tile_bg)
                        .border_1()
                        .border_color(pal.hairline)
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .flex_wrap()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_size(ui_px(11.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(crate::i18n::t(
                                            "How does Google Colab GPU work in Cockpit?",
                                            "¿Cómo funciona Google Colab GPU en Cockpit?",
                                        )),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .px_1p5()
                                                .py(ui_px(1.5))
                                                .rounded_full()
                                                .bg(surface)
                                                .border_1()
                                                .border_color(pal.hairline)
                                                .text_size(ui_px(9.5))
                                                .text_color(if snap.cli_available {
                                                    theme_pal.ok
                                                } else {
                                                    theme_pal.warn
                                                })
                                                .child(cli_badge),
                                        )
                                        .child(
                                            Button::new("colab-copy-install-cmd")
                                                .xsmall()
                                                .outline()
                                                .icon(LucideIconName::Copy)
                                                .label(crate::i18n::t("Copy CLI setup", "Copiar setup CLI"))
                                                .tooltip(crate::i18n::t(
                                                    "Copies the command to install and authenticate google-colab-cli",
                                                    "Copia el comando para instalar y autenticar google-colab-cli",
                                                ))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.write_to_clipboard(
                                                        gpui::ClipboardItem::new_string(
                                                            install_cmd.clone(),
                                                        ),
                                                    );
                                                    this.colab_notice = Some(
                                                        crate::i18n::t(
                                                            "Install command for `google-colab-cli` copied to clipboard.",
                                                            "Comando de instalación de `google-colab-cli` copiado al portapapeles.",
                                                        )
                                                        .into(),
                                                    );
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new("colab-open-web")
                                                .xsmall()
                                                .ghost()
                                                .icon(LucideIconName::ExternalLink)
                                                .label(crate::i18n::t("Open Colab", "Abrir Colab"))
                                                .on_click(cx.listener(|_, _, _, _| {
                                                    let _ = orchestrator_runtime::browser_open::open_url(
                                                        "https://colab.research.google.com/",
                                                    );
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .flex_wrap()
                                .child(colab_profile_explain_tile(
                                    crate::i18n::t(
                                        "1. Adaptive LLM (Free T4 → G4 96GB)",
                                        "1. LLM Adaptativo (T4 Gratis → G4 96GB)",
                                    ),
                                    crate::i18n::t(
                                        "In Auto mode, detects your Colab plan: Light 7B on T4 (Free/Pro), Medium 14B on L4, Large 32B on A100/H100, or Ultra GLM-5.3 on G4. Weights in /content (0 GB on PC), tunnel only on 127.0.0.1:18100.",
                                        "En Auto detecta tu plan de Colab: Ligero 7B en T4 (Gratis/Pro), Medio 14B en L4, Grande 32B en A100/H100 o Ultra GLM-5.3 en G4. Pesos en /content (0 GB en PC), solo túnel 127.0.0.1:18100.",
                                    ),
                                    "/colab start auto",
                                    surface,
                                    pal.hairline,
                                    fg,
                                    muted,
                                ))
                                .child(colab_profile_explain_tile(
                                    crate::i18n::t(
                                        "2. Ephemeral 3D (Hunyuan3D-2 / TRELLIS)",
                                        "2. 3D Efímero (Hunyuan3D-2 / TRELLIS)",
                                    ),
                                    crate::i18n::t(
                                        "Generates .glb from image or prompt adapting GPU to your account (L4/A100/G4 or T4), downloads to project, applies optional Roblox polish, and shuts down the VM automatically.",
                                        "Genera .glb desde imagen o prompt adaptando GPU según tu cuenta (L4/A100/G4 o T4), descarga al proyecto, aplica polish Roblox opcional y apaga la VM sola.",
                                    ),
                                    "/colab run 3d hero.png out.glb",
                                    surface,
                                    pal.hairline,
                                    fg,
                                    muted,
                                ))
                                .child(colab_profile_explain_tile(
                                    crate::i18n::t(
                                        "3. Ephemeral Audio (SFX / Music / TTS / Stems)",
                                        "3. Audio Efímero (SFX / Música / TTS / Stems)",
                                    ),
                                    crate::i18n::t(
                                        "Runs AudioGen, Stable Audio, ACE-Step, Chatterbox, F5-TTS, or Demucs on T4/L4 (works on free accounts), downloads .wav/.ogg, and shuts down the VM automatically.",
                                        "Corre AudioGen, Stable Audio, ACE-Step, Chatterbox, F5-TTS o Demucs en T4/L4 (apto para cuenta gratis), descarga .wav/.ogg y apaga la VM sola.",
                                    ),
                                    "/colab run audio sfx laser_zap",
                                    surface,
                                    pal.hairline,
                                    fg,
                                    muted,
                                )),
                        )
                        .child(
                            div()
                                .text_size(ui_px(10.5))
                                .text_color(muted)
                                .child(if is_en {
                                    format!(
                                        "Safety & savings: auto-stop after {} min idle · SSH tunnel 127.0.0.1 only (never ngrok) · 0 GB on your disk or Google Drive. Setup: {}",
                                        current_idle, snap.cli_install_hint
                                    )
                                } else {
                                    format!(
                                        "Seguridad y ahorro: auto-stop a los {} min sin requests · solo túnel SSH 127.0.0.1 (nunca ngrok) · 0 GB en tu disco ni Google Drive. Setup: {}",
                                        current_idle, snap.cli_install_hint
                                    )
                                }),
                        ),
                )
            })
    }
}

fn colab_metric_chip(
    title: &str,
    value: &str,
    bg: gpui::Rgba,
    border: gpui::Rgba,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
) -> impl IntoElement {
    v_flex()
        .px_2p5()
        .py_1p5()
        .rounded(crate::theme::radius::control())
        .bg(bg)
        .border_1()
        .border_color(border)
        .gap(ui_px(1.))
        .child(
            div()
                .text_size(ui_px(9.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(muted)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(ui_px(11.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(value.to_string()),
        )
}

fn colab_profile_explain_tile(
    title: &str,
    body: &str,
    cmd: &str,
    bg: gpui::Rgba,
    border: gpui::Rgba,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
) -> impl IntoElement {
    v_flex()
        .flex_1()
        .min_w(ui_px(190.))
        .p_2()
        .gap_1()
        .rounded(crate::theme::radius::control())
        .bg(bg)
        .border_1()
        .border_color(border)
        .child(
            div()
                .text_size(ui_px(11.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(ui_px(10.5))
                .text_color(muted)
                .child(body.to_string()),
        )
        .child(
            div()
                .text_size(ui_px(10.))
                .font_family(crate::theme::MONO_FONT)
                .text_color(fg)
                .child(cmd.to_string()),
        )
}

fn format_colab_status_report(snap: &colab_runner::ColabStatusSnapshot) -> String {
    let sessions_txt = if snap.sessions.is_empty() {
        "ninguna".to_string()
    } else {
        snap.sessions
            .iter()
            .map(|s| format!("{} ({}, {})", s.id, s.gpu, s.status))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let rem = snap
        .usage
        .remaining_cu
        .map(|v| format!("{v:.1} CU"))
        .unwrap_or_else(|| "—".into());
    format!(
        "### Google Colab GPU · Estado\n\
         - Fase: **{}** · CLI `colab`: **{}** (`{}`)\n\
         - GPUs habilitadas: **{}**\n\
         - Tamaño LLM preferido: **{}**\n\
         - Sesiones activas: {}\n\
         - Consumo: **{:.2} CU/hr** · Balance: **{}** · Verificado 0.00/hr: **{}**\n\
         - Auto-stop por inactividad: **{} min**{}",
        snap.state.phase.label_es(),
        if snap.cli_available { "disponible" } else { "no detectado" },
        snap.cli_mode,
        snap.usage.eligible_gpus_summary(),
        snap.state.preferred_llm_size.detail_label(),
        sessions_txt,
        snap.usage.cu_per_hour,
        rem,
        if snap.zero_burn_verified { "sí" } else { "no" },
        snap.state.idle_timeout_mins,
        if !snap.cli_available {
            format!("\n- Instalación: {}", snap.cli_install_hint)
        } else {
            String::new()
        }
    )
}

// Quoted paths can contain spaces, including on Windows. No shell evaluation.
fn colab_words(mut line: &str) -> Option<Vec<&str>> {
    let mut words = Vec::new();
    while !line.trim_start().is_empty() {
        line = line.trim_start();
        if let Some(quote) = line.chars().next().filter(|c| matches!(c, '\'' | '"')) {
            let (word, tail) = line[1..].split_once(quote)?;
            if !tail.is_empty() && !tail.starts_with(char::is_whitespace) { return None; }
            words.push(word);
            line = tail;
        } else {
            let end = line.find(char::is_whitespace).unwrap_or(line.len());
            words.push(&line[..end]);
            line = &line[end..];
        }
    }
    Some(words)
}

fn parse_slash_3d_args(rest: &[&str], working_dir: String) -> Colab3dJobRequest {
    let mut model = Colab3dModel::Hunyuan3d2;
    let mut gpu: Option<ColabGpu> = None;
    let mut positional = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "--model" if i + 1 < rest.len() => {
                if let Some(m) = Colab3dModel::parse(rest[i + 1]) {
                    model = m;
                }
                i += 2;
            }
            "--gpu" if i + 1 < rest.len() => {
                gpu = ColabGpu::parse(rest[i + 1]);
                i += 2;
            }
            tok => {
                positional.push(tok);
                i += 1;
            }
        }
    }
    let first = positional.first().copied().unwrap_or("");
    let looks_like_image = [".png", ".jpg", ".jpeg", ".webp"]
        .iter()
        .any(|ext| first.to_ascii_lowercase().ends_with(ext));
    let output_path = positional
        .iter()
        .rev()
        .find(|t| t.to_ascii_lowercase().ends_with(".glb"))
        .map(|s| (*s).to_string())
        .unwrap_or_else(|| "colab_3d_out.glb".into());
    let (input_image, prompt) = if looks_like_image {
        (Some(first.to_string()), None)
    } else {
        let p = positional
            .iter()
            .filter(|t| !t.to_ascii_lowercase().ends_with(".glb"))
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        (None, (!p.is_empty()).then_some(p))
    };
    Colab3dJobRequest {
        input_image,
        prompt,
        output_path,
        model,
        gpu,
        polish_roblox: true,
        working_dir: Some(working_dir),
    }
}

fn parse_slash_audio_args(rest: &[&str], working_dir: String) -> ColabAudioJobRequest {
    let task = ColabAudioTask::parse(rest[0]).unwrap_or(ColabAudioTask::Sfx);
    let mut model: Option<ColabAudioModel> = None;
    let mut gpu: Option<ColabGpu> = None;
    let mut positional = Vec::new();
    let mut i = 1;
    while i < rest.len() {
        match rest[i] {
            "--model" if i + 1 < rest.len() => {
                model = ColabAudioModel::parse(rest[i + 1]);
                i += 2;
            }
            "--gpu" if i + 1 < rest.len() => {
                gpu = ColabGpu::parse(rest[i + 1]);
                i += 2;
            }
            tok => {
                positional.push(tok);
                i += 1;
            }
        }
    }
    let output_path = positional
        .iter()
        .rev()
        .find(|t| {
            let low = t.to_ascii_lowercase();
            if task == ColabAudioTask::Stems {
                low.ends_with(".tar.gz")
            } else {
                low.ends_with(".wav") || low.ends_with(".ogg")
            }
        })
        .map(|s| (*s).to_string())
        .unwrap_or_else(|| {
            if matches!(task, ColabAudioTask::Stems) {
                "colab_stems.tar.gz".into()
            } else {
                "colab_audio.wav".into()
            }
        });
    let payload: Vec<&str> = positional
        .into_iter()
        .filter(|t| *t != output_path.as_str())
        .collect();
    let joined = payload.join(" ");
    let (input_path, prompt) = if matches!(task, ColabAudioTask::Stems) {
        (Some(joined), None)
    } else {
        (None, Some(joined))
    };
    ColabAudioJobRequest {
        task,
        model,
        prompt,
        input_path,
        output_path,
        duration_secs: None,
        gpu,
        working_dir: Some(working_dir),
    }
}

#[cfg(test)]
mod colab_command_tests {
    use super::*;

    #[test]
    fn paths_and_stems() {
        let words = colab_words(r#"stems "my file.wav" "four tracks.tar.gz""#).unwrap();
        let req = parse_slash_audio_args(&words, String::new());
        assert_eq!(req.input_path.as_deref(), Some("my file.wav"));
        assert_eq!(req.output_path, "four tracks.tar.gz");
        assert_eq!(colab_words(r#"media video "my file.mp4""#).unwrap()[2], "my file.mp4");
        assert!(colab_words(r#"media video "unfinished"#).is_none());
    }
}
