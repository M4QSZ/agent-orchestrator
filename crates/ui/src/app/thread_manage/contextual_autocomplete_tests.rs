// cockpit-size: Las pruebas comparan sugerencias bajo distintas variantes del mismo contexto de conversación y proyecto.
use super::*;

#[test]
fn suggests_direct_reply_to_assistant_question_without_repeating_user_history() {
    let mut prior = HashSet::new();
    prior.insert("si, hazlo por favor".to_string());
    let ctx = ContextualAutocompleteInput {
        trimmed: "si",
        prefer_spanish: true,
        has_ai_turn: true,
        last_ai_markdown: "Cambios listos.\n¿Quieres que suba estos cambios al PR?",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("Cockpit"),
        prior_user_folded: &prior,
    };
    let got = build_contextual_ghost_suggestion(&ctx).expect("should suggest contextual reply");
    assert!(
        got.contains("suba estos cambios al PR"),
        "expected contextual PR reply, got: {got}"
    );
}

#[test]
fn suggests_modified_file_followup_and_never_echoes_prior_user_prompt() {
    let mut prior = HashSet::new();
    prior.insert("revisa los cambios en sidebar.rs".to_string());
    let mods = vec!["crates/ui/src/app/sidebar.rs".to_string()];
    let ctx = ContextualAutocompleteInput {
        trimmed: "revisa",
        prefer_spanish: true,
        has_ai_turn: true,
        last_ai_markdown: "Actualicé `sidebar.rs` con tarjeta flotante.",
        has_error: false,
        next_plan_step: None,
        modified_files: &mods,
        analyzed_files: &[],
        project_label: Some("Cockpit"),
        prior_user_folded: &prior,
    };
    // Exact previously-sent prompt must be excluded.
    assert_ne!(
        build_contextual_ghost_suggestion(&ctx).as_deref(),
        Some(" los cambios en sidebar.rs")
    );

    let ctx_fresh = ContextualAutocompleteInput {
        trimmed: "ajus",
        prior_user_folded: &HashSet::new(),
        ..ctx
    };
    assert_eq!(
        build_contextual_ghost_suggestion(&ctx_fresh).as_deref(),
        Some("ta sidebar.rs para que ")
    );
}

#[test]
fn suggests_error_fix_and_backtick_tokens() {
    let ctx = ContextualAutocompleteInput {
        trimmed: "corr",
        prefer_spanish: true,
        has_ai_turn: true,
        last_ai_markdown: "Falló `render_right_panel` al compilar.",
        has_error: true,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: None,
        prior_user_folded: &HashSet::new(),
    };
    assert_eq!(
        build_contextual_ghost_suggestion(&ctx).as_deref(),
        Some("ige este error y vuelve a verificar")
    );
    let tokens = extract_backtick_tokens(ctx.last_ai_markdown);
    assert!(tokens.contains(&"render_right_panel".to_string()));
}

#[test]
fn suggests_numbered_options_from_assistant_reply() {
    let ctx = ContextualAutocompleteInput {
        trimmed: "opc",
        prefer_spanish: true,
        has_ai_turn: true,
        last_ai_markdown: "¿Cuál prefieres?\n1. Flotar con margen\n2. Overlay encima",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: None,
        prior_user_folded: &HashSet::new(),
    };
    assert_eq!(
        build_contextual_ghost_suggestion(&ctx).as_deref(),
        Some("ión 1: Flotar con margen")
    );
}

