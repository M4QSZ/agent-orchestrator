//! Cockpit Canva Studio (`cockpit_canva_studio`, `$0` / `0-GPU`, Rust nativo multiplataforma Win/Mac/Linux).
//!
//! Fábrica completa de plantillas editables para Canva (Free y Pro; redes propias, clientes y
//! venta en Etsy/Gumroad/IG):
//! - `types`: presets de formato, whitelist de fuentes Canva Free/Pro, `BrandKit` y `DesignPack`.
//! - `archetypes`: 20 arquetipos paramétricos diseñados a mano (slot-driven, 0 coordenadas inventadas) + pack de calibración.
//! - `palette`: extractor de estilo/paleta desde capturas ("Clona este estilo") + contraste WCAG.
//! - `audit`: auditor determinista `$0` (overflow +15% margen Canva, solapes, WCAG, safe-zones, checklist de Frames).
//! - `pptx_writer`: generador `.pptx` OpenXML puro Rust con tabla de calibración empírica Canva.
//! - `pptx_reader`: importador `.pptx -> DesignPack` puro Rust (extrae fotos/logos `ppt/media/*`, `<p:grpSp>` y tema).
//! - `parity`: verificador de paridad EMU/XML `.pptx` vs `DesignPack` + render opcional vía LibreOffice (`soffice`).
//! - `photos`: buscador/descarga de fotos reales libres (Pexels / Unsplash / Wikimedia CC0) para modo propio/cliente.
//! - `assets_fx`: recorte de fondo transparente (`remove_bg`), vectorizador logo->SVG recoloreable Canva (`<=5` colores) y comparativa visual `ANTES/DESPUÉS`.
//! - `svg_pack`: generador y validador de stickers/elementos `.svg` recoloreables (`<=5` colores planos).
//! - `render` + `render_html`: renderizador tipográfico real (HTML/Google Fonts + Chrome/Edge/Chromium headless) con fallback nativo Rust.
//! - `sales_pdf`: generador PDF 1.4 nativo de entrega ("Gracias por tu compra" con link clicable).
//! - `transform`: generador de packs (`scaffold_pack`), Magic Resize `$0` (`resize_pack`), `rebrand` `$0` y auto-pulido `polish_pack`.
//! - `upload`: Canva MCP oficial (2026 live editing + import) + enlace efímero TTL 5 min en `relay-worker` + `open_for_drag` multiplataforma.

pub mod archetypes;
pub mod assets_fx;
pub mod audit;
pub mod palette;
pub mod parity;
pub mod photos;
pub mod pptx_reader;
pub mod pptx_writer;
pub mod render;
pub mod render_html;
pub mod sales_pdf;
pub mod svg_pack;
pub mod transform;
pub mod types;
pub mod upload;

#[cfg(test)]
mod tests;

pub use archetypes::{
    ArchetypeMeta, ComposeOptions, SlideArchetype, SlideBlueprint, SlideSlots,
    build_calibration_pack, compose_pack,
};
pub use assets_fx::{
    BeforeAfterOptions, BeforeAfterReport, RemoveBgOptions, RemoveBgReport, VectorizeOptions,
    VectorizeSvgReport, find_rembg_executable, remove_background, render_before_after,
    vectorize_to_canva_svg,
};
pub use audit::{AuditIssue, AuditReport, FrameGuideItem, audit_pack};
pub use palette::{ExtractedStyle, contrast_ratio, extract_style_from_image, normalize_hex};
pub use parity::{
    PptxParityReport, find_soffice_executable, render_pptx_slides_via_soffice, verify_pptx_parity,
};
pub use photos::{FetchedPhoto, fetch_stock_photo};
pub use pptx_reader::{ImportedPptxReport, import_pptx};
pub use pptx_writer::write_pptx;
pub use render::{
    BackgroundStyle, ContactSheetOptions, MockupOptions, generate_background_png,
    render_contact_sheet, render_sales_mockup,
};
pub use render_html::{render_contact_sheet_hq, render_sales_mockup_hq};
pub use sales_pdf::{DeliveryPdfOptions, write_delivery_pdf};
pub use svg_pack::{SvgPackReport, SvgValidation, generate_svg_pack, validate_canva_svg};
pub use transform::{
    PolishOptions, PolishReport, RebrandOptions, ResizeReport, ScaffoldOptions, polish_pack,
    rebrand_pack, resize_pack, scaffold_pack,
};
pub use types::{
    BrandFonts, BrandKit, BrandPalette, CanvaPlan, CopyMode, DesignPack, ElementKind, ElementSpec,
    FormatInfo, FormatPreset, SafeZone, SlideSpec, TextAlign, VerticalAlign,
};
pub use upload::{
    EphemeralShareResult, OpenForDragResult, UploadPlan, build_upload_plan, open_for_drag,
    stage_ephemeral_url,
};
