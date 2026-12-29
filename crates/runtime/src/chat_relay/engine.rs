//! Máquina de estados event-driven + Boot Recovery para `Chat Relay` persistente.

use std::path::Path;

use crate::workspace_state::load_workspace_state_in;

use super::chats::last_assistant_turn;
use super::store::{
    create_relay_in, find_running_relay_for_thread_in, last_event_hash_for_thread_in,
    list_relays_in, save_relay_and_event_in, set_relay_state_in,
};
use super::{
    ChatRelay, CreateRelaySpec, OnCrashPolicy, RelayAction, RelayLeg, RelayState, RelayTurnOutcome,
    backoff_secs_for_error, extract_fenced_block, hash_output, is_permission_or_approval_error,
    is_rate_limit_error, matches_stop_phrase, render_template,
};

fn build_notify(relay: &ChatRelay, msg: String, final_state: RelayState) -> RelayAction {
    if let Some(target) = relay.notify_thread_id.clone() {
        RelayAction::Notify {
            relay_id: relay.id.clone(),
            target_thread_id: target,
            message: msg,
            final_state,
        }
    } else {
        RelayAction::None
    }
}

/// Inicia un nuevo relay persistente y devuelve `(relay, acción inicial para thread_a)`.
pub fn start_relay_in(
    base_dir: &Path,
    spec: CreateRelaySpec,
) -> Result<(ChatRelay, RelayAction), String> {
    let relay = create_relay_in(base_dir, spec)?;
    let action = RelayAction::Dispatch {
        relay_id: relay.id.clone(),
        target_thread_id: relay.thread_a.clone(),
        prompt: relay.initial_prompt_a.clone(),
        delay_secs: 0,
        round: relay.round,
        next_leg: RelayLeg::A,
    };
    Ok((relay, action))
}