#[test]
fn pipeline_prioritizes_prefix_then_files_then_similar_then_markov_then_contextual() {
    let now = 1_800_000_000u64;
    let mut usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
    for _ in 0..3 {
        usage.record_phrase_at("revisa los errores y corre los tests", "/proj/app", now - 20);
    }
    for _ in 0..2 {
        usage.record_phrase_at("compila el proyecto en release ahora", "/proj/app", now - 10);
    }

    let ws_files = vec![
        "crates/ui/src/app/sidebar.rs".to_string(),
        "crates/ui/src/app/autocomplete.rs".to_string(),
    ];
    let empty_prior = HashSet::new();

    // (a) Exact / accent-folded prefix match from AutocompleteUsage
    let ctx_a = ContextualAutocompleteInput {
        trimmed: "revisa los",
        prefer_spanish: true,
        has_ai_turn: false,
        last_ai_markdown: "",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("app"),
        prior_user_folded: &empty_prior,
    };
    let got_a = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "revisa los",
        trimmed: "revisa los",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &ws_files,
        contextual: &ctx_a,
        turn_index: None,
        entity_index: None,
    });
    assert_eq!(got_a.as_deref(), Some(" errores y corre los tests"));

    // (b) Contextual workspace file completion after cue word ("edita " + 2 chars)
    let ctx_b = ContextualAutocompleteInput {
        trimmed: "edita au",
        ..ctx_a
    };
    let got_b = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "edita au",
        trimmed: "edita au",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &ws_files,
        contextual: &ctx_b,
        turn_index: None,
        entity_index: None,
    });
    assert_eq!(got_b.as_deref(), Some("tocomplete.rs"));

    // (c) Similar-prompt continuation (skipped word "los")
    let ctx_c = ContextualAutocompleteInput {
        trimmed: "revisa errores",
        ..ctx_a
    };
    let got_c = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "revisa errores",
        trimmed: "revisa errores",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &ws_files,
        contextual: &ctx_c,
        turn_index: None,
        entity_index: None,
    });
    assert_eq!(got_c.as_deref(), Some(" y corre los tests"));

    // (d) Learned personal Markov next-word prediction after trailing space
    let ctx_d = ContextualAutocompleteInput {
        trimmed: "por favor compila ",
        ..ctx_a
    };
    let got_d = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "por favor compila ",
        trimmed: "por favor compila ",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &ws_files,
        contextual: &ctx_d,
        turn_index: None,
        entity_index: None,
    });
    assert_eq!(got_d.as_deref(), Some("el proyecto en release ahora"));

    // (e) Context-aware next-action prediction from build/test errors & proposed plans
    let ctx_err = ContextualAutocompleteInput {
        trimmed: "arr",
        prefer_spanish: true,
        has_ai_turn: true,
        last_ai_markdown: "cargo test terminó con test result: FAILED (2 errors).",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("app"),
        prior_user_folded: &empty_prior,
    };
    let got_err = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "arr",
        trimmed: "arr",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &ws_files,
        contextual: &ctx_err,
        turn_index: None,
        entity_index: None,
    });
    assert_eq!(got_err.as_deref(), Some("egla los errores y verifica"));

    let ctx_plan = ContextualAutocompleteInput {
        trimmed: "sí, ap",
        prefer_spanish: true,
        has_ai_turn: true,
        last_ai_markdown: "Propuesta de plan:\nPaso 1: actualizar parser.",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("app"),
        prior_user_folded: &empty_prior,
    };
    let got_plan = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "sí, ap",
        trimmed: "sí, ap",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &ws_files,
        contextual: &ctx_plan,
        turn_index: None,
        entity_index: None,
    });
    assert_eq!(got_plan.as_deref(), Some("lica los cambios"));

    // (f) Contextual reply to active AI question beats one-off history from another project
    let mut noisy_usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
    noisy_usage.record_phrase_at(
        "si necesito tener todo ese listo para inertia",
        "/proj/other-inertia",
        now - 30,
    );
    let ctx_q = ContextualAutocompleteInput {
        trimmed: "si ",
        prefer_spanish: true,
        has_ai_turn: true,
        last_ai_markdown: "¿Quieres que arregle ota.rs y lo suba?",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("app"),
        prior_user_folded: &empty_prior,
    };
    let got_q = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "si ",
        trimmed: "si ",
        usage: &noisy_usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &ws_files,
        contextual: &ctx_q,
        turn_index: None,
        entity_index: None,
    });
    assert!(
        got_q.as_deref().is_some_and(|s| !s.contains("inertia")),
        "contextual AI reply must beat other-project one-off: {got_q:?}"
    );

    // (g) Trailing-preposition recent-file injection ("arregla el bug en " / "fix the bug in ")
    let mod_files = vec!["crates/runtime/src/updater/ota.rs".to_string()];
    let ctx_file = ContextualAutocompleteInput {
        trimmed: "arregla el bug en ",
        prefer_spanish: true,
        has_ai_turn: true,
        last_ai_markdown: "Revisé ota.rs.",
        has_error: false,
        next_plan_step: None,
        modified_files: &mod_files,
        analyzed_files: &[],
        project_label: Some("app"),
        prior_user_folded: &empty_prior,
    };
    let got_file = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "arregla el bug en ",
        trimmed: "arregla el bug en ",
        usage: &noisy_usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &ws_files,
        contextual: &ctx_file,
        turn_index: None,
        entity_index: None,
    });
    assert_eq!(got_file.as_deref(), Some("ota.rs"));

    // (h) Mid-sentence bilingual clause & live conversation word completion
    let ctx_mid = ContextualAutocompleteInput {
        trimmed: "hola, necesito que ",
        prefer_spanish: true,
        has_ai_turn: false,
        last_ai_markdown: "",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("app"),
        prior_user_folded: &empty_prior,
    };
    let got_mid = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "hola, necesito que ",
        trimmed: "hola, necesito que ",
        usage: &noisy_usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &ws_files,
        contextual: &ctx_mid,
        turn_index: None,
        entity_index: None,
    });
    assert_eq!(got_mid.as_deref(), Some("revises y arregles esto"));
}

