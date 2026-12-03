//! Modelos de datos, presets de formato, safe-zones y catálogo de fuentes Canva Free/Pro.

use serde::{Deserialize, Serialize};

/// Plan de Canva objetivo (`free` garantiza compatibilidad universal; `pro` amplía fuentes y enlaces de plantilla).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CanvaPlan {
    #[default]
    Free,
    Pro,
}

impl CanvaPlan {
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "pro" | "teams" | "enterprise" => Self::Pro,
            _ => Self::Free,
        }
    }
}

/// Modo de redacción del pack: uso propio/cliente o plantilla lista para vender.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CopyMode {
    #[default]
    OwnBrand,
    SellTemplate,
}

impl CopyMode {
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "sell" | "sell_template" | "venta" | "etsy" | "gumroad" | "template" => {
                Self::SellTemplate
            }
            _ => Self::OwnBrand,
        }
    }
}

/// Presets exactos de formato con dimensiones nativas y safe-zones reales de plataforma.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FormatPreset {
    #[default]
    IgPost,
    IgSquare,
    IgStory,
    Pinterest,
    YtThumb,
    PitchDeck,
    LinkedinCarousel,
    A4Portrait,
    LetterPortrait,
    FbCover,
    Custom,
}

impl FormatPreset {
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "ig_post" | "instagram_post" | "ig_carousel" | "carrusel" | "post" | "4x5" => {
                Self::IgPost
            }
            "ig_square" | "square" | "1x1" | "cuadrado" => Self::IgSquare,
            "ig_story" | "story" | "stories" | "reel" | "reels" | "tiktok" | "shorts" | "9x16" => {
                Self::IgStory
            }
            "pinterest" | "pin" | "2x3" => Self::Pinterest,
            "yt_thumb" | "youtube" | "youtube_thumb" | "thumbnail" | "miniatura" => Self::YtThumb,
            "pitch_deck" | "deck" | "presentation" | "presentacion" | "slides" | "16x9" => {
                Self::PitchDeck
            }
            "linkedin" | "linkedin_carousel" => Self::LinkedinCarousel,
            "a4" | "a4_portrait" | "cv" | "resume" | "flyer" | "ebook" => Self::A4Portrait,
            "letter" | "letter_portrait" | "carta" => Self::LetterPortrait,
            "fb_cover" | "facebook_cover" | "portada_fb" => Self::FbCover,
            _ => Self::Custom,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::IgPost => "ig_post",
            Self::IgSquare => "ig_square",
            Self::IgStory => "ig_story",
            Self::Pinterest => "pinterest",
            Self::YtThumb => "yt_thumb",
            Self::PitchDeck => "pitch_deck",
            Self::LinkedinCarousel => "linkedin_carousel",
            Self::A4Portrait => "a4_portrait",
            Self::LetterPortrait => "letter_portrait",
            Self::FbCover => "fb_cover",
            Self::Custom => "custom",
        }
    }

    pub fn info(self) -> FormatInfo {
        match self {
            Self::IgPost => FormatInfo {
                preset: self,
                label: "Instagram Post / Carrusel (4:5)",
                width_px: 1080,
                height_px: 1350,
                dpi: 96.0,
                is_print: false,
                bleed_px: 0.0,
                safe_zone: SafeZone {
                    top: 72.0,
                    bottom: 72.0,
                    left: 64.0,
                    right: 64.0,
                    blocked_rects: vec![],
                    note: "Centro 1080x1080 visible en cuadrícula del perfil IG.",
                },
            },
            Self::IgSquare => FormatInfo {
                preset: self,
                label: "Instagram Cuadrado (1:1)",
                width_px: 1080,
                height_px: 1080,
                dpi: 96.0,
                is_print: false,
                bleed_px: 0.0,
                safe_zone: SafeZone {
                    top: 64.0,
                    bottom: 64.0,
                    left: 64.0,
                    right: 64.0,
                    blocked_rects: vec![],
                    note: "Márgenes limpios 64px en los 4 lados.",
                },
            },
            Self::IgStory => FormatInfo {
                preset: self,
                label: "Story / Reel / TikTok / Shorts (9:16)",
                width_px: 1080,
                height_px: 1920,
                dpi: 96.0,
                is_print: false,
                bleed_px: 0.0,
                safe_zone: SafeZone {
                    top: 200.0,
                    bottom: 340.0,
                    left: 60.0,
                    right: 140.0,
                    blocked_rects: vec![
                        BlockedRect {
                            label: "Barra superior perfil/cierre",
                            x: 0.0,
                            y: 0.0,
                            w: 1080.0,
                            h: 180.0,
                        },
                        BlockedRect {
                            label: "Botones like/comentarios Reels/TikTok",
                            x: 940.0,
                            y: 900.0,
                            w: 140.0,
                            h: 680.0,
                        },
                        BlockedRect {
                            label: "Caption y barra inferior Reels/TikTok",
                            x: 0.0,
                            y: 1580.0,
                            w: 1080.0,
                            h: 340.0,
                        },
                    ],
                    note: "Evita texto/CTAs arriba (<200px), derecha (>940px) y abajo (>1580px).",
                },
            },
            Self::Pinterest => FormatInfo {
                preset: self,
                label: "Pinterest Pin (2:3)",
                width_px: 1000,
                height_px: 1500,
                dpi: 96.0,
                is_print: false,
                bleed_px: 0.0,
                safe_zone: SafeZone {
                    top: 70.0,
                    bottom: 90.0,
                    left: 60.0,
                    right: 60.0,
                    blocked_rects: vec![],
                    note: "Titular grande arriba/centro para lectura en feed móvil.",
                },
            },
            Self::YtThumb => FormatInfo {
                preset: self,
                label: "Miniatura YouTube (16:9)",
                width_px: 1280,
                height_px: 720,
                dpi: 96.0,
                is_print: false,
                bleed_px: 0.0,
                safe_zone: SafeZone {
                    top: 48.0,
                    bottom: 56.0,
                    left: 56.0,
                    right: 56.0,
                    blocked_rects: vec![BlockedRect {
                        label: "Duración del video YouTube",
                        x: 1040.0,
                        y: 626.0,
                        w: 224.0,
                        h: 78.0,
                    }],
                    note: "Mantén libre la esquina inferior derecha (etiqueta de duración).",
                },
            },
            Self::PitchDeck => FormatInfo {
                preset: self,
                label: "Presentación / Pitch Deck (16:9)",
                width_px: 1920,
                height_px: 1080,
                dpi: 96.0,
                is_print: false,
                bleed_px: 0.0,
                safe_zone: SafeZone {
                    top: 72.0,
                    bottom: 72.0,
                    left: 96.0,
                    right: 96.0,
                    blocked_rects: vec![],
                    note: "Respiración editorial 16:9 con márgenes 96px.",
                },
            },
            Self::LinkedinCarousel => FormatInfo {
                preset: self,
                label: "Carrusel LinkedIn PDF (4:5)",
                width_px: 1080,
                height_px: 1350,
                dpi: 96.0,
                is_print: false,
                bleed_px: 0.0,
                safe_zone: SafeZone {
                    top: 72.0,
                    bottom: 84.0,
                    left: 68.0,
                    right: 68.0,
                    blocked_rects: vec![],
                    note: "Pensado para exportar como PDF de carrusel en LinkedIn.",
                },
            },
            Self::A4Portrait => FormatInfo {
                preset: self,
                label: "A4 Vertical / CV / Ebook (300 DPI + 3mm bleed)",
                width_px: 2480,
                height_px: 3508,
                dpi: 300.0,
                is_print: true,
                bleed_px: 36.0,
                safe_zone: SafeZone {
                    top: 150.0,
                    bottom: 150.0,
                    left: 150.0,
                    right: 150.0,
                    blocked_rects: vec![],
                    note: "Impresión A4 con 3mm bleed (36px) y margen seguro 12.7mm.",
                },
            },
            Self::LetterPortrait => FormatInfo {
                preset: self,
                label: "Carta US / CV / Workbook (300 DPI + 3mm bleed)",
                width_px: 2550,
                height_px: 3300,
                dpi: 300.0,
                is_print: true,
                bleed_px: 36.0,
                safe_zone: SafeZone {
                    top: 150.0,
                    bottom: 150.0,
                    left: 150.0,
                    right: 150.0,
                    blocked_rects: vec![],
                    note: "Impresión Carta US con 3mm bleed y margen seguro.",
                },
            },
            Self::FbCover => FormatInfo {
                preset: self,
                label: "Portada Facebook (1640x924)",
                width_px: 1640,
                height_px: 924,
                dpi: 96.0,
                is_print: false,
                bleed_px: 0.0,
                safe_zone: SafeZone {
                    top: 90.0,
                    bottom: 90.0,
                    left: 180.0,
                    right: 180.0,
                    blocked_rects: vec![],
                    note: "Zona segura central visible tanto en móvil como en escritorio.",
                },
            },
            Self::Custom => FormatInfo {
                preset: self,
                label: "Personalizado",
                width_px: 1080,
                height_px: 1350,
                dpi: 96.0,
                is_print: false,
                bleed_px: 0.0,
                safe_zone: SafeZone {
                    top: 64.0,
                    bottom: 64.0,
                    left: 64.0,
                    right: 64.0,
                    blocked_rects: vec![],
                    note: "Márgenes seguros estándar.",
                },
            },
        }
    }

    pub fn all_presets() -> &'static [FormatPreset] {
        &[
            Self::IgPost,
            Self::IgSquare,
            Self::IgStory,
            Self::Pinterest,
            Self::YtThumb,
            Self::PitchDeck,
            Self::LinkedinCarousel,
            Self::A4Portrait,
            Self::LetterPortrait,
            Self::FbCover,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockedRect {
    pub label: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafeZone {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    pub blocked_rects: Vec<BlockedRect>,
    pub note: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormatInfo {
    pub preset: FormatPreset,
    pub label: &'static str,
    pub width_px: u32,
    pub height_px: u32,
    pub dpi: f32,
    pub is_print: bool,
    pub bleed_px: f32,
    pub safe_zone: SafeZone,
}

/// Fuentes 100% disponibles en Canva Free (y Pro) para evitar sustituciones rotas al importar `.pptx`.
pub const CANVA_FREE_FONTS: &[&str] = &[
    "Inter",
    "Montserrat",
    "DM Sans",
    "Poppins",
    "Playfair Display",
    "Lora",
    "Merriweather",
    "Oswald",
    "Bebas Neue",
    "Open Sans",
    "Lato",
    "Raleway",
    "Nunito",
    "Quicksand",
    "Work Sans",
    "Plus Jakarta Sans",
    "Cormorant Garamond",
    "Libre Baskerville",
    "Space Grotesk",
    "Manrope",
    "Anton",
    "Archivo Black",
    "Cinzel",
    "Bodoni Moda",
    "Roboto",
    "PT Serif",
    "Source Sans 3",
    "Caveat",
    "Dancing Script",
    "Pacifico",
    "Glacial Indifference",
    "League Spartan",
    "Arimo",
    "Tinos",
];

/// Fuentes adicionales populares en Canva Pro.
pub const CANVA_PRO_FONTS: &[&str] = &[
    "Canva Sans",
    "Helvetica Neue",
    "Avenir",
    "Proxima Nova",
    "Futura",
    "Gotham",
    "Didot",
    "Garamond",
    "Baskerville",
    "TT Norms Pro",
    "Freight Display",
    "Brittany",
    "Apricots",
    "The Seasons",
    "TAN Mon Cheri",
    "TAN Pearl",
    "TAN Nimbus",
    "Editorial New",
];

pub fn is_font_allowed(font: &str, plan: CanvaPlan) -> bool {
    let needle = font.trim();
    if CANVA_FREE_FONTS
        .iter()
        .any(|f| f.eq_ignore_ascii_case(needle))
    {
        return true;
    }
    plan == CanvaPlan::Pro
        && CANVA_PRO_FONTS
            .iter()
            .any(|f| f.eq_ignore_ascii_case(needle))
}

/// Sugiere el sustituto Canva-native más cercano si una fuente no está en whitelist.
pub fn suggest_canva_font(font: &str, plan: CanvaPlan) -> &'static str {
    let low = font.trim().to_ascii_lowercase();
    if is_font_allowed(font, plan) {
        for &f in CANVA_FREE_FONTS {
            if f.eq_ignore_ascii_case(font.trim()) {
                return f;
            }
        }
        if plan == CanvaPlan::Pro {
            for &f in CANVA_PRO_FONTS {
                if f.eq_ignore_ascii_case(font.trim()) {
                    return f;
                }
            }
        }
    }
    if low.contains("serif") || low.contains("times") || low.contains("georgia") || low.contains("garamond") {
        "Playfair Display"
    } else if low.contains("script") || low.contains("hand") || low.contains("brush") || low.contains("cursive") {
        "Dancing Script"
    } else if low.contains("cond") || low.contains("impact") || low.contains("display") {
        "Bebas Neue"
    } else if low.contains("grotesk") || low.contains("helvetica") || low.contains("arial") {
        "Inter"
    } else {
        "DM Sans"
    }
}

/// Factor aproximado de ancho medio por carácter (em) para estimar saltos de línea sin motor tipográfico externo.
pub fn font_width_factor(font: &str) -> f32 {
    let low = font.trim().to_ascii_lowercase();
    if low.contains("bebas") || low.contains("oswald") || low.contains("anton") {
        0.44
    } else if low.contains("montserrat") || low.contains("poppins") || low.contains("spartan") || low.contains("archivo") {
        0.59
    } else if low.contains("playfair") || low.contains("cormorant") || low.contains("lora") || low.contains("bodoni") || low.contains("seasons") {
        0.52
    } else if low.contains("caveat") || low.contains("dancing") || low.contains("pacifico") || low.contains("brittany") {
        0.50
    } else {
        0.55
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrandPalette {
    pub bg: String,
    pub surface: String,
    pub ink: String,
    pub ink_muted: String,
    pub accent: String,
    pub accent_secondary: String,
}

impl Default for BrandPalette {
    fn default() -> Self {
        Self {
            bg: "#F7F3EE".into(),
            surface: "#FFFFFF".into(),
            ink: "#231F1E".into(),
            ink_muted: "#6B625C".into(),
            accent: "#B87A5A".into(),
            accent_secondary: "#D9C3B0".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrandFonts {
    pub heading: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
}

impl Default for BrandFonts {
    fn default() -> Self {
        Self {
            heading: "Playfair Display".into(),
            body: "DM Sans".into(),
            accent: Some("Cormorant Garamond".into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrandKit {
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub plan: CanvaPlan,
    #[serde(default)]
    pub style_mood: String,
    #[serde(default)]
    pub palette: BrandPalette,
    #[serde(default)]
    pub fonts: BrandFonts,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo_path: Option<String>,
}

impl Default for BrandKit {
    fn default() -> Self {
        Self {
            name: "Studio Brand".into(),
            tagline: "Diseño claro que convierte".into(),
            handle: "@tumarca".into(),
            plan: CanvaPlan::Free,
            style_mood: "editorial-minimal".into(),
            palette: BrandPalette::default(),
            fonts: BrandFonts::default(),
            logo_path: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ElementKind {
    #[default]
    Rect,
    RoundRect,
    Ellipse,
    Line,
    Pill,
    Text,
    PhotoPlaceholder,
    Image,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum VerticalAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElementSpec {
    #[serde(default)]
    pub id: String,
    pub kind: ElementKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Rol semántico: `bg_decor | card | heading | subhead | body | badge | footer | photo | cta | divider`.
    #[serde(default)]
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(default = "default_alpha")]
    pub fill_alpha: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(default)]
    pub stroke_width: f32,
    /// Radio de esquina para `RoundRect` / `PhotoPlaceholder` (0..=50%).
    #[serde(default)]
    pub corner_radius_pct: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default = "default_font_pt")]
    pub font_size_pt: f32,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub uppercase: bool,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub valign: VerticalAlign,
    #[serde(default = "default_line_height")]
    pub line_height: f32,
    #[serde(default)]
    pub letter_spacing: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    #[serde(default = "default_padding")]
    pub padding: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_label: Option<String>,
}

fn default_alpha() -> f32 {
    1.0
}

fn default_font_pt() -> f32 {
    24.0
}

fn default_line_height() -> f32 {
    1.22
}

fn default_padding() -> f32 {
    8.0
}

impl ElementSpec {
    pub fn is_background_or_decor(&self) -> bool {
        matches!(
            self.role.as_str(),
            "bg_decor" | "card" | "divider" | "frame_bg" | "accent_bar"
        ) || (matches!(self.kind, ElementKind::Rect | ElementKind::RoundRect | ElementKind::Ellipse | ElementKind::Line)
            && self.text.as_deref().unwrap_or("").trim().is_empty())
    }

    pub fn effective_text(&self) -> Option<String> {
        let raw = self.text.as_deref()?.trim();
        if raw.is_empty() {
            return None;
        }
        if self.uppercase {
            Some(raw.to_uppercase())
        } else {
            Some(raw.to_string())
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideSpec {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub role: String,
    pub background_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_image: Option<String>,
    #[serde(default)]
    pub elements: Vec<ElementSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignPack {
    pub pack_name: String,
    #[serde(default)]
    pub format: FormatPreset,
    pub width_px: u32,
    pub height_px: u32,
    #[serde(default)]
    pub copy_mode: CopyMode,
    #[serde(default = "default_lang")]
    pub language: String,
    #[serde(default)]
    pub canva_plan: CanvaPlan,
    #[serde(default)]
    pub brand: BrandKit,
    #[serde(default)]
    pub slides: Vec<SlideSpec>,
}

fn default_lang() -> String {
    "es".into()
}

impl DesignPack {
    pub fn format_info(&self) -> FormatInfo {
        let mut info = self.format.info();
        if self.width_px > 0 && self.height_px > 0 {
            let sx = self.width_px as f32 / info.width_px.max(1) as f32;
            let sy = self.height_px as f32 / info.height_px.max(1) as f32;
            if self.format == FormatPreset::Custom || (sx - 1.0).abs() > 0.02 || (sy - 1.0).abs() > 0.02 {
                info.width_px = self.width_px;
                info.height_px = self.height_px;
                info.safe_zone.left *= sx;
                info.safe_zone.right *= sx;
                info.safe_zone.top *= sy;
                info.safe_zone.bottom *= sy;
            }
        }
        info
    }
}
