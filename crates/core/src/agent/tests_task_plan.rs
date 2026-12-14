//! Pruebas unitarias de `TaskPlan`, checklists Markdown y acumulación de tokens en Antigravity.

use chrono::Utc;

use super::*;

#[test]
fn polling_a_delegate_does_not_create_a_task() {
    for action in ["get", "delegate_status"] {
        let args = serde_json::json!({"action": action, "id": "bg-demo"});
        assert!(TaskPlan::from_tool_input("cockpit_tasks", &args).is_none());
    }
}

#[test]
fn incremental_subtasks_stay_under_their_parent_even_with_repeated_titles() {
    let parse = |input| TaskPlan::from_tool_input("cockpit_tasks", &input).unwrap();
    let (mut plan, _) = parse(serde_json::json!({"action":"set","tasks":[
        {"id":"p","title":"Phase","children":[{"id":"x","title":"Review"}]},
        {"id":"q","title":"Review"}
    ]}));
    for input in [
        serde_json::json!({"action":"update","id":"x","status":"in_progress"}),
        serde_json::json!({"action":"update","id":"x","title":"Review","status":"in_progress"}),
    ] {
        let (incoming, replace) = parse(input);
        plan.merge_update(incoming, replace);
        assert_eq!(plan.tasks.len(), 2);
        assert_eq!(plan.tasks[0].children[0].status, TaskStatus::InProgress);
        assert_eq!(plan.tasks[1].status, TaskStatus::Pending);
        assert_eq!(plan.active_task_label().as_deref(), Some("Review"));
    }
    let before = plan.clone();
    let (incoming, replace) = parse(serde_json::json!({"action":"complete","id":"missing"}));
    plan.merge_update(incoming, replace);
    assert_eq!(plan, before);
    assert!(plan.complete_and_advance("x"));
    assert_eq!(plan.leaf_counts(), (1, 2));
    assert_eq!(plan.tasks[1].status, TaskStatus::InProgress);
}

#[test]
fn nested_phases_roll_up_and_advance_in_order() {
    let mut plan = TaskPlan {
        title: Some("Refactor grande".into()),
        tasks: vec![
            TaskNode {
                id: "1".into(),
                title: "Fase 1: Core".into(),
                status: TaskStatus::Pending,
                active_label: None,
                blocked_by: vec![],
                children: vec![
                    TaskNode {
                        id: "1.1".into(),
                        title: "Subfase A".into(),
                        status: TaskStatus::InProgress,
                        active_label: Some("Implementando Subfase A".into()),
                        blocked_by: vec![],
                        children: vec![],
                    },
                    TaskNode {
                        id: "1.2".into(),
                        title: "Subfase B".into(),
                        status: TaskStatus::InProgress,
                        active_label: None,
                        blocked_by: vec![],
                        children: vec![],
                    },
                ],
            },
            TaskNode {
                id: "2".into(),
                title: "Fase 2: UI".into(),
                status: TaskStatus::Pending,
                active_label: None,
                blocked_by: vec![],
                children: vec![],
            },
        ],
    };
    plan.normalize_and_enforce_order();
    assert_eq!(plan.tasks[0].status, TaskStatus::InProgress);
    assert_eq!(plan.tasks[0].children[0].status, TaskStatus::InProgress);
    assert_eq!(plan.tasks[0].children[1].status, TaskStatus::Pending);
    assert_eq!(plan.leaf_counts(), (0, 3));

    assert!(plan.complete_and_advance("1.1"));
    assert_eq!(plan.tasks[0].children[0].status, TaskStatus::Completed);
    assert_eq!(plan.tasks[0].children[1].status, TaskStatus::InProgress);
    assert_eq!(plan.tasks[0].status, TaskStatus::InProgress);
    assert_eq!(plan.leaf_counts(), (1, 3));

    assert!(plan.complete_and_advance("1.2"));
    assert_eq!(plan.tasks[0].status, TaskStatus::Completed);
    assert_eq!(plan.tasks[1].status, TaskStatus::InProgress);
    assert_eq!(plan.leaf_counts(), (2, 3));
}

#[test]
fn unresolved_blockers_tracks_incomplete_dependencies() {
    let mut plan = TaskPlan {
        title: None,
        tasks: vec![
            TaskNode {
                id: "1".into(),
                title: "Schema".into(),
                status: TaskStatus::Pending,
                active_label: None,
                blocked_by: vec![],
                children: vec![],
            },
            TaskNode {
                id: "2".into(),
                title: "UI".into(),
                status: TaskStatus::Pending,
                active_label: None,
                blocked_by: vec!["1".into()],
                children: vec![],
            },
        ],
    };
    assert_eq!(
        plan.unresolved_blockers(),
        vec![("2".to_string(), vec!["1".to_string()])]
    );
    plan.tasks[0].status = TaskStatus::Completed;
    assert!(plan.unresolved_blockers().is_empty());
}

