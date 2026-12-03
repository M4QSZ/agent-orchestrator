use std::fs;
use std::io::Read;

use image::{Rgba, RgbaImage};

use super::*;

fn temp_test_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cockpit_canva_studio_{tag}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn extracts_brand_style_from_reference_image_with_wcag_contrast() {
    let dir = temp_test_dir("palette");
    let img_path = dir.join("ref_beige.png");
    let mut img = RgbaImage::from_pixel(120, 120, Rgba([245, 238, 228, 255]));
    // Bloque acento terracota + bloque texto oscuro
    for y in 20..70 {
        for x in 20..70 {
            img.put_pixel(x, y, Rgba([186, 108, 76, 255]));
        }
    }
    for y in 75..100 {
        for x in 20..100 {
            img.put_pixel(x, y, Rgba([38, 30, 26, 255]));
        }
    }
    img.save(&img_path).unwrap();

    let style = extract_style_from_image(&img_path, Some("Estudio Aura"), Some("@estudioaura"), CanvaPlan::Pro).unwrap();
    assert!(!style.is_dark_aesthetic);
    assert!(style.bg_ink_contrast >= 7.0, "expected >=7.0, got {}", style.bg_ink_contrast);
    assert!(style.bg_muted_contrast >= 4.5, "expected >=4.5, got {}", style.bg_muted_contrast);
    assert_eq!(style.brand_kit.name, "Estudio Aura");
    assert_eq!(style.brand_kit.plan, CanvaPlan::Pro);
    assert!(!style.dominant_hexes.is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn scaffold_audit_pptx_contact_sheet_and_sales_kit_end_to_end() {
    let dir = temp_test_dir("e2e");
    let brand = BrandKit::default();

    // 1. Fondo procedural sin marcas de agua
    let bg_path = dir.join("bg_paper.png");
    generate_background_png(&brand, BackgroundStyle::PaperGrain, 540, 675, 42, &bg_path).unwrap();
    assert!(bg_path.is_file());

    // 2. Pack de 6 slides en modo venta
    let pack = scaffold_pack(&ScaffoldOptions {
        pack_name: "Pack Estetica Minimal".into(),
        topic: "Cuidado facial natural".into(),
        format: FormatPreset::IgPost,
        slide_count: 6,
        copy_mode: CopyMode::SellTemplate,
        language: "es".into(),
        canva_plan: CanvaPlan::Free,
        brand: brand.clone(),
        background_image: Some(bg_path.display().to_string()),
    });
    assert_eq!(pack.slides.len(), 6);

    // 3. Auditoría $0 debe pasar sin errores
    let report = audit_pack(&pack);
    assert!(
        report.pass,
        "Expected clean audit for scaffolded pack, got issues: {:?}",
        report.issues
    );
    assert!(report.score >= 85);
    assert!(!report.frame_checklist.is_empty());

    // 4. Exportación .pptx OpenXML válida y legible como ZIP
    let pptx_path = dir.join("pack_estetica.pptx");
    write_pptx(&pack, &pptx_path, Some(&dir)).unwrap();
    let f = fs::File::open(&pptx_path).unwrap();
    let mut zip = zip::ZipArchive::new(f).unwrap();
    assert!(zip.by_name("[Content_Types].xml").is_ok());
    assert!(zip.by_name("ppt/presentation.xml").is_ok());
    assert!(zip.by_name("ppt/theme/theme1.xml").is_ok());
    let mut slide1 = String::new();
    zip.by_name("ppt/slides/slide1.xml").unwrap().read_to_string(&mut slide1).unwrap();
    assert!(slide1.contains("PLANTILLA EDITABLE"));
    assert!(slide1.contains("Playfair Display"));

    // 5. Contact sheet PNG
    let cs_path = dir.join("contact_sheet.png");
    render_contact_sheet(&pack, &cs_path, &ContactSheetOptions::default()).unwrap();
    let cs_img = image::open(&cs_path).unwrap();
    assert!(cs_img.width() > 600 && cs_img.height() > 400);

    // 6. Stickers SVG recoloreables <=5 colores
    let svg_dir = dir.join("svg_stickers");
    let svg_rep = generate_svg_pack(&brand, &svg_dir).unwrap();
    assert_eq!(svg_rep.generated_count, 12);
    assert!(svg_rep.all_canva_recolorable);

    // Validador rechaza SVG con gradiente o >5 colores
    let bad = validate_canva_svg(
        "bad.svg",
        r##"<svg viewBox="0 0 10 10"><linearGradient id="g"/><text>Hi</text><path fill="#111111"/><path fill="#222222"/><path fill="#333333"/><path fill="#444444"/><path fill="#555555"/><path fill="#666666"/></svg>"##,
    );
    assert!(!bad.valid);
    assert!(bad.issues.len() >= 3);

    // 7. Sales kit: mockup portada + PDF entrega con enlace clicable
    let mockup_path = dir.join("etsy_mockup.png");
    render_sales_mockup(
        &pack,
        &mockup_path,
        &MockupOptions {
            headline: "20 PLANTILLAS EDITABLES CANVA".into(),
            badge: "CANVA FREE Y PRO".into(),
            subtitle: "Instagram Post · Stories · Stickers SVG".into(),
            width_px: 1400,
            height_px: 1050,
        },
    )
    .unwrap();
    assert!(mockup_path.is_file());

    let pdf_path = dir.join("Gracias_por_tu_compra.pdf");
    write_delivery_pdf(
        &brand,
        &DeliveryPdfOptions {
            pack_name: pack.pack_name.clone(),
            format_summary: "Instagram Post 1080x1350".into(),
            slide_count: pack.slides.len(),
            canva_template_url: "https://www.canva.com/design/DEMO123/view".into(),
            language: "es".into(),
            bonus_svg_count: svg_rep.generated_count,
        },
        &pdf_path,
    )
    .unwrap();
    let pdf_bytes = fs::read(&pdf_path).unwrap();
    let pdf_str = String::from_utf8_lossy(&pdf_bytes);
    assert!(pdf_str.starts_with("%PDF-1.4"));
    assert!(pdf_str.contains("/Subtype /Link"));
    assert!(pdf_str.contains("https://www.canva.com/design/DEMO123/view"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn magic_resize_and_rebrand_keep_wcag_and_safe_zones() {
    let base = scaffold_pack(&ScaffoldOptions {
        pack_name: "Carrusel Base".into(),
        topic: "Marketing organico".into(),
        format: FormatPreset::IgPost,
        slide_count: 5,
        copy_mode: CopyMode::OwnBrand,
        language: "es".into(),
        canva_plan: CanvaPlan::Free,
        brand: BrandKit::default(),
        background_image: None,
    });

    // Magic Resize a Story/Reel 9:16
    let (story, resize_rep) = resize_pack(&base, FormatPreset::IgStory);
    assert_eq!(story.width_px, 1080);
    assert_eq!(story.height_px, 1920);
    assert_eq!(resize_rep.slides_resized, 5);
    assert!(
        resize_rep.audit.error_count == 0,
        "Story resize should avoid blocked UI rects: {:?}",
        resize_rep.audit.issues
    );

    // Rebrand de beige claro a modo oscuro lujo (Canva Pro)
    let dark_brand = BrandKit {
        name: "Atelier Nocturne".into(),
        tagline: "Alta estetica editorial".into(),
        handle: "@ateliernocturne".into(),
        plan: CanvaPlan::Pro,
        style_mood: "dark-luxury".into(),
        palette: BrandPalette {
            bg: "#141316".into(),
            surface: "#201E24".into(),
            ink: "#F7F4EE".into(),
            ink_muted: "#C4BCB0".into(),
            accent: "#D4A86A".into(),
            accent_secondary: "#3A3229".into(),
        },
        fonts: BrandFonts {
            heading: "The Seasons".into(),
            body: "Canva Sans".into(),
            accent: Some("TAN Pearl".into()),
        },
        logo_path: None,
    };

    let (rebranded, rebrand_audit) = rebrand_pack(
        &story,
        &RebrandOptions {
            new_brand: dark_brand,
            auto_fix_contrast: true,
            update_handle: true,
            target_plan: Some(CanvaPlan::Pro),
        },
    );
    assert_eq!(rebranded.canva_plan, CanvaPlan::Pro);
    assert_eq!(rebranded.slides[0].background_hex, "#141316");
    assert!(
        rebrand_audit.issues.iter().all(|i| i.category != "contrast" && i.category != "font"),
        "Rebrand should maintain valid Canva Pro fonts and WCAG contrast: {:?}",
        rebrand_audit.issues
    );
}

#[test]
fn all_twenty_parametric_archetypes_compose_and_pass_audit() {
    let catalog = SlideArchetype::catalog();
    assert_eq!(catalog.len(), 20);

    let blueprints: Vec<SlideBlueprint> = catalog
        .iter()
        .map(|meta| SlideBlueprint {
            archetype: meta.id.to_string(),
            slots: SlideSlots::default(),
            background_hex: None,
            background_image: None,
        })
        .collect();

    let pack = compose_pack(&ComposeOptions {
        pack_name: "All 20 Archetypes Showcase".into(),
        topic: "Estudio Creativo".into(),
        format: FormatPreset::IgPost,
        copy_mode: CopyMode::SellTemplate,
        language: "es".into(),
        canva_plan: CanvaPlan::Free,
        brand: BrandKit::default(),
        default_background_image: None,
        blueprints,
    });
    assert_eq!(pack.slides.len(), 20);

    let report = audit_pack(&pack);
    assert!(
        report.pass,
        "All 20 archetypes must pass $0 audit with 0 errors, got: {:?}",
        report.issues
    );
}

#[test]
fn calibration_pack_and_open_for_drag_validate_cleanly() {
    let dir = temp_test_dir("calib");
    let pack = build_calibration_pack(CanvaPlan::Pro);
    assert_eq!(pack.slides.len(), 4);
    let audit = audit_pack(&pack);
    assert!(audit.pass, "Calibration pack must pass audit: {:?}", audit.issues);

    let pptx = dir.join("canva_calibration.pptx");
    write_pptx(&pack, &pptx, Some(&dir)).unwrap();
    let parity = verify_pptx_parity(&pack, &pptx).unwrap();
    assert!(parity.ok, "PPTX parity must pass: {:?}", parity.issues);
    assert_eq!(parity.actual_slides, 4);
    assert!(parity.aspect_ratio_delta < 0.005);
    assert!(parity.missing_texts.is_empty());
    assert!(parity.missing_fonts.is_empty());

    // Verifica que parity detecta divergencia si el pack esperado difiere del .pptx
    let mut mutated = pack.clone();
    mutated.slides[0].elements.push(ElementSpec {
        id: "ghost_text".into(),
        kind: ElementKind::Text,
        x: 80.0,
        y: 80.0,
        w: 300.0,
        h: 60.0,
        role: "body".into(),
        fill: None,
        fill_alpha: 1.0,
        stroke: None,
        stroke_width: 0.0,
        corner_radius_pct: 0.0,
        text: Some("TEXTO_INEXISTENTE_EN_PPTX".into()),
        font_family: Some("DM Sans".into()),
        font_size_pt: 20.0,
        bold: false,
        italic: false,
        uppercase: false,
        align: TextAlign::Left,
        valign: VerticalAlign::Top,
        line_height: 1.2,
        letter_spacing: 0.0,
        text_color: Some("#231F1E".into()),
        padding: 8.0,
        image_path: None,
        aspect_label: None,
    });
    let bad_parity = verify_pptx_parity(&mutated, &pptx).unwrap();
    assert!(!bad_parity.ok);
    assert!(!bad_parity.missing_texts.is_empty());

    let drag = open_for_drag(&pptx, false).unwrap();
    assert!(drag.pptx_path.ends_with("canva_calibration.pptx"));
    assert!(open_for_drag(&dir.join("missing.pptx"), false).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn import_pptx_preserves_text_fonts_and_embedded_images_and_polish_fixes_messy_design() {
    let dir = temp_test_dir("import_polish");

    // Crear imagen embebida real (logo / producto)
    let logo_path = dir.join("mi_logo.png");
    let mut logo = RgbaImage::from_pixel(64, 64, Rgba([180, 92, 66, 255]));
    for y in 16..48 {
        for x in 16..48 {
            logo.put_pixel(x, y, Rgba([250, 245, 238, 255]));
        }
    }
    logo.save(&logo_path).unwrap();

    // Construir diseño deliberadamente desprolijo: fuente no-Canva, bajo contraste, fuera de safe-zone IgStory, overflow
    let messy = DesignPack {
        pack_name: "Historia Desordenada".into(),
        format: FormatPreset::IgStory,
        width_px: 1080,
        height_px: 1920,
        copy_mode: CopyMode::OwnBrand,
        language: "es".into(),
        canva_plan: CanvaPlan::Free,
        brand: BrandKit {
            name: "Marca Test".into(),
            fonts: BrandFonts {
                heading: "Times New Roman".into(),
                body: "Helvetica Neue".into(),
                accent: None,
            },
            ..Default::default()
        },
        slides: vec![SlideSpec {
            id: "s1".into(),
            title: "Slide 1".into(),
            role: "cover".into(),
            background_hex: "#FFFFFF".into(),
            background_image: None,
            elements: vec![
                ElementSpec {
                    id: "logo_img".into(),
                    kind: ElementKind::Image,
                    x: 100.0,
                    y: 260.0,
                    w: 220.0,
                    h: 220.0,
                    role: "photo".into(),
                    fill: None,
                    fill_alpha: 1.0,
                    stroke: None,
                    stroke_width: 0.0,
                    corner_radius_pct: 0.0,
                    text: None,
                    font_family: None,
                    font_size_pt: 16.0,
                    bold: false,
                    italic: false,
                    uppercase: false,
                    align: TextAlign::Left,
                    valign: VerticalAlign::Top,
                    line_height: 1.2,
                    letter_spacing: 0.0,
                    text_color: None,
                    padding: 0.0,
                    image_path: Some(logo_path.display().to_string()),
                    aspect_label: None,
                },
                ElementSpec {
                    id: "bad_title".into(),
                    kind: ElementKind::Text,
                    x: 12.0, // fuera de safe zone izq (60)
                    y: 30.0, // dentro de barra bloqueada superior Reels/Stories (<180)
                    w: 980.0,
                    h: 48.0, // demasiado bajo -> overflow
                    role: "heading".into(),
                    fill: None,
                    fill_alpha: 1.0,
                    stroke: None,
                    stroke_width: 0.0,
                    corner_radius_pct: 0.0,
                    text: Some("Oferta Flash de Primavera para Tu Estudio Creativo".into()),
                    font_family: Some("Times New Roman".into()), // no-Canva
                    font_size_pt: 44.0,
                    bold: true,
                    italic: false,
                    uppercase: false,
                    align: TextAlign::Left,
                    valign: VerticalAlign::Top,
                    line_height: 1.2,
                    letter_spacing: 0.0,
                    text_color: Some("#EAEAEA".into()), // contraste roto sobre blanco
                    padding: 8.0,
                    image_path: None,
                    aspect_label: None,
                },
            ],
        }],
    };

    let pptx_in = dir.join("diseno_ella.pptx");
    write_pptx(&messy, &pptx_in, Some(&dir)).unwrap();

    // 1. Importar .pptx -> debe recuperar slide, texto, fuente y extraer la imagen incrustada
    let assets_dir = dir.join("extracted_assets");
    let (imported, imp_rep) = import_pptx(&pptx_in, &assets_dir, CanvaPlan::Free, "es").unwrap();
    assert_eq!(imp_rep.slide_count, 1);
    assert_eq!(imp_rep.detected_format, "ig_story");
    assert_eq!(imp_rep.extracted_assets.len(), 1);
    assert!(std::path::Path::new(&imp_rep.extracted_assets[0]).is_file());
    assert!(imp_rep.non_canva_fonts.iter().any(|f| f == "Times New Roman"));
    assert!(
        imported.slides[0]
            .elements
            .iter()
            .any(|e| e.kind == ElementKind::Image && e.image_path.is_some())
    );
    assert!(
        imported.slides[0]
            .elements
            .iter()
            .any(|e| e.text.as_deref().is_some_and(|t| t.contains("Oferta Flash")))
    );

    // 2. Auto-pulir diseño importado -> debe corregir fuentes, contraste, safe-zones y mejorar score
    let (polished, pol_rep) = polish_pack(&imported, &PolishOptions::default());
    assert!(
        pol_rep.after_score > pol_rep.before_score,
        "Expected score improvement: before={} after={} fixes={:?}",
        pol_rep.before_score,
        pol_rep.after_score,
        pol_rep.fixes_applied
    );
    let txt_el = polished.slides[0]
        .elements
        .iter()
        .find(|e| e.effective_text().is_some())
        .unwrap();
    assert!(types::is_font_allowed(
        txt_el.font_family.as_deref().unwrap_or(""),
        CanvaPlan::Free
    ));
    assert!(txt_el.y >= 190.0, "expected y pushed below top blocked zone, got {}", txt_el.y);
    assert!(contrast_ratio("#FFFFFF", txt_el.text_color.as_deref().unwrap_or("#FFFFFF")) >= 3.2);

    // 3. Re-exportar .pptx mejorado conservando la imagen extraída + comparativa ANTES/DESPUÉS
    let pptx_out = dir.join("diseno_mejorado.pptx");
    write_pptx(&polished, &pptx_out, Some(&dir)).unwrap();
    assert!(pptx_out.is_file());

    let before_png = dir.join("before.png");
    let after_png = dir.join("after.png");
    render_contact_sheet(&imported, &before_png, &ContactSheetOptions::default()).unwrap();
    render_contact_sheet(&polished, &after_png, &ContactSheetOptions::default()).unwrap();
    let ba_png = dir.join("before_after.png");
    let ba_rep = render_before_after(&before_png, &after_png, &ba_png, &BeforeAfterOptions::default()).unwrap();
    assert!(ba_png.is_file());
    assert!(ba_rep.width >= 1000 && ba_rep.height >= 600);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn remove_bg_and_vectorize_svg_produce_canva_ready_assets() {
    let dir = temp_test_dir("assets_fx");
    let src = dir.join("logo_studio.png");

    // Crear logo 2 colores (terracota + oscuro) sobre fondo blanco sólido
    let mut img = RgbaImage::from_pixel(140, 140, Rgba([255, 255, 255, 255]));
    for y in 25..115 {
        for x in 25..115 {
            let dx = x as i32 - 70;
            let dy = y as i32 - 70;
            let r2 = dx * dx + dy * dy;
            if r2 <= 42 * 42 && r2 >= 24 * 24 {
                img.put_pixel(x, y, Rgba([184, 122, 90, 255]));
            } else if r2 < 14 * 14 {
                img.put_pixel(x, y, Rgba([35, 31, 30, 255]));
            }
        }
    }
    img.save(&src).unwrap();

    // 1. Recorte de fondo -> PNG transparente (esquina transparente, anillo opaco)
    let cutout_p = dir.join("logo_cutout.png");
    let bg_rep = remove_background(&src, &cutout_p, &RemoveBgOptions::default()).unwrap();
    assert!(cutout_p.is_file());
    assert!(bg_rep.transparent_pct > 40.0);
    let cut_img = image::open(&cutout_p).unwrap().to_rgba8();
    assert_eq!(cut_img.get_pixel(2, 2)[3], 0, "corner must be transparent");
    assert!(cut_img.get_pixel(70, 70)[3] > 220, "center dot must remain opaque");

    // 2. Vectorizar logo -> SVG 100% recoloreable en Canva (<=5 colores planos, sin text/gradient)
    let svg_p = dir.join("logo_canva.svg");
    let vec_rep = vectorize_to_canva_svg(&src, &svg_p, &VectorizeOptions::default()).unwrap();
    assert!(svg_p.is_file());
    assert!(vec_rep.validation.valid, "SVG must pass Canva validator: {:?}", vec_rep.validation.issues);
    assert!(vec_rep.color_count >= 2 && vec_rep.color_count <= 5);
    let svg_str = fs::read_to_string(&svg_p).unwrap();
    assert!(svg_str.contains("fill-rule=\"evenodd\""));
    assert!(!svg_str.contains("<text"));

    let _ = fs::remove_dir_all(&dir);
}
