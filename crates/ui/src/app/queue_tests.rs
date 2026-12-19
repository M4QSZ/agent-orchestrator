//! Pruebas unitarias de cola de mensajes y prioridad de hilos.

use super::{AgentId, AgentKind, ChatThread, PermissionProfile, QueuedPrompt, SavedModelSelection, ThreadId, unavailable_model, user_message_preview};

fn thread() -> ChatThread {
    ChatThread::blank(
        ThreadId::new(),
        "Chat".into(),
        Default::default(),
        AgentKind::CodexCli,
        "Codex".into(),
    )
}

fn prompt(text: &str) -> QueuedPrompt {
    QueuedPrompt {
        text: text.into(),
        attachments: Vec::new(),
        model_kind: AgentKind::CodexCli,
        model_id: String::new(),
        model_label: "Codex".into(),
        effort: None,
        routing_reason: None,
    }
}

#[test]
fn followups_wait_for_the_active_turn_and_run_in_order() {
    let mut thread = thread();
    assert!(!thread.should_enqueue_message());
    thread.active_run_id = Some(AgentId::new());
    assert!(thread.should_enqueue_message());
    thread.queued_prompts.extend([prompt("primero"), prompt("segundo")]);
    assert!(thread.take_next_queued().is_none());

    thread.active_run_id = None;
    assert!(thread.should_enqueue_message());
    assert_eq!(thread.take_next_queued().unwrap().text, "primero");
    assert_eq!(thread.take_next_queued().unwrap().text, "segundo");
    assert!(!thread.should_enqueue_message());
}

#[test]
fn followups_wait_during_a_retry_and_keep_a_paused_backlog() {
    let mut thread = thread();
    thread.auto_resume_at = Some(1);
    assert!(thread.should_enqueue_message());
    thread.queued_prompts.push(prompt("pendiente"));
    thread.queue_paused = true;
    assert!(thread.take_next_queued().is_none());

    thread.auto_resume_at = None;
    assert!(thread.should_enqueue_message());
    assert!(thread.queue_paused);
    assert_eq!(thread.take_next_queued().unwrap().text, "pendiente");
    assert!(!thread.queue_paused);
}

#[test]
fn prioritized_message_waits_for_process_exit_and_preserves_the_rest() {
    let mut thread = thread();
    thread.active_run_id = Some(AgentId::new());
    thread.queued_prompts.extend([prompt("uno"), prompt("dos"), prompt("ahora"), prompt("tres")]);
    assert!(thread.prioritize_queued(2));
    thread.interrupting = true;
    assert!(!thread.prioritize_queued(1));
    assert!(thread.take_next_queued().is_none());

    thread.active_run_id = None;
    let order: Vec<_> = std::iter::from_fn(|| thread.take_next_queued()).map(|item| item.text).collect();
    assert_eq!(order, ["ahora", "uno", "dos", "tres"]);
}

#[test]
fn model_selection_is_independent_of_catalog_order_and_label() {
    let mut chat = thread();
    let other = unavailable_model(AgentKind::ClaudeCode, "same-id", "Claude");
    let preferred = unavailable_model(AgentKind::CodexCli, "same-id", "Etiqueta nueva");
    chat.model_selection = Some(SavedModelSelection {
        kind: AgentKind::CodexCli,
        id: "same-id".into(),
        label: "Etiqueta anterior".into(),
        automatic: false,
        coordinator: false,
        effort: None,
        speed_tier: None,
    });
    assert_eq!(chat.model_index(&[other.clone(), preferred.clone()]), Some(1));
    assert_eq!(chat.model_index(&[preferred, other]), Some(0));
}

