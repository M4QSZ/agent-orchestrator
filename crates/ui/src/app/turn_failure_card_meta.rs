//! Clasificación visual, textos localizados y payload de copia para tarjetas de fallo/cuota.

use super::{ChatTurn, FailureKind, kind_short};

pub(super) struct FailurePresentation {
    pub(super) tag: &'static str,
    pub(super) title: &'static str,
    pub(super) help: &'static str,
    pub(super) is_interrupted: bool,
    pub(super) is_warn: bool,
}

pub(super) fn failure_presentation(kind: FailureKind) -> FailurePresentation {
    let (tag, title, help) = match kind {
        FailureKind::Quota => (
            crate::i18n::t("Quota", "Cuota"),
            crate::i18n::t("Temporary usage limit", "Límite temporal de uso"),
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
    FailurePresentation {
        tag,
        title,
        help,
        is_interrupted,
        is_warn,
    }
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
    use super::{FailureKind, failure_presentation};

    #[test]
    fn failure_presentation_marks_severity_tiers() {
        let quota = failure_presentation(FailureKind::Quota);
        assert!(quota.is_warn);
        assert!(!quota.is_interrupted);

        let paused = failure_presentation(FailureKind::Interrupted);
        assert!(paused.is_interrupted);
        assert!(!paused.is_warn);

        let other = failure_presentation(FailureKind::Other);
        assert!(!other.is_warn);
        assert!(!other.is_interrupted);
    }
}
