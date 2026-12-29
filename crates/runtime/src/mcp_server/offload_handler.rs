//! Manejador MCP de `cockpit_offload` (multi-PC, Modo Juego y control seguro de chats locales).

use orchestrator_core::{AgentId, PermissionProfile};
use serde_json::{Value, json};

use super::*;

fn is_managed_child_chat() -> bool {
    std::env::var("COCKPIT_MANAGED_BY_BOT").as_deref() == Ok("1")
}

fn caller_bot_thread_id() -> Option<AgentId> {
    if std::env::var("COCKPIT_IS_ASSISTANT_BOT").as_deref() != Ok("1") {
        return None;
    }
    std::env::var("COCKPIT_THREAD_ID")
        .ok()
        .and_then(|raw| AgentId::from_uuid_str(raw.trim()))
}

fn clamped_dispatch_profile() -> Option<PermissionProfile> {
    match current_permission_profile() {
        PermissionProfile::SafeReadOnly => Some(PermissionProfile::SafeReadOnly),
        PermissionProfile::AcceptEdits => Some(PermissionProfile::AcceptEdits),
        PermissionProfile::FullAutoBypass => Some(PermissionProfile::FullAutoBypass),
    }
}

pub(super) fn handle_offload(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("status");
    let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or("");
    let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
    let peer = args.get("peer").and_then(Value::as_str);
    let project = args.get("project").and_then(Value::as_str);
    let thread_id = args.get("thread_id").and_then(Value::as_str);
    let title = args.get("title").and_then(Value::as_str);
    let model = args.get("model").and_then(Value::as_str);
    let effort = args.get("effort").and_then(Value::as_str);
    let focus = args.get("focus").and_then(Value::as_bool).unwrap_or(false);
    let max_turns = args
        .get("max_turns")
        .and_then(Value::as_u64)
        .unwrap_or(3) as usize;

    let mutating_chat_action = matches!(
        action,
        "dispatch" | "dispatch_local" | "steer_local" | "stop_local"
    );
    if mutating_chat_action && is_managed_child_chat() {
        return err_text(
            "Blocked: a chat dispatched by an assistant pet cannot spawn, steer, or stop other chats (anti-recursion guard).".into(),
        );
    }

    let owner_bot = caller_bot_thread_id();
    let profile = clamped_dispatch_profile();

    match action {
        "dispatch" => {
            if prompt.trim().is_empty() {
                return err_text("Missing `prompt` for `cockpit_offload(action:'dispatch')`.".into());
            }
            match crate::offload::dispatch_to_peer_ex(prompt, peer, project, thread_id, None) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "dispatch_local" => {
            if let Some(batch_val) = args.get("batch").and_then(Value::as_array) {
                let mut items = Vec::with_capacity(batch_val.len());
                for entry in batch_val {
                    let Ok(item) =
                        serde_json::from_value::<crate::offload::LocalBatchItem>(entry.clone())
                    else {
                        return err_text(
                            "Invalid `batch` entry: each item requires `{prompt, project?, thread_id?, title?, model?, effort?}`.".into(),
                        );
                    };
                    items.push(item);
                }
                return match crate::offload::dispatch_local_batch(&items, owner_bot, profile) {
                    Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                    Err(e) => err_text(e),
                };
            }
            let batch_id = owner_bot.map(|_| format!("single-{}", AgentId::new()));
            match crate::offload::dispatch_local_with_owner(
                prompt, project, thread_id, title, model, effort, profile, focus, owner_bot,
                batch_id,
            ) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "steer_local" => {
            let Some(tid) = thread_id.filter(|s| !s.trim().is_empty()) else {
                return err_text(
                    "Missing `thread_id` for `cockpit_offload(action:'steer_local')`.".into(),
                );
            };
            match crate::offload::steer_local(tid, prompt, owner_bot) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "stop_local" => {
            let Some(tid) = thread_id.filter(|s| !s.trim().is_empty()) else {
                return err_text(
                    "Missing `thread_id` for `cockpit_offload(action:'stop_local')`.".into(),
                );
            };
            match crate::offload::stop_local(tid, owner_bot) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "digest" => {
            let ids: Option<Vec<String>> = args
                .get("thread_ids")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                });
            let include_bots = args
                .get("include_bots")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let digest = crate::offload::digest_local_chats(ids.as_deref(), include_bots);
            ok_text(serde_json::to_string_pretty(&digest).unwrap_or_default())
        }
        "chats" => {
            let local_chats = crate::offload::inspect_local_chats(thread_id, max_turns);
            let remote_peers = crate::offload::inspect_remote_chats(peer, thread_id, max_turns)
                .unwrap_or_else(|e| json!({ "error": e }));
            let local_res = crate::resource_guard::snapshot();
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "game_mode": crate::offload::is_game_mode(),
                    "local_resources": local_res.label(),
                    "local_ram_pct": local_res.ram_used_pct,
                    "local_chats": local_chats,
                    "remote_peers": remote_peers,
                }))
                .unwrap_or_default(),
            )
        }
        "watch" => {
            let Some(tid) = thread_id.filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `thread_id` for `cockpit_offload(action:'watch')`.".into());
            };
            match crate::offload::watch_chat(tid, peer, max_turns.max(4)) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "game_mode" => {
            if let Some(enabled) = args.get("enabled").and_then(Value::as_bool)
                && let Err(e) = crate::offload::set_game_mode(enabled)
            {
                return err_text(e);
            }
            let current = crate::offload::is_game_mode();
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "game_mode": current,
                    "paired_peers": crate::remote_client::load_peers().len(),
                }))
                .unwrap_or_default(),
            )
        }
        _ => {
            let decision = crate::offload::evaluate_offload(prompt, force);
            let sccache = crate::offload::detect_sccache_path();
            let peers_health = crate::offload::list_peers_health();
            let lan_discovered = if peers_health.is_empty() {
                crate::remote_client::discover_lan_peers(350)
            } else {
                Vec::new()
            };
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "game_mode": crate::offload::is_game_mode(),
                    "decision": decision,
                    "sccache_detected": sccache,
                    "paired_peers": peers_health,
                    "lan_discovered": lan_discovered,
                }))
                .unwrap_or_default(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn managed_child_guard_blocks_recursive_chat_mutations() {
        let mutating = ["dispatch", "dispatch_local", "steer_local", "stop_local"];
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: serialized under ENV_LOCK in unit tests.
        unsafe { std::env::set_var("COCKPIT_MANAGED_BY_BOT", "1") };
        for act in mutating {
            let res = handle_offload(&json!({ "action": act, "prompt": "hi", "thread_id": AgentId::new().to_string() }));
            assert_eq!(res["isError"], true, "action `{act}` must be blocked in managed child");
            let txt = res["content"][0]["text"].as_str().unwrap_or("");
            assert!(txt.contains("anti-recursion"), "unexpected message for `{act}`: {txt}");
        }
        assert!(!pet_chat_manager_allowed(0));
        // Read-only digest stays allowed even inside managed child.
        let digest = handle_offload(&json!({ "action": "digest" }));
        assert!(digest["isError"].is_null(), "digest should succeed: {digest}");
        unsafe { std::env::remove_var("COCKPIT_MANAGED_BY_BOT") };
    }

    #[test]
    fn pet_chat_manager_env_gates_local_offload_only_at_depth_zero() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            std::env::remove_var("COCKPIT_MANAGED_BY_BOT");
            std::env::set_var("COCKPIT_PET_CHAT_MANAGER", "1");
        }
        assert!(pet_chat_manager_allowed(0));
        assert!(!pet_chat_manager_allowed(1));
        unsafe { std::env::remove_var("COCKPIT_PET_CHAT_MANAGER") };
        assert!(!pet_chat_manager_allowed(0));
    }
}