#[test]
fn flicker_free_prefix_trimming_advances_ghost_on_exact_case_and_accent_match() {
    // Exact char match
    assert_eq!(
        advance_inline_ghost_on_typing("revisa ", "revisa l", 8, "los cambios"),
        Some("os cambios".to_string())
    );
    // Case-insensitive match
    assert_eq!(
        advance_inline_ghost_on_typing("fix ", "fix T", 5, "the error"),
        Some("he error".to_string())
    );
    // Accent-folded UTF-8 match (typing 'o' matches 'ó' without mid-char panic)
    assert_eq!(
        advance_inline_ghost_on_typing("opci", "opcio", 5, "ón 1: Flotar"),
        Some("n 1: Flotar".to_string())
    );
    // Completing the full ghost returns Some("") so caller recomputes next suggestion
    assert_eq!(
        advance_inline_ghost_on_typing("revisa ", "revisa todo", 11, "todo"),
        Some(String::new())
    );
    // Multiline prompt at end of first line
    assert_eq!(
        advance_inline_ghost_on_typing("fix \nsecond", "fix t\nsecond", 5, "the bug"),
        Some("he bug".to_string())
    );
    // Diverging input returns None so caller recomputes
    assert_eq!(
        advance_inline_ghost_on_typing("revisa ", "revisa x", 8, "los cambios"),
        None
    );
}

#[test]
fn cold_start_es_en_and_curated_fallback_lowest_priority() {
    let now = 1_800_000_000u64;
    let empty_usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
    let empty_prior = HashSet::new();

    // Cold-start ES (no prior turns, no usage): 1 word + space & 2-char partial word
    let ctx_es_space = ContextualAutocompleteInput {
        trimmed: "corrige ",
        prefer_spanish: true,
        has_ai_turn: false,
        last_ai_markdown: "",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("app"),
        prior_user_folded: &empty_prior,
    };
    let got_es = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "corrige ",
        trimmed: "corrige ",
        usage: &empty_usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &[],
        contextual: &ctx_es_space,
        turn_index: None,
        entity_index: None,
    })
    .expect("cold-start ES after 1 word + space should suggest curated continuation");
    assert!(!got_es.starts_with(' '), "must not introduce double space: {got_es:?}");

    // Cold-start EN (no prior turns, no usage): 2-char partial word
    let ctx_en_part = ContextualAutocompleteInput {
        trimmed: "fi",
        prefer_spanish: false,
        has_ai_turn: false,
        last_ai_markdown: "",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: None,
        prior_user_folded: &empty_prior,
    };
    let got_en = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "fi",
        trimmed: "fi",
        usage: &empty_usage,
        active_project_dir: "",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &[],
        contextual: &ctx_en_part,
        turn_index: None,
        entity_index: None,
    })
    .expect("cold-start EN 2-char partial word should suggest curated continuation");
    assert!(got_en.starts_with("x "), "got: {got_en}");

    // AutocompleteUsage must override curated fallback
    let mut usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
    usage.record_phrase_at("corrige el parser custom de cockpit", "/proj/app", now - 5);
    let got_override = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "corrige ",
        trimmed: "corrige ",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &[],
        contextual: &ctx_es_space,
        turn_index: None,
        entity_index: None,
    })
    .expect("usage should override curated fallback");
    assert_eq!(got_override, "el parser custom de cockpit");
}

