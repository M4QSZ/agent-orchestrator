use super::*;

fn sample_index() -> WorkspaceEntityIndex {
    WorkspaceEntityIndex {
        entities: vec![
            MentionEntity {
                kind: EntityKind::Repo,
                id: "orchestrator-runtime".into(),
                label: "orchestrator-runtime".into(),
                detail: "crate · crates/runtime".into(),
                path_or_ref: "crates/runtime".into(),
                aliases: vec!["runtime".into()],
                boost: 16,
            },
            MentionEntity {
                kind: EntityKind::Project,
                id: "inertia-engine".into(),
                label: "inertia-engine".into(),
                detail: "D:/dev/inertia-engine".into(),
                path_or_ref: "D:/dev/inertia-engine".into(),
                aliases: vec!["inertia".into()],
                boost: 22,
            },
            MentionEntity {
                kind: EntityKind::Skill,
                id: "caveman".into(),
                label: "caveman".into(),
                detail: "Terse caveman voice".into(),
                path_or_ref: "caveman".into(),
                aliases: vec!["brief".into()],
                boost: 20,
            },
            MentionEntity {
                kind: EntityKind::Branch,
                id: "feat/predictive-entities".into(),
                label: "feat/predictive-entities".into(),
                detail: "git branch".into(),
                path_or_ref: "feat/predictive-entities".into(),
                aliases: vec!["predictive".into()],
                boost: 18,
            },
            MentionEntity {
                kind: EntityKind::Branch,
                id: "main".into(),
                label: "main".into(),
                detail: "git branch".into(),
                path_or_ref: "main".into(),
                aliases: vec![],
                boost: 10,
            },
            MentionEntity {
                kind: EntityKind::Bridge,
                id: "roblox-studio".into(),
                label: "Roblox Studio".into(),
                detail: "MCP bridge".into(),
                path_or_ref: "roblox-studio".into(),
                aliases: vec!["roblox".into()],
                boost: 19,
            },
            MentionEntity {
                kind: EntityKind::Model,
                id: "claude-sonnet-5-5".into(),
                label: "Claude Sonnet 5.5".into(),
                detail: "Anthropic".into(),
                path_or_ref: "claude-sonnet-5-5".into(),
                aliases: vec!["sonnet".into()],
                boost: 15,
            },
            MentionEntity {
                kind: EntityKind::Preset,
                id: "canva-studio".into(),
                label: "Canva Studio".into(),
                detail: "Preset".into(),
                path_or_ref: "canva-studio".into(),
                aliases: vec!["canva".into()],
                boost: 12,
            },
            MentionEntity {
                kind: EntityKind::Thread,
                id: "thr-42".into(),
                label: "Refactor compositor".into(),
                detail: "hilo reciente".into(),
                path_or_ref: "thr-42".into(),
                aliases: vec![],
                boost: 10,
            },
            MentionEntity {
                kind: EntityKind::Peer,
                id: "workstation-rtx".into(),
                label: "Workstation RTX".into(),
                detail: "LAN peer".into(),
                path_or_ref: "workstation-rtx".into(),
                aliases: vec!["rtx".into()],
                boost: 14,
            },
            MentionEntity {
                kind: EntityKind::Symbol,
                id: "render_composer_card".into(),
                label: "render_composer_card".into(),
                detail: "crates/ui/src/app/composer.rs".into(),
                path_or_ref: "crates/ui/src/app/composer.rs#render_composer_card".into(),
                aliases: vec![],
                boost: 14,
            },
        ],
        repo_commands: vec!["cargo test -p orchestrator-runtime".into()],
        ..Default::default()
    }
}

