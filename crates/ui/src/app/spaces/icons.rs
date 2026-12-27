use super::*;

pub(super) struct SpaceIconDef {
    pub(super) key: &'static str,
    pub(super) en: &'static str,
    pub(super) es: &'static str,
    pub(super) svg: &'static [u8],
}

pub(super) const SPACE_ICONS: &[SpaceIconDef] = &[
    SpaceIconDef { key: "general", en: "General", es: "General", svg: SPACE_GENERAL_DUOTONE_SVG },
    SpaceIconDef { key: "work", en: "Work", es: "Trabajo", svg: SPACE_WORK_DUOTONE_SVG },
    SpaceIconDef { key: "study", en: "Study", es: "Estudio", svg: SPACE_STUDY_DUOTONE_SVG },
    SpaceIconDef { key: "code", en: "Code", es: "Código", svg: SPACE_CODE_DUOTONE_SVG },
    SpaceIconDef { key: "personal", en: "Personal", es: "Personal", svg: SPACE_PERSONAL_DUOTONE_SVG },
    SpaceIconDef { key: "creative", en: "Creative", es: "Creativo", svg: SPACE_CREATIVE_DUOTONE_SVG },
    SpaceIconDef { key: "research", en: "Research", es: "Investigación", svg: SPACE_RESEARCH_DUOTONE_SVG },
    SpaceIconDef { key: "finance", en: "Finance", es: "Finanzas", svg: SPACE_FINANCE_DUOTONE_SVG },
    SpaceIconDef { key: "games", en: "Games", es: "Juegos", svg: SPACE_GAMES_DUOTONE_SVG },
    SpaceIconDef { key: "music", en: "Music", es: "Música", svg: SPACE_MUSIC_DUOTONE_SVG },
    SpaceIconDef { key: "notes", en: "Notes", es: "Notas", svg: SPACE_NOTES_DUOTONE_SVG },
    SpaceIconDef { key: "rocket", en: "Projects", es: "Proyectos", svg: SPACE_ROCKET_DUOTONE_SVG },
];

pub(super) const QUICK_SPACE_TEMPLATES: &[(&str, &str, &str, SpaceMode)] = &[
    ("study", "Study", "Estudio", SpaceMode::Work),
    ("personal", "Personal", "Personal", SpaceMode::SimpleChat),
    ("creative", "Creative", "Creativo", SpaceMode::Creative),
    ("research", "Research", "Investigación", SpaceMode::Work),
    ("finance", "Finance", "Finanzas", SpaceMode::Work),
];

pub(in crate::app) fn space_display_name(
    item: &workspace_state::spaces::Space,
    lang: crate::i18n::UiLanguage,
) -> String {
    let trimmed = item.name.trim();
    if item.id == 0
        && (trimmed.eq_ignore_ascii_case("General")
            || trimmed.eq_ignore_ascii_case("Code")
            || trimmed.eq_ignore_ascii_case("Código")
            || trimmed.eq_ignore_ascii_case("Codigo"))
    {
        return crate::i18n::tr(lang, "Code", "Código").to_owned();
    }
    match item.mode {
        SpaceMode::SimpleChat
            if trimmed.eq_ignore_ascii_case("Chat")
                || trimmed.eq_ignore_ascii_case("Simple chat")
                || trimmed.eq_ignore_ascii_case("Chat sencillo") =>
        {
            crate::i18n::tr(lang, "Chat", "Chat").to_owned()
        }
        SpaceMode::Work
            if trimmed.eq_ignore_ascii_case("Work")
                || trimmed.eq_ignore_ascii_case("Trabajo")
                || trimmed.eq_ignore_ascii_case("Work / Study")
                || trimmed.eq_ignore_ascii_case("Trabajo / Estudio")
                || trimmed.eq_ignore_ascii_case("Work & Study")
                || trimmed.eq_ignore_ascii_case("Trabajo y Estudio") =>
        {
            crate::i18n::tr(lang, "Work", "Trabajo").to_owned()
        }
        SpaceMode::Creative
            if trimmed.eq_ignore_ascii_case("Creative")
                || trimmed.eq_ignore_ascii_case("Creativo") =>
        {
            crate::i18n::tr(lang, "Creative", "Creativo").to_owned()
        }
        SpaceMode::Programming
            if trimmed.eq_ignore_ascii_case("Code")
                || trimmed.eq_ignore_ascii_case("Código")
                || trimmed.eq_ignore_ascii_case("Codigo") =>
        {
            crate::i18n::tr(lang, "Code", "Código").to_owned()
        }
        _ => item.name.clone(),
    }
}

