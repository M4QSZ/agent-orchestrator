//! Pruebas unitarias para descubrimiento de skills, expansión de prompts y reglas por glob.

use super::*;

#[test]
fn scoped_rules_match_globs_and_always_apply_only() {
    let root = std::env::temp_dir().join(format!("ruletest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let rules_dir = root.join(".cockpit").join("rules");
    std::fs::create_dir_all(&rules_dir).unwrap();
    std::fs::write(
        rules_dir.join("rust.md"),
        "---\nglobs: [\"**/*.rs\"]\n---\nUsa creation_flags(0x0800_0000) en Windows.",
    )
    .unwrap();
    std::fs::write(
        rules_dir.join("roblox.md"),
        "---\nglobs: [\"**/*.luau\"]\n---\nNo abrir Roblox Studio.",
    )
    .unwrap();
    std::fs::write(
        rules_dir.join("global.md"),
        "---\nalwaysApply: true\n---\nResponde conciso.",
    )
    .unwrap();

    let rust_out = collect_scoped_rules(&root, "Arregla crates/runtime/src/router.rs", &[]);
    assert!(rust_out.contains("0x0800_0000"), "rust_out={rust_out}");
    assert!(rust_out.contains("Responde conciso"), "rust_out={rust_out}");
    assert!(
        !rust_out.contains("Roblox Studio"),
        "luau rule should not match rust prompt"
    );

    let luau_out = collect_scoped_rules(&root, "Edita script", &["src/server/init.luau"]);
    assert!(luau_out.contains("Roblox Studio"));
    assert!(!luau_out.contains("0x0800_0000"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn parses_frontmatter_and_expands_skill() {
    let root = std::env::temp_dir().join(format!("skilltest-{}", std::process::id()));
    let skill = root.join(".claude").join("skills").join("demo-skill");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        "---\nname: demo-skill\ndescription: \"Does demo things\"\n---\nBody here",
    )
    .unwrap();
    let found = discover_skills(&root);
    let s = found.iter().find(|s| s.name == "demo-skill").unwrap();
    assert_eq!(s.description, "Does demo things");
    let expanded = expand_skills_in_prompt("run /demo-skill now", &root);
    assert!(expanded.contains("Body here"));
    assert!(
        !expanded.lines().next().unwrap_or("").contains("/demo-skill"),
        "prompt line should rewrite /demo-skill: {expanded}"
    );
    assert!(expanded.contains("(skill: demo-skill)"));
    let multiline = expand_skills_in_prompt(
        "/demo-skill  \n    literal\n```\n/demo-skill\n```\n/demo-skill",
        &root,
    );
    assert!(multiline.starts_with(
        "(skill: demo-skill)  \n    literal\n```\n/demo-skill\n```\n(skill: demo-skill)",
    ));
    assert_eq!(multiline.matches("### Skill: demo-skill").count(), 1);
    let named = expand_named_skill("demo-skill", &root).unwrap();
    assert!(named.contains("Body here"));
    assert!(named.starts_with("### Active Skill: demo-skill "));
    assert!(!named.contains(" /demo-skill"));
    let untouched = expand_skills_in_prompt("run /nope now", &root);
    assert_eq!(untouched, "run /nope now");

    assert!(found.iter().any(|s| s.name == "cli-anything"));
    assert!(found.iter().any(|s| s.name == "mcp-builder"));
    assert!(found.iter().any(|s| s.name == "blender-3d"));
    assert!(found.iter().any(|s| s.name == "roblox-studio"));
    let cli_skill = expand_named_skill("cli-anything", &root).unwrap();
    assert!(cli_skill.contains("cli-anything-hub"));
    let mcp_skill = expand_named_skill("mcp-builder", &root).unwrap();
    assert!(mcp_skill.contains("cockpit_add_connection"));
    let blender_skill = expand_named_skill("blender", &root).unwrap();
    assert!(blender_skill.contains("cockpit_blender_audit"));
    let roblox_skill = expand_named_skill("roblox", &root).unwrap();
    assert!(roblox_skill.contains("cockpit_roblox_audit"));
    let slash_expanded = expand_skills_in_prompt("usa /cli-anything para obs", &root);
    assert!(slash_expanded.contains("CLI-Anything"));
    let blender_slash = expand_skills_in_prompt("usa /blender-3d para una silla", &root);
    assert!(blender_slash.contains("Blender 3D Studio"));
    let roblox_slash = expand_skills_in_prompt("usa /roblox-studio para auditar UI", &root);
    assert!(roblox_slash.contains("Roblox Studio Pro"));
    for (name, alias, needle) in [
        ("systematic-debugging", "debug", "cockpit_debug_probes"),
        ("frontend-design", "frontend", "chrome-devtools"),
        ("office-docs", "xlsx", "cockpit_doc"),
        ("security-audit", "security", "cockpit_security_scan"),
        ("find-skills", "skills", "cockpit_save_skill"),
        ("verification-before-completion", "verify", "exit code"),
        ("agent-browser", "browser", "127.0.0.1:9222"),
        ("humanizer", "humanize", "AI Slop"),
        ("grill-me", "grill", "3 a 5 preguntas"),
        ("skill-creator", "create-skill", "Progressive disclosure"),
        ("qa", "e2e", "127.0.0.1:9222"),
        ("ship", "release", "cockpit_diff_radar"),
        ("careful", "safe-ops", "DROP TABLE"),
        ("using-git-worktrees", "worktree", "cockpit.json"),
        ("last30days", "reciente", "últimos 30 días"),
        ("roblox-ui", "hud", "IgnoreGuiInset"),
        ("roblox-backend", "profilestore", "ProcessReceipt"),
        ("blender-pbr-export", "blender-bake", "SurfaceAppearance"),
        ("roblox-level-design", "level-design", "GetPartBoundsInBox"),
        ("video-studio", "video-edit", "cut_list.json"),
        ("evolve-lab", "math-lab", "novelty_radar"),
    ] {
        assert!(found.iter().any(|s| s.name == name), "missing skill {name}");
        let body = expand_named_skill(alias, &root).unwrap();
        assert!(body.contains(needle), "{name} missing {needle}");
    }

    // Auto-activación `$0` por tema + deduplicación en sesión `--resume`.
    let auto_blender = expand_skills_in_prompt_scoped(
        "Necesito modelar una silla en Blender con textura madera",
        &root,
        Some("session-auto-test"),
    );
    assert!(auto_blender.contains("### Skill: blender-3d (Cockpit auto-skill)"));
    let auto_blender_again = expand_skills_in_prompt_scoped(
        "Ahora hazle bevel en Blender",
        &root,
        Some("session-auto-test"),
    );
    assert!(
        !auto_blender_again.contains("### Skill: blender-3d"),
        "auto-skill should deduplicate within same session: {auto_blender_again}"
    );
    let auto_browser = expand_skills_in_prompt(
        "Abre el navegador Chrome y revisa esa pestaña",
        &root,
    );
    assert!(auto_browser.contains("### Skill: agent-browser (Cockpit auto-skill)"));
    assert!(auto_browser.contains("Chrome principal abierto"));

    // Auto-activación de `asset-art-director` junto con Blender/Roblox.
    let auto_art = expand_skills_in_prompt(
        "Busca y elige props 3D de calidad para decorar el edificio en Blender y Roblox",
        &root,
    );
    assert!(
        auto_art.contains("### Skill: asset-art-director (Cockpit auto-skill)"),
        "expected asset-art-director auto-activation: {auto_art}"
    );
    assert!(auto_art.contains("NO mezclar estilos"));

    // Auto-activación de skill custom en `.cockpit/skills/` vía `triggers: [...]`.
    let custom_dir = root.join(".cockpit").join("skills").join("mi-estilo");
    std::fs::create_dir_all(&custom_dir).unwrap();
    std::fs::write(
        custom_dir.join("SKILL.md"),
        "---\nname: mi-estilo\ndescription: \"Guía visual propia\"\ntriggers: [neon cyberpunk, paleta oscura]\n---\nUsa siempre contraste alto y acentos cian.",
    )
    .unwrap();
    let auto_custom = expand_skills_in_prompt_scoped(
        "Aplica la paleta oscura al lobby principal",
        &root,
        Some("session-custom-trig"),
    );
    assert!(
        auto_custom.contains("### Skill: mi-estilo (auto-activated"),
        "expected custom trigger skill activation: {auto_custom}"
    );
    assert!(auto_custom.contains("acentos cian"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn team_and_noncode_builtins_are_cross_platform_and_support_pin_mute_tier3() {
    let root = std::env::temp_dir().join(format!("skill2026-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let found = discover_skills(&root);

    // 1) Todas las skills de equipo (incl. catch-up / chat-up) y multi-dominio están integradas.
    for (name, alias, expected_cat, needle) in [
        ("catch-up", "chat-up", "Equipo", "Dónde nos quedamos"),
        ("full-send", "fullsend", "Equipo", "gh pr create"),
        ("full-stop", "fullstop", "Equipo", "NUNCA ejecutes `gh pr merge`"),
        ("council", "consejo", "Equipo", "cockpit_delegate_agent"),
        ("sol-loop", "solloop", "Equipo", "cockpit_delegate_agent"),
        ("takeover", "relevo", "Equipo", "Co-Authored-By"),
        ("babysit-pr", "babysit", "Equipo", "cockpit_timer"),
        ("file-pr", "abrir-pr", "Equipo", "gh pr create"),
        ("leaving-pr-comments", "pr-comment", "Equipo", "responding on behalf of"),
        ("modernize", "modernizar-pr", "Equipo", "--force-with-lease"),
        ("daily-brief", "mi-dia", "Personal", "Top 3 prioridades"),
        ("sales-crm-outreach", "ventas", "Negocio", "borradores"),
        ("finance-sheets", "finanzas", "Negocio", "=SUM"),
        ("meeting-notes", "acta", "Personal", "Decisiones cerradas"),
        ("content-studio", "guion", "Creativo", "3 variantes de hook"),
        ("study-tutor", "flashcards", "Personal", "Feynman"),
        ("decision-matrix", "decidir", "Negocio", "irreversible"),
        ("contract-review", "contrato", "Negocio", "Propiedad intelectual"),
        ("pitch-deck", "slides", "Negocio", "1-idea-por-diapositiva"),
        ("video-studio", "video-keyframes", "Creativo", "cockpit_media_studio"),
    ] {
        let info = found
            .iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("missing builtin skill {name}"));
        assert_eq!(info.category, expected_cat, "wrong category for {name}");
        let body = expand_named_skill(alias, &root)
            .unwrap_or_else(|| panic!("alias {alias} did not resolve {name}"));
        assert!(body.contains(needle), "{name} missing `{needle}`");
    }

    // 2) Cero rutas hardcodeadas de usuario/SO en skills integradas (100% Win/Mac/Linux).
    for info in found.iter().filter(|s| s.source == "Cockpit") {
        let body = expand_named_skill(&info.name, &root).unwrap();
        assert!(
            !body.contains("C:\\Users\\") && !body.contains("/Users/") && !body.contains("AppData\\Local"),
            "builtin skill {} has OS/user-specific path!",
            info.name
        );
    }

    // 3) Auto-detección natural (`chat up`, `full send`, `flujo de caja`) + slash alias (`/chat-up`).
    let catchup = expand_skills_in_prompt("hazme un chat up del proyecto porfa", &root);
    assert!(catchup.contains("### Skill: catch-up"));
    let slash_alias = expand_skills_in_prompt("usa /chat-up ahora", &root);
    assert!(slash_alias.contains("(skill: catch-up)"));
    assert!(slash_alias.contains("### Skill: catch-up"));
    let fin = expand_skills_in_prompt("arma el flujo de caja trimestral en excel", &root);
    assert!(fin.contains("### Skill: finance-sheets"));

    // 4) Pinned skills deduplican por epoch + muted_skills bloquea auto-activación.
    let pins = vec!["catch-up".to_string()];
    let muted = vec!["finance-sheets".to_string()];
    let t1 = expand_skills_with_options(
        "revisa el flujo de caja hoy",
        &root,
        SkillExpandOptions {
            dedup_scope: Some("thread-1:2:0"),
            pinned_skills: &pins,
            muted_skills: &muted,
        },
    );
    assert!(t1.prompt.contains("### Skill: catch-up (pinned"));
    assert!(!t1.prompt.contains("### Skill: finance-sheets"), "muted skill must not auto-activate");
    assert!(t1.activated.contains(&"catch-up".to_string()));

    let t2 = expand_skills_with_options(
        "sigue con lo siguiente",
        &root,
        SkillExpandOptions {
            dedup_scope: Some("thread-1:2:0"),
            pinned_skills: &pins,
            muted_skills: &muted,
        },
    );
    assert!(
        !t2.prompt.contains("### Skill: catch-up"),
        "pinned skill must deduplicate on Turn 2 of same epoch: {}",
        t2.prompt
    );

    // 5) Progressive Disclosure Tier-1 catalog + Tier-3 resources hint.
    let tier1 = skills_tier1_catalog(&root, &muted);
    assert!(tier1.contains("Equipo:") && tier1.contains("catch-up"));
    assert!(tier1.contains("Negocio:") && !tier1.contains("finance-sheets"));

    let t3_dir = root.join(".cockpit").join("skills").join("t3-demo");
    std::fs::create_dir_all(t3_dir.join("scripts")).unwrap();
    std::fs::create_dir_all(t3_dir.join("references")).unwrap();
    std::fs::write(
        t3_dir.join("SKILL.md"),
        "---\nname: t3-demo\ncategory: Negocio\ndescription: \"Skill con recursos\"\n---\nBody T3.",
    )
    .unwrap();
    std::fs::write(t3_dir.join("scripts").join("run.py"), "print(1)\n").unwrap();
    std::fs::write(t3_dir.join("references").join("spec.md"), "# Spec\n").unwrap();
    let t3_body = expand_named_skill("t3-demo", &root).unwrap();
    assert!(t3_body.contains("scripts/run.py") && t3_body.contains("references/spec.md"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn skills_work_across_all_engines_discovery_prompt_and_sync() {
    use orchestrator_core::AgentKind;

    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");

    // 1) Project-level skills in .codex, .gemini, and .opencode are discovered alongside .claude/.cockpit.
    for (rel, name) in [
        (".codex/skills/codex-only", "codex-only"),
        (".gemini/skills/agy-only", "agy-only"),
        (".opencode/skills/oc-only", "oc-only"),
    ] {
        let dir = proj.join(rel);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: \"Test {name}\"\n---\nBody for {name}."),
        )
        .unwrap();
    }
    let found = discover_skills(&proj);
    for expected in ["codex-only", "agy-only", "oc-only"] {
        assert!(
            found.iter().any(|s| s.name == expected),
            "expected project skill `{expected}` to be discovered"
        );
    }

    // 2) Engine-aware Tier-1 prompt hint adapts to Code Mode vs direct tools.
    let agy_cm = skills_tier1_prompt_hint(AgentKind::Antigravity, &proj, &[], true).unwrap();
    assert!(agy_cm.contains("call_mcp_tool(ServerName:\"cockpit\", ToolName:\"cockpit_execute\""));
    assert!(agy_cm.contains("cockpit_use_skill"));

    let codex_cm = skills_tier1_prompt_hint(AgentKind::CodexCli, &proj, &[], true).unwrap();
    assert!(codex_cm.contains("cockpit_execute(tool:\"cockpit_use_skill\""));
    assert!(!codex_cm.contains("call_mcp_tool("));

    let oc_full = skills_tier1_prompt_hint(AgentKind::OpenCode, &proj, &[], false).unwrap();
    assert!(oc_full.contains("`cockpit_use_skill(name)`"));

    // 3) Cross-engine directory sync mirrors non-hidden skills and skips hidden/.system/synced dirs.
    let claude_root = tmp.path().join("claude_skills");
    let codex_root = tmp.path().join("codex_skills");
    let agy_root = tmp.path().join("agy_skills");
    let oc_root = tmp.path().join("oc_skills");
    std::fs::create_dir_all(claude_root.join("my-shared")).unwrap();
    std::fs::write(
        claude_root.join("my-shared").join("SKILL.md"),
        "---\nname: my-shared\ndescription: \"Shared\"\n---\nShared body.",
    )
    .unwrap();
    std::fs::create_dir_all(claude_root.join(".trash").join("ignored")).unwrap();
    std::fs::write(
        claude_root.join(".trash").join("ignored").join("SKILL.md"),
        "ignored",
    )
    .unwrap();
    std::fs::create_dir_all(codex_root.join("codex-native")).unwrap();
    std::fs::write(
        codex_root.join("codex-native").join("SKILL.md"),
        "---\nname: codex-native\ndescription: \"Codex\"\n---\nCodex body.",
    )
    .unwrap();

    let roots = vec![
        claude_root.clone(),
        codex_root.clone(),
        agy_root.clone(),
        oc_root.clone(),
    ];
    let copied = super::manage::sync_user_skills_across_roots(&roots);
    assert!(copied >= 6, "expected skills mirrored across all 4 roots, got {copied}");
    for r in &roots {
        assert!(r.join("my-shared").join("SKILL.md").is_file());
        assert!(r.join("codex-native").join("SKILL.md").is_file());
        assert!(!r.join(".trash").exists() || r == &claude_root);
    }
}