#[test]
fn entity_kind_tags_and_insert_tokens_match_spec() {
    assert_eq!(EntityKind::Repo.prefix_tag(), "repo");
    assert_eq!(EntityKind::Project.prefix_tag(), "proj");
    assert_eq!(EntityKind::Skill.prefix_tag(), "skill");
    assert_eq!(EntityKind::Branch.prefix_tag(), "branch");
    assert_eq!(EntityKind::Bridge.prefix_tag(), "mcp");
    assert_eq!(EntityKind::Model.prefix_tag(), "model");
    assert_eq!(EntityKind::Preset.prefix_tag(), "preset");
    assert_eq!(EntityKind::Thread.prefix_tag(), "chat");
    assert_eq!(EntityKind::Peer.prefix_tag(), "peer");
    assert_eq!(EntityKind::Symbol.prefix_tag(), "sym");
    assert_eq!(EntityKind::Directory.prefix_tag(), "dir");
    assert_eq!(EntityKind::Command.prefix_tag(), "cmd");

    assert_eq!(EntityKind::Repo.at_insert_token("runtime"), "@repo:runtime");
    assert_eq!(EntityKind::Skill.at_insert_token("caveman"), "@skill:caveman");
    assert_eq!(EntityKind::Branch.at_insert_token("main"), "@branch:main");
    assert_eq!(EntityKind::Bridge.at_insert_token("roblox"), "@mcp:roblox");
    assert_eq!(EntityKind::Thread.at_insert_token("thr-1"), "@chat:thr-1");
    assert_eq!(EntityKind::Model.at_insert_token("gpt-6"), "@model:gpt-6");
    assert_eq!(EntityKind::Preset.at_insert_token("canva"), "@preset:canva");
    assert_eq!(EntityKind::Peer.at_insert_token("pc-2"), "@peer:pc-2");
    assert_eq!(EntityKind::Symbol.at_insert_token("foo_bar"), "@#foo_bar");
    assert_eq!(EntityKind::Directory.at_insert_token("crates/ui"), "@crates/ui");
}

#[test]
fn inline_entity_suggests_on_cues_partials_and_freeform() {
    let idx = sample_index();

    // Cue + space
    let (_, proj) = idx
        .suggest_inline_entity("en el proyecto ", "en el proyecto", "", true)
        .expect("project cue");
    assert_eq!(proj, "inertia-engine");

    let (_, skill) = idx
        .suggest_inline_entity("usa la skill ", "usa la skill", "", true)
        .expect("skill cue");
    assert_eq!(skill, "caveman");

    let (_, branch) = idx
        .suggest_inline_entity("en la rama ", "en la rama", "", true)
        .expect("branch cue");
    assert_eq!(branch, "feat/predictive-entities");

    let (_, bridge) = idx
        .suggest_inline_entity("activa el mcp ", "activa el mcp", "", true)
        .expect("mcp cue");
    assert_eq!(bridge, "roblox-studio");

    let (_, model) = idx
        .suggest_inline_entity("delega al modelo ", "delega al modelo", "", true)
        .expect("model cue");
    assert_eq!(model, "claude-sonnet-5-5");

    // Partial after cue (Repo/Project interchangeable)
    let (_, crate_sfx) = idx
        .suggest_inline_entity("en el proyecto orch", "en el proyecto orch", "orch", false)
        .expect("interchangeable repo/project partial");
    assert_eq!(crate_sfx, "estrator-runtime");

    let (_, branch_sfx) = idx
        .suggest_inline_entity("checkout ma", "checkout ma", "ma", false)
        .expect("branch partial");
    assert_eq!(branch_sfx, "in");

    // Free-form distinctive entity completion without cue
    let (_, sym_sfx) = idx
        .suggest_inline_entity("revisa render_comp", "revisa render_comp", "render_comp", false)
        .expect("freeform symbol");
    assert_eq!(sym_sfx, "oser_card");

    let (_, skill_sfx) = idx
        .suggest_inline_entity("modo cave", "modo cave", "cave", false)
        .expect("freeform skill");
    assert_eq!(skill_sfx, "man");

    // Never repeats an entity already present in draft
    assert!(
        idx.suggest_inline_entity(
            "usa la skill caveman y otra skill ",
            "usa la skill caveman y otra skill",
            "",
            true
        )
        .is_none()
    );
}

#[test]
fn search_at_entities_supports_prefixed_and_unprefixed_queries() {
    let idx = sample_index();

    let repos = idx.search_at_entities("repo:run", 5);
    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].1.id, "orchestrator-runtime");

    let skills = idx.search_at_entities("skill:cav", 5);
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].1.id, "caveman");

    let branches = idx.search_at_entities("rama:main", 5);
    assert_eq!(branches.len(), 1);
    assert_eq!(branches[0].1.id, "main");

    let bridges = idx.search_at_entities("mcp:rob", 5);
    assert_eq!(bridges.len(), 1);
    assert_eq!(bridges[0].1.id, "roblox-studio");

    let syms = idx.search_at_entities("#render_comp", 5);
    assert_eq!(syms.len(), 1);
    assert_eq!(syms[0].1.id, "render_composer_card");

    // Unprefixed direct queries across high-level entity kinds
    let direct = idx.search_at_entities("inertia", 5);
    assert_eq!(direct.first().map(|(_, e)| e.id.as_str()), Some("inertia-engine"));

    let direct_mcp = idx.search_at_entities("roblox", 5);
    assert_eq!(direct_mcp.first().map(|(_, e)| e.id.as_str()), Some("roblox-studio"));
}