#[test]
fn accept_full_and_word_prevent_double_spaces_and_accent_mid_word_cuts() {
    // Tab full accept: trailing space in draft + leading space in ghost -> single space
    let (next, cursor) = apply_inline_ghost_full("revisa ", 7, " los cambios");
    assert_eq!(next, "revisa los cambios");
    assert_eq!(cursor, next.len());

    // Tab full accept in middle of text before space -> no double space
    let (next_mid, _) = apply_inline_ghost_full("revisa  ahora", 7, " rápido ");
    assert_eq!(next_mid, "revisa rápido ahora");

    // Ctrl+Right word accept with Spanish accents: never splits accented word mid-word
    let (w1, c1, r1) = apply_inline_ghost_word("op", 2, "ción rápida y útil");
    assert_eq!(w1, "opción ");
    assert_eq!(c1, "opción ".len());
    assert_eq!(r1, "rápida y útil");

    let (w2, c2, r2) = apply_inline_ghost_word(&w1, c1, &r1);
    assert_eq!(w2, "opción rápida ");
    assert_eq!(c2, "opción rápida ".len());
    assert_eq!(r2, "y útil");

    // Ctrl+Right with leading space in ghost when draft already ends with space -> no double space
    let (w_sp, _, r_sp) = apply_inline_ghost_word("revisa ", 7, "  código español");
    assert_eq!(w_sp, "revisa código ");
    assert_eq!(r_sp, "español");

    // Non-char-boundary cursor index clamps safely on multi-byte UTF-8
    let (safe_next, safe_cur) = apply_inline_ghost_full("añ", 2, "ade tests");
    assert!(safe_next.is_char_boundary(safe_cur));
}

#[test]
fn bilingual_english_draft_in_spanish_ui_suggests_english_without_contamination() {
    use orchestrator_runtime::autocomplete_usage::{
        AutocompleteUsage, detect_draft_prefer_spanish,
    };
    let now = 1_800_000_000u64;
    let empty_usage = AutocompleteUsage::default();
    let empty_prior = HashSet::new();

    // English draft inside Spanish UI -> auto-switches to English
    assert!(!detect_draft_prefer_spanish("please fix the ", "", true));
    assert!(!detect_draft_prefer_spanish("review ", "", true));
    assert!(detect_draft_prefer_spanish("revisa ", "", false));
    assert!(detect_draft_prefer_spanish("qué pasó", "", false));

    // 2-char cue word & English draft in Spanish UI produces English completion
    let ctx_en_in_es = ContextualAutocompleteInput {
        trimmed: "please fix ",
        prefer_spanish: detect_draft_prefer_spanish("please fix ", "", true),
        has_ai_turn: false,
        last_ai_markdown: "",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("cockpit"),
        prior_user_folded: &empty_prior,
    };
    let got = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "please fix ",
        trimmed: "please fix ",
        usage: &empty_usage,
        active_project_dir: "/proj/cockpit",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &[],
        contextual: &ctx_en_in_es,
        turn_index: None,
        entity_index: None,
    })
    .expect("English polite prefix must yield an English completion");
    assert!(
        got.is_ascii(),
        "expected clean English completion for English draft, got: {got:?}"
    );

    // Spanish draft inside English UI -> auto-switches to Spanish
    let ctx_es_in_en = ContextualAutocompleteInput {
        trimmed: "por favor revisa ",
        prefer_spanish: detect_draft_prefer_spanish("por favor revisa ", "", false),
        has_ai_turn: false,
        last_ai_markdown: "",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("cockpit"),
        prior_user_folded: &empty_prior,
    };
    let got_es = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "por favor revisa ",
        trimmed: "por favor revisa ",
        usage: &empty_usage,
        active_project_dir: "/proj/cockpit",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &[],
        contextual: &ctx_es_in_en,
        turn_index: None,
        entity_index: None,
    })
    .expect("Spanish polite prefix must yield a Spanish completion");
    assert!(
        got_es.contains("cambio") || got_es.contains("test") || got_es.contains("error") || got_es.contains("código"),
        "expected Spanish completion for Spanish draft, got: {got_es:?}"
    );
}