#[test]
fn incremental_merge_preserves_pending_items() {
    let mut plan = TaskPlan::default();
    let (init, rep) = TaskPlan::from_tool_input(
        "TodoWrite",
        &serde_json::json!({
            "todos": [
                {"id": "1", "content": "Leer código", "status": "in_progress"},
                {"id": "2", "content": "Editar UI", "status": "pending"},
                {"id": "3", "content": "Correr tests", "status": "pending"}
            ]
        }),
    )
    .unwrap();
    plan.merge_update(init, rep);
    assert_eq!(plan.leaf_counts(), (0, 3));

    let (upd, rep2) = TaskPlan::from_tool_input(
        "TaskUpdate",
        &serde_json::json!({"taskId": "1", "status": "completed"}),
    )
    .unwrap();
    assert!(!rep2);
    plan.merge_update(upd, rep2);
    assert_eq!(plan.leaf_counts(), (1, 3));
    assert_eq!(plan.tasks[1].status, TaskStatus::Pending);
    assert_eq!(plan.tasks[2].status, TaskStatus::Pending);
}

#[test]
fn parses_codex_todo_list_and_nested_markdown_checklists() {
    let id = AgentId::new();
    let mut st = StreamParseState::default();
    let line = r#"{"type":"item.completed","item":{"type":"todo_list","items":[{"text":"Analizar","completed":true},{"text":"Implementar","completed":false}]}}"#;
    let evs =
        parse_stream_json_line_with_state(id, AgentKind::CodexCli, line, Utc::now(), &mut st)
            .unwrap();
    assert!(evs.iter().any(|e| matches!(
        e,
        AgentEvent::TaskPlanUpdated { plan, .. } if plan.leaf_counts() == (1, 2)
    )));

    let md = "- [x] Fase 1\n  - [x] Paso 1.1\n  - [ ] Paso 1.2\n- [ ] Fase 2\n";
    let md_plan = TaskPlan::from_markdown_checklists(md).unwrap();
    assert_eq!(md_plan.tasks.len(), 2);
    assert_eq!(md_plan.tasks[0].children.len(), 2);
    assert_eq!(md_plan.tasks[0].status, TaskStatus::InProgress);
    assert_eq!(md_plan.leaf_counts(), (1, 3));
}

#[test]
fn toggle_completed_reopens_task_and_surfaces_in_prompt_summary() {
    let mut plan = TaskPlan {
        title: Some("Rediseño".into()),
        tasks: vec![
            TaskNode {
                id: "1".into(),
                title: "Sidebar".into(),
                status: TaskStatus::Completed,
                active_label: None,
                blocked_by: vec![],
                children: vec![],
            },
            TaskNode {
                id: "2".into(),
                title: "Popovers".into(),
                status: TaskStatus::Pending,
                active_label: None,
                blocked_by: vec![],
                children: vec![],
            },
        ],
    };
    assert!(plan.prompt_context_summary(true).is_none());
    assert!(plan.toggle_task("1"));
    assert_eq!(plan.tasks[0].status, TaskStatus::Reopened);
    let summary = plan.prompt_context_summary(true).unwrap();
    assert!(summary.contains("REABIERTO:"));
    assert!(summary.contains("Sidebar"));
    assert!(plan.toggle_task("1"));
    assert_eq!(plan.tasks[0].status, TaskStatus::Completed);
    assert!(plan.prompt_context_summary(true).is_none());
}

#[test]
fn parses_agy_update_steps_and_mcp_cockpit_tasks_variants() {
    let (p1, rep1) = TaskPlan::from_tool_input(
        "default_api:update_steps",
        &serde_json::json!({
            "steps": [
                {"title": "Audit menus", "status": "done"},
                {"title": "Fix resize", "status": "in_progress"},
                {"title": "Build release", "status": "pending"}
            ]
        }),
    )
    .unwrap();
    assert!(rep1);
    assert_eq!(p1.leaf_counts(), (1, 3));
    assert_eq!(p1.active_task_label().as_deref(), Some("Fix resize"));

    let (p2, rep2) = TaskPlan::from_tool_input(
        "mcp_cockpit_cockpit_tasks",
        &serde_json::json!({
            "action": "set",
            "title": "Plan",
            "tasks": [
                {"id": "1", "title": "A", "status": "completed"},
                {"id": "2", "title": "B", "status": "pending"}
            ]
        }),
    )
    .unwrap();
    assert!(rep2);
    assert_eq!(p2.leaf_counts(), (1, 2));

    let (p3, rep3) = TaskPlan::from_tool_input(
        "call_mcp_tool",
        &serde_json::json!({
            "ServerName": "cockpit",
            "ToolName": "cockpit_tasks",
            "Arguments": {
                "action": "set",
                "tasks": [{"id": "1", "title": "Step 1", "status": "in_progress"}]
            }
        }),
    )
    .unwrap();
    assert!(rep3);
    assert_eq!(p3.leaf_counts(), (0, 1));
}

