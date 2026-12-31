//! Pruebas unitarias para el módulo `offload`.

use crate::remote_client::Peer;
use crate::resource_guard::Resources;

use super::*;

#[test]
fn offloads_when_saturated_or_forced_or_game_mode_or_multi_chat_ram() {
    let peer = Peer {
        id: "remote-node".into(),
        label: "Remote Worker".into(),
        origin: "http://192.0.2.10:47823".into(),
        relay_origin: None,
        token: "tok".into(),
        trusted: true,
        expires_at: 0,
        transport: crate::remote_client::PeerTransport::Auto,
    };
    let calm = Resources {
        sampled_at: 100,
        cpu_pct: 22.0,
        ram_used_pct: 48.0,
        ..Default::default()
    };
    assert!(matches!(
        evaluate_offload_with("fix typo", &calm, &[peer.clone()], false),
        OffloadDecision::RunLocal { .. }
    ));
    assert!(matches!(
        evaluate_offload_with("render ffmpeg 9:16", &calm, &[peer.clone()], true),
        OffloadDecision::OffloadToPeer { peer_id, .. } if peer_id == "remote-node"
    ));
    // Modo Juego deriva incluso tareas pequeñas al equipo remoto.
    assert!(matches!(
        evaluate_offload_detailed("fix typo", &calm, &[peer.clone()], true, 0, false),
        OffloadDecision::OffloadToPeer { ref reason, .. } if reason.contains("Modo Juego")
    ));
    // Balanceo automático por RAM en multi-chat se dispara con >=72% RAM y >=2 chats activos.
    let ram_tight = Resources {
        sampled_at: 100,
        cpu_pct: 30.0,
        ram_used_pct: 75.0,
        ..Default::default()
    };
    assert!(matches!(
        evaluate_offload_detailed("refactor ui", &ram_tight, &[peer.clone()], false, 2, false),
        OffloadDecision::OffloadToPeer { ref reason, .. } if reason.contains("balanceando")
    ));

    let hot = Resources {
        sampled_at: 100,
        cpu_pct: 91.0,
        ram_used_pct: 86.0,
        ..Default::default()
    };
    assert!(matches!(
        evaluate_offload_with("cargo build --release", &hot, &[peer], false),
        OffloadDecision::OffloadToPeer { .. }
    ));
}

#[test]
fn parses_ram_pct_from_remote_resources_label() {
    assert_eq!(
        parse_resources_ram_pct("CPU 18% · RAM 42% (3.2 GB) · Disco 90.0 GB libres"),
        Some(42.0)
    );
    assert_eq!(parse_resources_ram_pct("Midiendo recursos…"), None);
}

#[test]
fn local_dispatch_rejects_empty_prompt_and_serializes_request() {
    let err = dispatch_local("   ", None, None, None, None, None, None, false).unwrap_err();
    assert!(err.contains("Missing `prompt`"));
    let bot_id = orchestrator_core::AgentId::new();
    let req = LocalDispatchRequest {
        id: orchestrator_core::AgentId::new(),
        action: LocalChatAction::Dispatch,
        thread_id: orchestrator_core::AgentId::new(),
        prompt: "Ejecuta pruebas".into(),
        project: Some("C:/Demo".into()),
        title: Some("Demo".into()),
        model: Some("auto".into()),
        effort: Some("high".into()),
        profile: Some(orchestrator_core::PermissionProfile::AcceptEdits),
        focus: true,
        dive_in: false,
        owner_bot_thread: Some(bot_id),
        batch_id: Some("batch-1".into()),
        created_at_ms: 12345,
    };
    let json = serde_json::to_vec(&req).unwrap();
    let back: LocalDispatchRequest = serde_json::from_slice(&json).unwrap();
    assert_eq!(back.action, LocalChatAction::Dispatch);
    assert_eq!(back.prompt, "Ejecuta pruebas");
    assert_eq!(back.owner_bot_thread, Some(bot_id));
    assert_eq!(back.batch_id.as_deref(), Some("batch-1"));
    assert!(back.focus);
}

#[test]
fn local_batch_enforces_cap_and_steer_stop_validate_ids() {
    let empty_err = dispatch_local_batch(&[], None, None).unwrap_err();
    assert!(empty_err.contains("cannot be empty"));
    let too_many: Vec<LocalBatchItem> = (0..=MAX_LOCAL_BATCH_ITEMS)
        .map(|i| LocalBatchItem {
            prompt: format!("task {i}"),
            ..Default::default()
        })
        .collect();
    let cap_err = dispatch_local_batch(&too_many, None, None).unwrap_err();
    assert!(cap_err.contains("at most"));
    assert!(steer_local("not-a-uuid", "hi", None).is_err());
    assert!(steer_local(&orchestrator_core::AgentId::new().to_string(), "   ", None).is_err());
    assert!(stop_local("not-a-uuid", None).is_err());
}