#[test]
fn permission_profile_is_isolated_per_thread() {
    let mut chat_a = thread();
    let mut chat_b = thread();
    assert_eq!(chat_a.permission_profile, PermissionProfile::AcceptEdits);
    assert_eq!(chat_b.permission_profile, PermissionProfile::AcceptEdits);
    chat_a.permission_profile = PermissionProfile::FullAutoBypass;
    chat_b.permission_profile = PermissionProfile::SafeReadOnly;
    assert_eq!(chat_a.permission_profile, PermissionProfile::FullAutoBypass);
    assert_eq!(chat_b.permission_profile, PermissionProfile::SafeReadOnly);
}

#[test]
fn long_message_preview_stops_at_unicode_and_line_boundaries() {
    let text = "á".repeat(901);
    assert_eq!(user_message_preview(&text).unwrap().chars().count(), 900);
    let text = "linea\n".repeat(13);
    assert_eq!(user_message_preview(&text).unwrap().lines().count(), 12);
    assert_eq!(user_message_preview("Texto corto"), None);
}

#[test]
fn attach_notice_distinguishes_info_from_errors() {
    use super::composer_banners::is_attach_notice_error;
    for error in [
        "No active chat to undo.",
        "No user message to recover.",
        "Wait for the current turn to finish before undoing.",
        "Open a project folder with the Project button before sending.",
        "Could not restore the checkpoint. QA",
    ] {
        assert!(is_attach_notice_error(error));
    }
    assert!(!is_attach_notice_error("Quote added · src/main.rs"));
    assert!(!is_attach_notice_error("Undone and ready to edit · QA"));
    assert!(!is_attach_notice_error(
        "Texto largo adjuntado como .txt para evitar lag."
    ));
    assert!(!is_attach_notice_error(
        "Cita añadida: src/main.rs:L1-L10 (~20 tok · #ab)"
    ));
    assert!(is_attach_notice_error(
        "No se pudo adjuntar archivo.png: permisos"
    ));
    assert!(is_attach_notice_error(
        "⚠ Cambió en disco antes de enviar: foo.rs"
    ));
}

#[test]
fn uppercase_and_unicode_prefix_stripping_never_panics() {
    use super::thread_manage::{strip_prefix_case_insensitive, strip_prefix_case_insensitive_suffix};

    assert_eq!(strip_prefix_case_insensitive("/MODEL CLAUDE", "/model "), Some("CLAUDE"));
    assert_eq!(
        strip_prefix_case_insensitive_suffix("claude-sonnet-5-5", "CLAUDE-"),
        Some("sonnet-5-5".into())
    );
    assert_eq!(
        strip_prefix_case_insensitive_suffix("módulo_diseño.rs", "MÓDULO_"),
        Some("diseño.rs".into())
    );
    // Variable-width Unicode case folds (Turkish dotted I `İ` -> `i\u{307}`, German `ẞ` -> `ß`, Kelvin `K` -> `k`).
    assert_eq!(strip_prefix_case_insensitive_suffix("i\u{307}ndex.rs", "İ"), Some("ndex.rs".into()));
    assert_eq!(strip_prefix_case_insensitive_suffix("İndex.rs", "i\u{307}"), Some("ndex.rs".into()));
    assert_eq!(strip_prefix_case_insensitive_suffix("straße.rs", "STRASSE"), None);
    assert_eq!(strip_prefix_case_insensitive_suffix("straße.rs", "STRAẞ"), Some("e.rs".into()));
    assert_eq!(strip_prefix_case_insensitive_suffix("kilobyte.rs", "KILO"), Some("byte.rs".into()));
    assert_eq!(strip_prefix_case_insensitive_suffix("hi", "HI"), None);
}

#[test]
fn quick_search_snippet_handles_uppercase_spanish_and_unicode() {
    use super::modals_search_palette::{extract_search_snippet, find_case_insensitive_byte_pos};

    let text = "Revisión de configuración para ñandú y árbol en producción.";
    assert!(find_case_insensitive_byte_pos(text, "CONFIGURACIÓN").is_some());
    assert!(find_case_insensitive_byte_pos(text, "ÑANDÚ").is_some());
    assert!(find_case_insensitive_byte_pos(text, "ÁRBOL").is_some());
    assert!(extract_search_snippet(text, "CONFIGURACIÓN").unwrap().contains("configuración"));
    // Variable-width Unicode fold inside haystack must never panic on slicing.
    let weird = "Prefijo İnterior y STRAẞE con emojis 🚀 final";
    assert!(extract_search_snippet(weird, "straß").is_some());
    assert!(extract_search_snippet(weird, "i\u{307}nterior").is_some());
}

