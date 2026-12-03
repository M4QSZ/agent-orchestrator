//! Extractor de estilo/paleta desde imágenes ("Clona este estilo") y utilidades WCAG 2.1.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::types::{BrandFonts, BrandKit, BrandPalette, CanvaPlan};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedStyle {
    pub source_image: String,
    pub dominant_hexes: Vec<String>,
    pub detected_mood: String,
    pub is_dark_aesthetic: bool,
    pub recommended_fonts_free: BrandFonts,
    pub recommended_fonts_pro: BrandFonts,
    pub brand_kit: BrandKit,
    pub bg_ink_contrast: f32,
    pub bg_muted_contrast: f32,
    pub accent_on_bg_contrast: f32,
}

/// Normaliza cualquier hex (`#abc`, `aabbcc`, `#AABBCC`) a `#RRGGBB`.
pub fn normalize_hex(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches('#');
    let expanded = if trimmed.len() == 3 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut s = String::with_capacity(6);
        for c in trimmed.chars() {
            s.push(c);
            s.push(c);
        }
        s
    } else if trimmed.len() >= 6 && trimmed[..6].chars().all(|c| c.is_ascii_hexdigit()) {
        trimmed[..6].to_string()
    } else {
        "231F1E".to_string()
    };
    format!("#{}", expanded.to_ascii_uppercase())
}

pub fn parse_rgb(hex: &str) -> (u8, u8, u8) {
    let clean = normalize_hex(hex);
    let s = clean.trim_start_matches('#');
    let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(35);
    let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(31);
    let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(30);
    (r, g, b)
}