#[test]
fn inline_ghost_predicts_repos_projects_skills_branches_and_bridges_cue_and_freeform() {
    use orchestrator_runtime::predictive::{EntityKind, MentionEntity, WorkspaceEntityIndex};

    let now = 1_800_000_000u64;
    let empty_usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
    let empty_prior = HashSet::new();
    let entity_index = WorkspaceEntityIndex {
        entities: vec![
            MentionEntity {
                kind: EntityKind::Repo,
                id: "orchestrator-runtime".into(),
                label: "orchestrator-runtime".into(),
                detail: "crate · crates/runtime".into(),
                path_or_ref: "crates/runtime".into(),
                aliases: vec!["runtime".into()],
                boost: 42,
            },
            MentionEntity {
                kind: EntityKind::Project,
                id: "inertia-engine".into(),
                label: "inertia-engine".into(),
                detail: "~/dev/inertia-engine".into(),
                path_or_ref: "/dev/inertia-engine".into(),
                aliases: vec![],
                boost: 48,
            },
            MentionEntity {
                kind: EntityKind::Skill,
                id: "caveman".into(),
                label: "caveman".into(),
                detail: "Terse caveman voice".into(),
                path_or_ref: "caveman".into(),
                aliases: vec!["brief".into()],
                boost: 38,
            },
            MentionEntity {
                kind: EntityKind::Branch,
                id: "feat/predictive-ui".into(),
                label: "feat/predictive-ui".into(),
                detail: "git branch".into(),
                path_or_ref: "feat/predictive-ui".into(),
                aliases: vec![],
                boost: 24,
            },
            MentionEntity {
                kind: EntityKind::Bridge,
                id: "roblox-studio".into(),
                label: "Roblox Studio".into(),
                detail: "Code & 3D · StudioMCP".into(),
                path_or_ref: "roblox-studio".into(),
                aliases: vec!["Roblox Studio".into()],
                boost: 22,
            },
        ],
        repo_commands: vec!["cargo test -p orchestrator-ui".into()],
        ..Default::default()
    };

    let run = |line: &str| {
        let ctx = ContextualAutocompleteInput {
            trimmed: line.trim_start(),
            prefer_spanish: true,
            has_ai_turn: false,
            last_ai_markdown: "",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("cockpit"),
            prior_user_folded: &empty_prior,
        };
        predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: line,
            trimmed: line.trim_start(),
            usage: &empty_usage,
            active_project_dir: "/proj/cockpit",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &[],
            contextual: &ctx,
            turn_index: None,
            entity_index: Some(&entity_index),
        })
    };

    // Cue-based entity suggestions (pinned Project boost=48 vs Repo boost=42)
    assert_eq!(run("en el proyecto ").as_deref(), Some("inertia-engine"));
    assert_eq!(run("en el repo orch").as_deref(), Some("estrator-runtime"));
    assert_eq!(run("usa la skill ").as_deref(), Some("caveman"));
    assert_eq!(run("en la rama ").as_deref(), Some("feat/predictive-ui"));
    assert_eq!(run("activa el mcp ").as_deref(), Some("roblox-studio"));

    // Free-form distinctive entity completion (without explicit cue)
    assert_eq!(run("revisa orchestrator-r").as_deref(), Some("untime"));
    assert_eq!(run("abre inertia-e").as_deref(), Some("ngine"));
    assert_eq!(run("modo cave").as_deref(), Some("man"));
    assert_eq!(run("conecta roblox-st").as_deref(), Some("udio"));
}

#[test]
fn dynamic_slash_skill_pin_and_preset_ghost_completion() {
    let skills = ["caveman", "token-saver", "plan-first"];
    let presets = ["audit-free", "hard-arch", "roblox-playtest"];
    let files = ["crates/ui/src/app/thread_manage.rs", "crates/ui/src/app/state.rs"];
    let peers = ["Workstation-RTX", "MacBook-Pro"];
    let models = ["anthropic/claude-sonnet-5-5", "opencode/big-pickle"];

    // Dynamic `/skill pin ` / `/skill unpin ` / `/skill mute `
    assert_eq!(
        complete_slash_ghost_arg("/skill pin ", &skills, &presets, &files, &peers, &models)
            .as_deref(),
        Some("caveman")
    );
    assert_eq!(
        complete_slash_ghost_arg("/skill pin tok", &skills, &presets, &files, &peers, &models)
            .as_deref(),
        Some("en-saver")
    );
    assert_eq!(
        complete_slash_ghost_arg("/skill mute pl", &skills, &presets, &files, &peers, &models)
            .as_deref(),
        Some("an-first")
    );

    // Dynamic `/preset `
    assert_eq!(
        complete_slash_ghost_arg("/preset ", &skills, &presets, &files, &peers, &models)
            .as_deref(),
        Some("audit-free")
    );
    assert_eq!(
        complete_slash_ghost_arg("/preset rob", &skills, &presets, &files, &peers, &models)
            .as_deref(),
        Some("lox-playtest")
    );

    // Dynamic `/citar ` and `/offload `
    assert_eq!(
        complete_slash_ghost_arg("/citar thr", &skills, &presets, &files, &peers, &models)
            .as_deref(),
        Some("ead_manage.rs")
    );
    assert_eq!(
        complete_slash_ghost_arg("/offload mac", &skills, &presets, &files, &peers, &models)
            .as_deref(),
        Some("Book-Pro")
    );

    // Expanded static slash commands
    assert_eq!(
        complete_slash_ghost_arg("/canva sc", &skills, &presets, &files, &peers, &models)
            .as_deref(),
        Some("affold ")
    );
    assert_eq!(
        complete_slash_ghost_arg("/skill p", &skills, &presets, &files, &peers, &models)
            .as_deref(),
        Some("in ")
    );
}

