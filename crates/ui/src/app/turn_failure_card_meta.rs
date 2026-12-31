//! Clasificación visual, textos localizados y payload de copia para tarjetas de fallo/cuota.

use super::{ChatTurn, FailureKind, kind_short};

pub(super) struct FailurePresentation {
    pub(super) tag: &'static str,
    pub(super) title: &'static str,
    pub(super) help: &'static str,
    pub(super) is_interrupted: bool,
    pub(super) is_warn: bool,
    pub(super) can_expand: bool,
}

pub(super) fn failure_presentation(kind: FailureKind) -> FailurePresentation {
    let (tag, title, help) = match kind {
        FailureKind::Quota => (
            crate::i18n::t("Quota", "Cuota"),
            crate::i18n::t("Usage limit", "Límite de uso"),
            crate::i18n::t(
                "Wait for quota reset or pick another available model.",
                "Espera el reinicio de la cuota o elige otro modelo disponible.",
            ),
        ),
        FailureKind::Credits => (
            crate::i18n::t("Balance", "Saldo"),
            crate::i18n::t("Out of credits or plan quota", "Sin saldo o cuota del plan"),
            crate::i18n::t(
                "Check your plan and credits in Usage, or pick another model.",
                "Revisa el plan y los créditos en Usos, o elige otro modelo.",
            ),
        ),
        FailureKind::Context => (
            crate::i18n::t("Context", "Contexto"),
            crate::i18n::t("Context too large", "Contexto demasiado grande"),
            crate::i18n::t(
                "Shorten the message or use /compact if history is the issue.",
                "Acorta el mensaje o usa /compact si el problema es el historial.",
            ),
        ),
        FailureKind::Region => (
            crate::i18n::t("Network / VPN", "Red / VPN"),
            crate::i18n::t("Region or network restriction", "Acceso limitado por región o red"),
            crate::i18n::t(
                "Check provider availability or enable Proton VPN App-Only.",
                "Revisa la disponibilidad del proveedor o activa Proton VPN Solo App.",
            ),
        ),
        FailureKind::Access => (
            crate::i18n::t("Session", "Sesión"),
            crate::i18n::t("Access denied", "Acceso rechazado"),
            crate::i18n::t(
                "Check your account and provider permissions in Accounts.",
                "Revisa la cuenta y los permisos del proveedor en Cuentas.",
            ),
        ),
        FailureKind::Interrupted => (
            crate::i18n::t("Paused", "Pausa"),
            crate::i18n::t("Response interrupted", "Respuesta interrumpida"),
            crate::i18n::t(
                "You can continue the turn without losing history.",
                "Puedes continuar el turno sin perder el historial.",
            ),
        ),
        FailureKind::Other => (
            crate::i18n::t("Failed", "Fallo"),
            crate::i18n::t("Response did not complete", "La respuesta no se completó"),
            crate::i18n::t(
                "Open details to inspect the error.",
                "Abre el detalle para ver el error.",
            ),
        ),
    };

    let is_interrupted = matches!(kind, FailureKind::Interrupted);
    let is_warn = matches!(kind, FailureKind::Quota | FailureKind::Credits | FailureKind::Context);
    let can_expand = !matches!(kind, FailureKind::Quota);
    FailurePresentation {
        tag,
        title,
        help,
        is_interrupted,
        is_warn,
        can_expand,
    }
}

pub(super) fn format_quota_wait(
    resume_ts: i64,
    now_ts: i64,
    auto_resumes: bool,
    is_en: bool,
) -> Option<String> {
    let rem = resume_ts - now_ts;
    if rem <= 0 {
        return auto_resumes.then(|| {
            if is_en { "Resuming…".into() } else { "Reanudando…".into() }
        });
    }
    let h = rem / 3600;
    let m = (rem % 3600) / 60;
    let s = rem % 60;
    let rem_str = if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    };
    let clock = chrono::DateTime::from_timestamp(resume_ts, 0)
        .map(|dt| dt.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default();
    let suffix = if clock.is_empty() {
        String::new()
    } else {
        format!(" ({clock})")
    };
    Some(match (auto_resumes, is_en) {
        (true, true) => format!("Resumes in {rem_str}{suffix}"),
        (true, false) => format!("Reanuda en {rem_str}{suffix}"),
        (false, true) => format!("Available in {rem_str}{suffix}"),
        (false, false) => format!("Disponible en {rem_str}{suffix}"),
    })
}

pub(super) fn resolve_quota_wait_label(
    error: &str,
    quota_auto_resume: Option<i64>,
    windows: &[orchestrator_runtime::accounts::PlanQuotaWindow],
    is_en: bool,
) -> Option<String> {
    let now = chrono::Utc::now().timestamp();
    if let Some(ts) = quota_auto_resume {
        format_quota_wait(ts, now, true, is_en)
    } else {
        orchestrator_runtime::workspace_state::parse_explicit_rate_limit_reset_utc(error, windows)
            .and_then(|(ts, _)| format_quota_wait(ts, now, false, is_en))
    }
}

