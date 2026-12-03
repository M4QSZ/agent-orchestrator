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
    let cli_skill = expand_named_skill("cli-anything", &root).unwrap();
    assert!(cli_skill.contains("cli-anything-hub"));
    let mcp_skill = expand_named_skill("mcp-builder", &root).unwrap();
    assert!(mcp_skill.contains("cockpit_add_connection"));
    let slash_expanded = expand_skills_in_prompt("usa /cli-anything para obs", &root);
    assert!(slash_expanded.contains("CLI-Anything"));
    let _ = std::fs::remove_dir_all(&root);
}
