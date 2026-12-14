//! Catálogo de las 23 paletas de Cockpit agrupadas en 5 categorías.
//!
//! Todas las paletas preservan la jerarquía de 3 superficies (`sidebar` < `bg` < `card`) y
//! conservan el tema original `Nadir` entre las opciones.

use super::presets_catalog::{spec_classic, spec_neutral};
use super::presets_catalog_warm::{spec_light, spec_warm};

/// Paleta cromática firma de 10 matices vibrantes compartida por toda la suite Cockpit.
#[allow(dead_code)]
pub(crate) mod signature_hues {
    pub(crate) const ICE: u32 = 0xe3e7f6;
    pub(crate) const SAKURA: u32 = 0xf4609e;
    pub(crate) const ORCHID: u32 = 0xcd5bd7;
    pub(crate) const VIOLET: u32 = 0x9956ff;
    pub(crate) const PERIWINKLE: u32 = 0x4f79ff;
    pub(crate) const SKY: u32 = 0x15aef4;
    pub(crate) const MINT: u32 = 0x15b79d;
    pub(crate) const LIME: u32 = 0xaed421;
    pub(crate) const AMBER: u32 = 0xffc43b;
    pub(crate) const CORAL: u32 = 0xff775c;
    pub(crate) const ALL: [u32; 10] = [
        ICE, SAKURA, ORCHID, VIOLET, PERIWINKLE, SKY, MINT, LIME, AMBER, CORAL,
    ];
}

/// Categoría visual del selector de paletas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThemeCategory {
    Suite,
    Neutral,
    Classic,
    Warm,
    Light,
}

impl ThemeCategory {
    pub(crate) const ALL: [Self; 5] = [Self::Suite, Self::Neutral, Self::Classic, Self::Warm, Self::Light];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Suite => "Suite",
            Self::Neutral => crate::i18n::t("Eclipse", "Eclipse"),
            Self::Classic => crate::i18n::t("Orbit", "Órbita"),
            Self::Warm => crate::i18n::t("Solstice", "Solsticio"),
            Self::Light => crate::i18n::t("Dawn", "Alba"),
        }
    }

    pub(crate) fn subtitle(self) -> &'static str {
        match self {
            Self::Suite => crate::i18n::t("App themes", "Temas de las apps"),
            Self::Neutral => crate::i18n::t("Black and gray with subtle accents", "Negros y grises con acentos discretos"),
            Self::Classic => crate::i18n::t("Blue and violet on dark backgrounds", "Azules y violetas sobre fondos oscuros"),
            Self::Warm => crate::i18n::t("Amber, rose and green on dark backgrounds", "Ámbar, rosa y verde sobre fondos oscuros"),
            Self::Light => crate::i18n::t("Light backgrounds with ink, blue or lavender accents", "Fondos claros con acentos de tinta, azul o lavanda"),
        }
    }
}

/// Identificador estable de cada una de las 23 paletas soportadas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ThemePreset {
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
    #[default]
    SuiteCockpit,
    SuiteCluster,
    SuiteKepler,
    SuiteTess,
    SuiteObliterate,
}

/// Definición completa de tokens hexadecimales para una paleta de Cockpit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ThemeSpec {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) short_name: &'static str,
    pub(crate) category: ThemeCategory,
    pub(crate) is_dark: bool,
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

pub(crate) const ALL_PRESETS: [ThemePreset; 23] = [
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
    ThemePreset::SuiteCockpit,
    ThemePreset::SuiteCluster,
    ThemePreset::SuiteKepler,
    ThemePreset::SuiteTess,
    ThemePreset::SuiteObliterate,
];

impl ThemePreset {
    pub(crate) fn from_id(raw: &str) -> Self {
        let key = raw.trim();
        if key.is_empty() {
            return Self::default();
        }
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
            Self::SuiteCockpit => super::suite_presets::COCKPIT,
            Self::SuiteCluster => super::suite_presets::CLUSTER,
            Self::SuiteKepler => super::suite_presets::KEPLER,
            Self::SuiteTess => super::suite_presets::TESS,
            Self::SuiteObliterate => super::suite_presets::OBLITERATE,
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
