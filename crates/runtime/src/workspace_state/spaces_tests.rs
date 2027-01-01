use super::*;

#[test]
fn project_icons_survive_workspace_reload_without_changing_space() {
    let mut spaces = Spaces::default().restore();
    spaces.project_icons.insert("demo".into(), "flame".into());
    let restored: Spaces = serde_json::from_str(&serde_json::to_string(&spaces).unwrap()).unwrap();
    assert_eq!(restored.project_icons["demo"], "flame");
    assert_eq!(restored.owner(Path::new("demo")), 0);
    assert!(!restored.project_icons.contains_key("other"));
}

#[test]
fn legacy_workspace_and_space_preferences_round_trip() {
    let legacy: super::super::SavedWorkspaceState = serde_json::from_str("{}").unwrap();
    let mut spaces = legacy.spaces.restore();
    let dir = Path::new("sample-project");
    assert_eq!(spaces.owner(dir), 0);
    assert!(!spaces.current().persistent);
    let work = spaces.create("Work".into());
    spaces.assign(dir, work);
    spaces.active = work;
    let s = spaces.current_mut();
    s.rules = "Use fictitious data".into();
    s.icon = "🌿".into();
    s.persistent = true;
    s.theme = Some(Appearance {
        preset: "tokyo-night".into(),
        mono: false,
        contrast: true,
        glass: true,
        opacity: 70,
    });
    let saved = serde_json::to_string(&spaces).unwrap();
    let mut restored = serde_json::from_str::<Spaces>(&saved).unwrap().restore();
    assert_eq!(restored.owner(dir), work);
    assert_eq!(restored.current().icon, "🌿");
    assert_eq!(restored.current().theme, spaces.current().theme);
    assert!(restored.current().persistent);
    restored.active = 0;
    assert!(restored.current().rules.is_empty());
    assert!(!restored.current().persistent);
    assert_eq!(restored.owner(Path::new("other")), 0);
}

#[test]
fn legacy_default_on_persistent_migrates_once_to_opt_in() {
    let legacy_json = r#"{
        "active": 0,
        "core_seeded": true,
        "items": [
            {"id": 0, "name": "Code", "icon": ":code", "mode": "programming", "persistent": true}
        ]
    }"#;
    let mut migrated = serde_json::from_str::<Spaces>(legacy_json).unwrap().restore();
    assert!(migrated.persistent_opt_in_migrated);
    assert!(!migrated.current().persistent);

    // Explicit opt-in after migration survives future restores.
    migrated.current_mut().persistent = true;
    let saved = serde_json::to_string(&migrated).unwrap();
    let reloaded = serde_json::from_str::<Spaces>(&saved).unwrap().restore();
    assert!(reloaded.persistent_opt_in_migrated);
    assert!(reloaded.current().persistent);
}

#[test]
fn space_mode_and_default_permission_round_trip_and_delete() {
    let mut spaces = Spaces::default().restore();
    assert_eq!(spaces.current().mode, SpaceMode::Programming);
    let chat_id = spaces.create_with_mode(
        "Chat".into(),
        ":personal".into(),
        SpaceMode::SimpleChat,
        Some(orchestrator_core::PermissionProfile::SafeReadOnly),
    );
    let work_id = spaces.create_with_mode(
        "Trabajo".into(),
        ":work".into(),
        SpaceMode::Work,
        Some(orchestrator_core::PermissionProfile::AcceptEdits),
    );
    let dir = Path::new("work-docs");
    spaces.assign(dir, work_id);
    spaces.active = work_id;
    let saved = serde_json::to_string(&spaces).unwrap();
    let mut restored = serde_json::from_str::<Spaces>(&saved).unwrap().restore();
    assert_eq!(restored.get(chat_id).unwrap().mode, SpaceMode::SimpleChat);
    assert_eq!(
        restored.get(chat_id).unwrap().default_permission,
        Some(orchestrator_core::PermissionProfile::SafeReadOnly)
    );
    assert_eq!(restored.current().mode, SpaceMode::Work);
    assert_eq!(
        restored.current().default_permission,
        Some(orchestrator_core::PermissionProfile::AcceptEdits)
    );
    assert!(restored.delete(work_id));
    assert!(!restored.delete(0));
    assert_eq!(restored.active, 0);
    assert_eq!(restored.owner(dir), 0);
}

