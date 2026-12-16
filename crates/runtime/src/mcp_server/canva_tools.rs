//! Manejador MCP para `cockpit_canva_studio` ($0 / 0-GPU, Rust nativo + render HQ Chrome/Edge).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::canva_studio::{
    self, BackgroundStyle, BeforeAfterOptions, BrandKit, CanvaPlan, ComposeOptions,
    ContactSheetOptions, CopyMode, DeliveryPdfOptions, DesignPack, FormatPreset, MockupOptions,
    PolishOptions, RebrandOptions, RemoveBgOptions, ScaffoldOptions, SlideArchetype,
    SlideBlueprint, VectorizeOptions,
};

fn resolve_dir(args: &Value, key: &str) -> PathBuf {
    resolve_fs_path(
        args.get(key)
            .and_then(Value::as_str)
            .or_else(|| args.get("working_dir").and_then(Value::as_str)),
    )
}

fn load_pack(args: &Value) -> Result<(DesignPack, Option<PathBuf>), String> {
    if let Some(spec_val) = args.get("spec")
        && spec_val.is_object()
    {
        let pack: DesignPack = serde_json::from_value(spec_val.clone())
            .map_err(|e| format!("`spec` JSON inválido: {e}"))?;
        return Ok((pack, None));
    }
    let Some(spec_path_s) = args.get("spec_path").and_then(Value::as_str) else {
        return Err("Falta `spec_path` o `spec` JSON.".into());
    };
    let path = resolve_fs_path(Some(spec_path_s));
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("No se pudo leer `{}`: {e}", path.display()))?;
    let pack: DesignPack = serde_json::from_str(&raw)
        .map_err(|e| format!("`{}` no es un DesignPack JSON válido: {e}", path.display()))?;
    let base = path.parent().map(Path::to_path_buf);
    Ok((pack, base))
}

fn load_brand_kit(args: &Value, plan_override: Option<CanvaPlan>) -> Result<BrandKit, String> {
    let mut kit = if let Some(bk_val) = args.get("brand_kit")
        && bk_val.is_object()
    {
        serde_json::from_value::<BrandKit>(bk_val.clone())
            .map_err(|e| format!("`brand_kit` JSON inválido: {e}"))?
    } else if let Some(bk_path_s) = args.get("brand_kit_path").and_then(Value::as_str) {
        let p = resolve_fs_path(Some(bk_path_s));
        let raw = fs::read_to_string(&p)
            .map_err(|e| format!("No se pudo leer brand_kit `{}`: {e}", p.display()))?;
        serde_json::from_str::<BrandKit>(&raw)
            .map_err(|e| format!("`brand_kit_path` inválido: {e}"))?
    } else {
        BrandKit::default()
    };

    if let Some(name) = args.get("brand_name").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        kit.name = name.trim().to_string();
    }
    if let Some(handle) = args.get("handle").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        kit.handle = handle.trim().to_string();
    }
    if let Some(plan) = plan_override {
        kit.plan = plan;
    }
    Ok(kit)
}

