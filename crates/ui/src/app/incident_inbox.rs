//! The existing error viewer remains local. Only an explicit moderator action
//! starts the GitHub flow. Never persist session credentials or fetched rows.
use super::*;
use crate::i18n::t;
use orchestrator_runtime::incident_inbox::{self as reports, Filters, Page};

#[derive(Default)]
pub(super) struct Inbox {
    pub(super) open: bool,
    loading: bool,
    revision: u64,
    filters: Filters,
    page: Page,
    error: Option<String>,
}

impl Inbox {
    pub(super) fn reset(&mut self) {
        *self = Self {
            revision: self.revision.wrapping_add(1),
            ..Default::default()
        };
    }
}

fn stamp(epoch: i64) -> String {
    chrono::DateTime::from_timestamp(epoch, 0)
        .map(|ts| {
            ts.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}
fn label(code: &str) -> String {
    match code {
        "cua_native_pipe" => t(
            "Windows native connection unavailable",
            "Canal nativo de Windows no disponible",
        ),
        "cua_window_id" => t("Missing window ID", "Falta el identificador de ventana"),
        "github_releases_404" => t(
            "GitHub releases returned 404",
            "GitHub devolvió 404 al consultar versiones",
        ),
        "unexpected_exit" => t(
            "Previous session ended unexpectedly",
            "La sesión anterior terminó de forma inesperada",
        ),
        "panic" => t("Application panic", "Fallo interno de la aplicación"),
        "pet_window" => t(
            "Pet window failed to open",
            "No se pudo abrir la ventana de la mascota",
        ),
        "network" => t("Connection error", "Error de conexión"),
        "permission" => t("Permission denied", "Permiso denegado"),
        "quota" => t("Quota reached", "Cuota agotada"),
        "session_crash" => t("Session stopped", "Sesión interrumpida"),
        "tool" => t("Tool error", "Error de herramienta"),
        _ => return code.replace('_', " "),
    }
    .into()
}

impl AgentCockpitApp {
    pub(in crate::app) fn open_bug_inbox(&mut self, cx: &mut Context<Self>) {
        self.bug_copied = false;
        self.bug_copied_id = None;
        self.unseen_bug_count = 0;
        self.modal_standalone = false;
        self.active_modal = Some(ActiveModal::BugReport);
        self.request_inbox(Filters::default(), cx);
    }

    fn request_inbox(&mut self, filters: Filters, cx: &mut Context<Self>) {
        if self.inbox.loading {
            return;
        }
        self.inbox.reset();
        self.inbox.open = true;
        self.inbox.loading = true;
        self.inbox.filters = filters;
        let revision = self.inbox.revision;
        cx.notify();
        cx.spawn(async move |weak, cx| {
            let mut current = filters;
            loop {
                let result = cx
                    .background_executor()
                    .spawn(async move { reports::load(current) })
                    .await;
                let Ok(true) = weak.update(cx, |this, cx| {
                    if this.inbox.revision != revision
                        || this.active_modal != Some(ActiveModal::BugReport)
                    {
                        return false;
                    }
                    this.inbox.loading = false;
                    match result {
                        Ok(page) => {
                            this.inbox.page = page;
                        }
                        Err(err) => {
                            this.inbox.page = Page::default();
                            this.inbox.error = Some(err);
                        }
                    }
                    cx.notify();
                    this.inbox.error.is_none() && current.offset == 0
                }) else {
                    break;
                };
                cx.background_executor()
                    .timer(Duration::from_secs(60))
                    .await;
                let Ok(true) = weak.update(cx, |this, _| {
                    this.inbox.revision == revision
                        && this.inbox.open
                        && this.active_modal == Some(ActiveModal::BugReport)
                }) else {
                    break;
                };
                current.before = 0;
            }
        })
        .detach();
    }

    pub(super) fn inbox_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new("cockpit-inbox")
            .small()
            .secondary()
            .label(t("Cockpit inbox · GitHub", "Bandeja de Cockpit · GitHub"))
            .tooltip(t(
                "For Cockpit creators and moderators. Verify access through GitHub CLI.",
                "Para creadores y moderadores de Cockpit. Verifica tu acceso con GitHub CLI.",
            ))
            .on_click(cx.listener(|this, _, _, cx| this.request_inbox(Filters::default(), cx)))
    }

    pub(super) fn render_inbox(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let pal = floating_palette(cx.theme().is_dark());
        let s = &self.inbox;
        let filters = s.filters;
        let mut view = v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("back-local")
                            .small()
                            .ghost()
                            .label(t("Local errors", "Errores locales"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.inbox.reset();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("refresh-inbox")
                            .small()
                            .secondary()
                            .loading(s.loading)
                            .disabled(s.loading)
                            .label(t("Refresh inbox", "Actualizar bandeja"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.request_inbox(
                                    Filters {
                                        offset: 0,
                                        before: 0,
                                        ..filters
                                    },
                                    cx,
                                )
                            })),
                    ),
            )
            .child(modal_section_label(
                t("COCKPIT INBOX", "BANDEJA DE COCKPIT"),
                muted,
            ));
        if s.loading {
            return view.child(div().text_sm().whitespace_normal().child(t(
                "Verifying access with GitHub CLI. This may take a minute.",
                "Verificando acceso con GitHub CLI. Puede tardar un minuto.",
            )));
        }
        if let Some(err) = s.error.as_ref() {
            return view.child(div().text_sm().whitespace_normal().child(err.clone()));
        }
        for (is_app, values) in [
            (
                true,
                vec![
                    ("", t("All apps", "Todas las apps")),
                    ("Cockpit", "Cockpit"),
                    ("Cluster", "Cluster"),
                    ("Kepler", "Kepler"),
                    ("Tess", "Tess"),
                    ("Obliterate", "Obliterate"),
                ],
            ),
            (
                false,
                vec![
                    ("", t("All platforms", "Todas las plataformas")),
                    ("windows", "Windows"),
                    ("macos", "macOS"),
                    ("linux", "Linux"),
                    ("ios", "iOS"),
                    ("android", "Android"),
                    ("web", "Web"),
                    ("unknown", t("Unknown", "Sin identificar")),
                ],
            ),
        ] {
            let mut bar = h_flex().min_w_0().w_full().flex_wrap().gap_1();
            for (i, (key, text)) in values.into_iter().enumerate() {
                let selected = if is_app {
                    filters.app
                } else {
                    filters.platform
                } == key;
                let mut next = Filters {
                    offset: 0,
                    before: 0,
                    ..filters
                };
                if is_app {
                    next.app = key;
                } else {
                    next.platform = key;
                }
                bar = bar.child(
                    Button::new((
                        if is_app {
                            "inbox-app"
                        } else {
                            "inbox-platform"
                        },
                        i,
                    ))
                    .xsmall()
                    .label(text)
                    .when(selected, |b| b.secondary())
                    .when(!selected, |b| b.ghost())
                    .on_click(cx.listener(move |this, _, _, cx| this.request_inbox(next, cx))),
                );
            }
            view = view.child(bar);
        }
        if s.page.rows.is_empty() {
            view = view.child(div().text_sm().text_color(muted).child(t(
                "No reports for these filters.",
                "Sin reportes para estos filtros.",
            )));
        }
        for group in &s.page.rows {
            let mut detail = format!(
                "{} · {} · {} · {}",
                group.app,
                match group.platform.as_str() {
                    "windows" => "Windows",
                    "macos" => "macOS",
                    "linux" => "Linux",
                    "ios" => "iOS",
                    "android" => "Android",
                    "web" => "Web",
                    _ => t("Unknown platform", "Plataforma sin identificar"),
                },
                if group.version == "0.0.0" {
                    t("Unknown version", "Versión sin identificar")
                } else {
                    &group.version
                },
                group.area
            );
            if group.line != 0 {
                detail.push_str(&format!(" · L{}", group.line));
            }
            if let Some(exit) = group.exit {
                detail.push_str(&format!(" · exit {exit}"));
            }
            let times = if group.first == group.last {
                stamp(group.last)
            } else {
                format!("{} / {}", stamp(group.first), stamp(group.last))
            };
            view = view.child(
                v_flex()
                    .min_w_0()
                    .w_full()
                    .gap_1()
                    .p_2p5()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.hairline)
                    .bg(modal_surface_bg(cx.theme().is_dark()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .whitespace_normal()
                            .child(detail),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .whitespace_normal()
                            .child(format!("{} × {}", group.count, label(&group.code))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .whitespace_normal()
                            .child(format!("{times} · {}", group.code)),
                    ),
            );
        }
        let base = Filters {
            before: s.page.before,
            ..filters
        };
        if filters.offset > 0 || s.page.more {
            view = view.child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("inbox-prev")
                            .small()
                            .ghost()
                            .disabled(filters.offset == 0)
                            .label(t("Previous", "Anterior"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.request_inbox(
                                    Filters {
                                        offset: base.offset.saturating_sub(50),
                                        ..base
                                    },
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new("inbox-next")
                            .small()
                            .secondary()
                            .disabled(!s.page.more)
                            .label(t("Next", "Siguiente"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.request_inbox(
                                    Filters {
                                        offset: base.offset + 50,
                                        ..base
                                    },
                                    cx,
                                );
                            })),
                    ),
            );
        }
        view
    }
}
