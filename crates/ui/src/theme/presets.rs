//! Catálogo de las 18 paletas de Cockpit agrupadas en 4 categorías.
//!
//! Todas las paletas preservan la jerarquía de 3 superficies (`sidebar` < `bg` < `card`) y
//! mantienen `Cockpit Graphite (Base)` como tema original exacto por defecto.

use super::presets_catalog::{spec_classic, spec_neutral};
use super::presets_catalog_warm::{spec_light, spec_warm};

/// Categoría visual del selector de paletas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThemeCategory {
    Neutral,
    Classic,
    Warm,
    Light,
}

impl ThemeCategory {
    pub(crate) const ALL: [Self; 4] = [Self::Neutral, Self::Classic, Self::Warm, Self::Light];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Neutral => crate::i18n::t("Neutral", "Neutros"),
            Self::Classic => crate::i18n::t("Dev Classics", "Clásicos Dev"),
            Self::Warm => crate::i18n::t("Warm / Retro", "Cálidos / Retro"),
            Self::Light => crate::i18n::t("Light", "Claros"),
        }
    }

    pub(crate) fn subtitle(self) -> &'static str {
        match self {
            Self::Neutral => crate::i18n::t(
                "Zero color distraction, minimalist and high contrast",
                "Sin distracción cromática, minimalistas y de alto contraste",
            ),
            Self::Classic => crate::i18n::t(
                "Favorites from modern IDEs and terminals",
                "Los favoritos de IDEs y terminales modernos",
            ),
            Self::Warm => crate::i18n::t(
                "Less blue light; ideal for long sessions",
                "Menos luz azul; ideales para sesiones largas",
            ),
            Self::Light => crate::i18n::t(
                "Paper-like surfaces with clean daytime contrast",
                "Superficies tipo papel con contraste limpio de día",
            ),
        }
    }
}

/// Identificador estable de cada una de las 18 paletas soportadas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ThemePreset {
    #[default]
    CockpitGraphite,
    ObsidianOled,
    GitHubDarkDimmed,
    TokyoNight,
    TokyoNightStorm,
    CatppuccinMocha,
    OneDarkPro,
    Dracula,
    Nord,
    GruvboxDark,
    KanagawaWave,
    RosePine,
    EverforestDark,
    AyuMirage,
    MonokaiPro,
    PaperLight,
    TokyoNightDay,
    CatppuccinLatte,
}

/// Definición completa de tokens hexadecimales para una paleta de Cockpit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ThemeSpec {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) short_name: &'static str,
    pub(crate) category: ThemeCategory,
    pub(crate) is_dark: bool,
    pub(crate) tag: &'static str,
    pub(crate) sidebar: u32,
    pub(crate) sidebar_border: u32,
    pub(crate) sidebar_accent: u32,
    pub(crate) bg: u32,
    pub(crate) card: u32,
    pub(crate) secondary: u32,
    pub(crate) border: u32,
    pub(crate) hairline_rgb: u32,
    pub(crate) hairline_alpha: f32,
    pub(crate) fg: u32,
    pub(crate) muted: u32,
    pub(crate) primary: u32,
    pub(crate) primary_fg: u32,
    pub(crate) ok: u32,
    pub(crate) warn: u32,
    pub(crate) err: u32,
    pub(crate) sel: u32,
}

impl ThemeSpec {
    pub(crate) fn localized_tag(&self, lang: crate::i18n::UiLanguage) -> &'static str {
        match self.tag {
            "OLED" => "OLED",
            "Suave 8h+" => crate::i18n::tr(lang, "Soft 8h+", "Suave 8h+"),
            "Original" => "Original",
            "Cian" => crate::i18n::tr(lang, "Cyan", "Cian"),
            "Mauve" => "Mauve",
            "Clásico" => crate::i18n::tr(lang, "Classic", "Clásico"),
            "Vibrante" => crate::i18n::tr(lang, "Vibrant", "Vibrante"),
            "Ártico" => crate::i18n::tr(lang, "Arctic", "Ártico"),
            "Favorito" => crate::i18n::tr(lang, "Favorite", "Favorito"),
            "Editorial" => "Editorial",
            "Elegante" => crate::i18n::tr(lang, "Elegant", "Elegante"),
            "Anti-fatiga" => crate::i18n::tr(lang, "Low-strain", "Anti-fatiga"),
            "Ámbar" => crate::i18n::tr(lang, "Amber", "Ámbar"),
            "Retro" => "Retro",
            "Claro técnico" => crate::i18n::tr(lang, "Tech Light", "Claro técnico"),
            "Claro pastel" => crate::i18n::tr(lang, "Pastel Light", "Claro pastel"),
            "Claro base" => crate::i18n::tr(lang, "Base Light", "Claro base"),
            other => other,
        }
    }
}

pub(crate) const ALL_PRESETS: [ThemePreset; 18] = [
    // 1. Neutros (3)
    ThemePreset::CockpitGraphite,
    ThemePreset::ObsidianOled,
    ThemePreset::GitHubDarkDimmed,
    // 2. Clásicos Dev (6)
    ThemePreset::TokyoNight,
    ThemePreset::TokyoNightStorm,
    ThemePreset::CatppuccinMocha,
    ThemePreset::OneDarkPro,
    ThemePreset::Dracula,
    ThemePreset::Nord,
    // 3. Cálidos / Retro (6)
    ThemePreset::GruvboxDark,
    ThemePreset::KanagawaWave,
    ThemePreset::RosePine,
    ThemePreset::EverforestDark,
    ThemePreset::AyuMirage,
    ThemePreset::MonokaiPro,
    // 4. Claros (3)
    ThemePreset::PaperLight,
    ThemePreset::TokyoNightDay,
    ThemePreset::CatppuccinLatte,
];

impl ThemePreset {
    pub(crate) fn from_id(raw: &str) -> Self {
        let key = raw.trim();
        ALL_PRESETS
            .iter()
            .copied()
            .find(|p| p.spec().id.eq_ignore_ascii_case(key))
            .unwrap_or(Self::CockpitGraphite)
    }

    pub(crate) const fn id(self) -> &'static str {
        self.spec().id
    }

    pub(crate) const fn is_dark(self) -> bool {
        self.spec().is_dark
    }

    pub(crate) fn by_category(cat: ThemeCategory) -> Vec<Self> {
        ALL_PRESETS
            .iter()
            .copied()
            .filter(|p| p.spec().category == cat)
            .collect()
    }

    pub(crate) const fn spec(self) -> &'static ThemeSpec {
        match self {
            Self::CockpitGraphite | Self::ObsidianOled | Self::GitHubDarkDimmed => spec_neutral(self),
            Self::TokyoNight
            | Self::TokyoNightStorm
            | Self::CatppuccinMocha
            | Self::OneDarkPro
            | Self::Dracula
            | Self::Nord => spec_classic(self),
            Self::GruvboxDark
            | Self::KanagawaWave
            | Self::RosePine
            | Self::EverforestDark
            | Self::AyuMirage
            | Self::MonokaiPro => spec_warm(self),
            Self::PaperLight | Self::TokyoNightDay | Self::CatppuccinLatte => spec_light(self),
        }
    }
}