#[test]
fn suppressed_top_candidate_falls_back_cleanly_to_next_best_scored_candidate() {
    let now = 1_800_000_000u64;
    let mut usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
    // Record a repeated #1 habit that beats contextual follow-up.
    for _ in 0..3 {
        usage.record_phrase_at("corrige el parser custom de cockpit", "/proj/app", now - 10);
    }
    let empty_prior = HashSet::new();
    let turn_idx = orchestrator_runtime::predictive::TurnPredictionIndex::build(
        &orchestrator_runtime::predictive::TurnPredictionInput {
            last_ai_markdown: "Intenté compilar el módulo.".into(),
            terminal_tail: "error[E0425]: cannot find value `foo`".into(),
            diff_files: vec!["crates/ui/src/app/state.rs".into()],
            prefer_spanish_ui: true,
            ..Default::default()
        },
    );
    let ctx = ContextualAutocompleteInput {
        trimmed: "corr",
        prefer_spanish: true,
        has_ai_turn: true,
        last_ai_markdown: "Intenté compilar el módulo.",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("app"),
        prior_user_folded: &empty_prior,
    };

    // Before dismissal: personal habit #1 wins.
    let top = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "corr",
        trimmed: "corr",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &[],
        contextual: &ctx,
        turn_index: Some(&turn_idx),
        entity_index: None,
    });
    assert_eq!(top.as_deref(), Some("ige el parser custom de cockpit"));

    // Dismiss #1 twice to trigger suppression -> must fall back cleanly to #2 (terminal-error contextual)!
    usage.record_dismiss("corr", "ige el parser custom de cockpit");
    usage.record_dismiss("corr", "ige el parser custom de cockpit");
    assert!(usage.is_suggestion_suppressed("corr", "ige el parser custom de cockpit"));

    let fallback = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "corr",
        trimmed: "corr",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &[],
        contextual: &ctx,
        turn_index: Some(&turn_idx),
        entity_index: None,
    });
    assert_eq!(
        fallback.as_deref(),
        Some("ige este error y vuelve a verificar"),
        "suppressed #1 must fall back to #2 terminal-error contextual candidate"
    );
}

#[test]
fn interaction_cost_gate_quiets_curated_under_fatigue_but_keeps_habits() {
    use orchestrator_runtime::autocomplete_usage::AutocompleteUsage;
    use orchestrator_runtime::predictive::SuggestionTier;

    let now = 1_800_000_000u64;
    let mut usage = AutocompleteUsage::default();
    for _ in 0..3 {
        usage.record_phrase_at("compila el proyecto completo", "/proj/app", now - 20);
    }
    let empty_prior = HashSet::new();
    let ctx = ContextualAutocompleteInput {
        trimmed: "explic",
        prefer_spanish: true,
        has_ai_turn: false,
        last_ai_markdown: "",
        has_error: false,
        next_plan_step: None,
        modified_files: &[],
        analyzed_files: &[],
        project_label: Some("app"),
        prior_user_folded: &empty_prior,
    };

    // Under normal state, curated cold-start suggestion works.
    let before = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "explic",
        trimmed: "explic",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &[],
        contextual: &ctx,
        turn_index: None,
        entity_index: None,
    });
    assert!(before.is_some());

    // After consecutive implicit rejections, low-score curated/base guesses stay quiet...
    usage.record_implicit_reject_with_tier("abc ", "xyz", Some(SuggestionTier::Curated));
    usage.record_implicit_reject_with_tier("def ", "uvw", Some(SuggestionTier::Curated));
    usage.record_implicit_reject_with_tier("ghi ", "rst", Some(SuggestionTier::Curated));
    let during_fatigue = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "explic",
        trimmed: "explic",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &[],
        contextual: &ctx,
        turn_index: None,
        entity_index: None,
    });
    assert!(
        during_fatigue.is_none(),
        "expected silence for low-confidence fallback under fatigue, got {during_fatigue:?}"
    );

    // ...while high-confidence personal habits still appear!
    let habit = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
        current_line: "compil",
        trimmed: "compil",
        usage: &usage,
        active_project_dir: "/proj/app",
        now_secs: now,
        thread_user_phrases: &[],
        workspace_files: &[],
        contextual: &ctx,
        turn_index: None,
        entity_index: None,
    });
    assert_eq!(habit.as_deref(), Some("a el proyecto completo"));
}