/// Hook event-driven llamado cuando un hilo termina un turno (`Completed` o `Error`).
pub fn on_thread_turn_finished_in(
    base_dir: &Path,
    outcome: &RelayTurnOutcome,
) -> Result<RelayAction, String> {
    let Some(mut relay) = find_running_relay_for_thread_in(base_dir, &outcome.thread_id)? else {
        return Ok(RelayAction::None);
    };
    let finished_leg = relay.current_leg;
    // Idempotency guard: never process the same turn_id twice.
    if relay.last_processed_for(finished_leg) == Some(outcome.turn_id.as_str()) {
        return Ok(RelayAction::None);
    }

    let from_thread = outcome.thread_id.clone();
    let to_thread = relay.opposite_thread().to_string();

    // Record processed turn_id immediately on the struct so SQLite persists it atomically.
    match finished_leg {
        RelayLeg::A => relay.last_processed_turn_a = Some(outcome.turn_id.clone()),
        RelayLeg::B => relay.last_processed_turn_b = Some(outcome.turn_id.clone()),
    }

    // 1. Approval / headless permission block -> pause immediately.
    if outcome.awaiting_approval
        || outcome
            .error_text
            .as_deref()
            .is_some_and(is_permission_or_approval_error)
    {
        let reason = outcome
            .error_text
            .clone()
            .unwrap_or_else(|| "Hilo esperando aprobación o bloqueado por permisos headless".into());
        relay.state = RelayState::Paused;
        relay.last_error = Some(reason.clone());
        save_relay_and_event_in(
            base_dir,
            &relay,
            &from_thread,
            &to_thread,
            &outcome.turn_id,
            "",
            "paused_permission",
            &reason,
        )?;
        return Ok(build_notify(
            &relay,
            format!("[Relay `{}` pausado] {reason}", relay.name),
            RelayState::Paused,
        ));
    }

    // 2. Error handling (rate-limit exponential backoff vs consecutive errors).
    if outcome.is_error {
        let err_msg = outcome
            .error_text
            .clone()
            .unwrap_or_else(|| "Error desconocido en turno".into());
        relay.consecutive_errors = relay.consecutive_errors.saturating_add(1);
        relay.last_error = Some(err_msg.clone());
        if is_rate_limit_error(&err_msg) && relay.consecutive_errors <= relay.max_consecutive_errors
        {
            let delay = backoff_secs_for_error(relay.consecutive_errors);
            save_relay_and_event_in(
                base_dir,
                &relay,
                &from_thread,
                &from_thread,
                &outcome.turn_id,
                "",
                "rate_limit_backoff",
                &format!("Backoff {delay}s por cuota/rate-limit: {err_msg}"),
            )?;
            let retry_prompt = "Continúa desde el último punto pendiente.".to_string();
            return Ok(RelayAction::Dispatch {
                relay_id: relay.id,
                target_thread_id: from_thread,
                prompt: retry_prompt,
                delay_secs: delay,
                round: relay.round,
                next_leg: finished_leg,
            });
        }
        let exhausted = relay.consecutive_errors >= relay.max_consecutive_errors;
        relay.state = if exhausted {
            RelayState::Failed
        } else {
            RelayState::Paused
        };
        save_relay_and_event_in(
            base_dir,
            &relay,
            &from_thread,
            &to_thread,
            &outcome.turn_id,
            "",
            if exhausted { "failed" } else { "paused_error" },
            &err_msg,
        )?;
        return Ok(build_notify(
            &relay,
            format!("[Relay `{}` detenido por error] {err_msg}", relay.name),
            relay.state,
        ));
    }

    // Success path: reset consecutive errors.
    relay.consecutive_errors = 0;
    relay.last_error = None;

    let raw_out = outcome.assistant_text.trim();
    if raw_out.is_empty() {
        let reason = "Salida vacía del asistente (loop repetido/vacío)".to_string();
        relay.state = RelayState::Paused;
        relay.last_error = Some(reason.clone());
        save_relay_and_event_in(
            base_dir,
            &relay,
            &from_thread,
            &to_thread,
            &outcome.turn_id,
            "",
            "paused_empty",
            &reason,
        )?;
        return Ok(build_notify(
            &relay,
            format!("[Relay `{}` pausado] {reason}", relay.name),
            RelayState::Paused,
        ));
    }

    let extracted = extract_fenced_block(raw_out, relay.extract_fenced_tag.as_deref());
    let out_hash = hash_output(&extracted);

    // 3. Stop phrase check.
    if let Some(phrase) = matches_stop_phrase(raw_out, &relay.stop_phrases) {
        relay.state = RelayState::Completed;
        let summary = format!("Frase de parada detectada: `{phrase}`");
        save_relay_and_event_in(
            base_dir,
            &relay,
            &from_thread,
            &to_thread,
            &outcome.turn_id,
            &out_hash,
            "completed_stop_phrase",
            &summary,
        )?;
        return Ok(build_notify(
            &relay,
            format!("[Relay `{}` completado] {summary}", relay.name),
            RelayState::Completed,
        ));
    }

    // 4. Repeated output hash detection for the same thread.
    let prev_hash = last_event_hash_for_thread_in(base_dir, &relay.id, &from_thread)?;
    if prev_hash.as_deref() == Some(out_hash.as_str()) {
        let reason = "loop repetido: salida idéntica al turno previo del mismo thread".to_string();
        relay.state = RelayState::Paused;
        relay.last_error = Some(reason.clone());
        save_relay_and_event_in(
            base_dir,
            &relay,
            &from_thread,
            &to_thread,
            &outcome.turn_id,
            &out_hash,
            "paused_repeated_loop",
            &reason,
        )?;
        return Ok(build_notify(
            &relay,
            format!("[Relay `{}` pausado] {reason}", relay.name),
            RelayState::Paused,
        ));
    }

    // 5. Increment round when B finishes (completing an A -> B pair).
    if finished_leg == RelayLeg::B {
        relay.round = relay.round.saturating_add(1);
    }

    // 6. Check max_rounds limit.
    if relay.round >= relay.max_rounds {
        relay.state = RelayState::Completed;
        let summary = format!("Alcanzó max_rounds ({}/{})", relay.round, relay.max_rounds);
        save_relay_and_event_in(
            base_dir,
            &relay,
            &from_thread,
            &to_thread,
            &outcome.turn_id,
            &out_hash,
            "completed_max_rounds",
            &summary,
        )?;
        return Ok(build_notify(
            &relay,
            format!("[Relay `{}` completado] {summary}", relay.name),
            RelayState::Completed,
        ));
    }

    // 7. Bounce to opposite leg.
    let next_leg = finished_leg.opposite();
    let template = match next_leg {
        RelayLeg::A => &relay.template_to_a,
        RelayLeg::B => &relay.template_to_b,
    };
    let next_prompt = render_template(template, &extracted);
    let preview: String = extracted.chars().take(160).collect();
    relay.current_leg = next_leg;
    save_relay_and_event_in(
        base_dir,
        &relay,
        &from_thread,
        &to_thread,
        &outcome.turn_id,
        &out_hash,
        "relayed",
        &preview,
    )?;

    Ok(RelayAction::Dispatch {
        relay_id: relay.id,
        target_thread_id: to_thread,
        prompt: next_prompt,
        delay_secs: relay.cooldown_secs,
        round: relay.round,
        next_leg,
    })
}

