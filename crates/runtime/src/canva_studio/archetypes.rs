//! Biblioteca de 20 arquetipos paramétricos diseñados a mano (slot-driven).
//!
//! La IA NUNCA necesita inventar coordenadas `(x, y)` libres: elige un `SlideArchetype` + `SlideSlots`
//! (copy, bullets, cifras, autor, CTA) y el motor calcula geometría exacta dentro de `SafeZone`,
//! con contraste WCAG garantizado y holgura `+15%` para importación fiel en Canva.

use serde::{Deserialize, Serialize};

use super::palette::{blend_hex, ensure_contrast_ink, normalize_hex};
use super::types::{
    BrandKit, CanvaPlan, CopyMode, DesignPack, ElementKind, ElementSpec, FormatPreset, SlideSpec,
    TextAlign, VerticalAlign, suggest_canva_font,
};

/// 20 arquetipos editoriales / comerciales diseñados a mano para cubrir redes, decks, CVs y packs Etsy.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SlideArchetype {
    CoverEditorial,
    CoverMinimal,
    EditorialSplit,
    HookCard,
    PhotoFeature,
    Moodboard3Photo,
    PolaroidFrame,
    ChecklistCards,
    TimelineSteps,
    StatsSpotlight,
    MultiStats,
    QuoteEditorial,
    TestimonialStars,
    ComparisonTwoCol,
    MythVsFact,
    FaqList,
    PricingTiers,
    PromoOffer,
    CvTwoCol,
    CtaCard,
}

#[derive(Debug, Clone, Serialize)]
pub struct ArchetypeMeta {
    pub id: &'static str,
    pub label: &'static str,
    pub best_for: &'static str,
    pub slots: &'static [&'static str],
    pub has_photo_frame: bool,
}

impl SlideArchetype {
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "cover" | "cover_editorial" | "portada" => Self::CoverEditorial,
            "cover_minimal" | "portada_minimal" | "minimal_cover" => Self::CoverMinimal,
            "editorial_split" | "split" | "mitad" => Self::EditorialSplit,
            "hook" | "hook_card" | "gancho" => Self::HookCard,
            "photo_feature" | "photo" | "foto" => Self::PhotoFeature,
            "moodboard" | "moodboard_3photo" | "collage" | "collage_3" => Self::Moodboard3Photo,
            "polaroid" | "polaroid_frame" => Self::PolaroidFrame,
            "checklist" | "checklist_cards" | "lista" => Self::ChecklistCards,
            "timeline" | "timeline_steps" | "pasos" | "proceso" => Self::TimelineSteps,
            "stats" | "stats_spotlight" | "dato" | "metrica" => Self::StatsSpotlight,
            "multi_stats" | "kpis" | "3_stats" => Self::MultiStats,
            "quote" | "quote_editorial" | "cita" => Self::QuoteEditorial,
            "testimonial" | "testimonial_stars" | "resena" | "review" => Self::TestimonialStars,
            "comparison" | "comparison_two_col" | "comparativa" | "antes_despues" => Self::ComparisonTwoCol,
            "myth_vs_fact" | "mito_realidad" | "mito" => Self::MythVsFact,
            "faq" | "faq_list" | "preguntas" => Self::FaqList,
            "pricing" | "pricing_tiers" | "precios" | "servicios" => Self::PricingTiers,
            "promo" | "promo_offer" | "oferta" | "lanzamiento" => Self::PromoOffer,
            "cv" | "cv_two_col" | "resume" | "bio" => Self::CvTwoCol,
            "cta" | "cta_card" | "cierre" => Self::CtaCard,
            _ => Self::HookCard,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::CoverEditorial => "cover_editorial",
            Self::CoverMinimal => "cover_minimal",
            Self::EditorialSplit => "editorial_split",
            Self::HookCard => "hook_card",
            Self::PhotoFeature => "photo_feature",
            Self::Moodboard3Photo => "moodboard_3photo",
            Self::PolaroidFrame => "polaroid_frame",
            Self::ChecklistCards => "checklist_cards",
            Self::TimelineSteps => "timeline_steps",
            Self::StatsSpotlight => "stats_spotlight",
            Self::MultiStats => "multi_stats",
            Self::QuoteEditorial => "quote_editorial",
            Self::TestimonialStars => "testimonial_stars",
            Self::ComparisonTwoCol => "comparison_two_col",
            Self::MythVsFact => "myth_vs_fact",
            Self::FaqList => "faq_list",
            Self::PricingTiers => "pricing_tiers",
            Self::PromoOffer => "promo_offer",
            Self::CvTwoCol => "cv_two_col",
            Self::CtaCard => "cta_card",
        }
    }

    pub fn catalog() -> Vec<ArchetypeMeta> {
        vec![
            ArchetypeMeta { id: "cover_editorial", label: "Portada Editorial con Foto", best_for: "Portadas IG, Pinterest, Decks", slots: &["badge", "title", "subtitle", "photo_label"], has_photo_frame: true },
            ArchetypeMeta { id: "cover_minimal", label: "Portada Tipográfica Limpia", best_for: "Portadas minimalistas sin foto", slots: &["badge", "title", "subtitle"], has_photo_frame: false },
            ArchetypeMeta { id: "editorial_split", label: "Split 50/50 Foto + Editorial", best_for: "Presentación de marca, producto, deck", slots: &["badge", "title", "body", "photo_label"], has_photo_frame: true },
            ArchetypeMeta { id: "hook_card", label: "Tarjeta Gancho Editorial", best_for: "Slide 2 de carrusel / dolor principal", slots: &["badge", "title", "body"], has_photo_frame: false },
            ArchetypeMeta { id: "photo_feature", label: "Foto Destacada + Historia", best_for: "Resultados, antes/después visual", slots: &["title", "body", "photo_label"], has_photo_frame: true },
            ArchetypeMeta { id: "moodboard_3photo", label: "Moodboard Collage 3 Fotos", best_for: "Packs Etsy, moda, estética, arquitectura", slots: &["badge", "title", "subtitle"], has_photo_frame: true },
            ArchetypeMeta { id: "polaroid_frame", label: "Marco Polaroid con Nota", best_for: "Lifestyle, testimonios visuales, detrás de cámara", slots: &["title", "subtitle", "photo_label"], has_photo_frame: true },
            ArchetypeMeta { id: "checklist_cards", label: "Checklist en Tarjetas (3-4)", best_for: "Consejos accionables, guías rápidas", slots: &["title", "bullets"], has_photo_frame: false },
            ArchetypeMeta { id: "timeline_steps", label: "Línea de Tiempo / Proceso", best_for: "Método en 3 pasos, onboarding, servicio", slots: &["title", "bullets"], has_photo_frame: false },
            ArchetypeMeta { id: "stats_spotlight", label: "Gran Cifra Protagonista", best_for: "Dato clave, prueba social, ROI", slots: &["stat", "body"], has_photo_frame: false },
            ArchetypeMeta { id: "multi_stats", label: "3 Métricas / KPIs en Bloques", best_for: "Resultados de clientes, pitch deck", slots: &["title", "bullets"], has_photo_frame: false },
            ArchetypeMeta { id: "quote_editorial", label: "Cita Editorial con Barra", best_for: "Frase memorable, autoridad", slots: &["title", "author"], has_photo_frame: false },
            ArchetypeMeta { id: "testimonial_stars", label: "Testimonio 5 Estrellas + Avatar", best_for: "Reseñas de clientes, prueba social", slots: &["body", "author", "photo_label"], has_photo_frame: true },
            ArchetypeMeta { id: "comparison_two_col", label: "Comparativa 2 Columnas", best_for: "Antes vs Después / Sin vs Con", slots: &["title", "left_title", "left_items", "right_title", "right_items"], has_photo_frame: false },
            ArchetypeMeta { id: "myth_vs_fact", label: "Mito vs Realidad", best_for: "Carruseles educativos virales", slots: &["left_title", "body", "right_title", "subtitle"], has_photo_frame: false },
            ArchetypeMeta { id: "faq_list", label: "Preguntas Frecuentes (3 Q&A)", best_for: "Resolver objeciones, servicios, Etsy", slots: &["title", "bullets"], has_photo_frame: false },
            ArchetypeMeta { id: "pricing_tiers", label: "Tabla de Paquetes / Servicios", best_for: "Menú de precios, propuestas, servicios", slots: &["title", "left_title", "left_items", "right_title", "right_items"], has_photo_frame: false },
            ArchetypeMeta { id: "promo_offer", label: "Anuncio de Oferta / Lanzamiento", best_for: "Descuentos, cupos abiertos, promo", slots: &["badge", "stat", "title", "body", "cta"], has_photo_frame: false },
            ArchetypeMeta { id: "cv_two_col", label: "CV / Hoja Profesional 2 Columnas", best_for: "Currículum A4/Carta, media kit, bio", slots: &["title", "subtitle", "left_items", "right_items", "photo_label"], has_photo_frame: true },
            ArchetypeMeta { id: "cta_card", label: "Cierre Llamada a la Acción", best_for: "Último slide de carrusel / bio / venta", slots: &["title", "body", "cta"], has_photo_frame: false },
        ]
    }
}

/// Slots semánticos que rellena la IA (sin tocar coordenadas).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlideSlots {
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub bullets: Vec<String>,
    #[serde(default)]
    pub stat: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub left_title: Option<String>,
    #[serde(default)]
    pub left_items: Vec<String>,
    #[serde(default)]
    pub right_title: Option<String>,
    #[serde(default)]
    pub right_items: Vec<String>,
    #[serde(default)]
    pub cta: Option<String>,
    #[serde(default)]
    pub photo_label: Option<String>,
}

/// Especificación compacta por slide para `compose_pack`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideBlueprint {
    pub archetype: String,
    #[serde(default)]
    pub slots: SlideSlots,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_image: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ComposeOptions {
    pub pack_name: String,
    pub topic: String,
    pub format: FormatPreset,
    pub copy_mode: CopyMode,
    pub language: String,
    pub canva_plan: CanvaPlan,
    pub brand: BrandKit,
    pub default_background_image: Option<String>,
    pub blueprints: Vec<SlideBlueprint>,
}