#[test]
fn predicts_slash_commands_cli_filenames_through_articles_and_multiword_phrases_bilingual() {
    let now = 1_800_000_000u64;
    let mut usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
    for _ in 0..2 {
        usage.record_slash_phrase_at("/goal --verify \"cargo test\" mejora el predictivo", now - 20);
        usage.record_phrase_at("revisa los errores y corre los tests", "/proj/app", now - 15);
    }

    // 1. Slash command dynamic `/run`, `/model` empty-arg, `/citar` segment & `:L1-L50`, learned habit, aliases
    let skills = ["caveman"];
    let presets = ["audit-free"];
    let files = ["crates/ui/src/app/thread_manage/pipeline.rs", "crates/ui/src/app/composer.rs"];
    let peers = ["Linux-Builder"];
    let models = ["anthropic/claude-sonnet-5-5"];
    let cmds = ["cargo test -p orchestrator-runtime"];

    assert_eq!(
        complete_slash_ghost_arg_rich(
            "/run car",
            &SlashGhostContext {
                skill_names: &skills,
                preset_ids: &presets,
                recent_files: &files,
                peer_names: &peers,
                model_ids: &models,
                commands: &cmds,
                learned_match: None,
                prefer_spanish: true,
            },
        )
        .as_deref(),
        Some("go test -p orchestrator-runtime")
    );
    assert_eq!(
        complete_slash_ghost_arg_rich(
            "/model ",
            &SlashGhostContext {
                skill_names: &skills,
                preset_ids: &presets,
                recent_files: &files,
                peer_names: &peers,
                model_ids: &models,
                commands: &cmds,
                learned_match: None,
                prefer_spanish: false,
            },
        )
        .as_deref(),
        Some("anthropic/claude-sonnet-5-5")
    );
    assert_eq!(
        complete_slash_ghost_arg_rich(
            "/citar thread_manage/pip",
            &SlashGhostContext {
                skill_names: &skills,
                preset_ids: &presets,
                recent_files: &files,
                peer_names: &peers,
                model_ids: &models,
                commands: &cmds,
                learned_match: None,
                prefer_spanish: true,
            },
        )
        .as_deref(),
        Some("eline.rs")
    );
    assert_eq!(
        complete_slash_ghost_arg_rich(
            "/citar pipeline.rs",
            &SlashGhostContext {
                skill_names: &skills,
                preset_ids: &presets,
                recent_files: &files,
                peer_names: &peers,
                model_ids: &models,
                commands: &cmds,
                learned_match: None,
                prefer_spanish: true,
            },
        )
        .as_deref(),
        Some(":L1-L50")
    );
    assert_eq!(
        usage.best_slash_phrase_match("/goal --ver", now).as_deref(),
        Some("ify \"cargo test\" mejora el predictivo")
    );

    // 2. Filenames through articles/prepositions (ES + EN) and segment paths
    let ws_files = vec![
        "crates/ui/src/app/thread_manage/pipeline.rs".to_string(),
        "crates/ui/src/app/composer.rs".to_string(),
    ];
    let empty_prior = HashSet::new();
    let run_pipe = |line: &str, prefer_es: bool| {
        let ctx = ContextualAutocompleteInput {
            trimmed: line.trim_start(),
            prefer_spanish: prefer_es,
            has_ai_turn: false,
            last_ai_markdown: "",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };
        predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: line,
            trimmed: line.trim_start(),
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &ws_files,
            contextual: &ctx,
            turn_index: None,
            entity_index: None,
        })
    };

    assert_eq!(run_pipe("revisa el pip", true).as_deref(), Some("eline.rs"));
    assert_eq!(run_pipe("arregla el bug en com", true).as_deref(), Some("poser.rs"));
    assert_eq!(run_pipe("fix the comp", false).as_deref(), Some("oser.rs"));
    assert_eq!(run_pipe("abre thread_manage/pip", true).as_deref(), Some("eline.rs"));
    assert_eq!(run_pipe("pipeline", false).as_deref(), Some(".rs"));

    // 3. Mid-sentence repeated clause completion & obvious multi-word bilingual phrases
    assert_eq!(
        run_pipe("vale, revisa los er", true).as_deref(),
        Some("rores y corre los tests")
    );
    let en_phrase = run_pipe("on the other ", false).unwrap_or_default();
    assert!(en_phrase.contains(' '), "expected multi-word EN phrase, got {en_phrase:?}");
    let es_phrase = run_pipe("sin embargo ", true).unwrap_or_default();
    assert!(es_phrase.contains(' '), "expected multi-word ES phrase, got {es_phrase:?}");
}