fn slugify(raw: &str) -> String {
    let s: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let trimmed = s.trim_matches('_');
    if trimmed.is_empty() {
        "canva_pack".into()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn emit_pack_bundle(
    pack: &DesignPack,
    out_dir: &Path,
    bg_img_path: Option<String>,
    args: &Value,
) -> Result<Value, String> {
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("No se pudo crear carpeta `{}`: {e}", out_dir.display()))?;

    let brand_path = out_dir.join("brand_kit.json");
    let spec_path = out_dir.join("design_spec.json");
    let pptx_path = out_dir.join(format!("{}.pptx", slugify(&pack.pack_name)));
    let cs_path = out_dir.join("contact_sheet.png");

    let _ = fs::write(&brand_path, serde_json::to_string_pretty(&pack.brand).unwrap_or_default());
    fs::write(&spec_path, serde_json::to_string_pretty(pack).unwrap_or_default())
        .map_err(|e| format!("Error guardando design_spec.json: {e}"))?;
    canva_studio::write_pptx(pack, &pptx_path, Some(out_dir))?;

    let show_safe = args.get("show_safe_zones").and_then(Value::as_bool).unwrap_or(true);
    let (_, cs_renderer) = canva_studio::render_contact_sheet_hq(
        pack,
        &cs_path,
        &ContactSheetOptions {
            show_safe_zones: show_safe,
            ..Default::default()
        },
    )?;

    let svg_report = if args.get("include_svg_pack").and_then(Value::as_bool).unwrap_or(false) {
        Some(canva_studio::generate_svg_pack(&pack.brand, &out_dir.join("svg_stickers"))?)
    } else {
        None
    };

    let sales_files = if args.get("include_sales_kit").and_then(Value::as_bool).unwrap_or(false) {
        let is_en = pack.language.eq_ignore_ascii_case("en");
        let mockup_p = out_dir.join("sales_mockup.png");
        let pdf_p = out_dir.join(if is_en {
            "Thank_You_Canva_Access.pdf"
        } else {
            "Gracias_por_tu_compra.pdf"
        });
        let (_, mock_renderer) = canva_studio::render_sales_mockup_hq(
            pack,
            &mockup_p,
            &MockupOptions {
                headline: pack.pack_name.to_uppercase(),
                badge: if is_en { "EDITABLE CANVA TEMPLATES".into() } else { "PLANTILLAS EDITABLES CANVA".into() },
                subtitle: format!("{} Slides · {} · Canva Free & Pro", pack.slides.len(), pack.format.info().label),
                width_px: 1800,
                height_px: 1350,
            },
        )?;
        canva_studio::write_delivery_pdf(
            &pack.brand,
            &DeliveryPdfOptions {
                pack_name: pack.pack_name.clone(),
                format_summary: pack.format.info().label.into(),
                slide_count: pack.slides.len(),
                canva_template_url: args
                    .get("canva_template_url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .into(),
                language: pack.language.clone(),
                bonus_svg_count: svg_report.as_ref().map(|r| r.generated_count).unwrap_or(0),
            },
            &pdf_p,
        )?;
        Some(json!({
            "mockup_png": mockup_p.display().to_string(),
            "mockup_renderer": mock_renderer,
            "delivery_pdf": pdf_p.display().to_string(),
        }))
    } else {
        None
    };

    let audit = canva_studio::audit_pack(pack);
    let parity = canva_studio::verify_pptx_parity(pack, &pptx_path).ok();
    let upload = canva_studio::build_upload_plan(
        &pptx_path,
        svg_report.as_ref().map(|r| Path::new(&r.output_dir)),
        pack.canva_plan,
        audit.frame_checklist.clone(),
    );

    Ok(json!({
        "output_dir": out_dir.display().to_string(),
        "brand_kit_path": brand_path.display().to_string(),
        "spec_path": spec_path.display().to_string(),
        "pptx_path": pptx_path.display().to_string(),
        "contact_sheet_path": cs_path.display().to_string(),
        "contact_sheet_renderer": cs_renderer,
        "background_texture_path": bg_img_path,
        "svg_pack": svg_report,
        "sales_kit": sales_files,
        "audit": audit,
        "pptx_parity": parity,
        "upload_plan": upload,
    }))
}

pub(super) fn handle_canva_studio(args: &Value) -> Value {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("presets")
        .trim()
        .to_ascii_lowercase();

    match action.as_str() {
        "validate_edit" | "validate_merge" => {
            // A rejected draft is a successful validation result, not a failed MCP call.
            let validation = if action == "validate_merge" {
                crate::diagnostics::canva::validate_merge(&args["merge"], &args["document_types"])
            } else {
                crate::diagnostics::canva::validate(&args["edit"])
            };
            let result = match validation {
                Ok(()) => json!({
                    "ok": true,
                    "scope": "known_fields_only",
                    "hint": if action == "validate_merge" {
                        "Check live document types, page numbers and permissions. No merge was sent."
                    } else { "Check the live operation schema, transaction and IDs. After editing, inspect page previews with `get-design-thumbnails` before committing. No edit was sent." }
                }),
                Err(issue) => {
                    let summary = issue.summary();
                    json!({"ok": false, "issue": issue, "reason": summary.title, "hint": summary.hint})
                }
            };
            ok_text(result.to_string())
        }
        "presets" => {
            let formats: Vec<Value> = FormatPreset::all_presets()
                .iter()
                .map(|p| {
                    let info = p.info();
                    json!({
                        "id": p.id(),
                        "label": info.label,
                        "width_px": info.width_px,
                        "height_px": info.height_px,
                        "dpi": info.dpi,
                        "is_print": info.is_print,
                        "bleed_px": info.bleed_px,
                        "safe_zone": info.safe_zone,
                    })
                })
                .collect();
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "formats": formats,
                    "archetypes": SlideArchetype::catalog(),
                    "canva_mcp_helpers": [
                        "read-design",
                        "edit-design",
                        "get-design-thumbnails",
                        "import-design-from-url",
                        "export-design"
                    ],
                    "canva_free_fonts": canva_studio::types::CANVA_FREE_FONTS,
                    "canva_pro_fonts": canva_studio::types::CANVA_PRO_FONTS,
                    "background_styles": ["paper_grain", "soft_gradient", "arch_minimal", "organic_blobs", "grid_editorial", "linen"],
                    "copy_modes": ["own_brand", "sell_template"],
                    "plans": ["free", "pro"],
                    "headless_browser_detected": canva_studio::render_html::find_headless_browser().is_some(),
                    "soffice_detected": canva_studio::find_soffice_executable().is_some(),
                    "rembg_detected": canva_studio::find_rembg_executable().is_some(),
                    "canva_mcp_live_editing": {
                        "enabled": crate::bridges::load_state().get("canva").is_some_and(|b| b.enabled),
                        "protocol": "read-design(open_transaction:true) -> validate_edit -> edit-design -> read-design(transaction_id, thumbnails) -> explicit approval -> edit-design(finalize:'commit')"
                    },
                }))
                .unwrap_or_default(),
            )
        }
        "extract_style" => {
            let Some(img_s) = args.get("image_path").and_then(Value::as_str) else {
                return err_text("Falta `image_path` para `cockpit_canva_studio(action:'extract_style')`.".into());
            };
            let img_path = resolve_fs_path(Some(img_s));
            let plan = args
                .get("canva_plan")
                .and_then(Value::as_str)
                .map(CanvaPlan::from_str_loose)
                .unwrap_or(CanvaPlan::Free);
            let brand_name = args.get("brand_name").and_then(Value::as_str);
            let handle = args.get("handle").and_then(Value::as_str);
            match canva_studio::extract_style_from_image(&img_path, brand_name, handle, plan) {
                Ok(style) => {
                    let saved_to = if let Some(out_s) = args.get("output_path").and_then(Value::as_str) {
                        let out_p = resolve_fs_path(Some(out_s));
                        if let Some(par) = out_p.parent() {
                            let _ = fs::create_dir_all(par);
                        }
                        if let Ok(json_s) = serde_json::to_string_pretty(&style.brand_kit) {
                            let _ = fs::write(&out_p, json_s);
                        }
                        Some(out_p.display().to_string())
                    } else {
                        None
                    };
                    ok_text(
                        serde_json::to_string_pretty(&json!({
                            "saved_brand_kit": saved_to,
                            "style": style,
                        }))
                        .unwrap_or_default(),
                    )
                }
                Err(e) => err_text(e),
            }
        }
        "compose_pack" | "scaffold_pack" => {
            let format = args
                .get("format")
                .and_then(Value::as_str)
                .map(FormatPreset::from_str_loose)
                .unwrap_or(FormatPreset::IgPost);
            let plan = args
                .get("canva_plan")
                .and_then(Value::as_str)
                .map(CanvaPlan::from_str_loose)
                .unwrap_or(CanvaPlan::Free);
            let copy_mode = args
                .get("copy_mode")
                .and_then(Value::as_str)
                .map(CopyMode::from_str_loose)
                .unwrap_or(CopyMode::OwnBrand);
            let language = args
                .get("language")
                .and_then(Value::as_str)
                .unwrap_or("es")
                .to_string();
            let topic = args
                .get("topic")
                .and_then(Value::as_str)
                .unwrap_or("Tu Marca")
                .to_string();
            let pack_name = args
                .get("pack_name")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("Pack {topic}"));

            let mut brand = match load_brand_kit(args, Some(plan)) {
                Ok(b) => b,
                Err(e) => return err_text(e),
            };
            if let Some(ref_img) = args.get("reference_image").and_then(Value::as_str) {
                let ref_p = resolve_fs_path(Some(ref_img));
                if let Ok(st) = canva_studio::extract_style_from_image(
                    &ref_p,
                    Some(&brand.name),
                    Some(&brand.handle),
                    plan,
                ) {
                    brand = st.brand_kit;
                }
            }

            let out_dir = args
                .get("output_dir")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    resolve_dir(args, "working_dir")
                        .join("canva_packs")
                        .join(slugify(&pack_name))
                });
            if let Err(e) = fs::create_dir_all(&out_dir) {
                return err_text(format!("No se pudo crear carpeta `{}`: {e}", out_dir.display()));
            }

            let bg_img_path = if let Some(bg_style_s) = args.get("background_style").and_then(Value::as_str) {
                let bg_style = BackgroundStyle::from_str_loose(bg_style_s);
                let info = format.info();
                let bg_p = out_dir.join("background_texture.png");
                match canva_studio::generate_background_png(
                    &brand,
                    bg_style,
                    info.width_px.min(1600),
                    info.height_px.min(2000),
                    7,
                    &bg_p,
                ) {
                    Ok(p) => Some(p.display().to_string()),
                    Err(e) => return err_text(e),
                }
            } else {
                None
            };

            let mut pack = if let Some(slides_val) = args.get("slides")
                && slides_val.is_array()
            {
                let blueprints: Vec<SlideBlueprint> = match serde_json::from_value(slides_val.clone()) {
                    Ok(v) => v,
                    Err(e) => return err_text(format!("`slides` blueprint JSON inválido: {e}")),
                };
                if blueprints.is_empty() {
                    return err_text("`slides` no puede estar vacío en `compose_pack`.".into());
                }
                canva_studio::compose_pack(&ComposeOptions {
                    pack_name: pack_name.clone(),
                    topic: topic.clone(),
                    format,
                    copy_mode,
                    language,
                    canva_plan: plan,
                    brand,
                    default_background_image: bg_img_path.clone(),
                    blueprints,
                })
            } else {
                let slide_count = args
                    .get("slide_count")
                    .and_then(Value::as_u64)
                    .unwrap_or(6) as usize;
                canva_studio::scaffold_pack(&ScaffoldOptions {
                    pack_name: pack_name.clone(),
                    topic: topic.clone(),
                    format,
                    slide_count,
                    copy_mode,
                    language,
                    canva_plan: plan,
                    brand,
                    background_image: bg_img_path.clone(),
                })
            };

            // Relleno opcional de fotos libres reales CC0/stock para modo propio/cliente (`fill_photos: true`)
            if args.get("fill_photos").and_then(Value::as_bool).unwrap_or(false) {
                let query = args
                    .get("photo_query")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&topic);
                let ori = if pack.width_px > pack.height_px {
                    Some("landscape")
                } else {
                    Some("portrait")
                };
                if let Ok(photo) = canva_studio::fetch_stock_photo(query, ori, &out_dir.join("photos")) {
                    for slide in &mut pack.slides {
                        for el in &mut slide.elements {
                            if el.kind == canva_studio::ElementKind::PhotoPlaceholder {
                                el.kind = canva_studio::ElementKind::Image;
                                el.image_path = Some(photo.local_path.clone());
                            }
                        }
                    }
                }
            }

            match emit_pack_bundle(&pack, &out_dir, bg_img_path, args) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "calibration_pack" => {
            let plan = args
                .get("canva_plan")
                .and_then(Value::as_str)
                .map(CanvaPlan::from_str_loose)
                .unwrap_or(CanvaPlan::Pro);
            let out_dir = args
                .get("output_dir")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    resolve_dir(args, "working_dir")
                        .join("canva_packs")
                        .join("calibration")
                });
            let pack = canva_studio::build_calibration_pack(plan);
            match emit_pack_bundle(&pack, &out_dir, None, args) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "open_for_drag" => {
            let Some(pptx_s) = args.get("pptx_path").and_then(Value::as_str) else {
                return err_text("Falta `pptx_path` para `cockpit_canva_studio(action:'open_for_drag')`.".into());
            };
            let pptx_p = resolve_fs_path(Some(pptx_s));
            let open_browser = args
                .get("open_browser")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            match canva_studio::open_for_drag(&pptx_p, open_browser) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "stage_ephemeral_url" => {
            let Some(file_s) = args
                .get("pptx_path")
                .or_else(|| args.get("file_path"))
                .and_then(Value::as_str)
            else {
                return err_text("Falta `pptx_path` para `cockpit_canva_studio(action:'stage_ephemeral_url')`.".into());
            };
            let p = resolve_fs_path(Some(file_s));
            let ttl = args.get("ttl_secs").and_then(Value::as_u64).unwrap_or(300);
            match canva_studio::stage_ephemeral_url(&p, ttl) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "fetch_photo" => {
            let Some(q) = args
                .get("query")
                .or_else(|| args.get("photo_query"))
                .and_then(Value::as_str)
            else {
                return err_text("Falta `query` para `cockpit_canva_studio(action:'fetch_photo')`.".into());
            };
            let ori = args.get("orientation").and_then(Value::as_str);
            let out_dir = args
                .get("output_dir")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| resolve_dir(args, "working_dir").join("canva_photos"));
            match canva_studio::fetch_stock_photo(q, ori, &out_dir) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "verify_parity" => {
            let (pack, base_dir) = match load_pack(args) {
                Ok(v) => v,
                Err(e) => return err_text(e),
            };
            let pptx_p = args
                .get("pptx_path")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    base_dir
                        .clone()
                        .unwrap_or_else(|| resolve_dir(args, "working_dir"))
                        .join(format!("{}.pptx", slugify(&pack.pack_name)))
                });
            match canva_studio::verify_pptx_parity(&pack, &pptx_p) {
                Ok(rep) => {
                    let soffice_pngs = if args.get("render_via_soffice").and_then(Value::as_bool).unwrap_or(false) {
                        let out_d = pptx_p
                            .parent()
                            .unwrap_or(Path::new("."))
                            .join("soffice_parity_pngs");
                        canva_studio::render_pptx_slides_via_soffice(&pptx_p, &out_d)
                            .ok()
                            .map(|v| v.into_iter().map(|p| p.display().to_string()).collect::<Vec<_>>())
                    } else {
                        None
                    };
                    ok_text(
                        serde_json::to_string_pretty(&json!({
                            "parity": rep,
                            "soffice_pngs": soffice_pngs,
                        }))
                        .unwrap_or_default(),
                    )
                }
                Err(e) => err_text(e),
            }
        }
        "audit" => {
            let (pack, _) = match load_pack(args) {
                Ok(v) => v,
                Err(e) => return err_text(e),
            };
            let report = canva_studio::audit_pack(&pack);
            ok_text(serde_json::to_string_pretty(&report).unwrap_or_default())
        }
        "build_pptx" => {
            let (pack, base_dir) = match load_pack(args) {
                Ok(v) => v,
                Err(e) => return err_text(e),
            };
            let out_pptx = args
                .get("output_path")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    base_dir
                        .clone()
                        .unwrap_or_else(|| resolve_dir(args, "working_dir"))
                        .join(format!("{}.pptx", slugify(&pack.pack_name)))
                });
            if let Err(e) = canva_studio::write_pptx(&pack, &out_pptx, base_dir.as_deref()) {
                return err_text(e);
            }
            let cs_path = out_pptx.with_file_name("contact_sheet.png");
            let show_safe = args.get("show_safe_zones").and_then(Value::as_bool).unwrap_or(true);
            let renderer = canva_studio::render_contact_sheet_hq(
                &pack,
                &cs_path,
                &ContactSheetOptions {
                    show_safe_zones: show_safe,
                    ..Default::default()
                },
            )
            .map(|(_, r)| r)
            .unwrap_or("rust_fallback");
            let audit = canva_studio::audit_pack(&pack);
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "pptx_path": out_pptx.display().to_string(),
                    "contact_sheet_path": cs_path.display().to_string(),
                    "contact_sheet_renderer": renderer,
                    "audit": audit,
                }))
                .unwrap_or_default(),
            )
        }
        "contact_sheet" => {
            let (pack, base_dir) = match load_pack(args) {
                Ok(v) => v,
                Err(e) => return err_text(e),
            };
            let out_png = args
                .get("output_path")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    base_dir
                        .unwrap_or_else(|| resolve_dir(args, "working_dir"))
                        .join("contact_sheet.png")
                });
            let opts = ContactSheetOptions {
                cols: args.get("cols").and_then(Value::as_u64).unwrap_or(3) as usize,
                tile_width: args.get("tile_width").and_then(Value::as_u64).unwrap_or(380) as u32,
                show_safe_zones: args.get("show_safe_zones").and_then(Value::as_bool).unwrap_or(true),
                max_slides: args.get("max_slides").and_then(Value::as_u64).unwrap_or(12) as usize,
            };
            match canva_studio::render_contact_sheet_hq(&pack, &out_png, &opts) {
                Ok((p, renderer)) => ok_text(
                    json!({ "contact_sheet_path": p.display().to_string(), "renderer": renderer, "slides": pack.slides.len() })
                        .to_string(),
                ),
                Err(e) => err_text(e),
            }
        }
        "resize_pack" => {
            let (pack, base_dir) = match load_pack(args) {
                Ok(v) => v,
                Err(e) => return err_text(e),
            };
            let Some(fmt_s) = args.get("target_format").or_else(|| args.get("format")).and_then(Value::as_str) else {
                return err_text("Falta `target_format` (p. ej. `ig_story`, `pinterest`, `yt_thumb`, `pitch_deck`, `a4_portrait`).".into());
            };
            let target = FormatPreset::from_str_loose(fmt_s);
            let (resized, report) = canva_studio::resize_pack(&pack, target);
            let out_dir = args
                .get("output_dir")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    base_dir
                        .unwrap_or_else(|| resolve_dir(args, "working_dir"))
                        .join(format!("resized_{}", target.id()))
                });
            let _ = fs::create_dir_all(&out_dir);
            let spec_p = out_dir.join("design_spec.json");
            let pptx_p = out_dir.join(format!("{}_{}.pptx", slugify(&resized.pack_name), target.id()));
            let cs_p = out_dir.join("contact_sheet.png");
            let _ = fs::write(&spec_p, serde_json::to_string_pretty(&resized).unwrap_or_default());
            if let Err(e) = canva_studio::write_pptx(&resized, &pptx_p, Some(&out_dir)) {
                return err_text(e);
            }
            let renderer = canva_studio::render_contact_sheet_hq(&resized, &cs_p, &ContactSheetOptions::default())
                .map(|(_, r)| r)
                .unwrap_or("rust_fallback");
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "output_dir": out_dir.display().to_string(),
                    "spec_path": spec_p.display().to_string(),
                    "pptx_path": pptx_p.display().to_string(),
                    "contact_sheet_path": cs_p.display().to_string(),
                    "contact_sheet_renderer": renderer,
                    "resize_report": report,
                }))
                .unwrap_or_default(),
            )
        }
        "rebrand" => {
            let (pack, base_dir) = match load_pack(args) {
                Ok(v) => v,
                Err(e) => return err_text(e),
            };
            let target_plan = args
                .get("canva_plan")
                .and_then(Value::as_str)
                .map(CanvaPlan::from_str_loose);
            let new_brand = match load_brand_kit(args, target_plan) {
                Ok(b) => b,
                Err(e) => return err_text(e),
            };
            let auto_fix_contrast = args
                .get("auto_fix_contrast")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let update_handle = args
                .get("update_handle")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let (rebranded, audit) = canva_studio::rebrand_pack(
                &pack,
                &RebrandOptions {
                    new_brand: new_brand.clone(),
                    auto_fix_contrast,
                    update_handle,
                    target_plan,
                },
            );
            let out_dir = args
                .get("output_dir")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    base_dir
                        .unwrap_or_else(|| resolve_dir(args, "working_dir"))
                        .join(format!("rebrand_{}", slugify(&new_brand.name)))
                });
            let _ = fs::create_dir_all(&out_dir);
            let spec_p = out_dir.join("design_spec.json");
            let pptx_p = out_dir.join(format!("{}.pptx", slugify(&new_brand.name)));
            let cs_p = out_dir.join("contact_sheet.png");
            let _ = fs::write(&spec_p, serde_json::to_string_pretty(&rebranded).unwrap_or_default());
            if let Err(e) = canva_studio::write_pptx(&rebranded, &pptx_p, Some(&out_dir)) {
                return err_text(e);
            }
            let renderer = canva_studio::render_contact_sheet_hq(&rebranded, &cs_p, &ContactSheetOptions::default())
                .map(|(_, r)| r)
                .unwrap_or("rust_fallback");
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "output_dir": out_dir.display().to_string(),
                    "spec_path": spec_p.display().to_string(),
                    "pptx_path": pptx_p.display().to_string(),
                    "contact_sheet_path": cs_p.display().to_string(),
                    "contact_sheet_renderer": renderer,
                    "audit": audit,
                }))
                .unwrap_or_default(),
            )
        }
        "svg_pack" => {
            if let Some(svg_p) = args.get("svg_path").and_then(Value::as_str) {
                let p = resolve_fs_path(Some(svg_p));
                let raw = match fs::read_to_string(&p) {
                    Ok(s) => s,
                    Err(e) => return err_text(format!("No se pudo leer SVG `{}`: {e}", p.display())),
                };
                let val = canva_studio::validate_canva_svg(&p.display().to_string(), &raw);
                return ok_text(serde_json::to_string_pretty(&val).unwrap_or_default());
            }
            let brand = match load_brand_kit(args, None) {
                Ok(b) => b,
                Err(e) => return err_text(e),
            };
            let out_dir = args
                .get("output_dir")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| resolve_dir(args, "working_dir").join("canva_svg_stickers"));
            match canva_studio::generate_svg_pack(&brand, &out_dir) {
                Ok(rep) => ok_text(serde_json::to_string_pretty(&rep).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "generate_background" => {
            let brand = match load_brand_kit(args, None) {
                Ok(b) => b,
                Err(e) => return err_text(e),
            };
            let style = args
                .get("background_style")
                .and_then(Value::as_str)
                .map(BackgroundStyle::from_str_loose)
                .unwrap_or(BackgroundStyle::PaperGrain);
            let format = args
                .get("format")
                .and_then(Value::as_str)
                .map(FormatPreset::from_str_loose)
                .unwrap_or(FormatPreset::IgPost);
            let info = format.info();
            let w = args.get("width_px").and_then(Value::as_u64).unwrap_or(info.width_px as u64) as u32;
            let h = args.get("height_px").and_then(Value::as_u64).unwrap_or(info.height_px as u64) as u32;
            let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(7) as u32;
            let out_p = args
                .get("output_path")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| resolve_dir(args, "working_dir").join("background_texture.png"));
            match canva_studio::generate_background_png(&brand, style, w, h, seed, &out_p) {
                Ok(p) => ok_text(json!({ "background_path": p.display().to_string(), "width_px": w, "height_px": h }).to_string()),
                Err(e) => err_text(e),
            }
        }
        "sales_kit" => {
            let (pack, base_dir) = match load_pack(args) {
                Ok(v) => v,
                Err(e) => return err_text(e),
            };
            let out_dir = args
                .get("output_dir")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| base_dir.unwrap_or_else(|| resolve_dir(args, "working_dir")));
            let _ = fs::create_dir_all(&out_dir);
            let is_en = pack.language.eq_ignore_ascii_case("en");
            let headline = args
                .get("headline")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| pack.pack_name.to_uppercase());
            let badge = args
                .get("badge")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    if is_en {
                        "EDITABLE CANVA TEMPLATES".into()
                    } else {
                        "PLANTILLAS EDITABLES CANVA".into()
                    }
                });
            let subtitle = args
                .get("subtitle")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("{} Slides · {} · Canva Free & Pro", pack.slides.len(), pack.format.info().label));
            let mockup_p = out_dir.join("sales_mockup.png");
            let pdf_p = out_dir.join(if is_en {
                "Thank_You_Canva_Access.pdf"
            } else {
                "Gracias_por_tu_compra.pdf"
            });
            let (_, renderer) = match canva_studio::render_sales_mockup_hq(
                &pack,
                &mockup_p,
                &MockupOptions {
                    headline,
                    badge,
                    subtitle,
                    width_px: 2000,
                    height_px: 1500,
                },
            ) {
                Ok(v) => v,
                Err(e) => return err_text(e),
            };
            if let Err(e) = canva_studio::write_delivery_pdf(
                &pack.brand,
                &DeliveryPdfOptions {
                    pack_name: pack.pack_name.clone(),
                    format_summary: pack.format.info().label.into(),
                    slide_count: pack.slides.len(),
                    canva_template_url: args
                        .get("canva_template_url")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .into(),
                    language: pack.language.clone(),
                    bonus_svg_count: args.get("bonus_svg_count").and_then(Value::as_u64).unwrap_or(0) as usize,
                },
                &pdf_p,
            ) {
                return err_text(e);
            }
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "mockup_png": mockup_p.display().to_string(),
                    "mockup_renderer": renderer,
                    "delivery_pdf": pdf_p.display().to_string(),
                }))
                .unwrap_or_default(),
            )
        }
        "upload_plan" => {
            let pptx_p = args
                .get("pptx_path")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| resolve_dir(args, "working_dir").join("pack.pptx"));
            let svg_dir = args
                .get("svg_dir")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)));
            let (plan, frames) = if let Ok((pack, _)) = load_pack(args) {
                let audit = canva_studio::audit_pack(&pack);
                (pack.canva_plan, audit.frame_checklist)
            } else {
                let p = args
                    .get("canva_plan")
                    .and_then(Value::as_str)
                    .map(CanvaPlan::from_str_loose)
                    .unwrap_or(CanvaPlan::Pro);
                (p, Vec::new())
            };
            let up = canva_studio::build_upload_plan(&pptx_p, svg_dir.as_deref(), plan, frames);
            ok_text(serde_json::to_string_pretty(&up).unwrap_or_default())
        }
        "import_pptx" => {
            let Some(pptx_s) = args
                .get("pptx_path")
                .or_else(|| args.get("input_path"))
                .and_then(Value::as_str)
            else {
                return err_text("Falta `pptx_path` para `cockpit_canva_studio(action:'import_pptx')`.".into());
            };
            let pptx_p = resolve_fs_path(Some(pptx_s));
            let plan = args
                .get("canva_plan")
                .and_then(Value::as_str)
                .map(CanvaPlan::from_str_loose)
                .unwrap_or(CanvaPlan::Free);
            let language = args
                .get("language")
                .and_then(Value::as_str)
                .unwrap_or("es");
            let stem = pptx_p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("imported_design");
            let out_dir = args
                .get("output_dir")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    resolve_dir(args, "working_dir")
                        .join("canva_packs")
                        .join(format!("imported_{}", slugify(stem)))
                });
            let _ = fs::create_dir_all(&out_dir);
            let assets_dir = out_dir.join("imported_assets");

            match canva_studio::import_pptx(&pptx_p, &assets_dir, plan, language) {
                Ok((pack, report)) => {
                    let spec_p = out_dir.join("design_spec.json");
                    let brand_p = out_dir.join("brand_kit.json");
                    let cs_p = out_dir.join("contact_sheet_before.png");
                    let _ = fs::write(&spec_p, serde_json::to_string_pretty(&pack).unwrap_or_default());
                    let _ = fs::write(&brand_p, serde_json::to_string_pretty(&pack.brand).unwrap_or_default());
                    let renderer = canva_studio::render_contact_sheet_hq(
                        &pack,
                        &cs_p,
                        &ContactSheetOptions {
                            show_safe_zones: args
                                .get("show_safe_zones")
                                .and_then(Value::as_bool)
                                .unwrap_or(true),
                            ..Default::default()
                        },
                    )
                    .map(|(_, r)| r)
                    .unwrap_or("rust_fallback");
                    ok_text(
                        serde_json::to_string_pretty(&json!({
                            "output_dir": out_dir.display().to_string(),
                            "spec_path": spec_p.display().to_string(),
                            "brand_kit_path": brand_p.display().to_string(),
                            "contact_sheet_before_path": cs_p.display().to_string(),
                            "contact_sheet_renderer": renderer,
                            "import_report": report,
                        }))
                        .unwrap_or_default(),
                    )
                }
                Err(e) => err_text(e),
            }
        }
        "polish_pack" => {
            let (pack, base_dir) = match load_pack(args) {
                Ok(v) => v,
                Err(e) => return err_text(e),
            };
            let opts = PolishOptions {
                target_plan: args
                    .get("canva_plan")
                    .and_then(Value::as_str)
                    .map(CanvaPlan::from_str_loose),
                unify_fonts: args.get("unify_fonts").and_then(Value::as_bool).unwrap_or(true),
                fix_contrast: args.get("fix_contrast").and_then(Value::as_bool).unwrap_or(true),
                fix_safe_zones: args.get("fix_safe_zones").and_then(Value::as_bool).unwrap_or(true),
                fix_overflow: args.get("fix_overflow").and_then(Value::as_bool).unwrap_or(true),
                snap_alignment: args.get("snap_alignment").and_then(Value::as_bool).unwrap_or(true),
            };
            let out_dir = args
                .get("output_dir")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    base_dir
                        .clone()
                        .unwrap_or_else(|| resolve_dir(args, "working_dir"))
                        .join("polished")
                });
            let _ = fs::create_dir_all(&out_dir);

            // Renderizar "antes" para comparativa visual automática
            let before_png = base_dir
                .as_ref()
                .map(|d| d.join("contact_sheet_before.png"))
                .filter(|p| p.is_file())
                .unwrap_or_else(|| {
                    let p = out_dir.join("contact_sheet_before.png");
                    let _ = canva_studio::render_contact_sheet_hq(
                        &pack,
                        &p,
                        &ContactSheetOptions::default(),
                    );
                    p
                });

            let (polished, polish_report) = canva_studio::polish_pack(&pack, &opts);
            let spec_p = out_dir.join("design_spec.json");
            let pptx_p = out_dir.join(format!("{}_mejorado.pptx", slugify(&polished.pack_name)));
            let cs_after = out_dir.join("contact_sheet.png");
            let ba_p = out_dir.join("before_after.png");
            let _ = fs::write(&spec_p, serde_json::to_string_pretty(&polished).unwrap_or_default());
            if let Err(e) = canva_studio::write_pptx(&polished, &pptx_p, base_dir.as_deref().or(Some(&out_dir))) {
                return err_text(e);
            }
            let cs_renderer = canva_studio::render_contact_sheet_hq(
                &polished,
                &cs_after,
                &ContactSheetOptions::default(),
            )
            .map(|(_, r)| r)
            .unwrap_or("rust_fallback");

            let before_after = canva_studio::render_before_after(
                &before_png,
                &cs_after,
                &ba_p,
                &BeforeAfterOptions {
                    title: format!("Mejora · {}", polished.pack_name),
                    before_label: format!("ANTES · {}/100", polish_report.before_score),
                    after_label: format!("DESPUÉS · {}/100", polish_report.after_score),
                    summary_note: polish_report.fixes_applied.first().cloned().unwrap_or_default(),
                },
            )
            .ok();
            let parity = canva_studio::verify_pptx_parity(&polished, &pptx_p).ok();
            let upload = canva_studio::build_upload_plan(
                &pptx_p,
                None,
                polished.canva_plan,
                polish_report.audit.frame_checklist.clone(),
            );
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "output_dir": out_dir.display().to_string(),
                    "spec_path": spec_p.display().to_string(),
                    "pptx_path": pptx_p.display().to_string(),
                    "contact_sheet_path": cs_after.display().to_string(),
                    "contact_sheet_renderer": cs_renderer,
                    "before_after": before_after,
                    "polish_report": polish_report,
                    "pptx_parity": parity,
                    "upload_plan": upload,
                }))
                .unwrap_or_default(),
            )
        }
        "remove_bg" => {
            let Some(img_s) = args
                .get("image_path")
                .or_else(|| args.get("input_path"))
                .and_then(Value::as_str)
            else {
                return err_text("Falta `image_path` para `cockpit_canva_studio(action:'remove_bg')`.".into());
            };
            let in_p = resolve_fs_path(Some(img_s));
            let out_p = args
                .get("output_path")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    let stem = in_p.file_stem().and_then(|s| s.to_str()).unwrap_or("imagen");
                    in_p.parent()
                        .unwrap_or_else(|| Path::new("."))
                        .join(format!("{stem}_cutout.png"))
                });
            let opts = RemoveBgOptions {
                mode: args
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("auto")
                    .to_string(),
                tolerance: args.get("tolerance").and_then(Value::as_f64).unwrap_or(28.0) as f32,
                feather_px: args.get("feather_px").and_then(Value::as_u64).unwrap_or(2) as u32,
                target_hex: args
                    .get("target_hex")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                trim_transparent: args
                    .get("trim_transparent")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            };
            match canva_studio::remove_background(&in_p, &out_p, &opts) {
                Ok(rep) => ok_text(serde_json::to_string_pretty(&rep).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "vectorize_svg" => {
            let Some(img_s) = args
                .get("image_path")
                .or_else(|| args.get("input_path"))
                .and_then(Value::as_str)
            else {
                return err_text("Falta `image_path` para `cockpit_canva_studio(action:'vectorize_svg')`.".into());
            };
            let in_p = resolve_fs_path(Some(img_s));
            let out_p = args
                .get("output_path")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    let stem = in_p.file_stem().and_then(|s| s.to_str()).unwrap_or("logo");
                    in_p.parent()
                        .unwrap_or_else(|| Path::new("."))
                        .join(format!("{stem}_canva.svg"))
                });
            let opts = VectorizeOptions {
                max_colors: args.get("max_colors").and_then(Value::as_u64).unwrap_or(4) as usize,
                max_dim: args.get("max_dim").and_then(Value::as_u64).unwrap_or(180) as u32,
                strip_bg: args.get("strip_bg").and_then(Value::as_bool).unwrap_or(true),
                bg_tolerance: args.get("tolerance").and_then(Value::as_f64).unwrap_or(26.0) as f32,
                simplify_eps: args.get("simplify_eps").and_then(Value::as_f64).unwrap_or(1.1) as f32,
            };
            match canva_studio::vectorize_to_canva_svg(&in_p, &out_p, &opts) {
                Ok(rep) => ok_text(serde_json::to_string_pretty(&rep).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "before_after" => {
            let Some(before_s) = args.get("before_path").and_then(Value::as_str) else {
                return err_text("Falta `before_path` para `cockpit_canva_studio(action:'before_after')`.".into());
            };
            let Some(after_s) = args.get("after_path").and_then(Value::as_str) else {
                return err_text("Falta `after_path` para `cockpit_canva_studio(action:'before_after')`.".into());
            };
            let before_p = resolve_fs_path(Some(before_s));
            let after_p = resolve_fs_path(Some(after_s));
            let out_p = args
                .get("output_path")
                .and_then(Value::as_str)
                .map(|s| resolve_fs_path(Some(s)))
                .unwrap_or_else(|| {
                    after_p
                        .parent()
                        .unwrap_or_else(|| Path::new("."))
                        .join("before_after.png")
                });
            let opts = BeforeAfterOptions {
                title: args
                    .get("headline")
                    .or_else(|| args.get("title"))
                    .and_then(Value::as_str)
                    .unwrap_or("Mejora de diseño · Canva Studio")
                    .to_string(),
                before_label: args
                    .get("before_label")
                    .and_then(Value::as_str)
                    .unwrap_or("ANTES")
                    .to_string(),
                after_label: args
                    .get("after_label")
                    .and_then(Value::as_str)
                    .unwrap_or("DESPUÉS")
                    .to_string(),
                summary_note: args
                    .get("subtitle")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            };
            match canva_studio::render_before_after(&before_p, &after_p, &out_p, &opts) {
                Ok(rep) => ok_text(serde_json::to_string_pretty(&rep).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        _ => err_text(format!(
            "Acción `{action}` no reconocida en `cockpit_canva_studio`. Usa: validate_edit, validate_merge, presets, extract_style, compose_pack, scaffold_pack, calibration_pack, import_pptx, polish_pack, build_pptx, audit, verify_parity, contact_sheet, before_after, resize_pack, rebrand, svg_pack, vectorize_svg, remove_bg, generate_background, fetch_photo, sales_kit, upload_plan, stage_ephemeral_url, open_for_drag."
        )),
    }
}