fn base_el(id: &str, kind: ElementKind, x: f32, y: f32, w: f32, h: f32, role: &str) -> ElementSpec {
    ElementSpec {
        id: id.into(),
        kind,
        x,
        y,
        w,
        h,
        role: role.into(),
        fill: None,
        fill_alpha: 1.0,
        stroke: None,
        stroke_width: 0.0,
        corner_radius_pct: 0.0,
        text: None,
        font_family: None,
        font_size_pt: 20.0,
        bold: false,
        italic: false,
        uppercase: false,
        align: TextAlign::Left,
        valign: VerticalAlign::Top,
        line_height: 1.24,
        letter_spacing: 0.0,
        text_color: None,
        padding: 10.0,
        image_path: None,
        aspect_label: None,
    }
}

struct LayoutCtx<'a> {
    w: f32,
    sx: f32,
    sy: f32,
    sw: f32,
    sh: f32,
    content_h: f32,
    footer_h: f32,
    is_wide: bool,
    pt_unit: f32,
    dpi_comp: f32,
    bg: String,
    surf: String,
    acc: String,
    acc2: String,
    ink_bg: String,
    muted_bg: String,
    ink_surf: String,
    muted_surf: String,
    ink_acc: String,
    brand: &'a BrandKit,
    is_en: bool,
    is_sell: bool,
    topic: &'a str,
}

impl<'a> LayoutCtx<'a> {
    fn pt(&self, base: f32) -> f32 {
        (base * self.pt_unit * self.dpi_comp).clamp(11.0, 68.0)
    }

    fn pick<'b>(&self, slot: &'b Option<String>, sell_es: &'b str, sell_en: &'b str, own_es: &'b str, own_en: &'b str) -> String {
        if let Some(v) = slot.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return v.to_string();
        }
        match (self.is_sell, self.is_en) {
            (true, true) => sell_en.to_string(),
            (true, false) => sell_es.to_string(),
            (false, true) => own_en.to_string(),
            (false, false) => own_es.to_string(),
        }
    }
}