pub(super) fn default_icon_key_for_mode(mode: SpaceMode) -> &'static str {
    match mode {
        SpaceMode::SimpleChat => "personal",
        SpaceMode::Work => "work",
        SpaceMode::Creative => "creative",
        SpaceMode::Programming => "code",
    }
}

pub(super) const ICONS: &[(&str, LucideIconName)] = &[
    ("hash", LucideIconName::Hash),
    ("sparkles", LucideIconName::Sparkles),
    ("flame", LucideIconName::Flame),
    ("zap", LucideIconName::Zap),
    ("folder", LucideIconName::FolderOpen),
    ("calendar", LucideIconName::Calendar),
    ("users", LucideIconName::Users),
    ("bell", LucideIconName::Bell),
    ("file", LucideIconName::FileText),
    ("clock", LucideIconName::Clock),
    ("dollar", LucideIconName::CircleDollarSign),
    ("headphones", LucideIconName::Headphones),
    ("list", LucideIconName::List),
    ("message", LucideIconName::MessageSquare),
    ("palette", LucideIconName::Palette),
    ("image", LucideIconName::Image),
];

pub(in crate::app) fn project_glyph(key: &str) -> Option<LucideIconName> {
    ICONS.iter().find(|(name, _)| *name == key).map(|(_, icon)| icon.clone())
}

pub(super) fn space_icon_svg(key: &str) -> Option<&'static [u8]> {
    SPACE_ICONS.iter().find(|d| d.key == key).map(|d| d.svg)
}

fn infer_space_icon_key(name: &str) -> &'static str {
    let low = name.to_ascii_lowercase();
    if low.contains("trabaj") || low.contains("work") || low.contains("oficin") || low.contains("client") || low.contains("empres") {
        "work"
    } else if low.contains("estudi") || low.contains("study") || low.contains("uni") || low.contains("clase") || low.contains("curso") {
        "study"
    } else if low.contains("cod") || low.contains("cód") || low.contains("dev") || low.contains("prog") {
        "code"
    } else if low.contains("person") || low.contains("casa") || low.contains("home") {
        "personal"
    } else if low.contains("creativ") || low.contains("diseñ") || low.contains("design") || low.contains("art") {
        "creative"
    } else if low.contains("invest") || low.contains("research") || low.contains("lab") {
        "research"
    } else if low.contains("finan") || low.contains("diner") || low.contains("money") {
        "finance"
    } else if low.contains("jueg") || low.contains("game") || low.contains("roblox") || low.contains("unity") {
        "games"
    } else if low.contains("músic") || low.contains("music") || low.contains("audio") {
        "music"
    } else if low.contains("nota") || low.contains("note") || low.contains("doc") {
        "notes"
    } else if low.contains("proyect") || low.contains("project") {
        "rocket"
    } else {
        "general"
    }
}

pub(super) fn resolved_space_icon_key<'a>(icon: &'a str, name: &str, mode: Option<SpaceMode>) -> Option<&'a str> {
    let trimmed = icon.trim();
    if trimmed.is_empty() || trimmed == "◈" {
        if let Some(m) = mode {
            let inferred = infer_space_icon_key(name);
            if inferred == "general" {
                return Some(default_icon_key_for_mode(m));
            }
            return Some(inferred);
        }
        Some(infer_space_icon_key(name))
    } else if trimmed == ":general" && mode == Some(SpaceMode::Programming)
        && (name.trim().eq_ignore_ascii_case("General")
            || name.trim().eq_ignore_ascii_case("Code")
            || name.trim().eq_ignore_ascii_case("Código")
            || name.trim().eq_ignore_ascii_case("Codigo"))
    {
        Some("code")
    } else {
        trimmed.strip_prefix(':')
    }
}

pub(super) fn space_mark(
    value: &str,
    name: &str,
    mode: Option<SpaceMode>,
    size: f32,
    color: gpui::Hsla,
) -> gpui::AnyElement {
    if let Some(key) = resolved_space_icon_key(value, name, mode) {
        if let Some(svg) = space_icon_svg(key) {
            return Icon::empty()
                .data(svg)
                .size(ui_px(size))
                .text_color(color)
                .into_any_element();
        }
        if let Some(glyph) = project_glyph(key) {
            return Icon::new(glyph)
                .size(ui_px(size))
                .text_color(color)
                .into_any_element();
        }
    }
    div()
        .max_w(ui_px(28.))
        .truncate()
        .text_xs()
        .text_color(color)
        .child(value.to_owned())
        .into_any_element()
}

pub(in crate::app) fn space_shortcut_label(index: usize) -> Option<String> {
    if index >= 9 {
        return None;
    }
    if cfg!(target_os = "macos") {
        Some(format!("⌥{}", index + 1))
    } else {
        Some(format!("Alt+{}", index + 1))
    }
}
