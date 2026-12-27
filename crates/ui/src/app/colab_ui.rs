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

mod commands;
mod usage_card;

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
}

impl AgentCockpitApp {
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
}
