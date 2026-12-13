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

/// Both templates are checked by the compiler. Only the selected branch
/// evaluates the arguments. Like t(), English comes first.
macro_rules! format_text {
    ($en:literal, $es:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::current() {
            $crate::i18n::UiLanguage::En => format!($en $(, $arg)*),
            $crate::i18n::UiLanguage::Es => format!($es $(, $arg)*),
        }
    };
}
pub(crate) use format_text;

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
        let name = "Equipo Ñ";
        let mut calls = 0;
        let mut notice = || format_text!("Added {} to {name}", "Se añadió {} a {name}", {
            calls += 1;
            "QA"
        });
        set_current(UiLanguage::En);
        assert_eq!(notice(), "Added QA to Equipo Ñ");
        assert_eq!(t("Copy", "Copiar"), "Copy");
        set_current(UiLanguage::Es);
        assert_eq!(notice(), "Se añadió QA a Equipo Ñ");
        assert_eq!(calls, 2);
        assert_eq!(t("Copy", "Copiar"), "Copiar");
    }
}