/// Boot Recovery al iniciar Cockpit: reanuda relays `running` cuyo turno terminó mientras Cockpit
/// estaba cerrado, o aplica `on_crash` (`retry_once` | `pause`) si murió a medias.
pub fn boot_recover_relays_in(base_dir: &Path) -> Result<Vec<RelayAction>, String> {
    let running: Vec<ChatRelay> = list_relays_in(base_dir, true)?
        .into_iter()
        .filter(|r| r.state == RelayState::Running)
        .collect();
    if running.is_empty() {
        return Ok(Vec::new());
    }
    let Some(ws) = load_workspace_state_in(base_dir) else {
        return Ok(Vec::new());
    };
    let mut actions = Vec::new();
    for relay in running {
        let expected_tid = relay.expected_thread().to_string();
        let Some(thread) = ws.threads.iter().find(|t| t.id == expected_tid) else {
            let _ = set_relay_state_in(
                base_dir,
                &relay.id,
                RelayState::Paused,
                Some(format!("Thread `{expected_tid}` no encontrado al reiniciar.")),
            );
            continue;
        };
        let last_ai = last_assistant_turn(thread);
        let last_tid_str = last_ai.map(|t| t.id.to_string());
        let already_processed =
            last_tid_str.as_deref() == relay.last_processed_for(relay.current_leg);

        if let Some(turn) = last_ai && !turn.was_active && !already_processed {
            // Turn finished while Cockpit was closed -> process normally!
            let outcome = RelayTurnOutcome {
                thread_id: expected_tid,
                turn_id: turn.id.to_string(),
                assistant_text: turn.markdown_text.clone(),
                is_error: turn.error_text.is_some(),
                error_text: turn.error_text.clone(),
                awaiting_approval: false,
            };
            let act = on_thread_turn_finished_in(base_dir, &outcome)?;
            if act != RelayAction::None {
                actions.push(act);
            }
        } else {
            // Turn crashed mid-flight or never produced a new assistant turn.
            match relay.on_crash {
                OnCrashPolicy::RetryOnce if relay.consecutive_errors == 0 => {
                    let mut updated = relay.clone();
                    updated.consecutive_errors = 1;
                    updated.last_error = Some("Reintento automático tras reinicio (on_crash=retry_once)".into());
                    save_relay_and_event_in(
                        base_dir,
                        &updated,
                        &expected_tid,
                        &expected_tid,
                        "boot-recovery",
                        "",
                        "boot_retry_once",
                        "Reintentando turno interrumpido tras reinicio",
                    )?;
                    let prompt = if relay.round == 0 && relay.current_leg == RelayLeg::A {
                        relay.initial_prompt_a.clone()
                    } else {
                        "Continúa donde quedó el último turno tras el reinicio.".to_string()
                    };
                    actions.push(RelayAction::Dispatch {
                        relay_id: relay.id,
                        target_thread_id: expected_tid,
                        prompt,
                        delay_secs: relay.cooldown_secs,
                        round: relay.round,
                        next_leg: relay.current_leg,
                    });
                }
                _ => {
                    let msg = "Pausado tras reinicio: turno incompleto (on_crash=pause o reintento agotado).".to_string();
                    let _ = set_relay_state_in(base_dir, &relay.id, RelayState::Paused, Some(msg.clone()));
                    let notify = build_notify(&relay, format!("[Relay `{}` pausado] {msg}", relay.name), RelayState::Paused);
                    if notify != RelayAction::None {
                        actions.push(notify);
                    }
                }
            }
        }
    }
    Ok(actions)
}
