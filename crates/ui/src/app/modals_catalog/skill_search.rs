use super::*;

pub(super) fn skill_columns(available: f32) -> u16 {
    if available >= 720. { 3 } else if available >= 470. { 2 } else { 1 }
}

pub(super) fn skill_category_label(cat: &'static str, lang: crate::i18n::UiLanguage) -> &'static str {
    match (cat, lang) {
        ("Equipo", crate::i18n::UiLanguage::En) => "Team",
        ("Negocio", crate::i18n::UiLanguage::En) => "Business",
        ("Creativo", crate::i18n::UiLanguage::En) => "Creative",
        ("Código", crate::i18n::UiLanguage::En) => "Code",
        ("Personal", crate::i18n::UiLanguage::En) => "Personal",
        ("Propias", crate::i18n::UiLanguage::En) => "Custom",
        ("Otros", crate::i18n::UiLanguage::En) => "Other",
        _ => cat,
    }
}

pub(super) fn skill_category_subtitle(cat: &'static str, lang: crate::i18n::UiLanguage) -> &'static str {
    match cat {
        "Equipo" => crate::i18n::tr(
            lang,
            "Git, PRs, releases, branches & team workflows",
            "Git, PRs, entregas, ramas y flujos de equipo",
        ),
        "Negocio" => crate::i18n::tr(
            lang,
            "Sales, finance, contracts, Office & WhatsApp",
            "Ventas, finanzas, contratos, Office y WhatsApp",
        ),
        "Creativo" => crate::i18n::tr(
            lang,
            "UI/web design, Canva, video, 3D & Roblox",
            "Diseño UI/web, Canva, video, 3D y Roblox",
        ),
        "Código" => crate::i18n::tr(
            lang,
            "Token saving, planning, QA, debugging & MCP",
            "Ahorro de tokens, planes, QA, debug y MCP",
        ),
        "Personal" => crate::i18n::tr(
            lang,
            "Concise writing, notes, study & daily brief",
            "Escritura concisa, notas, estudio y resumen diario",
        ),
        "Propias" => crate::i18n::tr(
            lang,
            "Custom skills from your workspace or folders",
            "Skills propias de tu proyecto o carpetas locales",
        ),
        _ => "",
    }
}

fn normalize_skill_search(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars().flat_map(|c| c.to_lowercase()) {
        let mapped = match ch {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            '/' | '-' | '_' | ',' | '.' | ';' | ':' => ' ',
            other => other,
        };
        out.push(mapped);
    }
    out
}

/// Intent/synonym table so searching by need (e.g. "reducir tokens", "revisar bug", "hacer video")
/// surfaces the right skills even when the exact word isn't in the skill name.
const SKILL_INTENT_ALIASES: &[(&[&str], &[&str])] = &[
    (
        &[
            "token", "tokens", "ahorrar", "ahorro", "reducir", "barato", "gratis", "free",
            "corto", "breve", "resumen", "economico", "gastar", "cuota", "save", "cheap",
            "short", "terse", "concise", "compact",
        ],
        &["caveman", "token-saver", "free-scout", "quiet-verify", "handoff"],
    ),
    (
        &[
            "revisar", "review", "bug", "error", "errores", "qa", "probar", "test", "tests",
            "verificar", "auditar", "seguridad", "security", "cuidado",
        ],
        &[
            "qa",
            "verification-before-completion",
            "careful",
            "security-audit",
            "leaving-pr-comments",
            "council",
        ],
    ),
    (
        &[
            "plan", "planear", "planificar", "entrevista", "preguntas", "arquitectura",
            "investigar", "research", "decidir",
        ],
        &["plan-first", "grill-me", "council", "research", "decision-matrix"],
    ),
    (
        &[
            "git", "pr", "push", "deploy", "publicar", "rama", "branch", "worktree", "merge",
            "subir", "ship", "release", "commit",
        ],
        &[
            "ship",
            "file-pr",
            "babysit-pr",
            "using-git-worktrees",
            "leaving-pr-comments",
            "catch-up",
            "full-send",
        ],
    ),
    (
        &[
            "video", "editar", "clip", "youtube", "contenido", "guion", "redes", "post",
            "reels", "tiktok",
        ],
        &["video-studio", "content-studio", "canva-template", "nano-banana"],
    ),
    (
        &[
            "diseno", "ui", "ux", "web", "frontend", "pagina", "css", "interfaz", "imagen",
            "foto", "logo", "plantilla", "canva", "design",
        ],
        &[
            "gemini-frontend-design",
            "modern-web-guidance",
            "frontend-design",
            "canva-template",
            "nano-banana",
            "asset-art-director",
        ],
    ),
    (
        &["3d", "blender", "modelo", "textura", "pbr", "roblox", "juego", "game", "luau"],
        &["blender-pbr-export", "roblox-studio", "roblox-backend", "asset-art-director"],
    ),
    (
        &[
            "negocio", "ventas", "clientes", "excel", "finanzas", "contrato", "presentacion",
            "pitch", "whatsapp", "office", "word", "pdf", "business", "sales",
        ],
        &[
            "sales-crm-outreach",
            "finance-sheets",
            "contract-review",
            "pitch-deck",
            "decision-matrix",
            "whatsapp-studio",
            "office-docs",
            "last30days",
        ],
    ),
    (
        &[
            "personal", "notas", "reunion", "estudiar", "aprender", "diario", "humanizar",
            "escribir", "mascota", "pet", "notes", "study",
        ],
        &["daily-brief", "meeting-notes", "study-tutor", "humanizer", "caveman", "hatch-pet"],
    ),
    (
        &["crear", "nueva", "mcp", "cli", "automatizar", "matematicas", "musica", "math", "music"],
        &["skill-creator", "find-skills", "mcp-builder", "cli-anything", "evolve-lab"],
    ),
];

fn is_search_stopword(w: &str) -> bool {
    matches!(
        w,
        "para" | "por" | "con" | "sin" | "de" | "del" | "la" | "el" | "los" | "las" | "un"
            | "una" | "unos" | "unas" | "que" | "como" | "algo" | "mi" | "mis" | "en" | "y"
            | "o" | "a" | "al" | "for" | "to" | "the" | "an" | "with" | "my" | "how"
            | "of" | "in" | "on" | "and" | "or"
    )
}

pub(in crate::app) fn skill_matches_need_query(skill: &SkillInfo, raw_query: &str) -> bool {
    let norm_q = normalize_skill_search(raw_query);
    let words: Vec<&str> = norm_q
        .split_whitespace()
        .filter(|w| w.len() >= 2 && !is_search_stopword(w))
        .collect();
    if words.is_empty() {
        return true;
    }

    let mut haystack = String::with_capacity(
        skill.name.len() + skill.description.len() + skill.category.len() + 32,
    );
    haystack.push_str(&normalize_skill_search(&skill.name));
    haystack.push(' ');
    haystack.push_str(&normalize_skill_search(&skill.description));
    haystack.push(' ');
    haystack.push_str(&normalize_skill_search(skill.category));
    haystack.push(' ');
    haystack.push_str(&normalize_skill_search(skill.source));
    for tr in &skill.triggers {
        haystack.push(' ');
        haystack.push_str(&normalize_skill_search(tr));
    }

    let skill_name_lc = skill.name.to_ascii_lowercase();
    words.iter().all(|w| {
        if haystack.contains(w) {
            return true;
        }
        SKILL_INTENT_ALIASES.iter().any(|(keywords, skill_names)| {
            keywords.iter().any(|kw| kw.starts_with(w) || w.starts_with(kw))
                && skill_names.iter().any(|&sn| sn == skill_name_lc)
        })
    })
}

#[cfg(test)]
mod skill_search_tests {
    use super::*;

    #[test]
    fn skill_grid_adapts_to_content_width() {
        assert_eq!(skill_columns(360.), 1);
        assert_eq!(skill_columns(578.), 2);
        assert_eq!(skill_columns(750.), 3);
    }

    fn mk_skill(name: &str, desc: &str, cat: &'static str) -> SkillInfo {
        SkillInfo {
            name: name.to_string(),
            description: desc.to_string(),
            path: std::path::PathBuf::new(),
            source: "Cockpit",
            category: cat,
            triggers: Vec::new(),
        }
    }

    #[test]
    fn need_search_finds_token_saving_skills_in_spanish_and_english() {
        let caveman = mk_skill("caveman", "Respuestas ultra-concisas", "Personal");
        let saver = mk_skill("token-saver", "Optimiza contexto", "Código");
        let blender = mk_skill("blender-pbr-export", "Exportar 3D", "Creativo");

        assert!(skill_matches_need_query(&caveman, "algo para reducir tokens"));
        assert!(skill_matches_need_query(&saver, "algo para reducir tokens"));
        assert!(!skill_matches_need_query(&blender, "algo para reducir tokens"));
        assert!(skill_matches_need_query(&caveman, "save tokens"));
    }

    #[test]
    fn need_search_handles_accents_and_stopwords() {
        let web = mk_skill("gemini-frontend-design", "UI moderna", "Creativo");
        assert!(skill_matches_need_query(&web, "diseño de una página web"));
    }
}