pub fn format_rgb(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Luminancia relativa según WCAG 2.1 (0.0 = negro, 1.0 = blanco).
pub fn relative_luminance(rgb: (u8, u8, u8)) -> f32 {
    let chan = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * chan(rgb.0) + 0.7152 * chan(rgb.1) + 0.0722 * chan(rgb.2)
}

/// Relación de contraste WCAG 2.1 (`1.0 ..= 21.0`).
pub fn contrast_ratio(hex_a: &str, hex_b: &str) -> f32 {
    let l1 = relative_luminance(parse_rgb(hex_a));
    let l2 = relative_luminance(parse_rgb(hex_b));
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Mezcla lineal entre dos colores RGB (`t = 0` -> `a`, `t = 1` -> `b`).
pub fn blend_hex(hex_a: &str, hex_b: &str, t: f32) -> String {
    let t = t.clamp(0.0, 1.0);
    let (r1, g1, b1) = parse_rgb(hex_a);
    let (r2, g2, b2) = parse_rgb(hex_b);
    let lerp = |u: u8, v: u8| (u as f32 + (v as f32 - u as f32) * t).round().clamp(0.0, 255.0) as u8;
    format_rgb(lerp(r1, r2), lerp(g1, g2), lerp(b1, b2))
}

/// Devuelve el color de texto óptimo (`>= min_ratio` contra `bg_hex`) manteniendo matiz de `preferred` si es posible.
pub fn ensure_contrast_ink(bg_hex: &str, preferred: &str, min_ratio: f32) -> String {
    if contrast_ratio(bg_hex, preferred) >= min_ratio {
        return normalize_hex(preferred);
    }
    // El punto de cruce real WCAG entre blanco y negro es L ≈ 0.179; probamos el polo de mayor contraste primero.
    let dark_pole = "#111111";
    let light_pole = "#FFFFFF";
    let (primary, secondary) = if contrast_ratio(bg_hex, dark_pole) >= contrast_ratio(bg_hex, light_pole) {
        (dark_pole, light_pole)
    } else {
        (light_pole, dark_pole)
    };
    for target in [primary, secondary] {
        for step in 1..=12 {
            let candidate = blend_hex(preferred, target, step as f32 / 12.0);
            if contrast_ratio(bg_hex, &candidate) >= min_ratio {
                return candidate;
            }
        }
        if contrast_ratio(bg_hex, target) >= min_ratio {
            return target.to_string();
        }
    }
    primary.to_string()
}

fn rgb_to_hsl(rgb: (u8, u8, u8)) -> (f32, f32, f32) {
    let r = rgb.0 as f32 / 255.0;
    let g = rgb.1 as f32 / 255.0;
    let b = rgb.2 as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - r).abs() < 1e-5 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-5 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h *= 60.0;
    (h, s, l)
}

fn color_dist_sq(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    let dr = a.0 - b.0;
    let dg = a.1 - b.1;
    let db = a.2 - b.2;
    // Ponderación perceptual aproximada (redmean)
    let r_mean = 0.5 * (a.0 + b.0);
    (2.0 + r_mean / 256.0) * dr * dr + 4.0 * dg * dg + (2.0 + (255.0 - r_mean) / 256.0) * db * db
}

/// Extrae paleta real y estilo desde cualquier PNG/JPG/WEBP ("Clona este estilo") a `$0`.
pub fn extract_style_from_image(
    image_path: &Path,
    brand_name: Option<&str>,
    handle: Option<&str>,
    plan: CanvaPlan,
) -> Result<ExtractedStyle, String> {
    let img = image::open(image_path)
        .map_err(|e| format!("No se pudo abrir la imagen `{}`: {e}", image_path.display()))?;
    let small = img.thumbnail(140, 140).to_rgba8();

    // Cuantización rápida en cubetas 5-bit por canal (32x32x32) ponderando píxeles opacos.
    let mut buckets: std::collections::HashMap<(u8, u8, u8), (u64, u64, u64, u64)> =
        std::collections::HashMap::new();
    let mut border_buckets: std::collections::HashMap<(u8, u8, u8), (u64, u64, u64, u64)> =
        std::collections::HashMap::new();
    let (w, h) = small.dimensions();

    for (x, y, px) in small.enumerate_pixels() {
        if px[3] < 160 {
            continue;
        }
        let key = (px[0] >> 3, px[1] >> 3, px[2] >> 3);
        let e = buckets.entry(key).or_insert((0, 0, 0, 0));
        e.0 += px[0] as u64;
        e.1 += px[1] as u64;
        e.2 += px[2] as u64;
        e.3 += 1;

        let on_edge = x < 8 || y < 8 || x + 8 >= w || y + 8 >= h;
        if on_edge {
            let be = border_buckets.entry(key).or_insert((0, 0, 0, 0));
            be.0 += px[0] as u64;
            be.1 += px[1] as u64;
            be.2 += px[2] as u64;
            be.3 += 1;
        }
    }

    if buckets.is_empty() {
        return Err("La imagen no contiene píxeles visibles para extraer paleta.".into());
    }

    let to_sorted = |map: &std::collections::HashMap<(u8, u8, u8), (u64, u64, u64, u64)>| {
        let mut list: Vec<((u8, u8, u8), u64)> = map
            .values()
            .filter(|v| v.3 > 0)
            .map(|&(sr, sg, sb, c)| (((sr / c) as u8, (sg / c) as u8, (sb / c) as u8), c))
            .collect();
        list.sort_by(|a, b| b.1.cmp(&a.1));
        list
    };

    let all_sorted = to_sorted(&buckets);
    let edge_sorted = to_sorted(&border_buckets);

    // Deduplicar colores perceptualmente cercanos para quedarnos con hasta 8 muestras limpias.
    let mut dominant: Vec<((u8, u8, u8), u64)> = Vec::new();
    for (rgb, cnt) in &all_sorted {
        let f = (rgb.0 as f32, rgb.1 as f32, rgb.2 as f32);
        let too_close = dominant.iter().any(|(d, _)| {
            color_dist_sq(f, (d.0 as f32, d.1 as f32, d.2 as f32)) < 2600.0
        });
        if !too_close {
            dominant.push((*rgb, *cnt));
            if dominant.len() >= 8 {
                break;
            }
        }
    }
    if dominant.is_empty() {
        dominant.push(all_sorted[0]);
    }

    // Fondo preferido: color dominante del borde (típico canvas) o mayor área global.
    let bg_rgb = edge_sorted
        .first()
        .map(|(rgb, _)| *rgb)
        .unwrap_or(dominant[0].0);
    let bg_hex = format_rgb(bg_rgb.0, bg_rgb.1, bg_rgb.2);
    let bg_lum = relative_luminance(bg_rgb);
    let is_dark = bg_lum < 0.28;

    // Superficie (tarjeta): busca un segundo color cercano en luminosidad o deriva suavemente del fondo.
    let surface_hex = dominant
        .iter()
        .skip(1)
        .find(|(rgb, _)| {
            let (_, s, l) = rgb_to_hsl(*rgb);
            let (_, _, bg_l) = rgb_to_hsl(bg_rgb);
            s < 0.35 && (l - bg_l).abs() > 0.04 && (l - bg_l).abs() < 0.24
        })
        .map(|(rgb, _)| format_rgb(rgb.0, rgb.1, rgb.2))
        .unwrap_or_else(|| {
            if is_dark {
                blend_hex(&bg_hex, "#FFFFFF", 0.09)
            } else if bg_lum > 0.90 {
                blend_hex(&bg_hex, "#D8CFC6", 0.16)
            } else {
                blend_hex(&bg_hex, "#FFFFFF", 0.55)
            }
        });

    // Tinta principal: elige el tono más contrastado presente en la imagen y garantiza WCAG >= 7.0.
    let raw_ink = dominant
        .iter()
        .map(|(rgb, _)| format_rgb(rgb.0, rgb.1, rgb.2))
        .max_by(|a, b| {
            contrast_ratio(&bg_hex, a)
                .partial_cmp(&contrast_ratio(&bg_hex, b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or_else(|| if is_dark { "#F6F4F0".into() } else { "#1F1C1A".into() });
    let ink_hex = ensure_contrast_ink(&bg_hex, &raw_ink, 7.0);
    let ink_muted_raw = blend_hex(&ink_hex, &bg_hex, 0.34);
    let ink_muted_hex = ensure_contrast_ink(&bg_hex, &ink_muted_raw, 4.6);

    // Acento primario: el color más cromático/expresivo distinto al fondo.
    let mut chroma_ranked: Vec<((u8, u8, u8), f32)> = dominant
        .iter()
        .filter(|(rgb, _)| {
            color_dist_sq(
                (rgb.0 as f32, rgb.1 as f32, rgb.2 as f32),
                (bg_rgb.0 as f32, bg_rgb.1 as f32, bg_rgb.2 as f32),
            ) > 1800.0
        })
        .map(|(rgb, _)| {
            let (_, s, l) = rgb_to_hsl(*rgb);
            let score = s * (1.0 - (l - 0.5).abs() * 1.4);
            (*rgb, score)
        })
        .collect();
    chroma_ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let accent_hex = chroma_ranked
        .first()
        .map(|(rgb, _)| format_rgb(rgb.0, rgb.1, rgb.2))
        .unwrap_or_else(|| if is_dark { "#E2B57B".into() } else { "#B87A5A".into() });
    let accent_secondary_hex = chroma_ranked
        .get(1)
        .map(|(rgb, _)| format_rgb(rgb.0, rgb.1, rgb.2))
        .unwrap_or_else(|| blend_hex(&accent_hex, &bg_hex, 0.52));

    // Clasificación del mood visual + recomendación de par tipográfico Canva Free y Pro.
    let (acc_h, acc_s, acc_l) = rgb_to_hsl(parse_rgb(&accent_hex));
    let (bg_h, bg_s, _) = rgb_to_hsl(bg_rgb);
    let detected_mood = if is_dark && acc_s < 0.48 {
        "dark-luxury"
    } else if is_dark {
        "bold-modern"
    } else if bg_s > 0.08 && (15.0..=55.0).contains(&bg_h) && acc_s < 0.55 {
        "warm-organic"
    } else if acc_s > 0.58 && acc_l > 0.65 {
        "pastel-soft"
    } else if acc_s > 0.60 {
        "bold-vibrant"
    } else if (190.0..=255.0).contains(&acc_h) {
        "corporate-clean"
    } else {
        "editorial-minimal"
    };

    let (recommended_fonts_free, recommended_fonts_pro) = match detected_mood {
        "dark-luxury" => (
            BrandFonts {
                heading: "Cinzel".into(),
                body: "Montserrat".into(),
                accent: Some("Cormorant Garamond".into()),
            },
            BrandFonts {
                heading: "The Seasons".into(),
                body: "Avenir".into(),
                accent: Some("TAN Pearl".into()),
            },
        ),
        "warm-organic" => (
            BrandFonts {
                heading: "Playfair Display".into(),
                body: "DM Sans".into(),
                accent: Some("Cormorant Garamond".into()),
            },
            BrandFonts {
                heading: "TAN Mon Cheri".into(),
                body: "Canva Sans".into(),
                accent: Some("Brittany".into()),
            },
        ),
        "pastel-soft" => (
            BrandFonts {
                heading: "Quicksand".into(),
                body: "Nunito".into(),
                accent: Some("Caveat".into()),
            },
            BrandFonts {
                heading: "TAN Nimbus".into(),
                body: "Proxima Nova".into(),
                accent: Some("Apricots".into()),
            },
        ),
        "bold-modern" | "bold-vibrant" => (
            BrandFonts {
                heading: "Space Grotesk".into(),
                body: "Inter".into(),
                accent: Some("Bebas Neue".into()),
            },
            BrandFonts {
                heading: "Gotham".into(),
                body: "Helvetica Neue".into(),
                accent: Some("Futura".into()),
            },
        ),
        "corporate-clean" => (
            BrandFonts {
                heading: "Plus Jakarta Sans".into(),
                body: "Inter".into(),
                accent: Some("Work Sans".into()),
            },
            BrandFonts {
                heading: "TT Norms Pro".into(),
                body: "Helvetica Neue".into(),
                accent: Some("Proxima Nova".into()),
            },
        ),
        _ => (
            BrandFonts {
                heading: "Playfair Display".into(),
                body: "Inter".into(),
                accent: Some("Lora".into()),
            },
            BrandFonts {
                heading: "Editorial New".into(),
                body: "Canva Sans".into(),
                accent: Some("Freight Display".into()),
            },
        ),
    };

    let chosen_fonts = match plan {
        CanvaPlan::Pro => recommended_fonts_pro.clone(),
        CanvaPlan::Free => recommended_fonts_free.clone(),
    };

    let palette = BrandPalette {
        bg: bg_hex.clone(),
        surface: surface_hex,
        ink: ink_hex.clone(),
        ink_muted: ink_muted_hex.clone(),
        accent: accent_hex.clone(),
        accent_secondary: accent_secondary_hex,
    };

    let brand_kit = BrandKit {
        name: brand_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Mi Marca")
            .to_string(),
        tagline: "Estilo extraído automáticamente de tu referencia".into(),
        handle: handle
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("@tumarca")
            .to_string(),
        plan,
        style_mood: detected_mood.to_string(),
        palette,
        fonts: chosen_fonts,
        logo_path: None,
    };

    let dominant_hexes = dominant
        .into_iter()
        .map(|(rgb, _)| format_rgb(rgb.0, rgb.1, rgb.2))
        .collect();

    Ok(ExtractedStyle {
        source_image: image_path.display().to_string(),
        dominant_hexes,
        detected_mood: detected_mood.to_string(),
        is_dark_aesthetic: is_dark,
        recommended_fonts_free,
        recommended_fonts_pro,
        brand_kit,
        bg_ink_contrast: (contrast_ratio(&bg_hex, &ink_hex) * 100.0).round() / 100.0,
        bg_muted_contrast: (contrast_ratio(&bg_hex, &ink_muted_hex) * 100.0).round() / 100.0,
        accent_on_bg_contrast: (contrast_ratio(&bg_hex, &accent_hex) * 100.0).round() / 100.0,
    })
}
