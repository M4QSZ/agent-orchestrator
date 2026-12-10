//! Infraestructura i18n ultraligera (0 dependencias, compile-time safe) para EN / ES.

use std::sync::atomic::{AtomicU8, Ordering};

static CURRENT_LANG: AtomicU8 = AtomicU8::new(0);

/// Idioma de interfaz soportado por Cockpit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum UiLanguage {
    #[default]
    Es,
    En,
}

impl UiLanguage {
    pub(crate) fn from_code(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "en-gb" | "english" | "ingles" | "inglés" => Self::En,
            _ => Self::Es,
        }
    }

    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
        }
    }

    pub(crate) const fn toggle(self) -> Self {
        match self {
            Self::En => Self::Es,
            Self::Es => Self::En,
        }
    }
}

/// Actualiza el idioma activo global para helpers de UI sin referencia directa a `AgentCockpitApp`.
#[inline]
pub(crate) fn set_current(lang: UiLanguage) {
    let val = match lang {
        UiLanguage::Es => 0,
        UiLanguage::En => 1,
    };
    CURRENT_LANG.store(val, Ordering::Relaxed);
}

/// Lee el idioma activo global de la interfaz.
#[inline]
pub(crate) fn current() -> UiLanguage {
    match CURRENT_LANG.load(Ordering::Relaxed) {
        1 => UiLanguage::En,
        _ => UiLanguage::Es,
    }
}

/// Selector compile-time safe para cadenas estáticas `(en, es)` sin archivos externos.
#[inline]
pub(crate) const fn tr(lang: UiLanguage, en: &'static str, es: &'static str) -> &'static str {
    match lang {
        UiLanguage::En => en,
        UiLanguage::Es => es,
    }
}

/// Atajo sin asignaciones que usa el idioma activo global (`current()`).
#[inline]
pub(crate) fn t(en: &'static str, es: &'static str) -> &'static str {
    tr(current(), en, es)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_language_codes_and_translates_zero_alloc() {
        assert_eq!(UiLanguage::from_code("en"), UiLanguage::En);
        assert_eq!(UiLanguage::from_code("english"), UiLanguage::En);
        assert_eq!(UiLanguage::from_code("es"), UiLanguage::Es);
        assert_eq!(tr(UiLanguage::En, "Settings", "Ajustes"), "Settings");
        assert_eq!(tr(UiLanguage::Es, "Settings", "Ajustes"), "Ajustes");
        set_current(UiLanguage::En);
        assert_eq!(t("Copy", "Copiar"), "Copy");
        set_current(UiLanguage::Es);
        assert_eq!(t("Copy", "Copiar"), "Copiar");
    }
}
