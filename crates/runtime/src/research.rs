//! Motor duradero de Deep Research (`/research`) en Rust puro ($0).
//!
//! Persiste sesiones de investigación con evidencias, URLs verificadas, banderas anti-injection
//! y genera reportes `.md` reutilizables en `<working_dir>/.cockpit/research/<slug>.md`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::workspace_state::atomic_write_bytes;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchSource {
    pub url: String,
    pub fetched_at_utc: i64,
    pub source_kind: String,
    pub excerpt: String,
    pub injection_flags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchDossier {
    pub slug: String,
    pub topic: String,
    pub created_at_utc: i64,
    pub updated_at_utc: i64,
    pub sources: Vec<ResearchSource>,
    pub findings: Vec<String>,
    pub summary: String,
}

pub fn slugify_topic(topic: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in topic.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let clean = slug.trim_matches('-').to_string();
    if clean.is_empty() {
        "research-topic".into()
    } else {
        clean
    }
}

fn research_dir(working_dir: &Path) -> PathBuf {
    working_dir.join(".cockpit").join("research")
}

fn dossier_json_path(working_dir: &Path, slug: &str) -> PathBuf {
    research_dir(working_dir).join(format!("{slug}.json"))
}

pub fn dossier_markdown_path(working_dir: &Path, slug: &str) -> PathBuf {
    research_dir(working_dir).join(format!("{slug}.md"))
}

pub fn load_dossier(working_dir: &Path, slug: &str) -> Option<ResearchDossier> {
    let raw = fs::read_to_string(dossier_json_path(working_dir, slug)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn list_dossiers(working_dir: &Path) -> Vec<ResearchDossier> {
    let dir = research_dir(working_dir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ent in entries.flatten() {
        let p = ent.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json")
            && let Ok(raw) = fs::read_to_string(&p)
            && let Ok(d) = serde_json::from_str::<ResearchDossier>(&raw)
        {
            out.push(d);
        }
    }
    out.sort_by(|a, b| b.updated_at_utc.cmp(&a.updated_at_utc));
    out
}

fn render_markdown_report(d: &ResearchDossier) -> String {
    let mut md = format!("# Investigación: {}\n\n", d.topic);
    md.push_str(&format!("- **Slug:** `{}`\n", d.slug));
    md.push_str(&format!("- **Fuentes recopiladas:** {}\n", d.sources.len()));
    md.push_str(&format!("- **Hallazgos clave:** {}\n\n", d.findings.len()));
    if !d.summary.trim().is_empty() {
        md.push_str("## Síntesis\n\n");
        md.push_str(d.summary.trim());
        md.push_str("\n\n");
    }
    if !d.findings.is_empty() {
        md.push_str("## Hallazgos verificados\n\n");
        for f in &d.findings {
            md.push_str(&format!("- {f}\n"));
        }
        md.push('\n');
    }
    if !d.sources.is_empty() {
        md.push_str("## Fuentes y evidencias\n\n");
        for (ix, s) in d.sources.iter().enumerate() {
            let warn = if s.injection_flags.is_empty() {
                String::new()
            } else {
                format!(" *(⚠ {} flags anti-injection)*", s.injection_flags.len())
            };
            md.push_str(&format!("### {}. {}{}\n\n", ix + 1, s.url, warn));
            md.push_str(&s.excerpt);
            md.push_str("\n\n");
        }
    }
    md
}

pub fn save_dossier(working_dir: &Path, dossier: &ResearchDossier) -> Result<PathBuf, String> {
    let dir = research_dir(working_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear .cockpit/research: {e}"))?;
    let json_bytes = serde_json::to_vec_pretty(dossier).map_err(|e| e.to_string())?;
    atomic_write_bytes(&dossier_json_path(working_dir, &dossier.slug), &json_bytes)?;
    let md_path = dossier_markdown_path(working_dir, &dossier.slug);
    let md = render_markdown_report(dossier);
    atomic_write_bytes(&md_path, md.as_bytes())?;
    Ok(md_path)
}

/// Crea o reabre un dossier de investigación en `<working_dir>/.cockpit/research/`.
pub fn start_or_open_dossier(working_dir: &Path, topic: &str) -> Result<ResearchDossier, String> {
    let clean = topic.trim();
    if clean.is_empty() {
        return Err("Indica un tema para iniciar `/research`.".into());
    }
    let slug = slugify_topic(clean);
    if let Some(existing) = load_dossier(working_dir, &slug) {
        return Ok(existing);
    }
    let now = chrono::Utc::now().timestamp();
    let d = ResearchDossier {
        slug,
        topic: clean.to_string(),
        created_at_utc: now,
        updated_at_utc: now,
        sources: Vec::new(),
        findings: Vec::new(),
        summary: String::new(),
    };
    save_dossier(working_dir, &d)?;
    Ok(d)
}

/// Descarga y añade una fuente URL al dossier pasando obligatoriamente por el chokepoint anti-injection.
pub fn fetch_and_add_source(
    working_dir: &Path,
    slug: &str,
    url: &str,
    max_chars: usize,
) -> Result<(ResearchDossier, ResearchSource), String> {
    let mut dossier = load_dossier(working_dir, slug)
        .ok_or_else(|| format!("Dossier `{slug}` no encontrado. Créalo primero con action='start'."))?;
    let web = crate::web_read::read_url_markdown(url, 3_500, max_chars.clamp(1_000, 12_000))?;
    let safe = crate::hooks::sanitize_and_fence_untrusted(&web.url, &web.content);
    let entry = ResearchSource {
        url: web.url,
        fetched_at_utc: chrono::Utc::now().timestamp(),
        source_kind: web.source.to_string(),
        excerpt: safe.fenced,
        injection_flags: safe.findings,
    };
    dossier.sources.retain(|s| s.url != entry.url);
    dossier.sources.push(entry.clone());
    dossier.updated_at_utc = chrono::Utc::now().timestamp();
    save_dossier(working_dir, &dossier)?;
    Ok((dossier, entry))
}

/// Registra hallazgos verificados y síntesis final en el dossier y actualiza el `.md`.
pub fn record_findings(
    working_dir: &Path,
    slug: &str,
    new_findings: &[String],
    summary: Option<&str>,
) -> Result<PathBuf, String> {
    let mut dossier = load_dossier(working_dir, slug)
        .ok_or_else(|| format!("Dossier `{slug}` no encontrado."))?;
    for f in new_findings {
        let t = f.trim();
        if !t.is_empty() && !dossier.findings.iter().any(|x| x == t) {
            dossier.findings.push(t.to_string());
        }
    }
    if let Some(s) = summary.map(str::trim).filter(|s| !s.is_empty()) {
        dossier.summary = s.to_string();
    }
    dossier.updated_at_utc = chrono::Utc::now().timestamp();
    save_dossier(working_dir, &dossier)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_records_and_renders_research_dossier() {
        let dir = std::env::temp_dir().join(format!("cockpit_res_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let d = start_or_open_dossier(&dir, "Comparativa motores Rust 2026").unwrap();
        assert_eq!(d.slug, "comparativa-motores-rust-2026");
        let md_path = record_findings(
            &dir,
            &d.slug,
            &["GPUI CE 0.3.0 renderiza nativo sin Electron.".into()],
            Some("Rust nativo gana en RAM."),
        )
        .unwrap();
        let md = fs::read_to_string(md_path).unwrap();
        assert!(md.contains("Rust nativo gana en RAM."));
        assert!(md.contains("GPUI CE 0.3.0"));
        assert_eq!(list_dossiers(&dir).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