pub(super) fn render_error_log_blocks(
    turn_id: usize,
    preview: String,
    truncated: bool,
    console_tail: Vec<String>,
    is_en: bool,
    line_col: gpui::Hsla,
    muted: gpui::Hsla,
    detail_bg: gpui::Rgba,
    detail_border: gpui::Rgba,
) -> gpui::Div {
    use crate::readability::ui_px;
    use gpui::{InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div};
    use gpui_kit::component::v_flex;
    use gpui::prelude::FluentBuilder as _;

    v_flex()
        .w_full()
        .gap_2()
        .when(!preview.trim().is_empty(), |c| {
            c.child(
                div()
                    .id(("turn-error-text", turn_id))
                    .w_full()
                    .max_h(ui_px(200.))
                    .overflow_y_scroll()
                    .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                    .px_2p5()
                    .py_2()
                    .rounded(crate::theme::radius::control())
                    .border_1()
                    .border_color(detail_border)
                    .bg(detail_bg)
                    .font_family(crate::theme::MONO_FONT)
                    .text_size(ui_px(11.))
                    .whitespace_normal()
                    .children(preview.lines().map(move |line| {
                        div().text_color(line_col).child(line.to_owned())
                    })),
            )
        })
        .when(!console_tail.is_empty(), |c| {
            c.child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        div()
                            .text_size(ui_px(10.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(if is_en {
                                format!("Console output ({} lines)", console_tail.len())
                            } else {
                                format!("Salida de consola ({} líneas)", console_tail.len())
                            }),
                    )
                    .child(
                        div()
                            .id(("turn-error-console-tail", turn_id))
                            .w_full()
                            .max_h(ui_px(140.))
                            .overflow_y_scroll()
                            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                            .px_2p5()
                            .py_1p5()
                            .rounded(crate::theme::radius::control())
                            .border_1()
                            .border_color(detail_border)
                            .bg(detail_bg)
                            .font_family(crate::theme::MONO_FONT)
                            .text_size(ui_px(10.5))
                            .whitespace_normal()
                            .children(console_tail.into_iter().map(move |line| {
                                div().text_color(muted).child(line)
                            })),
                    ),
            )
        })
        .when(truncated, |c| {
            c.child(
                div()
                    .text_size(ui_px(10.))
                    .text_color(muted)
                    .child(crate::i18n::t(
                        "Partial view. Copy keeps the full text.",
                        "Vista parcial. Copiar conserva el texto completo.",
                    )),
            )
        })
}

pub(super) fn build_failure_copy_payload(
    turn: &ChatTurn,
    redacted_err: &str,
    console_tail: &[String],
    is_en: bool,
) -> String {
    if console_tail.is_empty() {
        return redacted_err.to_string();
    }
    if is_en {
        format!(
            "[{} · {}]\n{}\n\n--- Console (last {} lines) ---\n{}",
            kind_short(turn.kind),
            turn.model_label,
            redacted_err,
            console_tail.len(),
            console_tail.join("\n")
        )
    } else {
        format!(
            "[{} · {}]\n{}\n\n--- Consola (últimas {} líneas) ---\n{}",
            kind_short(turn.kind),
            turn.model_label,
            redacted_err,
            console_tail.len(),
            console_tail.join("\n")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{FailureKind, failure_presentation, format_quota_wait};

    #[test]
    fn failure_presentation_marks_severity_tiers() {
        let quota = failure_presentation(FailureKind::Quota);
        assert!(quota.is_warn);
        assert!(!quota.is_interrupted);
        assert!(!quota.can_expand);

        let paused = failure_presentation(FailureKind::Interrupted);
        assert!(paused.is_interrupted);
        assert!(!paused.is_warn);
        assert!(paused.can_expand);

        let other = failure_presentation(FailureKind::Other);
        assert!(!other.is_warn);
        assert!(!other.is_interrupted);
        assert!(other.can_expand);
    }

    #[test]
    fn format_quota_wait_shows_live_countdown_and_hides_expired_static_reset() {
        let now = 1_798_675_000;
        let auto_lbl = format_quota_wait(now + 4 * 3600 + 12 * 60, now, true, false).unwrap();
        assert!(auto_lbl.starts_with("Reanuda en 4h 12m ("));
        let avail_lbl = format_quota_wait(now + 95, now, false, true).unwrap();
        assert!(avail_lbl.starts_with("Available in 1m 35s ("));
        assert_eq!(format_quota_wait(now - 5, now, true, false).as_deref(), Some("Reanudando…"));
        assert_eq!(format_quota_wait(now - 5, now, false, false), None);
    }
}