fn render_archetype_elements(
    arch: SlideArchetype,
    slots: &SlideSlots,
    idx: usize,
    total: usize,
    c: &LayoutCtx<'_>,
) -> Vec<ElementSpec> {
    let mut els = Vec::new();
    let (sx, sy, sw, ch) = (c.sx, c.sy, c.sw, c.content_h);

    match arch {
        SlideArchetype::CoverEditorial => {
            let mut orb = base_el("bg_orb", ElementKind::Ellipse, c.w - sw * 0.42, -ch * 0.08, sw * 0.56, sw * 0.56, "bg_decor");
            orb.fill = Some(c.acc2.clone());
            orb.fill_alpha = 0.32;
            els.push(orb);

            let pill_w = (sw * 0.50).clamp(200.0, 460.0);
            let pill_h = (c.sh * 0.055).clamp(44.0, 64.0);
            let mut badge = base_el("cover_badge", ElementKind::Pill, sx, sy + 6.0, pill_w, pill_h, "badge");
            badge.fill = Some(c.acc.clone());
            badge.text = Some(c.pick(&slots.badge, "PLANTILLA EDITABLE", "EDITABLE TEMPLATE", "GUIA DESTACADA", "FEATURED GUIDE"));
            badge.font_family = Some(c.brand.fonts.body.clone());
            badge.font_size_pt = c.pt(14.5);
            badge.bold = true;
            badge.uppercase = true;
            badge.text_color = Some(c.ink_acc.clone());
            badge.padding = 6.0;
            els.push(badge);

            let title_default_es = format!("Tu titular principal sobre {}", c.topic);
            let title_default_en = format!("Your Main Headline About {}", c.topic);
            let own_es = format!("{}: Guia clara paso a paso", c.topic);
            let own_en = format!("{}: Clear Steps That Work", c.topic);
            let title_txt = c.pick(&slots.title, &title_default_es, &title_default_en, &own_es, &own_en);
            let sub_txt = c.pick(&slots.subtitle, "Escribe aqui un subtitulo breve o gancho.", "Add a concise subtitle or swipe prompt here.", "Guarda esta guia y desliza para ver cada paso.", "Save this guide and swipe through every step.");
            let photo_lbl = slots.photo_label.clone().unwrap_or_else(|| "[FOTO PORTADA · Arrastra Canva Frame]".into());

            if c.is_wide {
                let lw = sw * 0.54;
                let mut h1 = base_el("cover_title", ElementKind::Text, sx, sy + pill_h + 26.0, lw, ch * 0.54, "heading");
                h1.text = Some(title_txt);
                h1.font_family = Some(c.brand.fonts.heading.clone());
                h1.font_size_pt = c.pt(42.0);
                h1.bold = true;
                h1.text_color = Some(c.ink_bg.clone());
                els.push(h1);

                let mut sub = base_el("cover_sub", ElementKind::Text, sx, sy + pill_h + ch * 0.58, lw, ch * 0.24, "subhead");
                sub.text = Some(sub_txt);
                sub.font_family = Some(c.brand.fonts.body.clone());
                sub.font_size_pt = c.pt(19.0);
                sub.text_color = Some(c.muted_bg.clone());
                els.push(sub);

                let mut photo = base_el("cover_photo", ElementKind::PhotoPlaceholder, sx + lw + 28.0, sy + 10.0, sw - lw - 28.0, ch - 14.0, "photo");
                photo.corner_radius_pct = 12.0;
                photo.aspect_label = Some(photo_lbl);
                els.push(photo);
            } else {
                let ty = sy + pill_h + 22.0;
                let th = ch * 0.33;
                let mut h1 = base_el("cover_title", ElementKind::Text, sx, ty, sw, th, "heading");
                h1.text = Some(title_txt);
                h1.font_family = Some(c.brand.fonts.heading.clone());
                h1.font_size_pt = c.pt(44.0);
                h1.bold = true;
                h1.text_color = Some(c.ink_bg.clone());
                els.push(h1);

                let sub_y = ty + th + 10.0;
                let sub_h = ch * 0.14;
                let mut sub = base_el("cover_sub", ElementKind::Text, sx, sub_y, sw, sub_h, "subhead");
                sub.text = Some(sub_txt);
                sub.font_family = Some(c.brand.fonts.body.clone());
                sub.font_size_pt = c.pt(20.0);
                sub.text_color = Some(c.muted_bg.clone());
                els.push(sub);

                let py = sub_y + sub_h + 16.0;
                let mut photo = base_el("cover_photo", ElementKind::PhotoPlaceholder, sx, py, sw, (sy + ch - py).max(150.0), "photo");
                photo.corner_radius_pct = 14.0;
                photo.aspect_label = Some(photo_lbl);
                els.push(photo);
            }
        }
        SlideArchetype::CoverMinimal => {
            let mut frame = base_el("min_frame", ElementKind::RoundRect, sx, sy + ch * 0.08, sw, ch * 0.84, "card");
            frame.fill = Some(c.surf.clone());
            frame.stroke = Some(c.acc2.clone());
            frame.stroke_width = 2.0;
            frame.corner_radius_pct = 6.0;
            els.push(frame);

            let mut tag = base_el("min_badge", ElementKind::Text, sx + 48.0, sy + ch * 0.18, sw - 96.0, ch * 0.10, "badge");
            tag.text = Some(c.pick(&slots.badge, "COLECCION EDITORIAL", "EDITORIAL COLLECTION", "NUEVA EDICION", "NEW EDITION"));
            tag.font_family = Some(c.brand.fonts.body.clone());
            tag.font_size_pt = c.pt(15.0);
            tag.bold = true;
            tag.uppercase = true;
            tag.letter_spacing = 2.0;
            tag.align = TextAlign::Center;
            tag.text_color = Some(ensure_contrast_ink(&c.surf, &c.acc, 4.5));
            els.push(tag);

            let mut h1 = base_el("min_title", ElementKind::Text, sx + 48.0, sy + ch * 0.30, sw - 96.0, ch * 0.32, "heading");
            h1.text = Some(c.pick(&slots.title, "Titular minimalista con presencia", "Minimalist Headline With Presence", &format!("Guia esencial de {}", c.topic), &format!("Essential Guide to {}", c.topic)));
            h1.font_family = Some(c.brand.fonts.heading.clone());
            h1.font_size_pt = c.pt(44.0);
            h1.bold = true;
            h1.align = TextAlign::Center;
            h1.valign = VerticalAlign::Middle;
            h1.text_color = Some(c.ink_surf.clone());
            els.push(h1);

            let mut line = base_el("min_line", ElementKind::Line, sx + sw * 0.38, sy + ch * 0.66, sw * 0.24, 4.0, "divider");
            line.stroke = Some(c.acc.clone());
            line.stroke_width = 3.0;
            els.push(line);

            let mut sub = base_el("min_sub", ElementKind::Text, sx + 64.0, sy + ch * 0.71, sw - 128.0, ch * 0.16, "subhead");
            sub.text = Some(c.pick(&slots.subtitle, "Subtitulo elegante de dos lineas para enmarcar el tema.", "Clean two-line subtitle framing your message.", "Ideas directas y aplicables desde el primer minuto.", "Direct, actionable insights from minute one."));
            sub.font_family = Some(c.brand.fonts.body.clone());
            sub.font_size_pt = c.pt(19.0);
            sub.align = TextAlign::Center;
            sub.text_color = Some(c.muted_surf.clone());
            els.push(sub);
        }
        SlideArchetype::EditorialSplit => {
            let gap = 26.0;
            let half_w = (sw - gap) * 0.5;
            let mut photo = base_el("split_photo", ElementKind::PhotoPlaceholder, sx, sy + 12.0, half_w, ch - 24.0, "photo");
            photo.corner_radius_pct = 10.0;
            photo.aspect_label = Some(slots.photo_label.clone().unwrap_or_else(|| "[FOTO VERTICAL · Frame]".into()));
            els.push(photo);

            let rx = sx + half_w + gap;
            let pill_h = (c.sh * 0.05).clamp(34.0, 52.0);
            let mut pill = base_el("split_badge", ElementKind::Pill, rx, sy + 24.0, (half_w * 0.72).max(140.0), pill_h, "badge");
            pill.fill = Some(c.acc.clone());
            pill.text = Some(c.pick(&slots.badge, "DESTACADO", "SPOTLIGHT", "CLAVE VISUAL", "KEY INSIGHT"));
            pill.font_family = Some(c.brand.fonts.body.clone());
            pill.font_size_pt = c.pt(14.0);
            pill.bold = true;
            pill.uppercase = true;
            pill.text_color = Some(c.ink_acc.clone());
            els.push(pill);

            let mut head = base_el("split_title", ElementKind::Text, rx, sy + pill_h + 44.0, half_w, ch * 0.34, "heading");
            head.text = Some(c.pick(&slots.title, "Titular editorial en columna", "Editorial Split Headline", "Diseno limpio que destaca tu oferta", "Clean layout that elevates your offer"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(32.0);
            head.bold = true;
            head.text_color = Some(c.ink_bg.clone());
            els.push(head);

            let mut body = base_el("split_body", ElementKind::Text, rx, sy + pill_h + 44.0 + ch * 0.36, half_w, ch * 0.38, "body");
            body.text = Some(c.pick(&slots.body, "Cuenta aqui la historia de tu producto o servicio en 3 lineas breves.", "Share your product story or key benefit in three crisp lines.", "Combina fotografia luminosa con jerarquia clara para retener la atencion.", "Pair bright imagery with clear hierarchy to hold attention effortlessly."));
            body.font_family = Some(c.brand.fonts.body.clone());
            body.font_size_pt = c.pt(18.5);
            body.text_color = Some(c.muted_bg.clone());
            els.push(body);
        }
        SlideArchetype::HookCard => {
            let mut card = base_el("hook_card", ElementKind::RoundRect, sx, sy + ch * 0.12, sw, ch * 0.76, "card");
            card.fill = Some(c.surf.clone());
            card.stroke = Some(c.acc2.clone());
            card.stroke_width = 2.0;
            card.corner_radius_pct = 8.0;
            els.push(card);

            let mut num = base_el("hook_num", ElementKind::Text, sx + 40.0, sy + ch * 0.18, sw - 80.0, ch * 0.11, "badge");
            num.text = Some(slots.badge.clone().unwrap_or_else(|| format!("{:02} / {:02}", idx + 1, total)));
            num.font_family = Some(c.brand.fonts.body.clone());
            num.font_size_pt = c.pt(17.0);
            num.bold = true;
            num.text_color = Some(ensure_contrast_ink(&c.surf, &c.acc, 4.5));
            els.push(num);

            let mut head = base_el("hook_title", ElementKind::Text, sx + 40.0, sy + ch * 0.31, sw - 80.0, ch * 0.28, "heading");
            head.text = Some(c.pick(&slots.title, "Frase gancho potente va aqui", "Strong Hook Statement Goes Here", "El error mas comun que frena tus resultados", "Most people overlook this one key detail"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(36.0);
            head.bold = true;
            head.text_color = Some(c.ink_surf.clone());
            els.push(head);

            let mut body = base_el("hook_body", ElementKind::Text, sx + 40.0, sy + ch * 0.61, sw - 80.0, ch * 0.21, "body");
            body.text = Some(c.pick(&slots.body, "Explica el punto clave en dos frases directas para tu audiencia.", "Explain the core pain point in two crisp sentences.", "Simplifica el mensaje principal y da aire visual: la claridad convierte mas.", "Focus on clarity and rhythm first — small shifts multiply engagement."));
            body.font_family = Some(c.brand.fonts.body.clone());
            body.font_size_pt = c.pt(20.0);
            body.text_color = Some(c.muted_surf.clone());
            els.push(body);
        }
        SlideArchetype::PhotoFeature => {
            let mut photo = base_el("feat_photo", ElementKind::PhotoPlaceholder, sx, sy + 8.0, sw, ch * 0.56, "photo");
            photo.corner_radius_pct = 12.0;
            photo.aspect_label = Some(slots.photo_label.clone().unwrap_or_else(|| "[FOTO DESTACADA · Arrastra Canva Frame]".into()));
            els.push(photo);

            let ty = sy + ch * 0.60;
            let mut head = base_el("feat_title", ElementKind::Text, sx, ty, sw, ch * 0.17, "heading");
            head.text = Some(c.pick(&slots.title, "Titulo destacado con foto", "Visual Spotlight Title", "Muestra el resultado real a primera vista", "Show the transformation in one glance"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(33.0);
            head.bold = true;
            head.text_color = Some(c.ink_bg.clone());
            els.push(head);

            let mut body = base_el("feat_body", ElementKind::Text, sx, ty + ch * 0.18, sw, ch * 0.19, "body");
            body.text = Some(c.pick(&slots.body, "Acompana la foto con un beneficio breve o historia real.", "Pair your photo with a short story or client win.", "Una imagen limpia con dos lineas de contexto genera confianza al instante.", "Clean imagery plus two lines of context builds instant trust."));
            body.font_family = Some(c.brand.fonts.body.clone());
            body.font_size_pt = c.pt(19.5);
            body.text_color = Some(c.muted_bg.clone());
            els.push(body);
        }
        SlideArchetype::Moodboard3Photo => {
            let mut head = base_el("mood_title", ElementKind::Text, sx, sy + 6.0, sw, ch * 0.13, "heading");
            head.text = Some(c.pick(&slots.title, "Moodboard · Inspiracion de Marca", "Brand Moodboard · Visual Story", "Estetica visual coherente en 3 tomas", "Cohesive visual mood in three frames"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(30.0);
            head.bold = true;
            head.text_color = Some(c.ink_bg.clone());
            els.push(head);

            let top = sy + ch * 0.16;
            let grid_h = ch * 0.72;
            let gap = 18.0;
            let lw = sw * 0.56 - gap * 0.5;
            let rw = sw - lw - gap;
            let rh = (grid_h - gap) * 0.5;

            let mut p1 = base_el("mood_photo_1", ElementKind::PhotoPlaceholder, sx, top, lw, grid_h, "photo");
            p1.corner_radius_pct = 10.0;
            p1.aspect_label = Some("[FOTO 1 PRINCIPAL · Frame]".into());
            els.push(p1);

            let mut p2 = base_el("mood_photo_2", ElementKind::PhotoPlaceholder, sx + lw + gap, top, rw, rh, "photo");
            p2.corner_radius_pct = 10.0;
            p2.aspect_label = Some("[FOTO 2 DETALLE]".into());
            els.push(p2);

            let mut p3 = base_el("mood_photo_3", ElementKind::PhotoPlaceholder, sx + lw + gap, top + rh + gap, rw, rh, "photo");
            p3.corner_radius_pct = 10.0;
            p3.aspect_label = Some("[FOTO 3 TEXTURA]".into());
            els.push(p3);

            let mut sub = base_el("mood_sub", ElementKind::Text, sx, top + grid_h + 12.0, sw, ch * 0.10, "subhead");
            sub.text = Some(c.pick(&slots.subtitle, "Paleta, texturas y detalles de temporada.", "Seasonal palette, textures, and signature details.", "Tres encuadres clave que resumen tu estilo.", "Three signature angles that define your brand."));
            sub.font_family = Some(c.brand.fonts.body.clone());
            sub.font_size_pt = c.pt(17.5);
            sub.text_color = Some(c.muted_bg.clone());
            els.push(sub);
        }
        SlideArchetype::PolaroidFrame => {
            let card_w = (sw * 0.82).min(ch * 0.78);
            let card_h = ch * 0.88;
            let cx = sx + (sw - card_w) * 0.5;
            let cy = sy + (ch - card_h) * 0.5;

            let mut card = base_el("pol_card", ElementKind::RoundRect, cx, cy, card_w, card_h, "card");
            card.fill = Some(c.surf.clone());
            card.stroke = Some(c.acc2.clone());
            card.stroke_width = 2.0;
            card.corner_radius_pct = 4.0;
            els.push(card);

            let pad = 26.0;
            let mut photo = base_el("pol_photo", ElementKind::PhotoPlaceholder, cx + pad, cy + pad, card_w - pad * 2.0, card_h * 0.68, "photo");
            photo.corner_radius_pct = 4.0;
            photo.aspect_label = Some(slots.photo_label.clone().unwrap_or_else(|| "[FOTO POLAROID · Frame]".into()));
            els.push(photo);

            let cap_y = cy + pad + card_h * 0.67 + 12.0;
            let mut cap = base_el("pol_title", ElementKind::Text, cx + pad, cap_y, card_w - pad * 2.0, card_h * 0.11, "heading");
            cap.text = Some(c.pick(&slots.title, "Momento destacado", "Featured Moment", "Detras de cada detalle", "Behind every single detail"));
            cap.font_family = Some(c.brand.fonts.heading.clone());
            cap.font_size_pt = c.pt(25.0);
            cap.bold = true;
            cap.align = TextAlign::Center;
            cap.text_color = Some(c.ink_surf.clone());
            els.push(cap);

            let mut sub = base_el("pol_sub", ElementKind::Text, cx + pad, cap_y + card_h * 0.125, card_w - pad * 2.0, card_h * 0.095, "subhead");
            sub.text = Some(c.pick(&slots.subtitle, "Nota corta o fecha especial", "Short caption or special date", "Proceso real, resultados reales", "Real process, real craft"));
            sub.font_family = Some(c.brand.fonts.body.clone());
            sub.font_size_pt = c.pt(16.5);
            sub.align = TextAlign::Center;
            sub.text_color = Some(c.muted_surf.clone());
            els.push(sub);
        }
        SlideArchetype::ChecklistCards => {
            let mut head = base_el("list_title", ElementKind::Text, sx, sy + 8.0, sw, ch * 0.17, "heading");
            head.text = Some(c.pick(&slots.title, "Lista rapida en 3 pasos", "3 Quick Steps Checklist", "3 pasos clave para aplicarlo hoy", "3 Essential Steps to Get It Right"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(34.0);
            head.bold = true;
            head.text_color = Some(c.ink_bg.clone());
            els.push(head);

            let items: Vec<String> = if !slots.bullets.is_empty() {
                slots.bullets.iter().take(4).cloned().collect()
            } else if c.is_sell {
                if c.is_en {
                    vec!["01 · First step headline and short note".into(), "02 · Second step headline and short note".into(), "03 · Third step headline and short note".into()]
                } else {
                    vec!["01 · Primer paso con descripcion breve".into(), "02 · Segundo paso con descripcion breve".into(), "03 · Tercer paso con descripcion breve".into()]
                }
            } else if c.is_en {
                vec!["01 · Define one clear promise per slide".into(), "02 · Keep breathing room around every box".into(), "03 · End with one unmistakable next action".into()]
            } else {
                vec!["01 · Define una sola idea fuerte por slide".into(), "02 · Deja aire visual y buen contraste".into(), "03 · Cierra con una llamada a la accion clara".into()]
            };

            let row_top = sy + ch * 0.22;
            let row_gap = 16.0;
            let n = items.len().max(1);
            let row_h = ((ch * 0.74) - row_gap * (n.saturating_sub(1) as f32)) / n as f32;
            for (k, item) in items.iter().enumerate() {
                let ry = row_top + k as f32 * (row_h + row_gap);
                let mut card = base_el(&format!("step_card_{}", k + 1), ElementKind::RoundRect, sx, ry, sw, row_h, "card");
                card.fill = Some(c.surf.clone());
                card.stroke = Some(c.acc2.clone());
                card.stroke_width = 1.5;
                card.corner_radius_pct = 12.0;
                els.push(card);

                let mut txt = base_el(&format!("step_text_{}", k + 1), ElementKind::Text, sx + 28.0, ry + 10.0, sw - 56.0, row_h - 20.0, "body");
                txt.text = Some(item.clone());
                txt.font_family = Some(c.brand.fonts.body.clone());
                txt.font_size_pt = c.pt(20.5);
                txt.bold = true;
                txt.valign = VerticalAlign::Middle;
                txt.text_color = Some(c.ink_surf.clone());
                els.push(txt);
            }
        }
        SlideArchetype::TimelineSteps => {
            let mut head = base_el("tl_title", ElementKind::Text, sx, sy + 8.0, sw, ch * 0.16, "heading");
            head.text = Some(c.pick(&slots.title, "Tu proceso en 3 etapas", "Your 3-Stage Roadmap", "Como trabajamos paso a paso", "How Our Process Works"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(34.0);
            head.bold = true;
            head.text_color = Some(c.ink_bg.clone());
            els.push(head);

            let items: Vec<String> = if !slots.bullets.is_empty() {
                slots.bullets.iter().take(4).cloned().collect()
            } else if c.is_en {
                vec!["Step 1 · Discovery & brand palette alignment".into(), "Step 2 · Modular layout & copy polish".into(), "Step 3 · Final delivery ready in Canva".into()]
            } else {
                vec!["Etapa 1 · Diagnostico y paleta de marca".into(), "Etapa 2 · Diseno modular y textos claros".into(), "Etapa 3 · Entrega final lista en Canva".into()]
            };

            let top = sy + ch * 0.22;
            let n = items.len().max(1);
            let gap = 18.0;
            let row_h = ((ch * 0.74) - gap * (n.saturating_sub(1) as f32)) / n as f32;
            let node_d = (row_h * 0.46).clamp(44.0, 68.0);

            // Riel vertical conector detrás de los nodos
            let mut rail = base_el("tl_rail", ElementKind::Rect, sx + node_d * 0.5 - 2.0, top + node_d * 0.5, 4.0, (n.saturating_sub(1) as f32) * (row_h + gap), "bg_decor");
            rail.fill = Some(c.acc2.clone());
            els.push(rail);

            for (k, item) in items.iter().enumerate() {
                let ry = top + k as f32 * (row_h + gap);
                let mut dot = base_el(&format!("tl_node_{}", k + 1), ElementKind::Ellipse, sx, ry + (row_h - node_d) * 0.5, node_d, node_d, "badge");
                dot.fill = Some(c.acc.clone());
                dot.text = Some(format!("{}", k + 1));
                dot.font_family = Some(c.brand.fonts.body.clone());
                dot.font_size_pt = c.pt(18.0);
                dot.bold = true;
                dot.align = TextAlign::Center;
                dot.valign = VerticalAlign::Middle;
                dot.text_color = Some(c.ink_acc.clone());
                dot.padding = 4.0;
                els.push(dot);

                let tx = sx + node_d + 22.0;
                let mut card = base_el(&format!("tl_card_{}", k + 1), ElementKind::RoundRect, tx, ry, sw - node_d - 22.0, row_h, "card");
                card.fill = Some(c.surf.clone());
                card.stroke = Some(c.acc2.clone());
                card.stroke_width = 1.5;
                card.corner_radius_pct = 10.0;
                els.push(card);

                let mut txt = base_el(&format!("tl_txt_{}", k + 1), ElementKind::Text, tx + 22.0, ry + 10.0, sw - node_d - 66.0, row_h - 20.0, "body");
                txt.text = Some(item.clone());
                txt.font_family = Some(c.brand.fonts.body.clone());
                txt.font_size_pt = c.pt(19.5);
                txt.valign = VerticalAlign::Middle;
                txt.text_color = Some(c.ink_surf.clone());
                els.push(txt);
            }
        }
        SlideArchetype::StatsSpotlight => {
            let mut card = base_el("stat_card", ElementKind::RoundRect, sx, sy + ch * 0.14, sw, ch * 0.72, "card");
            card.fill = Some(c.acc.clone());
            card.corner_radius_pct = 10.0;
            els.push(card);

            let mut big = base_el("stat_value", ElementKind::Text, sx + 32.0, sy + ch * 0.21, sw - 64.0, ch * 0.28, "heading");
            big.text = Some(slots.stat.clone().unwrap_or_else(|| if c.is_sell { "94%".into() } else { "3X".into() }));
            big.font_family = Some(c.brand.fonts.heading.clone());
            big.font_size_pt = c.pt(62.0);
            big.bold = true;
            big.align = TextAlign::Center;
            big.valign = VerticalAlign::Middle;
            big.text_color = Some(c.ink_acc.clone());
            els.push(big);

            let mut cap = base_el("stat_desc", ElementKind::Text, sx + 48.0, sy + ch * 0.53, sw - 96.0, ch * 0.25, "body");
            cap.text = Some(c.pick(&slots.body, "Destaca aqui tu dato, porcentaje o resultado clave.", "Highlight your key metric or client win right here.", "Mas rapido crear contenido semanal con plantillas listas.", "Faster weekly content creation with reusable templates."));
            cap.font_family = Some(c.brand.fonts.body.clone());
            cap.font_size_pt = c.pt(21.0);
            cap.align = TextAlign::Center;
            cap.text_color = Some(c.ink_acc.clone());
            els.push(cap);
        }
        SlideArchetype::MultiStats => {
            let mut head = base_el("ms_title", ElementKind::Text, sx, sy + 8.0, sw, ch * 0.16, "heading");
            head.text = Some(c.pick(&slots.title, "Resultados en cifras", "Results by the Numbers", "Impacto real en numeros", "Real Impact at a Glance"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(34.0);
            head.bold = true;
            head.text_color = Some(c.ink_bg.clone());
            els.push(head);

            let items: Vec<String> = if !slots.bullets.is_empty() {
                slots.bullets.iter().take(3).cloned().collect()
            } else if c.is_en {
                vec!["+120% | Higher weekly reach".into(), "5 MIN | Average edit time".into(), "4.9/5 | Client satisfaction".into()]
            } else {
                vec!["+120% | Mas alcance semanal".into(), "5 MIN | Edicion por post".into(), "4.9/5 | Valoracion clientas".into()]
            };

            let top = sy + ch * 0.24;
            let gap = 18.0;
            let n = items.len().max(1);
            if c.is_wide {
                let cw = (sw - gap * (n.saturating_sub(1) as f32)) / n as f32;
                let bh = ch * 0.66;
                for (k, raw) in items.iter().enumerate() {
                    let (metric, desc) = raw.split_once('|').unwrap_or((raw.as_str(), ""));
                    let cx = sx + k as f32 * (cw + gap);
                    let mut card = base_el(&format!("ms_card_{}", k + 1), ElementKind::RoundRect, cx, top, cw, bh, "card");
                    card.fill = Some(c.surf.clone());
                    card.stroke = Some(c.acc2.clone());
                    card.stroke_width = 1.5;
                    card.corner_radius_pct = 10.0;
                    els.push(card);

                    let mut v = base_el(&format!("ms_val_{}", k + 1), ElementKind::Text, cx + 16.0, top + 28.0, cw - 32.0, bh * 0.42, "heading");
                    v.text = Some(metric.trim().into());
                    v.font_family = Some(c.brand.fonts.heading.clone());
                    v.font_size_pt = c.pt(36.0);
                    v.bold = true;
                    v.align = TextAlign::Center;
                    v.valign = VerticalAlign::Middle;
                    v.text_color = Some(ensure_contrast_ink(&c.surf, &c.acc, 4.5));
                    els.push(v);

                    let mut d = base_el(&format!("ms_desc_{}", k + 1), ElementKind::Text, cx + 16.0, top + bh * 0.54, cw - 32.0, bh * 0.36, "body");
                    d.text = Some(desc.trim().into());
                    d.font_family = Some(c.brand.fonts.body.clone());
                    d.font_size_pt = c.pt(17.5);
                    d.align = TextAlign::Center;
                    d.text_color = Some(c.muted_surf.clone());
                    els.push(d);
                }
            } else {
                let rh = ((ch * 0.72) - gap * (n.saturating_sub(1) as f32)) / n as f32;
                for (k, raw) in items.iter().enumerate() {
                    let (metric, desc) = raw.split_once('|').unwrap_or((raw.as_str(), ""));
                    let ry = top + k as f32 * (rh + gap);
                    let mut card = base_el(&format!("ms_card_{}", k + 1), ElementKind::RoundRect, sx, ry, sw, rh, "card");
                    card.fill = Some(c.surf.clone());
                    card.stroke = Some(c.acc2.clone());
                    card.stroke_width = 1.5;
                    card.corner_radius_pct = 10.0;
                    els.push(card);

                    let mut v = base_el(&format!("ms_val_{}", k + 1), ElementKind::Text, sx + 24.0, ry + 12.0, sw * 0.34, rh - 24.0, "heading");
                    v.text = Some(metric.trim().into());
                    v.font_family = Some(c.brand.fonts.heading.clone());
                    v.font_size_pt = c.pt(34.0);
                    v.bold = true;
                    v.valign = VerticalAlign::Middle;
                    v.text_color = Some(ensure_contrast_ink(&c.surf, &c.acc, 4.5));
                    els.push(v);

                    let mut d = base_el(&format!("ms_desc_{}", k + 1), ElementKind::Text, sx + sw * 0.38, ry + 12.0, sw * 0.58, rh - 24.0, "body");
                    d.text = Some(desc.trim().into());
                    d.font_family = Some(c.brand.fonts.body.clone());
                    d.font_size_pt = c.pt(19.5);
                    d.valign = VerticalAlign::Middle;
                    d.text_color = Some(c.ink_surf.clone());
                    els.push(d);
                }
            }
        }
        SlideArchetype::QuoteEditorial => {
            let mut bar = base_el("quote_bar", ElementKind::Rect, sx, sy + ch * 0.22, 10.0, ch * 0.46, "accent_bar");
            bar.fill = Some(c.acc.clone());
            els.push(bar);

            let mut q = base_el("quote_text", ElementKind::Text, sx + 34.0, sy + ch * 0.20, sw - 40.0, ch * 0.42, "heading");
            q.text = Some(c.pick(&slots.title, "\"Agrega aqui una cita inspiradora o testimonio de clienta.\"", "\"Insert an inspiring quote or client testimonial here.\"", "\"Un diseno coherente hace que te reconozcan antes de leer una sola palabra.\"", "\"Consistent design makes your brand recognizable before anyone reads a word.\""));
            q.font_family = Some(c.brand.fonts.heading.clone());
            q.font_size_pt = c.pt(31.0);
            q.italic = true;
            q.text_color = Some(c.ink_bg.clone());
            els.push(q);

            let mut author = base_el("quote_author", ElementKind::Text, sx + 34.0, sy + ch * 0.66, sw - 40.0, ch * 0.12, "subhead");
            author.text = Some(c.pick(&slots.author, "— NOMBRE CLIENTA · CARGO", "— CLIENT NAME · ROLE", "— NOTA DE ESTUDIO", "— STUDIO NOTE"));
            author.font_family = Some(c.brand.fonts.body.clone());
            author.font_size_pt = c.pt(16.5);
            author.bold = true;
            author.text_color = Some(c.muted_bg.clone());
            els.push(author);
        }
        SlideArchetype::TestimonialStars => {
            let mut card = base_el("rev_card", ElementKind::RoundRect, sx, sy + ch * 0.08, sw, ch * 0.84, "card");
            card.fill = Some(c.surf.clone());
            card.stroke = Some(c.acc2.clone());
            card.stroke_width = 2.0;
            card.corner_radius_pct = 10.0;
            els.push(card);

            let stars_w = (sw * 0.38).clamp(180.0, 300.0);
            let mut stars = base_el("rev_stars", ElementKind::Pill, sx + (sw - stars_w) * 0.5, sy + ch * 0.13, stars_w, 48.0, "badge");
            stars.fill = Some(c.acc.clone());
            stars.text = Some("* * * * *  5.0".into());
            stars.font_family = Some(c.brand.fonts.body.clone());
            stars.font_size_pt = c.pt(15.0);
            stars.bold = true;
            stars.padding = 6.0;
            stars.text_color = Some(c.ink_acc.clone());
            els.push(stars);

            let mut body = base_el("rev_body", ElementKind::Text, sx + 44.0, sy + ch * 0.25, sw - 88.0, ch * 0.36, "body");
            body.text = Some(c.pick(&slots.body, "\"Estas plantillas me ahorraron horas cada semana y mi perfil ahora luce super profesional.\"", "\"These templates saved me hours every week and elevated our entire brand presence.\"", "\"Desde que usamos este sistema de marca, cada publicacion sale en minutos y atrae mejores clientes.\"", "\"Since adopting this brand system, every post ships in minutes and attracts higher-value clients.\""));
            body.font_family = Some(c.brand.fonts.heading.clone());
            body.font_size_pt = c.pt(25.0);
            body.italic = true;
            body.align = TextAlign::Center;
            body.valign = VerticalAlign::Middle;
            body.text_color = Some(c.ink_surf.clone());
            els.push(body);

            let av_d = (ch * 0.13).clamp(64.0, 108.0);
            let mut avatar = base_el("rev_avatar", ElementKind::PhotoPlaceholder, sx + (sw - av_d) * 0.5, sy + ch * 0.63, av_d, av_d, "photo");
            avatar.corner_radius_pct = 50.0;
            avatar.aspect_label = Some(slots.photo_label.clone().unwrap_or_else(|| "AVATAR".into()));
            els.push(avatar);

            let mut who = base_el("rev_author", ElementKind::Text, sx + 44.0, sy + ch * 0.64 + av_d + 8.0, sw - 88.0, ch * 0.11, "subhead");
            who.text = Some(c.pick(&slots.author, "Sofia Mendez · Fundadora", "Sophia Reed · Founder", "Camila Ortiz · Directora Creativa", "Claire Bennett · Creative Director"));
            who.font_family = Some(c.brand.fonts.body.clone());
            who.font_size_pt = c.pt(17.0);
            who.bold = true;
            who.align = TextAlign::Center;
            who.text_color = Some(c.muted_surf.clone());
            els.push(who);
        }
        SlideArchetype::ComparisonTwoCol => {
            let mut head = base_el("cmp_title", ElementKind::Text, sx, sy + 8.0, sw, ch * 0.15, "heading");
            head.text = Some(c.pick(&slots.title, "Comparativa: Antes vs. Despues", "Before vs. After Comparison", "Improvisar vs. Sistema de Marca", "Generic Posts vs. Brand System"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(33.0);
            head.bold = true;
            head.text_color = Some(c.ink_bg.clone());
            els.push(head);

            let gap = 22.0;
            let col_w = (sw - gap) * 0.5;
            let top = sy + ch * 0.21;
            let card_h = ch * 0.74;

            let left_head = c.pick(&slots.left_title, "ANTES", "BEFORE", "SIN SISTEMA", "WITHOUT SYSTEM");
            let right_head = c.pick(&slots.right_title, "DESPUES", "AFTER", "CON PLANTILLAS", "WITH TEMPLATES");
            let left_list = if !slots.left_items.is_empty() {
                slots.left_items.iter().map(|s| format!("- {s}")).collect::<Vec<_>>().join("\n")
            } else if c.is_en {
                "- Hours from scratch\n- Mixed fonts\n- Low recall".into()
            } else {
                "- Horas desde cero\n- Fuentes mezcladas\n- Poco recuerdo".into()
            };
            let right_list = if !slots.right_items.is_empty() {
                slots.right_items.iter().map(|s| format!("+ {s}")).collect::<Vec<_>>().join("\n")
            } else if c.is_en {
                "+ Ready in 5 min\n+ Cohesive feed\n+ Instant trust".into()
            } else {
                "+ Listo en 5 min\n+ Feed coherente\n+ Confianza real".into()
            };

            let mut lc = base_el("cmp_left_bg", ElementKind::RoundRect, sx, top, col_w, card_h, "card");
            lc.fill = Some(c.surf.clone());
            lc.stroke = Some(c.acc2.clone());
            lc.stroke_width = 1.5;
            lc.corner_radius_pct = 8.0;
            els.push(lc);

            let mut lt = base_el("cmp_left_txt", ElementKind::Text, sx + 22.0, top + 24.0, col_w - 44.0, card_h - 48.0, "body");
            lt.text = Some(format!("{left_head}\n\n{left_list}"));
            lt.font_family = Some(c.brand.fonts.body.clone());
            lt.font_size_pt = c.pt(19.5);
            lt.text_color = Some(c.ink_surf.clone());
            els.push(lt);

            let right_bg = blend_hex(&c.acc2, &c.surf, 0.45);
            let mut rc = base_el("cmp_right_bg", ElementKind::RoundRect, sx + col_w + gap, top, col_w, card_h, "card");
            rc.fill = Some(right_bg.clone());
            rc.stroke = Some(c.acc.clone());
            rc.stroke_width = 2.0;
            rc.corner_radius_pct = 8.0;
            els.push(rc);

            let mut rt = base_el("cmp_right_txt", ElementKind::Text, sx + col_w + gap + 22.0, top + 24.0, col_w - 44.0, card_h - 48.0, "body");
            rt.text = Some(format!("{right_head}\n\n{right_list}"));
            rt.font_family = Some(c.brand.fonts.body.clone());
            rt.font_size_pt = c.pt(19.5);
            rt.bold = true;
            rt.text_color = Some(ensure_contrast_ink(&right_bg, &c.brand.palette.ink, 5.5));
            els.push(rt);
        }
        SlideArchetype::MythVsFact => {
            let gap = 22.0;
            let block_h = (ch - gap - 12.0) * 0.5;
            // Bloque superior: MITO
            let mut m_card = base_el("myth_card", ElementKind::RoundRect, sx, sy + 6.0, sw, block_h, "card");
            m_card.fill = Some(c.surf.clone());
            m_card.stroke = Some(c.acc2.clone());
            m_card.stroke_width = 1.5;
            m_card.corner_radius_pct = 10.0;
            els.push(m_card);

            let mut m_tag = base_el("myth_tag", ElementKind::Pill, sx + 28.0, sy + 24.0, 210.0, 46.0, "badge");
            m_tag.fill = Some(c.acc2.clone());
            m_tag.text = Some(c.pick(&slots.left_title, "MITO", "MYTH", "MITO COMUN", "COMMON MYTH"));
            m_tag.font_family = Some(c.brand.fonts.body.clone());
            m_tag.font_size_pt = c.pt(14.0);
            m_tag.bold = true;
            m_tag.padding = 6.0;
            m_tag.text_color = Some(ensure_contrast_ink(&c.acc2, &c.brand.palette.ink, 4.6));
            els.push(m_tag);

            let mut m_txt = base_el("myth_body", ElementKind::Text, sx + 28.0, sy + 82.0, sw - 56.0, block_h - 96.0, "body");
            m_txt.text = Some(c.pick(&slots.body, "\"Necesitas horas de diseno para que tu cuenta se vea profesional.\"", "\"You need hours of design work to make your feed look polished.\"", "\"Publicar todos los dias importa mas que tener identidad visual.\"", "\"Posting daily matters more than having visual identity.\""));
            m_txt.font_family = Some(c.brand.fonts.heading.clone());
            m_txt.font_size_pt = c.pt(24.0);
            m_txt.text_color = Some(c.muted_surf.clone());
            els.push(m_txt);

            // Bloque inferior: REALIDAD
            let fy = sy + 6.0 + block_h + gap;
            let mut f_card = base_el("fact_card", ElementKind::RoundRect, sx, fy, sw, block_h, "card");
            f_card.fill = Some(c.acc.clone());
            f_card.corner_radius_pct = 10.0;
            els.push(f_card);

            let mut f_tag = base_el("fact_tag", ElementKind::Pill, sx + 28.0, fy + 20.0, 220.0, 46.0, "badge");
            f_tag.fill = Some(c.surf.clone());
            f_tag.text = Some(c.pick(&slots.right_title, "REALIDAD", "FACT", "REALIDAD", "REALITY"));
            f_tag.font_family = Some(c.brand.fonts.body.clone());
            f_tag.font_size_pt = c.pt(14.0);
            f_tag.bold = true;
            f_tag.padding = 6.0;
            f_tag.text_color = Some(c.ink_surf.clone());
            els.push(f_tag);

            let mut f_txt = base_el("fact_body", ElementKind::Text, sx + 28.0, fy + 78.0, sw - 56.0, block_h - 92.0, "body");
            f_txt.text = Some(c.pick(&slots.subtitle, "Con 10 plantillas bien estructuradas creas un mes completo en minutos.", "With 10 structured templates you create a full month in minutes.", "Un sistema reconocible convierte visitas frias en seguidores fieles.", "A recognizable system turns casual visitors into loyal followers."));
            f_txt.font_family = Some(c.brand.fonts.body.clone());
            f_txt.font_size_pt = c.pt(22.0);
            f_txt.bold = true;
            f_txt.text_color = Some(c.ink_acc.clone());
            els.push(f_txt);
        }
        SlideArchetype::FaqList => {
            let mut head = base_el("faq_title", ElementKind::Text, sx, sy + 6.0, sw, ch * 0.15, "heading");
            head.text = Some(c.pick(&slots.title, "Preguntas Frecuentes", "Frequently Asked Questions", "Dudas rapidas resueltas", "Quick Answers"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(34.0);
            head.bold = true;
            head.text_color = Some(c.ink_bg.clone());
            els.push(head);

            let qas: Vec<String> = if !slots.bullets.is_empty() {
                slots.bullets.iter().take(3).cloned().collect()
            } else if c.is_en {
                vec!["Q: Does it work with Canva Free? | Yes — every font and shape works on Free and Pro.".into(), "Q: Can I customize colors? | 100% editable palette, text, and photo frames.".into(), "Q: How fast do I receive it? | Instant digital PDF link right after checkout.".into()]
            } else {
                vec!["P: Funciona en Canva Free? | Si — compatible con Canva Free y Canva Pro.".into(), "P: Puedo cambiar colores y fuentes? | 100% editable para adaptarlo a tu marca.".into(), "P: Como lo recibo? | Acceso inmediato por PDF con enlace directo a Canva.".into()]
            };

            let top = sy + ch * 0.21;
            let gap = 16.0;
            let n = qas.len().max(1);
            let rh = ((ch * 0.75) - gap * (n.saturating_sub(1) as f32)) / n as f32;
            for (k, raw) in qas.iter().enumerate() {
                let (q, a) = raw.split_once('|').unwrap_or((raw.as_str(), ""));
                let ry = top + k as f32 * (rh + gap);
                let mut card = base_el(&format!("faq_card_{}", k + 1), ElementKind::RoundRect, sx, ry, sw, rh, "card");
                card.fill = Some(c.surf.clone());
                card.stroke = Some(c.acc2.clone());
                card.stroke_width = 1.5;
                card.corner_radius_pct = 8.0;
                els.push(card);

                let mut qt = base_el(&format!("faq_q_{}", k + 1), ElementKind::Text, sx + 24.0, ry + 12.0, sw - 48.0, rh * 0.42, "subhead");
                qt.text = Some(q.trim().into());
                qt.font_family = Some(c.brand.fonts.body.clone());
                qt.font_size_pt = c.pt(18.5);
                qt.bold = true;
                qt.text_color = Some(ensure_contrast_ink(&c.surf, &c.acc, 4.5));
                els.push(qt);

                let mut at = base_el(&format!("faq_a_{}", k + 1), ElementKind::Text, sx + 24.0, ry + rh * 0.46, sw - 48.0, rh * 0.48, "body");
                at.text = Some(a.trim().into());
                at.font_family = Some(c.brand.fonts.body.clone());
                at.font_size_pt = c.pt(17.5);
                at.text_color = Some(c.ink_surf.clone());
                els.push(at);
            }
        }
        SlideArchetype::PricingTiers => {
            let mut head = base_el("prc_title", ElementKind::Text, sx, sy + 6.0, sw, ch * 0.14, "heading");
            head.text = Some(c.pick(&slots.title, "Paquetes y Servicios", "Packages & Pricing", "Elige el plan ideal", "Choose Your Package"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(33.0);
            head.bold = true;
            head.text_color = Some(c.ink_bg.clone());
            els.push(head);

            let gap = 22.0;
            let cw = (sw - gap) * 0.5;
            let top = sy + ch * 0.20;
            let card_h = ch * 0.76;

            let l_title = c.pick(&slots.left_title, "ESENCIAL · $49", "ESSENTIAL · $49", "BASICO · $99", "STARTER · $99");
            let r_title = c.pick(&slots.right_title, "PRO COMPLETO · $99", "FULL PRO · $99", "ESTUDIO VIP · $199", "VIP STUDIO · $199");
            let l_body = if !slots.left_items.is_empty() {
                slots.left_items.join("\n")
            } else if c.is_en {
                "• 15 Editable Posts\n• Brand Colors Guide\n• Canva Free Ready".into()
            } else {
                "• 15 Posts Editables\n• Guia de Paleta\n• Apto Canva Free".into()
            };
            let r_body = if !slots.right_items.is_empty() {
                slots.right_items.join("\n")
            } else if c.is_en {
                "• 30 Posts + Stories\n• 12 SVG Stickers\n• Sales Mockup + PDF".into()
            } else {
                "• 30 Posts + Stories\n• 12 Stickers SVG\n• Mockup + PDF Venta".into()
            };

            let mut lc = base_el("prc_left", ElementKind::RoundRect, sx, top, cw, card_h, "card");
            lc.fill = Some(c.surf.clone());
            lc.stroke = Some(c.acc2.clone());
            lc.stroke_width = 1.5;
            lc.corner_radius_pct = 10.0;
            els.push(lc);

            let mut lt = base_el("prc_left_t", ElementKind::Text, sx + 22.0, top + 24.0, cw - 44.0, card_h * 0.22, "subhead");
            lt.text = Some(l_title);
            lt.font_family = Some(c.brand.fonts.heading.clone());
            lt.font_size_pt = c.pt(23.0);
            lt.bold = true;
            lt.text_color = Some(c.ink_surf.clone());
            els.push(lt);

            let mut lb = base_el("prc_left_b", ElementKind::Text, sx + 22.0, top + card_h * 0.28, cw - 44.0, card_h * 0.64, "body");
            lb.text = Some(l_body);
            lb.font_family = Some(c.brand.fonts.body.clone());
            lb.font_size_pt = c.pt(18.5);
            lb.text_color = Some(c.muted_surf.clone());
            els.push(lb);

            let mut rc = base_el("prc_right", ElementKind::RoundRect, sx + cw + gap, top, cw, card_h, "card");
            rc.fill = Some(c.acc.clone());
            rc.corner_radius_pct = 10.0;
            els.push(rc);

            let mut rt = base_el("prc_right_t", ElementKind::Text, sx + cw + gap + 22.0, top + 24.0, cw - 44.0, card_h * 0.22, "subhead");
            rt.text = Some(r_title);
            rt.font_family = Some(c.brand.fonts.heading.clone());
            rt.font_size_pt = c.pt(23.0);
            rt.bold = true;
            rt.text_color = Some(c.ink_acc.clone());
            els.push(rt);

            let mut rb = base_el("prc_right_b", ElementKind::Text, sx + cw + gap + 22.0, top + card_h * 0.28, cw - 44.0, card_h * 0.64, "body");
            rb.text = Some(r_body);
            rb.font_family = Some(c.brand.fonts.body.clone());
            rb.font_size_pt = c.pt(18.5);
            rb.bold = true;
            rb.text_color = Some(c.ink_acc.clone());
            els.push(rb);
        }
        SlideArchetype::PromoOffer => {
            let mut card = base_el("promo_card", ElementKind::RoundRect, sx, sy + ch * 0.08, sw, ch * 0.84, "card");
            card.fill = Some(c.surf.clone());
            card.stroke = Some(c.acc.clone());
            card.stroke_width = 3.0;
            card.corner_radius_pct = 10.0;
            els.push(card);

            let bw = (sw * 0.48).clamp(200.0, 400.0);
            let mut tag = base_el("promo_tag", ElementKind::Pill, sx + (sw - bw) * 0.5, sy + ch * 0.13, bw, 50.0, "badge");
            tag.fill = Some(c.acc.clone());
            tag.text = Some(c.pick(&slots.badge, "OFERTA ESPECIAL", "SPECIAL OFFER", "LANZAMIENTO", "NEW LAUNCH"));
            tag.font_family = Some(c.brand.fonts.body.clone());
            tag.font_size_pt = c.pt(15.0);
            tag.bold = true;
            tag.padding = 6.0;
            tag.text_color = Some(c.ink_acc.clone());
            els.push(tag);

            let mut off = base_el("promo_stat", ElementKind::Text, sx + 36.0, sy + ch * 0.24, sw - 72.0, ch * 0.20, "heading");
            off.text = Some(slots.stat.clone().unwrap_or_else(|| "30% OFF".into()));
            off.font_family = Some(c.brand.fonts.heading.clone());
            off.font_size_pt = c.pt(54.0);
            off.bold = true;
            off.align = TextAlign::Center;
            off.text_color = Some(ensure_contrast_ink(&c.surf, &c.acc, 4.5));
            els.push(off);

            let mut head = base_el("promo_title", ElementKind::Text, sx + 40.0, sy + ch * 0.46, sw - 80.0, ch * 0.16, "subhead");
            head.text = Some(c.pick(&slots.title, "Solo por tiempo limitado", "Limited-Time Launch Pricing", "Abre tu agenda esta semana", "Book Your Spot This Week"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(28.0);
            head.bold = true;
            head.align = TextAlign::Center;
            head.text_color = Some(c.ink_surf.clone());
            els.push(head);

            let mut body = base_el("promo_body", ElementKind::Text, sx + 56.0, sy + ch * 0.62, sw - 112.0, ch * 0.12, "body");
            body.text = Some(c.pick(&slots.body, "Usa el codigo STUDIO30 antes del domingo.", "Use code STUDIO30 before Sunday.", "Cupos limitados — enlace directo en bio.", "Limited slots — direct link in bio."));
            body.font_family = Some(c.brand.fonts.body.clone());
            body.font_size_pt = c.pt(18.5);
            body.align = TextAlign::Center;
            body.text_color = Some(c.muted_surf.clone());
            els.push(body);

            let btn_w = (sw * 0.54).clamp(210.0, 460.0);
            let mut btn = base_el("promo_cta", ElementKind::Pill, sx + (sw - btn_w) * 0.5, sy + ch * 0.76, btn_w, 54.0, "cta");
            btn.fill = Some(c.acc.clone());
            btn.text = Some(c.pick(&slots.cta, "QUIERO LA OFERTA", "CLAIM OFFER NOW", "RESERVAR AHORA", "BOOK NOW"));
            btn.font_family = Some(c.brand.fonts.body.clone());
            btn.font_size_pt = c.pt(17.0);
            btn.bold = true;
            btn.text_color = Some(c.ink_acc.clone());
            els.push(btn);
        }
        SlideArchetype::CvTwoCol => {
            let side_w = sw * 0.34;
            let gap = 24.0;
            let main_x = sx + side_w + gap;
            let main_w = sw - side_w - gap;

            let mut side = base_el("cv_sidebar", ElementKind::RoundRect, sx, sy + 6.0, side_w, ch - 12.0, "card");
            side.fill = Some(c.surf.clone());
            side.stroke = Some(c.acc2.clone());
            side.stroke_width = 1.5;
            side.corner_radius_pct = 6.0;
            els.push(side);

            let av_d = (side_w * 0.56).clamp(72.0, 180.0);
            let mut av = base_el("cv_photo", ElementKind::PhotoPlaceholder, sx + (side_w - av_d) * 0.5, sy + 28.0, av_d, av_d, "photo");
            av.corner_radius_pct = 50.0;
            av.aspect_label = Some(slots.photo_label.clone().unwrap_or_else(|| "FOTO 1:1".into()));
            els.push(av);

            let left_txt = if !slots.left_items.is_empty() {
                slots.left_items.join("\n")
            } else if c.is_en {
                "CONTACT\nhello@brand.com\n@portfolio\n\nSKILLS\n• Art Direction\n• Canva Systems\n• Brand Identity".into()
            } else {
                "CONTACTO\nhola@marca.com\n@portafolio\n\nHABILIDADES\n• Direccion de Arte\n• Sistemas Canva\n• Identidad Visual".into()
            };
            let mut sb = base_el("cv_side_txt", ElementKind::Text, sx + 18.0, sy + av_d + 46.0, side_w - 36.0, ch - av_d - 70.0, "body");
            sb.text = Some(left_txt);
            sb.font_family = Some(c.brand.fonts.body.clone());
            sb.font_size_pt = c.pt(15.5);
            sb.text_color = Some(c.ink_surf.clone());
            els.push(sb);

            let mut name = base_el("cv_name", ElementKind::Text, main_x, sy + 14.0, main_w, ch * 0.16, "heading");
            name.text = Some(c.pick(&slots.title, "Tu Nombre Apellido", "Your Full Name", "Elena Morales", "Elena Morales"));
            name.font_family = Some(c.brand.fonts.heading.clone());
            name.font_size_pt = c.pt(36.0);
            name.bold = true;
            name.text_color = Some(c.ink_bg.clone());
            els.push(name);

            let mut role = base_el("cv_role", ElementKind::Text, main_x, sy + ch * 0.17, main_w, ch * 0.08, "subhead");
            role.text = Some(c.pick(&slots.subtitle, "DISENADORA VISUAL & ESTRATEGA", "VISUAL DESIGNER & STRATEGIST", "DIRECTORA CREATIVA", "CREATIVE DIRECTOR"));
            role.font_family = Some(c.brand.fonts.body.clone());
            role.font_size_pt = c.pt(15.5);
            role.bold = true;
            role.text_color = Some(ensure_contrast_ink(&c.bg, &c.acc, 4.5));
            els.push(role);

            let right_txt = if !slots.right_items.is_empty() {
                slots.right_items.join("\n\n")
            } else if c.is_en {
                "EXPERIENCE\nSenior Brand Designer · Studio (2023-2026)\nLed template systems for 40+ digital creators.\n\nEDUCATION\nB.A. Visual Communication".into()
            } else {
                "EXPERIENCIA\nDisenadora de Marca · Estudio (2023-2026)\nSistemas de plantillas para +40 marcas digitales.\n\nFORMACION\nLic. Comunicacion Visual".into()
            };
            let mut mb = base_el("cv_main_txt", ElementKind::Text, main_x, sy + ch * 0.28, main_w, ch * 0.68, "body");
            mb.text = Some(right_txt);
            mb.font_family = Some(c.brand.fonts.body.clone());
            mb.font_size_pt = c.pt(16.5);
            mb.text_color = Some(c.ink_bg.clone());
            els.push(mb);
        }
        SlideArchetype::CtaCard => {
            let mut card = base_el("cta_card", ElementKind::RoundRect, sx, sy + ch * 0.14, sw, ch * 0.72, "card");
            card.fill = Some(c.surf.clone());
            card.stroke = Some(c.acc.clone());
            card.stroke_width = 2.5;
            card.corner_radius_pct = 10.0;
            els.push(card);

            let mut head = base_el("cta_title", ElementKind::Text, sx + 40.0, sy + ch * 0.22, sw - 80.0, ch * 0.23, "heading");
            head.text = Some(c.pick(&slots.title, "Lista para el siguiente paso?", "Ready for Your Next Step?", "Guarda este post y compartelo hoy", "Save this guide and share it today"));
            head.font_family = Some(c.brand.fonts.heading.clone());
            head.font_size_pt = c.pt(35.0);
            head.bold = true;
            head.align = TextAlign::Center;
            head.text_color = Some(c.ink_surf.clone());
            els.push(head);

            let mut sub = base_el("cta_sub", ElementKind::Text, sx + 48.0, sy + ch * 0.47, sw - 96.0, ch * 0.15, "body");
            sub.text = Some(c.pick(&slots.body, "Agrega aqui tu web, enlace de reserva o palabra clave por DM.", "Add your website, booking link, or DM keyword below.", "Comenta 'GUIA' o entra al enlace de la bio.", "Comment 'GUIDE' or tap the link in bio."));
            sub.font_family = Some(c.brand.fonts.body.clone());
            sub.font_size_pt = c.pt(19.5);
            sub.align = TextAlign::Center;
            sub.text_color = Some(c.muted_surf.clone());
            els.push(sub);

            let btn_w = (sw * 0.56).clamp(220.0, 480.0);
            let btn_h = (c.sh * 0.07).clamp(46.0, 72.0);
            let mut btn = base_el("cta_button", ElementKind::Pill, sx + (sw - btn_w) * 0.5, sy + ch * 0.66, btn_w, btn_h, "cta");
            btn.fill = Some(c.acc.clone());
            btn.text = Some(c.pick(&slots.cta, "TU LLAMADA A LA ACCION", "YOUR CALL TO ACTION", "GUARDAR Y SEGUIR", "FOLLOW & SAVE NOW"));
            btn.font_family = Some(c.brand.fonts.body.clone());
            btn.font_size_pt = c.pt(17.5);
            btn.bold = true;
            btn.uppercase = true;
            btn.text_color = Some(c.ink_acc.clone());
            els.push(btn);
        }
    }

    // Pie de marca discreto dentro de safe-zone
    let footer_y = sy + c.sh - c.footer_h;
    let handle = if c.brand.handle.trim().is_empty() {
        "@tumarca".to_string()
    } else {
        c.brand.handle.clone()
    };
    let mut foot = base_el("footer_brand", ElementKind::Text, sx, footer_y, sw * 0.72, c.footer_h, "footer");
    foot.text = Some(handle);
    foot.font_family = Some(c.brand.fonts.body.clone());
    foot.font_size_pt = c.pt(14.0);
    foot.valign = VerticalAlign::Middle;
    foot.text_color = Some(c.muted_bg.clone());
    foot.padding = 4.0;
    els.push(foot);

    let mut pg = base_el("footer_page", ElementKind::Text, sx + sw * 0.74, footer_y, sw * 0.26, c.footer_h, "footer");
    pg.text = Some(format!("{:02}/{:02}", idx + 1, total));
    pg.font_family = Some(c.brand.fonts.body.clone());
    pg.font_size_pt = c.pt(14.0);
    pg.align = TextAlign::Right;
    pg.valign = VerticalAlign::Middle;
    pg.text_color = Some(c.muted_bg.clone());
    pg.padding = 4.0;
    els.push(pg);

    els
}

/// Ensambla un `DesignPack` completo a partir de blueprints por arquetipo + slots (0 coordenadas inventadas).
pub fn compose_pack(opts: &ComposeOptions) -> DesignPack {
    let info = opts.format.info();
    let w = info.width_px as f32;
    let h = info.height_px as f32;
    let sz = &info.safe_zone;

    let sx = sz.left;
    let sy = sz.top;
    let sw = (w - sz.left - sz.right).max(240.0);
    let sh = (h - sz.top - sz.bottom).max(240.0);
    let footer_h = (sh * 0.055).clamp(32.0, 56.0);
    let content_h = (sh - footer_h - 14.0).max(160.0);

    let mut brand = opts.brand.clone();
    brand.plan = opts.canva_plan;
    brand.fonts.heading = suggest_canva_font(&brand.fonts.heading, opts.canva_plan).into();
    brand.fonts.body = suggest_canva_font(&brand.fonts.body, opts.canva_plan).into();

    let bg = normalize_hex(&brand.palette.bg);
    let surf = normalize_hex(&brand.palette.surface);
    let acc = normalize_hex(&brand.palette.accent);
    let acc2 = normalize_hex(&brand.palette.accent_secondary);

    let ctx = LayoutCtx {
        w,
        sx,
        sy,
        sw,
        sh,
        content_h,
        footer_h,
        is_wide: sw > sh * 1.15,
        pt_unit: (sw.min(sh) / 960.0).clamp(0.55, 1.85),
        dpi_comp: (96.0 / info.dpi.max(72.0)).clamp(0.28, 1.0),
        ink_bg: ensure_contrast_ink(&bg, &brand.palette.ink, 7.0),
        muted_bg: ensure_contrast_ink(&bg, &brand.palette.ink_muted, 4.6),
        ink_surf: ensure_contrast_ink(&surf, &brand.palette.ink, 7.0),
        muted_surf: ensure_contrast_ink(&surf, &brand.palette.ink_muted, 4.6),
        ink_acc: ensure_contrast_ink(&acc, "#FFFFFF", 4.6),
        bg: bg.clone(),
        surf,
        acc,
        acc2,
        brand: &brand,
        is_en: opts.language.eq_ignore_ascii_case("en"),
        is_sell: opts.copy_mode == CopyMode::SellTemplate,
        topic: if opts.topic.trim().is_empty() { "Tu Marca" } else { opts.topic.trim() },
    };

    let total = opts.blueprints.len().clamp(1, 30);
    let mut slides = Vec::with_capacity(total);
    for (idx, bp) in opts.blueprints.iter().take(30).enumerate() {
        let arch = SlideArchetype::from_str_loose(&bp.archetype);
        let slide_bg = bp
            .background_hex
            .as_deref()
            .map(normalize_hex)
            .unwrap_or_else(|| bg.clone());
        let slide_ctx = if slide_bg != ctx.bg {
            LayoutCtx {
                ink_bg: ensure_contrast_ink(&slide_bg, &brand.palette.ink, 7.0),
                muted_bg: ensure_contrast_ink(&slide_bg, &brand.palette.ink_muted, 4.6),
                bg: slide_bg.clone(),
                ..LayoutCtx {
                    w: ctx.w,
                    sx: ctx.sx,
                    sy: ctx.sy,
                    sw: ctx.sw,
                    sh: ctx.sh,
                    content_h: ctx.content_h,
                    footer_h: ctx.footer_h,
                    is_wide: ctx.is_wide,
                    pt_unit: ctx.pt_unit,
                    dpi_comp: ctx.dpi_comp,
                    bg: slide_bg.clone(),
                    surf: ctx.surf.clone(),
                    acc: ctx.acc.clone(),
                    acc2: ctx.acc2.clone(),
                    ink_bg: ctx.ink_bg.clone(),
                    muted_bg: ctx.muted_bg.clone(),
                    ink_surf: ctx.ink_surf.clone(),
                    muted_surf: ctx.muted_surf.clone(),
                    ink_acc: ctx.ink_acc.clone(),
                    brand: ctx.brand,
                    is_en: ctx.is_en,
                    is_sell: ctx.is_sell,
                    topic: ctx.topic,
                }
            }
        } else {
            LayoutCtx {
                w: ctx.w,
                sx: ctx.sx,
                sy: ctx.sy,
                sw: ctx.sw,
                sh: ctx.sh,
                content_h: ctx.content_h,
                footer_h: ctx.footer_h,
                is_wide: ctx.is_wide,
                pt_unit: ctx.pt_unit,
                dpi_comp: ctx.dpi_comp,
                bg: ctx.bg.clone(),
                surf: ctx.surf.clone(),
                acc: ctx.acc.clone(),
                acc2: ctx.acc2.clone(),
                ink_bg: ctx.ink_bg.clone(),
                muted_bg: ctx.muted_bg.clone(),
                ink_surf: ctx.ink_surf.clone(),
                muted_surf: ctx.muted_surf.clone(),
                ink_acc: ctx.ink_acc.clone(),
                brand: ctx.brand,
                is_en: ctx.is_en,
                is_sell: ctx.is_sell,
                topic: ctx.topic,
            }
        };

        let elements = render_archetype_elements(arch, &bp.slots, idx, total, &slide_ctx);
        slides.push(SlideSpec {
            id: format!("slide_{:02}", idx + 1),
            title: format!("Slide {:02} ({})", idx + 1, arch.id()),
            role: arch.id().into(),
            background_hex: slide_bg,
            background_image: bp
                .background_image
                .clone()
                .or_else(|| opts.default_background_image.clone()),
            elements,
        });
    }

    DesignPack {
        pack_name: if opts.pack_name.trim().is_empty() {
            format!("Pack {}", ctx.topic)
        } else {
            opts.pack_name.clone()
        },
        format: opts.format,
        width_px: info.width_px,
        height_px: info.height_px,
        copy_mode: opts.copy_mode,
        language: if ctx.is_en { "en".into() } else { "es".into() },
        canva_plan: opts.canva_plan,
        brand,
        slides,
    }
}

/// Genera el pack de calibración de 4 slides para subir a Canva y medir desviaciones reales de fuente/radio/opacidad.
pub fn build_calibration_pack(plan: CanvaPlan) -> DesignPack {
    let brand = BrandKit {
        name: "Canva Calibration".into(),
        tagline: "Calibracion empirica PPTX -> Canva".into(),
        handle: "@cockpit_calibration".into(),
        plan,
        style_mood: "editorial-minimal".into(),
        ..BrandKit::default()
    };
    let blueprints = vec![
        SlideBlueprint {
            archetype: "cover_editorial".into(),
            slots: SlideSlots {
                badge: Some("CALIBRACION 01 · FUENTES".into()),
                title: Some("Prueba real de Playfair Display y DM Sans en Canva".into()),
                subtitle: Some("Verifica si alguna linea salta fuera del recuadro o cambia el interlineado.".into()),
                photo_label: Some("[MARCO FOTO 4:5 · Reemplazar por Canva Frame]".into()),
                ..Default::default()
            },
            background_hex: None,
            background_image: None,
        },
        SlideBlueprint {
            archetype: "checklist_cards".into(),
            slots: SlideSlots {
                title: Some("Calibracion 02 · Radios y Tarjetas".into()),
                bullets: vec![
                    "01 · RoundRect 12% + borde sutil 1.5px sin sombra".into(),
                    "02 · Contraste WCAG AA verificado >= 4.5:1".into(),
                    "03 · Holgura +15% anti-wrap en cajas de texto".into(),
                ],
                ..Default::default()
            },
            background_hex: None,
            background_image: None,
        },
        SlideBlueprint {
            archetype: "myth_vs_fact".into(),
            slots: SlideSlots {
                left_title: Some("TEST MITO".into()),
                body: Some("Comprueba alineacion vertical, relleno de pildoras (adj=50000) y contraste en tarjeta clara.".into()),
                right_title: Some("TEST REALIDAD".into()),
                subtitle: Some("Comprueba texto sobre color acento y bordes redondeados tras importar en Canva.".into()),
                ..Default::default()
            },
            background_hex: None,
            background_image: None,
        },
        SlideBlueprint {
            archetype: "moodboard_3photo".into(),
            slots: SlideSlots {
                title: Some("Calibracion 04 · Grilla 3 Fotos + Safe-Zone".into()),
                subtitle: Some("Toma 1 captura en Canva de estos 4 slides y pegala en Cockpit para ajustar constantes al milimetro.".into()),
                ..Default::default()
            },
            background_hex: None,
            background_image: None,
        },
    ];
    compose_pack(&ComposeOptions {
        pack_name: "Canva Calibration Kit".into(),
        topic: "Calibracion PPTX Canva".into(),
        format: FormatPreset::IgPost,
        copy_mode: CopyMode::OwnBrand,
        language: "es".into(),
        canva_plan: plan,
        brand,
        default_background_image: None,
        blueprints,
    })
}