#[test]
fn antigravity_step_usage_accumulates_before_timeout_without_double_counting_result() {
    let id = AgentId::new();
    let mut st = StreamParseState::default();
    let step1 = r#"{"event":"step_update","step_update":{"step_index":1,"state":"DONE","step_type":"agent_response","usage":{"input_tokens":12000,"output_tokens":300,"thinking_tokens":100,"cache_read_tokens":4000}}}"#;
    let step2 = r#"{"event":"step_update","step_update":{"step_index":3,"state":"DONE","step_type":"agent_response","usage":{"input_tokens":8000,"output_tokens":200,"thinking_tokens":50,"cache_read_tokens":2000}}}"#;
    let final_res = r#"{"event":"result","result":{"status":"SUCCESS","response":"OK","usage":{"input_tokens":20500,"output_tokens":550,"thinking_tokens":150,"cache_read_tokens":6000}}}"#;

    let mut total_in = 0u64;
    let mut total_out = 0u64;
    for line in [step1, step2] {
        if let Some(evs) =
            parse_stream_json_line_with_state(id, AgentKind::Antigravity, line, Utc::now(), &mut st)
        {
            for ev in evs {
                if let AgentEvent::Usage {
                    input_tokens,
                    output_tokens,
                    ..
                } = ev
                {
                    total_in += input_tokens;
                    total_out += output_tokens;
                }
            }
        }
    }
    assert_eq!((total_in, total_out), (20000, 500));

    if let Some(evs) = parse_stream_json_line_with_state(
        id,
        AgentKind::Antigravity,
        final_res,
        Utc::now(),
        &mut st,
    ) {
        for ev in evs {
            if let AgentEvent::Usage {
                input_tokens,
                output_tokens,
                ..
            } = ev
            {
                total_in += input_tokens;
                total_out += output_tokens;
            }
        }
    }
    assert_eq!((total_in, total_out), (20500, 550));
}

#[test]
fn parses_markdown_parts_headings_into_nested_phases_and_part_summary() {
    let md = "\
# Plan Maestro: Pagos

## Notas previas
Sin casillas aquí, no debe crear parte vacía.

## Parte 1: Base de datos
- [x] Crear migración
- [x] Agregar índices

## Parte 2: API y Webhooks
- [-] Implementar endpoint de checkout
- [ ] Verificar firma de webhook
";
    let plan = TaskPlan::from_markdown_checklists(md).expect("plan");
    assert_eq!(plan.title.as_deref(), Some("Plan Maestro: Pagos"));
    assert_eq!(plan.tasks.len(), 2);
    assert_eq!(plan.tasks[0].title, "Parte 1: Base de datos");
    assert_eq!(plan.tasks[0].status, TaskStatus::Completed);
    assert_eq!(plan.tasks[0].children.len(), 2);
    assert_eq!(plan.tasks[1].title, "Parte 2: API y Webhooks");
    assert_eq!(plan.tasks[1].status, TaskStatus::InProgress);
    assert_eq!(plan.tasks[1].children.len(), 2);
    assert_eq!(plan.leaf_counts(), (2, 4));
    let summary = plan.prompt_context_summary(false).expect("summary");
    assert!(summary.contains("PARTES:"));
    assert!(summary.contains("[x] Parte 1: Base de datos (2/2)"));
    assert!(summary.contains("[>] Parte 2: API y Webhooks (0/2)"));
}

#[test]
fn complete_and_advance_skips_blocked_steps_and_tracks_active_id() {
    let mut plan = TaskPlan {
        title: Some("Release".into()),
        tasks: vec![
            TaskNode {
                id: "1".into(),
                title: "Build core".into(),
                status: TaskStatus::InProgress,
                active_label: None,
                blocked_by: vec![],
                children: vec![],
            },
            TaskNode {
                id: "2".into(),
                title: "Deploy (blocked on 3)".into(),
                status: TaskStatus::Pending,
                active_label: None,
                blocked_by: vec!["3".into()],
                children: vec![],
            },
            TaskNode {
                id: "3".into(),
                title: "Run tests".into(),
                status: TaskStatus::Pending,
                active_label: None,
                blocked_by: vec!["1".into()],
                children: vec![],
            },
        ],
    };
    assert_eq!(plan.active_task_id().as_deref(), Some("1"));
    assert_eq!(plan.remaining_pending_count(), 3);

    // Completing "1" must skip "2" (blocked by "3") and promote "3" (now unblocked).
    assert!(plan.complete_and_advance("1"));
    assert_eq!(plan.active_task_id().as_deref(), Some("3"));
    assert_eq!(plan.remaining_pending_count(), 2);

    // Completing "3" unblocks and promotes "2".
    assert!(plan.complete_and_advance("3"));
    assert_eq!(plan.active_task_id().as_deref(), Some("2"));
    assert_eq!(plan.remaining_pending_count(), 1);

    assert!(plan.complete_and_advance("2"));
    assert_eq!(plan.active_task_id(), None);
    assert_eq!(plan.remaining_pending_count(), 0);
}