#[test]
fn detects_repo_commands_workspace_crates_and_recent_symbols_from_disk() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();

    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/*\"]\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("crates/alpha/src")).unwrap();
    std::fs::write(
        root.join("crates/alpha/Cargo.toml"),
        "[package]\nname = \"alpha-core\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("crates/alpha/src/lib.rs"),
        "pub struct AlphaEngine {\n    pub score: i32,\n}\n\npub fn compute_alpha_score(x: i32) -> i32 {\n    x + 1\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("package.json"),
        r#"{"scripts":{"test":"vitest","build":"vite build"},"workspaces":["packages/*"]}"#,
    )
    .unwrap();
    std::fs::create_dir_all(root.join("packages/web")).unwrap();
    std::fs::write(
        root.join("packages/web/package.json"),
        r#"{"name":"@app/web"}"#,
    )
    .unwrap();
    std::fs::write(root.join("Makefile"), ".PHONY: lint\nlint:\n\techo ok\n").unwrap();

    let cmds = WorkspaceEntityIndex::detect_repo_commands(root);
    assert!(cmds.iter().any(|c| c == "npm run test"));
    assert!(cmds.iter().any(|c| c == "npm run build"));
    assert!(cmds.iter().any(|c| c == "cargo test -p alpha-core"));
    assert!(cmds.iter().any(|c| c == "cargo check -p alpha-core"));
    assert!(cmds.iter().any(|c| c == "make lint"));

    let crates = WorkspaceEntityIndex::detect_workspace_crates(root);
    assert!(crates.iter().any(|e| e.kind == EntityKind::Repo && e.id == "alpha-core"));
    assert!(crates.iter().any(|e| e.id == "@app/web"));

    let syms = WorkspaceEntityIndex::extract_recent_symbols(
        root,
        &["crates/alpha/src/lib.rs".to_string()],
        4,
    );
    assert!(
        syms.iter()
            .any(|s| s.kind == EntityKind::Symbol && s.id == "compute_alpha_score")
    );
    assert!(
        syms.iter()
            .any(|s| s.path_or_ref == "crates/alpha/src/lib.rs#compute_alpha_score")
    );
}

#[test]
fn inline_cli_commands_and_pre_normalized_workspace_files() {
    let idx = WorkspaceEntityIndex {
        entities: vec![
            MentionEntity {
                kind: EntityKind::Command,
                id: "cargo test -p orchestrator-runtime".into(),
                label: "cargo test -p orchestrator-runtime".into(),
                detail: "repo command".into(),
                path_or_ref: "cargo test -p orchestrator-runtime".into(),
                aliases: vec![],
                boost: 30,
            },
            MentionEntity {
                kind: EntityKind::Command,
                id: "git status".into(),
                label: "git status".into(),
                detail: "cli".into(),
                path_or_ref: "git status".into(),
                aliases: vec![],
                boost: 18,
            },
        ],
        repo_commands: vec!["cargo test -p orchestrator-runtime".into()],
        preset_ids: vec!["audit-free".into()],
        workspace_files: vec![
            WorkspaceFileEntry::from_rel_path("crates\\ui\\src\\app\\thread_manage\\pipeline.rs").unwrap(),
            WorkspaceFileEntry::from_rel_path("crates/ui/src/app/composer.rs").unwrap(),
        ],
    };

    assert_eq!(
        idx.suggest_inline_entity("corre ", "corre", "", true).map(|(_, s)| s).as_deref(),
        Some("cargo test -p orchestrator-runtime")
    );
    assert_eq!(
        idx.suggest_inline_entity("cargo te", "cargo te", "te", false).map(|(_, s)| s).as_deref(),
        Some("st -p orchestrator-runtime")
    );
    assert_eq!(
        idx.suggest_inline_entity("run git st", "run git st", "st", false).map(|(_, s)| s).as_deref(),
        Some("atus")
    );
    assert_eq!(
        idx.match_workspace_files("thread_manage/pip", 8),
        vec!["crates/ui/src/app/thread_manage/pipeline.rs".to_string()]
    );
}