#[test]
fn restore_seeds_chat_work_code_order_and_respects_slider_visibility_and_reorder() {
    let mut spaces = Spaces::default().restore();
    assert!(spaces.core_seeded);
    assert_eq!(spaces.items.len(), 3);
    assert_eq!(spaces.items[0].mode, SpaceMode::SimpleChat);
    assert!(!spaces.items[0].mode.is_programming());
    assert_eq!(spaces.items[1].mode, SpaceMode::Work);
    assert_eq!(spaces.items[1].name, "Work");
    assert!(!spaces.items[1].mode.is_programming());

    // Legacy saved "Work / Study" name migrates cleanly to "Work" on restore.
    let mut legacy = spaces.clone();
    legacy.items[1].name = "Work / Study".into();
    let migrated = legacy.restore();
    assert_eq!(migrated.items[1].name, "Work");
    assert_eq!(spaces.items[2].id, 0);
    assert_eq!(spaces.items[2].mode, SpaceMode::Programming);
    assert!(spaces.items[2].mode.is_programming());
    assert_eq!(spaces.active, 0);

    let chat_id = spaces.items[0].id;
    let work_id = spaces.items[1].id;
    assert!(spaces.set_show_in_slider(work_id, false));
    assert_eq!(
        spaces.slider_items().iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![chat_id, 0]
    );
    // Active space stays visible in slider even if toggled off, and last visible cannot be hidden.
    assert!(spaces.set_show_in_slider(chat_id, false));
    assert!(!spaces.set_show_in_slider(0, false));

    // Reorder and delete survive restore without re-seeding.
    assert!(spaces.move_item(0, -1));
    assert_eq!(spaces.items[1].id, 0);
    assert!(spaces.delete(work_id));
    let saved = serde_json::to_string(&spaces).unwrap();
    let restored = serde_json::from_str::<Spaces>(&saved).unwrap().restore();
    assert_eq!(restored.items.len(), 2);
    assert!(restored.get(work_id).is_none());
    assert_eq!(restored.items[1].id, 0);
}

#[test]
fn space_display_prefs_resolve_defaults_per_mode_and_support_overrides() {
    let chat = SpaceMode::SimpleChat.default_display();
    assert!(!chat.advanced_model_picker);
    assert!(!chat.permissions_and_skills);
    assert!(!chat.tool_activity_and_subagents);
    assert!(!chat.dev_panels_and_bugs);
    assert!(!chat.raw_console_and_tech_errors);

    let work = SpaceMode::Work.default_display();
    assert!(work.advanced_model_picker);
    assert!(work.permissions_and_skills);
    assert!(work.tool_activity_and_subagents);
    assert!(work.analyzed_and_diffs);
    assert!(!work.raw_console_and_tech_errors);
    assert!(!work.dev_panels_and_bugs);
    assert!(work.timeline_and_projects);

    let code = SpaceMode::Programming.default_display();
    assert!(code.raw_console_and_tech_errors);
    assert!(code.dev_panels_and_bugs);

    let mut prefs = SpaceDisplayPrefs::default();
    assert!(!prefs.has_overrides());
    prefs.dev_panels_and_bugs = Some(true);
    prefs.raw_console_and_tech_errors = Some(true);
    assert!(prefs.has_overrides());
    let resolved = prefs.resolve(SpaceMode::Work);
    assert!(resolved.dev_panels_and_bugs);
    assert!(resolved.raw_console_and_tech_errors);

    let saved = serde_json::to_string(&prefs).unwrap();
    let loaded: SpaceDisplayPrefs = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded, prefs);

    prefs.reset();
    assert!(!prefs.has_overrides());
    assert_eq!(prefs.resolve(SpaceMode::Work), work);
}

#[test]
fn creative_space_mode_round_trip_and_default_display() {
    assert!(SpaceMode::Creative.is_creative());
    assert!(!SpaceMode::Creative.is_simple());
    assert!(!SpaceMode::Creative.is_programming());
    assert!(!SpaceMode::Work.is_creative());

    let creative = SpaceMode::Creative.default_display();
    assert!(creative.advanced_model_picker);
    assert!(creative.permissions_and_skills);
    assert!(creative.tool_activity_and_subagents);
    assert!(!creative.analyzed_and_diffs);
    assert!(!creative.raw_console_and_tech_errors);
    assert!(!creative.dev_panels_and_bugs);
    assert!(creative.timeline_and_projects);

    let json = serde_json::to_string(&SpaceMode::Creative).unwrap();
    assert_eq!(json, "\"creative\"");
    assert_eq!(
        serde_json::from_str::<SpaceMode>(&json).unwrap(),
        SpaceMode::Creative
    );

    let mut spaces = Spaces::default().restore();
    let id = spaces.create_with_mode(
        "Creative".into(),
        ":creative".into(),
        SpaceMode::Creative,
        Some(orchestrator_core::PermissionProfile::AcceptEdits),
    );
    spaces.active = id;
    let saved = serde_json::to_string(&spaces).unwrap();
    let restored = serde_json::from_str::<Spaces>(&saved).unwrap().restore();
    assert_eq!(restored.current().mode, SpaceMode::Creative);
    assert_eq!(restored.current().resolved_display(), creative);
}