#[test]
fn fuzzy_match_and_fenced_blocks_handle_uppercase_unicode_safely() {
    use super::thread_manage::fuzzy_match_score;
    use super::{compact_display_dir, fenced_blocks};

    assert!(fuzzy_match_score("MÓDULO", "src/módulo_principal.rs").is_some());
    assert!(fuzzy_match_score("AÑADIR", "añadir-skill").is_some());
    let blocks = fenced_blocks("```rust\nlet ñ = \"ÁÉÍÓÚ\";\n```\n~~~txt\nsin cerrar");
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].0.as_deref(), Some("rust"));
    assert_eq!(blocks[1].0.as_deref(), Some("txt"));
    let brain = compact_display_dir("C:\\Users\\José\\.gemini\\antigravity-cli\\brain\\12345678-1234-1234-1234-1234567890ab\\scratch");
    assert_eq!(brain, "brain/…/scratch");
}

#[test]
fn subagent_file_dedup_normalizes_verbatim_and_relative_paths() {
    use super::subagent_panel::{dedup_subagent_files, normalize_subagent_rel_path};

    let ws = "C:/Users/Dev/Projects/Demo";
    assert_eq!(
        normalize_subagent_rel_path(r"\\?\C:\Users\dev\projects\demo\artifacts\a.py", ws),
        "artifacts/a.py"
    );
    assert_eq!(
        normalize_subagent_rel_path(r"C:\Users\Dev\Projects\Demo2\artifacts\a.py", ws),
        "C:/Users/Dev/Projects/Demo2/artifacts/a.py"
    );
    let dedup = dedup_subagent_files(
        &[
            "./artifacts/build/script.py".into(),
            r"\\?\C:\Users\dev\projects\demo\artifacts\build\script.py".into(),
            r"C:\Users\Dev\Projects\Demo\src\main.rs".into(),
        ],
        ws,
    );
    assert_eq!(dedup, vec!["src/main.rs", "artifacts/build/script.py"]);
}

#[test]
fn interrupt_and_send_advances_queue_while_manual_stop_stays_paused() {
    use super::runtime_events_complete::should_advance_queue_on_complete;

    // "Enviar de una vez / Interrumpir y enviar": interrupted=true y manually_stopped=true => DEBE avanzar.
    assert!(should_advance_queue_on_complete(true, true, false, false, true, false, false));
    assert!(should_advance_queue_on_complete(true, true, true, false, true, false, false));
    // Detener manual (Stop): interrupted=false, manually_stopped=true => NO debe avanzar.
    assert!(!should_advance_queue_on_complete(false, true, false, false, true, false, false));
    // Turno normal terminado con cola sin pausa => DEBE avanzar.
    assert!(should_advance_queue_on_complete(false, false, false, false, true, false, false));
    // Editando un mensaje en cola => NO debe enviarse mientras se edita.
    assert!(!should_advance_queue_on_complete(false, false, false, true, true, false, false));
    assert!(!should_advance_queue_on_complete(true, true, false, true, true, false, false));
    // Cola pausada, vacía, failover o auto-resume => NO debe avanzar.
    assert!(!should_advance_queue_on_complete(false, false, true, false, true, false, false));
    assert!(!should_advance_queue_on_complete(true, true, false, false, false, false, false));
    assert!(!should_advance_queue_on_complete(true, true, false, false, true, true, false));
    assert!(!should_advance_queue_on_complete(true, true, false, false, true, false, true));
}