#[test]
fn spanish_draft_never_leaks_english_and_predicts_live_conversation_files_and_symbols() {
    let now = 1_800_000_000u64;
    let mut usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
    // Seed English phrases & habits in history to try to poison Spanish drafts.
    for _ in 0..4 {
        usage.record_phrase_at("config changes working in this folder", "/proj/app", now - 20);
        usage.record_phrase_at("no, instead check the missing files", "/proj/app", now - 10);
    }

    let turn_idx = orchestrator_runtime::predictive::TurnPredictionIndex::build(
        &orchestrator_runtime::predictive::TurnPredictionInput {
            last_ai_markdown: "I updated the module.\n```rust\npub fn compute_ghost_rank() {}\n```\nWould you like me to apply these changes? 1. Keep strict mode 2. Relax gate".into(),
            tool_activities: vec![(
                "fs_patch".into(),
                "crates/runtime/src/predictive/lang_guard.rs (1 hunk)".into(),
            )],
            prefer_spanish_ui: true,
            ..Default::default()
        },
    );

    let empty_prior = HashSet::new();
    let run_es = |line: &str| {
        let ctx = ContextualAutocompleteInput {
            trimmed: line.trim_start(),
            prefer_spanish: true,
            has_ai_turn: true,
            last_ai_markdown: "I updated the module. Would you like me to apply these changes?",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };
        predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: line,
            trimmed: line.trim_start(),
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &[],
            contextual: &ctx,
            turn_index: Some(&turn_idx),
            entity_index: None,
        })
    };

    // 1. Strict Spanish isolation even with English AI reply + English user history.
    if let Some(sfx) = run_es("no, ") {
        assert!(
            !sfx.contains("instead") && !sfx.contains("missing") && !sfx.contains("files"),
            "English leaked into Spanish draft `no, `: {sfx:?}"
        );
    }
    if let Some(sfx) = run_es("revisa la config") {
        assert!(
            !sfx.starts_with("uration") && !sfx.contains("working") && !sfx.contains("changes"),
            "English leaked into Spanish partial `config`: {sfx:?}"
        );
    }

    // 2. Real-time conversation file from live `tool_activities` predicted immediately!
    assert_eq!(run_es("revisa el archivo ").as_deref(), Some("lang_guard.rs"));
    assert_eq!(run_es("abre lang_").as_deref(), Some("guard.rs"));

    // 3. Real-time conversation symbol from fenced code block predicted after symbol cue!
    assert_eq!(run_es("revisa la función ").as_deref(), Some("compute_ghost_rank"));
}

#[test]
fn pipeline_tense_coherence_unaccented_esta_allcaps_and_dangling_trim() {
    let now = 1_800_000_000u64;
    let empty_usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
    let empty_prior = HashSet::new();
    let run = |line: &str, prefer_es: bool, usage: &orchestrator_runtime::autocomplete_usage::AutocompleteUsage| {
        let ctx = ContextualAutocompleteInput {
            trimmed: line.trim_start(),
            prefer_spanish: prefer_es,
            has_ai_turn: false,
            last_ai_markdown: "",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };
        predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: line,
            trimmed: line.trim_start(),
            usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &[],
            contextual: &ctx,
            turn_index: None,
            entity_index: None,
        })
    };

    // 1. Morphology must honor English past-tense coherence (`yesterday it wor` -> `ked...`, never `ks`).
    let past_en = run("yesterday it wor", false, &empty_usage).expect("past-tense EN completion");
    assert!(
        past_en.starts_with("ked"),
        "expected past-tense `ked...`, got {past_en:?}"
    );

    // 2. Unaccented Spanish `no esta func` completes to gerund `ionando`, not `ionalidad`.
    assert_eq!(run("no esta func", true, &empty_usage).as_deref(), Some("ionando"));

    // 3. ALLCAPS draft preserves uppercase in ghost suffix (`REVIEW THE CH` -> `ANGES...`).
    let caps = run("REVIEW THE CH", false, &empty_usage).expect("ALLCAPS completion");
    assert!(
        caps.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase),
        "expected ALLCAPS suffix, got {caps:?}"
    );

    // 4. Short personal LM chains never end with dangling prepositions/conjunctions.
    let mut lm_usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
    for _ in 0..4 {
        lm_usage.record_phrase_at("mejora el diseño de", "/proj/app", now - 10);
    }
    if let Some(sfx) = run("mejora ", true, &lm_usage) {
        assert!(!sfx.ends_with(" de"), "dangling preposition leaked: {sfx:?}");
    }
}
