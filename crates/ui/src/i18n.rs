//! Infraestructura i18n ultraligera (0 dependencias, compile-time safe) para EN / ES.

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

/// Selector compile-time safe para cadenas estáticas `(en, es)` sin archivos externos.
#[inline]
pub(crate) const fn tr(lang: UiLanguage, en: &'static str, es: &'static str) -> &'static str {
    match lang {
        UiLanguage::En => en,
        UiLanguage::Es => es,
    }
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
    }
}
