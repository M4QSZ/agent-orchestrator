//! Pruebas unitarias del lanzador de agentes, resolución CLI, políticas MCP y captura de medios.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use orchestrator_core::{AgentKind, AgentLaunchSpec, PermissionProfile};

use super::agy_settings::{
    antigravity_session_settings_payload, antigravity_session_settings_payload_with_denies,
};
use super::delegated::{RESULT_OK, wait_delegated_child};
use super::invocation::build_headless_invocation;
use super::invocation_engines::codex_bridge_args;
use super::proxy::{proxy_changes, uses_cockpit_proxy};
use super::pty::extract_opencode_stderr_error;
#[cfg(target_os = "windows")]
use super::proxy::CREATE_NO_WINDOW;
#[cfg(target_os = "windows")]
use super::resolve_cli::{NpmCmdTarget, parse_npm_cmd_target};
use super::resolve_cli::find_unix_cli_in;
use super::stream_meta::{
    extract_media_paths_from_stream_line, is_capture_media_path, is_internal_mcp_schema_path,
    terminal_headless_result_ok,
};
use super::worktree_diff::changed_files_between;

#[test]
fn extracts_opencode_stderr_usage_limit_error() {
    let log = r#"timestamp=2026-11-17T05:31:12Z level=ERROR run=x message="stream error" error.error="AI_APICallError: Free usage limit reached.""#;
    let parsed = extract_opencode_stderr_error(log).unwrap();
    assert!(parsed.contains("Free usage limit reached"));

    let groq_log = r#"timestamp=2026-11-17T14:09:36Z level=ERROR run=x message="stream error" error.error="AI_APICallError: Request too large for model `qwen/qwen3.8-27b` ... Limit 7000, Requested 11046""#;
    let groq_parsed = extract_opencode_stderr_error(groq_log).unwrap();
    assert_eq!(
        groq_parsed,
        "AI_APICallError: Request too large for model `qwen/qwen3.8-27b` ... Limit 7000, Requested 11046"
    );

    assert!(extract_opencode_stderr_error("timestamp=2026 level=INFO msg=ok").is_none());
}

#[test]
fn isolates_direct_engines_from_the_internal_proxy_only() {
    let proxy = "http://127.0.0.1:18080";
    for kind in [
        AgentKind::OpenCode,
        AgentKind::Antigravity,
        AgentKind::ClaudeCode,
        AgentKind::CodexCli,
    ] {
        let mut spec = AgentLaunchSpec::new(kind, "hola", PathBuf::new());
        spec.proxy_url = Some(proxy.into());
        let changes = proxy_changes(&spec, |key| match key {
            "HTTPS_PROXY" => Some(proxy.into()),
            "ALL_PROXY" => Some("http://other-proxy.local:8000".into()),
            _ => None,
        });
        if uses_cockpit_proxy(kind) {
            assert!(changes.contains(&("HTTPS_PROXY", Some(proxy.to_owned()))));
        } else {
            assert_eq!(changes, vec![("HTTPS_PROXY", None)]);
        }
    }
    assert!(uses_cockpit_proxy(AgentKind::Antigravity));
    assert!(uses_cockpit_proxy(AgentKind::ClaudeCode));
    assert!(uses_cockpit_proxy(AgentKind::CodexCli));
    assert!(!uses_cockpit_proxy(AgentKind::OpenCode));
}

#[cfg(target_os = "windows")]
#[test]
fn resolves_npm_cmd_native_exe_and_node_script() {
    let root = std::env::temp_dir().join(format!("npm-cmd-test-{}", std::process::id()));
    let bin_dir = root
        .join("node_modules")
        .join("@anthropic-ai")
        .join("claude-code")
        .join("bin");
    let js_dir = root.join("node_modules").join("opencode-ai").join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    std::fs::create_dir_all(&js_dir).unwrap();
    let exe = bin_dir.join("claude.exe");
    let js = js_dir.join("opencode.js");
    std::fs::write(&exe, b"MZ").unwrap();
    std::fs::write(&js, b"console.log(1)").unwrap();

    let claude_cmd = root.join("claude.cmd");
    std::fs::write(
        &claude_cmd,
        "\"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe\" %*\n",
    )
    .unwrap();
    assert_eq!(
        parse_npm_cmd_target(&claude_cmd),
        Some(NpmCmdTarget::NativeExe(exe))
    );

    let oc_cmd = root.join("opencode.cmd");
    std::fs::write(
        &oc_cmd,
        "\"%dp0%\\node_modules\\opencode-ai\\bin\\opencode.js\" %*\n",
    )
    .unwrap();
    assert!(matches!(
        parse_npm_cmd_target(&oc_cmd),
        Some(NpmCmdTarget::NodeScript { script, .. }) if script == js
    ));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn keeps_codex_prompt_separate_from_multiple_images() {
    let mut spec =
        AgentLaunchSpec::new(AgentKind::CodexCli, "describe las capturas", PathBuf::from("."));
    spec.attachments = vec![PathBuf::from("una captura.png"), PathBuf::from("otra.png")];
    for resume in [None, Some("thread-id")] {
        spec.resume_id = resume.map(str::to_owned);
        let (_, args, _) = build_headless_invocation(&spec).unwrap();
        let boundary = args.iter().position(|arg| arg == "--").unwrap();
        assert_eq!(
            &args[boundary - 4..boundary],
            ["--image", "una captura.png", "--image", "otra.png"]
        );
        assert_eq!(args[boundary + 1..].len(), if resume.is_some() { 2 } else { 1 });
        if let Some(session_id) = resume {
            assert_eq!(args[boundary + 1], session_id);
        }
        assert!(
            args.last().unwrap().contains("describe las capturas"),
            "prompt missing user text: {:?}",
            args.last()
        );
    }
}

#[test]
fn builds_headless_flags_for_claude_codex_and_antigravity() {
    let claude = AgentLaunchSpec::new(AgentKind::ClaudeCode, "fix bug", PathBuf::from("."));
    let (_, _, claude_cmd) = build_headless_invocation(&claude).unwrap();
    assert!(
        claude_cmd.starts_with("claude -p ") && claude_cmd.contains("fix bug"),
        "CMD={claude_cmd:?}"
    );
    assert!(claude_cmd.contains("--output-format stream-json"));
    assert!(claude_cmd.contains("--disable-slash-commands"));

    let codex = AgentLaunchSpec::new(AgentKind::CodexCli, "audit code", PathBuf::from("."));
    let (_, _, codex_cmd) = build_headless_invocation(&codex).unwrap();
    assert!(codex_cmd.contains("codex exec --json"));

    let mut agy = AgentLaunchSpec::new(AgentKind::Antigravity, "review app", PathBuf::from("."));
    let (_, _, agy_cmd) = build_headless_invocation(&agy).unwrap();
    assert!(
        agy_cmd.starts_with("agy -p ") && agy_cmd.contains("review app"),
        "CMD={agy_cmd:?}"
    );
    assert!(agy_cmd.contains("--output-format stream-json"));
    assert!(agy_cmd.contains("--disable-slash-commands"));
    assert!(!agy_cmd.contains("--dangerously-skip-permissions"));
    assert!(!agy_cmd.contains("accept-edits"));

    agy.permission_profile = PermissionProfile::SafeReadOnly;
    let (_, _, agy_ro_cmd) = build_headless_invocation(&agy).unwrap();
    assert!(agy_ro_cmd.contains("--mode plan"));
    assert!(agy_ro_cmd.contains("--settings"));
    assert!(agy_ro_cmd.contains("agy-readonly-settings.json"));
    assert!(!agy_ro_cmd.contains("--disable-slash-commands"));
    assert!(!agy_ro_cmd.contains("--dangerously-skip-permissions"));

    let mut codex_res = codex;
    codex_res.resume_id = Some("th-1".into());
    let (_, _, codex_res_cmd) = build_headless_invocation(&codex_res).unwrap();
    assert!(codex_res_cmd.contains("codex exec resume --json --skip-git-repo-check"));
    assert!(codex_res_cmd.contains("th-1"));

    let mut oc = AgentLaunchSpec::new(AgentKind::OpenCode, "check app", PathBuf::from("."));
    oc.model = Some("opencode/big-pickle".into());
    oc.pc_control = true;
    let (_, _, oc_first_cmd) = build_headless_invocation(&oc).unwrap();
    assert!(oc_first_cmd.contains("opencode run --format json --print-logs --log-level error"));
    assert!(!oc_first_cmd.contains("--pure"));
    assert!(!oc_first_cmd.contains("--variant"));
    assert!(oc_first_cmd.contains("--title cockpit"));
    assert!(!oc_first_cmd.contains("--auto"));
    assert!(oc_first_cmd.contains("-m opencode/big-pickle"));
    assert!(oc_first_cmd.contains("fs_patch"));

    oc.resume_id = Some("ses_123".into());
    let (_, _, oc_res_cmd) = build_headless_invocation(&oc).unwrap();
    assert!(oc_res_cmd.contains("--session ses_123"));
    assert!(oc_res_cmd.contains("fs_patch"));
    oc.effort = Some("medium".into());
    assert!(build_headless_invocation(&oc).unwrap().2.contains("opencode/big-pickle#medium"));
    oc.model = Some("opencode/big-pickle#high".into());
    assert!(!build_headless_invocation(&oc).unwrap().2.contains("#high#medium"));
}

#[test]
fn detects_newly_dirty_and_modified_files_between_snapshots() {
    use std::time::{Duration, UNIX_EPOCH};
    let mut before = std::collections::BTreeMap::new();
    before.insert(
        "already_dirty.rs".into(),
        Some((100, Some(UNIX_EPOCH + Duration::from_secs(10)))),
    );
    before.insert(
        "modified_dirty.rs".into(),
        Some((200, Some(UNIX_EPOCH + Duration::from_secs(20)))),
    );

    let mut after = std::collections::BTreeMap::new();
    after.insert(
        "already_dirty.rs".into(),
        Some((100, Some(UNIX_EPOCH + Duration::from_secs(10)))),
    );
    after.insert(
        "modified_dirty.rs".into(),
        Some((240, Some(UNIX_EPOCH + Duration::from_secs(25)))),
    );
    after.insert(
        "new_file.rs".into(),
        Some((50, Some(UNIX_EPOCH + Duration::from_secs(30)))),
    );

    assert_eq!(
        changed_files_between(&before, &after),
        vec!["modified_dirty.rs".to_string(), "new_file.rs".to_string()]
    );
}

#[test]
fn antigravity_readonly_settings_allow_mcp_and_deny_mutations() {
    let payload = antigravity_session_settings_payload(
        Some(Path::new(r"C:\Users\demo")),
        true,
        None,
    )
    .unwrap();
    let allow = payload["permissions"]["allow"].as_array().unwrap();
    let deny = payload["permissions"]["deny"].as_array().unwrap();
    assert!(allow.iter().any(|v| v.as_str() == Some("mcp(*)")));
    assert!(
        allow
            .iter()
            .any(|v| v.as_str() == Some("read_file(/Users/demo/.gemini/antigravity-cli/mcp)"))
    );
    assert!(deny.iter().any(|v| v.as_str() == Some("write_file(*)")));
    assert!(allow.iter().any(|v| v.as_str() == Some("command(Get-ChildItem)")));
    assert!(allow.iter().any(|v| v.as_str() == Some("unsandboxed(Get-ChildItem)")));
    assert!(
        allow
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.starts_with("unsandboxed(regex:(?i)(Get-ChildItem")))
    );
    assert!(deny.iter().any(|v| v.as_str() == Some("unsandboxed(regex:.*>.*)")));
    assert!(allow.iter().any(|v| v.as_str() == Some("command(rg)")));
    assert!(allow.iter().any(|v| v.as_str() == Some("command(git status)")));
    assert!(allow.iter().any(|v| v.as_str() == Some("command(gh run view)")));
    assert!(allow.iter().any(|v| v.as_str() == Some("unsandboxed(gh run view)")));
    assert!(deny.iter().any(|v| v.as_str() == Some("command(Remove-Item)")));
    assert!(deny.iter().any(|v| v.as_str() == Some("mcp(cockpit/fs_patch)")));
    assert!(deny.iter().any(|v| v.as_str() == Some("mcp(roblox-studio/save_place)")));
    assert!(!deny.iter().any(|v| v.as_str() == Some("mcp(roblox-studio/execute_luau)")));
    assert!(!deny.iter().any(|v| v.as_str() == Some("mcp(blender/execute_blender_code)")));
    assert!(!deny.iter().any(|v| v.as_str() == Some("mcp(roblox-studio/list_roblox_studios)")));

    let ro_scoped = antigravity_session_settings_payload(
        Some(Path::new(r"C:\Users\demo")),
        true,
        Some(&["roblox".to_string()]),
    )
    .unwrap();
    let ro_allow = ro_scoped["permissions"]["allow"].as_array().unwrap();
    let ro_deny = ro_scoped["permissions"]["deny"].as_array().unwrap();
    assert!(ro_allow.iter().any(|v| v.as_str() == Some("mcp(cockpit/fs_tree)")));
    assert!(ro_allow.iter().any(|v| v.as_str() == Some("mcp(cockpit/fs_search)")));
    assert!(!ro_deny.iter().any(|v| v.as_str() == Some("mcp(cockpit/*)")));
    assert!(ro_deny.iter().any(|v| v.as_str() == Some("mcp(blender/*)")));

    let scoped = antigravity_session_settings_payload(
        Some(Path::new(r"C:\Users\demo")),
        false,
        Some(&["roblox".to_string()]),
    )
    .unwrap();
    let sdeny = scoped["permissions"]["deny"].as_array().unwrap();
    assert!(sdeny.iter().any(|v| v.as_str() == Some("mcp(blender/*)")));
    assert!(sdeny.iter().any(|v| v.as_str() == Some("mcp(chrome-devtools/*)")));
    assert!(!sdeny.iter().any(|v| v.as_str() == Some("mcp(roblox-studio/*)")));

    let offline_rbx = antigravity_session_settings_payload_with_denies(
        Some(Path::new(r"C:\Users\demo")),
        false,
        None,
        &["roblox-studio"],
    )
    .unwrap();
    let odeny = offline_rbx["permissions"]["deny"].as_array().unwrap();
    assert!(odeny.iter().any(|v| v.as_str() == Some("mcp(roblox-studio/*)")));
}

#[test]
fn extracts_capture_media_paths_and_filters_internal_mcp_schemas() {
    let line = r#"{"event":"step_update","step_update":{"step_type":"tool","state":"DONE","tool_name":"call_mcp_tool","tool_info":{"parameters":{"ServerName":"roblox-studio","ToolName":"screen_capture"},"output":"Saved screenshot to C:\\Users\\demo\\AppData\\Local\\Temp\\media_0.jpg"}}}"#;
    let got = extract_media_paths_from_stream_line(line);
    assert_eq!(got, vec!["C:/Users/demo/AppData/Local/Temp/media_0.jpg"]);
    let tree_line = r#"{"event":"step_update","step_update":{"step_type":"tool","state":"DONE","tool_name":"call_mcp_tool","tool_info":{"parameters":{"ServerName":"cockpit","ToolName":"fs_tree"},"output":"_tex_pbr_m07/acanalada_col.jpg\n_tex_pbr_m07/acanalada_nrm.png"}}}"#;
    assert!(extract_media_paths_from_stream_line(tree_line).is_empty());
    assert!(is_capture_media_path("C:/tmp/media_0.jpg"));
    assert!(!is_capture_media_path("crates/runtime/src/mcp_server.rs"));
    assert!(is_internal_mcp_schema_path(
        r"C:\Users\demo\.gemini\antigravity-cli\mcp\roblox-studio\execute_luau.json"
    ));
    assert!(!is_internal_mcp_schema_path("C:/tmp/media_0.jpg"));
}

#[test]
fn terminal_headless_result_detects_completed_turns_without_false_positives() {
    assert_eq!(
        terminal_headless_result_ok(
            AgentKind::Antigravity,
            r#"{"event":"result","result":{"status":"SUCCESS","response":"OK"}}"#
        ),
        Some(true)
    );
    assert_eq!(
        terminal_headless_result_ok(
            AgentKind::Antigravity,
            r#"{"event":"result","result":{"status":"ERROR","error":"boom"}}"#
        ),
        Some(false)
    );
    assert_eq!(
        terminal_headless_result_ok(
            AgentKind::Antigravity,
            r#"{"event":"result","result":{"status":"RUNNING"}}"#
        ),
        None
    );
    assert_eq!(
        terminal_headless_result_ok(
            AgentKind::Antigravity,
            r#"{"event":"step_update","step_update":{"state":"DONE","step_type":"agent_response"}}"#
        ),
        None
    );
    assert_eq!(
        terminal_headless_result_ok(
            AgentKind::ClaudeCode,
            r#"{"type":"result","is_error":false,"result":"done"}"#
        ),
        Some(true)
    );
    assert_eq!(
        terminal_headless_result_ok(
            AgentKind::CodexCli,
            r#"{"type":"turn.completed","usage":{"input_tokens":10}}"#
        ),
        Some(true)
    );
    assert_eq!(
        terminal_headless_result_ok(
            AgentKind::OpenCode,
            r#"{"type":"step_finish","part":{"reason":"stop"}}"#
        ),
        None
    );
}

#[test]
fn wait_delegated_child_reaps_lingering_process_after_terminal_result() {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 20"]);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(CREATE_NO_WINDOW);
        }
        c
    } else {
        let mut c = std::process::Command::new("sh");
        c.args(["-c", "sleep 20"]);
        c
    };
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn lingering test child");
    let abort = std::sync::atomic::AtomicBool::new(false);
    let term = std::sync::atomic::AtomicU8::new(RESULT_OK);
    let last_act = std::sync::atomic::AtomicU64::new(0);
    let started = std::time::Instant::now();
    let (code, timed_out) = wait_delegated_child(
        &mut child,
        "test-run",
        15,
        std::time::Duration::from_millis(250),
        &abort,
        &term,
        false,
        started,
        &last_act,
        0,
    );
    assert_eq!(code, Some(0));
    assert!(!timed_out);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn coordinator_is_per_launch_and_never_inherited_by_remote_or_nested_runs() {
    let mut spec = AgentLaunchSpec::new(AgentKind::CodexCli, "check", std::env::temp_dir());
    assert!(!super::scoped_turn(&spec));
    assert!(!super::coordinator_enabled(&spec));
    spec.model = Some("gpt-6.3-astra".into());
    spec.effort = Some("max".into());
    spec.env.push(("COCKPIT_COORDINATOR".into(), "0".into()));
    for resume in [None, Some("resume-id".to_owned())] {
        spec.resume_id = resume;
        for enabled in [false, true] {
            spec.env[0].1 = if enabled { "1" } else { "0" }.into();
            let mut args = Vec::new();
            super::invocation_engines::push_codex_args(&mut args, &spec, "check", true, false);
            assert!(args.contains(&format!("features.multi_agent={enabled}")));
            assert!(args.contains(&"gpt-6.3-astra".to_owned()));
            assert!(args.contains(&"model_reasoning_effort=\"max\"".to_owned()));
            assert_eq!(args.last().unwrap(), "check");
            let mut cfg = serde_json::json!({"permission":{"edit":"deny"}});
            super::apply_opencode_policy(&mut cfg, &spec);
            assert_eq!(cfg["permission"]["edit"], "deny");
            assert_eq!(cfg["permission"]["task"] == "deny", !enabled);
        }
    }
    spec.env.push(("COCKPIT_PIN_MODEL".into(), "gpt-6.3-astra".into()));
    for (key, value) in [("COCKPIT_REMOTE_RUN", "1"), ("COCKPIT_DELEGATE_DEPTH", "2")] {
        spec.env.push((key.into(), value.into()));
        assert_eq!(super::coordinator_env(&spec), vec![("COCKPIT_COORDINATOR".to_owned(), "0".to_owned())]);
        spec.env.pop();
    }
}

#[test]
fn claude_blocks_native_workers_only_for_restricted_turns() {
    let mut spec = AgentLaunchSpec::new(AgentKind::ClaudeCode, "check", std::env::temp_dir());
    spec.resume_id = Some("existing".into());
    for flag in ["0", "1"] {
        spec.env = vec![("COCKPIT_COORDINATOR".into(), flag.into())];
        let mut args = Vec::new();
        super::invocation_engines::push_claude_args(&mut args, &spec, "check", None, false, true, false, false, false);
        assert_eq!(args.iter().any(|a| a == "--disallowedTools"), flag == "0");
        assert!(!args.iter().any(|a| a.contains("NotebookEdit")));
        assert!(args.iter().any(|a| a == "acceptEdits"));
        assert_eq!(args.iter().any(|a| a.contains("TeamCreate")), flag == "0");
        assert!(args.iter().any(|a| a == "--resume"));
    }
}

#[test]
fn remote_cli_avoids_personal_chrome_and_keeps_desktop_settings_intact() {
    use crate::bridges::{ServerSpec, ServerTransport};

    let mut spec = AgentLaunchSpec::new(AgentKind::CodexCli, "check", std::env::temp_dir());
    spec.browser = true;
    spec.permission_profile = PermissionProfile::SafeReadOnly;
    let mut servers = vec![ServerSpec {
        id: "playwright".into(),
        transport: ServerTransport::Stdio {
            command: "node".into(),
            args: vec!["cli.js".into(), "--cdp-endpoint".into(), "http://127.0.0.1:9222".into()],
            env: vec![],
        },
    }];
    let local = codex_bridge_args(&spec, &mut servers);
    assert!(local.iter().any(|arg| arg.contains("127.0.0.1:9222")));

    spec.env.push(("COCKPIT_REMOTE_RUN".into(), "1".into()));
    let remote = codex_bridge_args(&spec, &mut servers);
    assert!(!remote.iter().any(|arg| arg.contains("9222") || arg.contains("approval_mode")));
    assert!(remote.iter().any(|arg| arg.contains("playwright-work-profile")));

    spec.kind = AgentKind::ClaudeCode;
    let mut args = Vec::new();
    super::invocation_engines::push_claude_args(
        &mut args, &spec, "check", None, false, true, false, true, false,
    );
    assert!(!args.iter().any(|a| a == "--chrome"));
    assert!(args.iter().any(|a| a == "--strict-mcp-config"));

    spec.kind = AgentKind::OpenCode;
    let mut args = Vec::new();
    super::invocation_engines::push_opencode_args(&mut args, &spec, "check".into());
    assert!(args.iter().any(|a| a == "--standalone"));
    let mut cfg = serde_json::json!({
        "mcp":{"servers":{"playwright":{"command":["--cdp-endpoint","chrome"]}}},
        "permission":{"edit":"deny"}
    });
    super::apply_opencode_policy(&mut cfg, &spec);
    assert_eq!(cfg["permission"]["edit"], "deny");
    for id in ["chrome-devtools", "playwright"] {
        assert_eq!(cfg["mcp"]["servers"][id]["disabled"], true);
        assert_eq!(cfg["mcp"]["servers"][id]["command"], serde_json::json!([]));
    }
    assert!(!cfg.to_string().contains("--cdp-endpoint"));
}

#[test]
fn remote_agy_checks_the_actual_persisted_browser_target() {
    use super::invocation_engines::agy_personal_browser_config;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".gemini/config");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mcp_config.json");
    for (id, args, personal) in [
        ("chrome-devtools", vec!["--autoConnect"], true),
        ("chrome-devtools", vec!["--browserUrl=http://127.0.0.1:9222"], true),
        ("playwright", vec!["--cdp-endpoint", "chrome"], true),
        ("playwright", vec!["--cdp-endpoint", "http://127.0.0.1:9223"], false),
        ("playwright", vec!["--browser", "chrome", "--user-data-dir", "playwright-work-profile"], false),
    ] {
        let cfg = serde_json::json!({"mcpServers":{(id):{"args":args}}});
        std::fs::write(&path, cfg.to_string()).unwrap();
        assert_eq!(agy_personal_browser_config(home.path()), personal);
    }
}

#[test]
fn every_chat_engine_requests_progress_without_pc_control() {
    let dir = tempfile::tempdir().unwrap();
    for kind in [AgentKind::ClaudeCode, AgentKind::CodexCli, AgentKind::Antigravity, AgentKind::OpenCode] {
        let mut spec = AgentLaunchSpec::new(kind, "example", dir.path().to_path_buf());
        spec.pc_control = false;
        spec.lean_mcp = true;
        spec.permission_profile = PermissionProfile::SafeReadOnly;
        spec.env.push(("COCKPIT_THREAD_ID".into(), "demo".into()));
        let args = build_headless_invocation(&spec).unwrap().1.join(" ");
        assert!(args.contains("[Progress]") && args.contains("cockpit_tasks"), "{kind:?}");
        assert!(!args.contains("--pc-control"));
    }
}

#[test]
fn research_bridges_retain_the_clients_own_approval_policy() {
    let mut spec = AgentLaunchSpec::new(AgentKind::CodexCli, "QA", std::env::temp_dir());
    spec.permission_profile = PermissionProfile::AcceptEdits;
    let ids = ["firecrawl", "perplexity", "composio", "posthog"];
    let state = ids.into_iter().map(|id| (id.to_owned(), crate::bridges::BridgeState {
        enabled: true,
        ..Default::default()
    })).collect();
    let mut servers = crate::bridges::build_all_servers(&state, &[], false, false, false);
    let args = codex_bridge_args(&spec, &mut servers);
    for id in ids {
        assert!(args.iter().any(|s| s.starts_with(&format!("mcp_servers.{id}.url="))));
    }
    assert!(!args.iter().any(|s| s.contains("approval_mode")));
}

#[test]
fn approval_only_covers_scoped_coordinator_tools() {
    use crate::bridges::{ServerSpec, ServerTransport};
    let servers = || {
        [ServerSpec {
            id: "cockpit".into(),
            transport: ServerTransport::Stdio {
                command: "orchestrator-ui".into(),
                args: vec!["--mcp-bridge".into()],
                env: Vec::new(),
            },
        }]
    };
    let mut spec = AgentLaunchSpec::new(AgentKind::CodexCli, "test", std::env::temp_dir());
    spec.permission_profile = PermissionProfile::SafeReadOnly;
    spec.env.push(("COCKPIT_THREAD_ID".into(), "thread-1".into()));
    let plain = codex_bridge_args(&spec, &mut servers());
    assert!(plain.iter().any(|arg| arg.contains("cockpit_terminal_status.approval_mode=\"approve\"")));
    assert!(plain.iter().any(|arg| arg.contains("cockpit_timer.approval_mode=\"approve\"")));
    assert!(plain.iter().any(|arg| arg.contains("cockpit_tasks.approval_mode=\"approve\"")));
    assert!(plain.iter().any(|arg| arg.contains("cockpit_blender_audit.approval_mode=\"approve\"")));
    assert!(plain.iter().any(|arg| arg.contains("cockpit_roblox_audit.approval_mode=\"approve\"")));
    assert!(plain.iter().any(|arg| arg.contains("cockpit_unity_audit.approval_mode=\"approve\"")));
    assert!(plain.iter().any(|arg| arg.contains("cockpit_web_read.approval_mode=\"approve\"")));
    assert!(plain.iter().any(|arg| arg.contains("cockpit_doc.approval_mode=\"approve\"")));
    assert!(!plain.iter().any(|arg| arg.contains("cockpit_evolve.approval_mode=\"approve\"")));
    assert!(!plain.iter().any(|arg| arg.contains("cockpit_delegate_agent.approval_mode=\"approve\"")));
    assert!(!plain.iter().any(|arg| arg.contains("cockpit_offload.approval_mode=\"approve\"")));
    assert!(!plain.iter().any(|arg| arg.contains("fs_patch.approval_mode=\"approve\"")));
    assert!(!plain.iter().any(|arg| arg.contains("pc_run_command_queued.approval_mode=\"approve\"")));

    spec.env.push(("COCKPIT_COORDINATOR".into(), "1".into()));
    let scope = codex_bridge_args(&spec, &mut servers());
    assert!(scope.iter().any(|arg| arg.contains("cockpit_delegate_agent.approval_mode=\"approve\"")));
    assert!(scope.iter().any(|arg| arg.contains("cockpit_offload.approval_mode=\"approve\"")));
    assert!(scope.iter().any(|arg| arg.contains("cockpit_list_connections.approval_mode=\"approve\"")));
    assert!(scope.iter().any(|arg| arg.contains("cockpit_use_skill.approval_mode=\"approve\"")));
    assert!(scope.iter().any(|arg| arg.contains("fs_search.approval_mode=\"approve\"")));
    assert!(scope.iter().any(|arg| arg.contains("fs_graph.approval_mode=\"approve\"")));
    assert!(!scope.iter().any(|arg| arg.contains("fs_patch.approval_mode=\"approve\"")));
    assert!(!scope.iter().any(|arg| arg.contains("cockpit_colab.approval_mode=\"approve\"")));
    assert!(scope.iter().any(|arg| arg.contains("COCKPIT_COORD_WRITE=\"0\"")));
    assert_eq!(scope.iter().filter(|arg| arg.contains("approval_mode")).count(), 39);

    spec.permission_profile = PermissionProfile::AcceptEdits;
    spec.pc_control = true;
    let write_scope = codex_bridge_args(&spec, &mut servers());
    assert!(write_scope.iter().any(|arg| arg.contains("fs_patch.approval_mode=\"approve\"")));
    assert!(write_scope.iter().any(|arg| arg.contains("cockpit_self_rebuild.approval_mode=\"approve\"")));
    assert!(write_scope.iter().any(|arg| arg.contains("pc_list_windows.approval_mode=\"approve\"")));
    assert!(write_scope.iter().any(|arg| arg.contains("pc_ui_tree.approval_mode=\"approve\"")));
    assert!(write_scope.iter().any(|arg| arg.contains("pc_act.approval_mode=\"approve\"")));
    assert!(write_scope.iter().any(|arg| arg.contains("cockpit_settings.approval_mode=\"approve\"")));
    assert!(write_scope.iter().any(|arg| arg.contains("pc_run_command_queued.approval_mode=\"approve\"")));
    assert!(write_scope.iter().any(|arg| arg.contains("cockpit_generate_image.approval_mode=\"approve\"")));
    assert!(write_scope.iter().any(|arg| arg.contains("cockpit_colab.approval_mode=\"approve\"")));
    assert!(write_scope.iter().any(|arg| arg.contains("cockpit_suite_releases.approval_mode=\"approve\"")));
    assert!(!scope.iter().any(|arg| arg.contains("cockpit_suite_releases.approval_mode")));
    let mut without_pc = spec.clone();
    without_pc.pc_control = false;
    assert!(!codex_bridge_args(&without_pc, &mut servers()).iter()
        .any(|arg| arg.contains("cockpit_suite_releases.approval_mode")));
    assert_eq!(write_scope.iter().filter(|arg| arg.contains("approval_mode")).count(), 70);
    assert_eq!(write_scope.iter().filter(|arg| arg.contains("approval_mode"))
        .collect::<std::collections::HashSet<_>>().len(), 70);
    let mut turbo = spec.clone();
    turbo.permission_profile = PermissionProfile::FullAutoBypass;
    turbo.env.push(("COCKPIT_PIN_MODEL".into(), "gpt-6.3-astra".into()));
    turbo.env.push(("COCKPIT_PIN_EFFORT".into(), "max".into()));
    let local = codex_bridge_args(&turbo, &mut servers());
    assert!(local.iter().any(|a| a.contains("cockpit_memory.approval_mode")));
    assert!(local.iter().any(|a| a.contains("cluster.approval_mode")));
    assert!(!write_scope.iter().any(|a| a.contains("cluster.approval_mode")));
    assert!(local.iter().any(|a| a.contains("COCKPIT_PIN_EFFORT=\"max\"")));
    assert!(!local.iter().any(|a| a.contains("cockpit_browser.approval_mode")));
    turbo.env.push(("COCKPIT_REMOTE_RUN".into(), "1".into()));
    let remote = codex_bridge_args(&turbo, &mut servers());
    assert!(!remote.iter().any(|a| a.contains("cockpit_memory.approval_mode") || a.contains("COCKPIT_PIN_MODEL")));
    assert!(!remote.iter().any(|a| a.contains("cluster.approval_mode")));
    assert!(!remote.iter().any(|a| a.contains("cockpit_suite_releases.approval_mode")));

    spec.env.push(("COCKPIT_DELEGATE_DEPTH".into(), "1".into()));
    let nested = codex_bridge_args(&spec, &mut servers());
    assert!(nested.iter().any(|arg| arg.contains("fs_read_range.approval_mode=\"approve\"")));
    assert!(nested.iter().any(|arg| arg.contains("fs_patch.approval_mode=\"approve\"")));
    assert!(!nested.iter().any(|arg| arg.contains("cockpit_delegate_agent.approval_mode")));
    assert!(!nested.iter().any(|arg| arg.contains("cockpit_offload.approval_mode")));
    assert!(!nested.iter().any(|arg| arg.contains("cockpit_self_rebuild.approval_mode")));
    assert!(nested.iter().any(|arg| arg.contains("COCKPIT_DELEGATE_DEPTH")));
    assert!(nested.iter().any(|arg| arg.contains("cockpit_tasks.approval_mode")));
    assert!(!nested.iter().any(|arg| arg.contains("cockpit_suite_releases.approval_mode")));

    // Duplicate keys invalidate the inline TOML table, making Codex reject the entire config.
    for args in [&plain, &scope, &write_scope, &nested] {
        let env = args.iter().find(|a| a.starts_with("mcp_servers.cockpit.env=")).unwrap();
        assert_eq!(env.matches("COCKPIT_THREAD_ID=").count(), 1);
        assert!(env.contains("COCKPIT_THREAD_ID=\"thread-1\""));
    }

    let mut ext_servers = vec![
        ServerSpec {
            id: "cockpit".into(),
            transport: ServerTransport::Stdio {
                command: "orchestrator-ui".into(),
                args: vec!["--mcp-bridge".into()],
                env: Vec::new(),
            },
        },
        ServerSpec {
            id: "roblox-studio".into(),
            transport: ServerTransport::Stdio {
                command: "StudioMCP.exe".into(),
                args: vec!["--stdio".into()],
                env: Vec::new(),
            },
        },
    ];
    let mut ext_spec = AgentLaunchSpec::new(AgentKind::CodexCli, "test", std::env::temp_dir());
    ext_spec.permission_profile = PermissionProfile::SafeReadOnly;
    let ro_args = codex_bridge_args(&ext_spec, &mut ext_servers);
    assert!(!ro_args.iter().any(|arg| arg.contains("mcp_servers.roblox_studio.default_tools_approval_mode")));

    ext_spec.permission_profile = PermissionProfile::AcceptEdits;
    let edit_args = codex_bridge_args(&ext_spec, &mut ext_servers);
    assert!(!edit_args.iter().any(|arg| arg == "mcp_servers.roblox_studio.default_tools_approval_mode=\"approve\""));
}

#[test]
fn user_bin_dirs_are_used_only_when_path_misses_the_cli() {
    let home = tempfile::tempdir().unwrap();
    let local_bin = home.path().join(".local").join("bin");
    std::fs::create_dir_all(&local_bin).unwrap();
    std::fs::write(local_bin.join("claude"), b"").unwrap();
    let empty_path = tempfile::tempdir().unwrap();
    let path_var = std::env::join_paths([empty_path.path()]).unwrap();
    assert_eq!(
        find_unix_cli_in("claude", Some(&path_var), Some(home.path())),
        Some(local_bin.join("claude"))
    );
    let on_path = std::env::join_paths([local_bin.as_path()]).unwrap();
    assert_eq!(find_unix_cli_in("claude", Some(&on_path), Some(home.path())), None);
    assert_eq!(find_unix_cli_in("codex", Some(&path_var), Some(home.path())), None);
    assert_eq!(find_unix_cli_in("/usr/bin/claude", None, Some(home.path())), None);
}

#[test]
fn augment_child_path_includes_program_parent_dir_without_duplication() {
    let base_dir = tempfile::tempdir().unwrap();
    let tool_dir = tempfile::tempdir().unwrap();
    let fake_bin = tool_dir.path().join("opencode.exe");
    std::fs::write(&fake_bin, b"").unwrap();
    let base_path = std::env::join_paths([base_dir.path()]).unwrap();
    let augmented =
        super::resolve_cli::augment_child_path(Some(&base_path), &fake_bin.to_string_lossy())
            .unwrap();
    let dirs: Vec<PathBuf> = std::env::split_paths(&augmented).collect();
    assert!(dirs.iter().any(|d| d == base_dir.path()));
    assert!(dirs.iter().any(|d| d == tool_dir.path()));
    let count_tool = dirs.iter().filter(|d| *d == tool_dir.path()).count();
    assert_eq!(count_tool, 1);
}

#[test]
fn codex_stderr_mcp_logs_do_not_leak_into_markdown_delta() {
    let (tx, rx) = flume::unbounded();
    let mut state = orchestrator_core::agent::StreamParseState::default();
    let agent_id = orchestrator_core::AgentId::new();
    let err_line = r#"2026-12-10T02:06:38.681973Z ERROR rmcp::transport::worker: worker quit with fatal: Transport channel closed"#;
    let warn_line = r#"2026-12-10T02:06:38.682022Z  WARN codex_mcp_startup: MCP server unavailable server_name="slack""#;

    super::pty::emit_normalized_line(
        agent_id,
        AgentKind::CodexCli,
        orchestrator_core::StreamChannel::Stderr,
        err_line,
        &mut state,
        &tx,
    );
    super::pty::emit_normalized_line(
        agent_id,
        AgentKind::CodexCli,
        orchestrator_core::StreamChannel::Stderr,
        warn_line,
        &mut state,
        &tx,
    );

    let events: Vec<_> = rx.try_iter().collect();
    assert_eq!(events.len(), 2);
    for ev in events {
        match ev {
            orchestrator_core::RuntimeEvent::Agent(orchestrator_core::AgentEvent::AnsiOutput {
                channel,
                ..
            }) => assert_eq!(channel, orchestrator_core::StreamChannel::Stderr),
            other => panic!("Expected only AnsiOutput(Stderr), got {other:?}"),
        }
    }
}

#[test]
fn permission_profiles_produce_distinct_flags_across_agy_claude_and_codex() {
    use crate::bridges::{ServerSpec, ServerTransport};

    // Antigravity: Read vs Edit vs Turbo must be distinct.
    let mut agy = AgentLaunchSpec::new(AgentKind::Antigravity, "check repo", PathBuf::from("."));
    agy.permission_profile = PermissionProfile::SafeReadOnly;
    let (_, _, ro_cmd) = build_headless_invocation(&agy).unwrap();
    assert!(ro_cmd.contains("--mode plan"));
    assert!(ro_cmd.contains("agy-readonly-settings.json"));
    assert!(ro_cmd.contains("[Permissions: READ-ONLY]"));

    agy.permission_profile = PermissionProfile::AcceptEdits;
    let (_, _, edit_cmd) = build_headless_invocation(&agy).unwrap();
    assert!(edit_cmd.contains("agy-edit-settings.json"), "EDIT={edit_cmd}");
    assert!(edit_cmd.contains("[Permissions: EDIT]"));

    let edit_payload = super::agy_settings::antigravity_session_settings_payload_for_profile(
        Some(Path::new("/Users/demo")),
        PermissionProfile::AcceptEdits,
        None,
        &[],
        false,
    )
    .unwrap();
    let edit_allow = edit_payload["permissions"]["allow"].as_array().unwrap();
    assert!(edit_allow.iter().any(|v| v.as_str() == Some("mcp(cockpit/*)")));
    assert!(edit_allow.iter().any(|v| v.as_str() == Some("read_file(*)")));
    assert!(edit_allow.iter().any(|v| v.as_str() == Some("write_file(*)")));
    assert!(edit_allow.iter().any(|v| v.as_str() == Some("command(*)")));
    assert!(edit_allow.iter().any(|v| v.as_str() == Some("unsandboxed(*)")));
    assert!(edit_allow.iter().any(|v| v.as_str() == Some("command(regex:[\\s\\S]+)")));
    assert!(edit_allow.iter().any(|v| v.as_str() == Some("unsandboxed(regex:[\\s\\S]+)")));
    assert!(edit_allow.iter().any(|v| v.as_str() == Some("command(cargo)")));
    assert!(edit_allow.iter().any(|v| v.as_str() == Some("command(git)")));
    assert!(edit_allow.iter().any(|v| v.as_str() == Some("command(gh)")));
    let edit_deny = edit_payload["permissions"]["deny"].as_array().unwrap();
    assert!(edit_deny.iter().any(|v| v.as_str() == Some("command(rm -rf)")));
    assert!(edit_deny.iter().any(|v| v.as_str() == Some("unsandboxed(rm -rf)")));
    assert!(edit_deny.iter().any(|v| v.as_str() == Some("command(sudo)")));
    assert!(edit_deny.iter().any(|v| v.as_str() == Some("unsandboxed(sudo)")));
    assert!(edit_deny.iter().any(|v| v.as_str() == Some("unsandboxed(git push --force)")));
    assert!(edit_deny.iter().any(|v| v.as_str() == Some("write_file(/etc)")));
    assert!(edit_deny.iter().any(|v| v.as_str() == Some("read_file(/Users/demo/.ssh)")));
    assert!(edit_deny.iter().any(|v| v.as_str() == Some("write_file(/Users/demo/.ssh)")));
    assert!(!edit_deny.iter().any(|v| v.as_str() == Some("write_file(*)")));

    agy.permission_profile = PermissionProfile::FullAutoBypass;
    let (_, _, turbo_cmd) = build_headless_invocation(&agy).unwrap();
    assert!(turbo_cmd.contains("--dangerously-skip-permissions"));
    assert!(!turbo_cmd.contains("agy-edit-settings.json"));
    assert!(!turbo_cmd.contains("[Permissions: EDIT]"));

    // Claude Code in SafeReadOnly must use plan mode and never blanket-allow mutating MCP tools.
    let mut claude = AgentLaunchSpec::new(AgentKind::ClaudeCode, "inspect", PathBuf::from("."));
    claude.permission_profile = PermissionProfile::SafeReadOnly;
    let (_, _, claude_ro) = build_headless_invocation(&claude).unwrap();
    assert!(claude_ro.contains("--permission-mode plan"));
    assert!(claude_ro.contains("[Permissions: READ-ONLY]"));
    assert!(!claude_ro.contains("--allowedTools mcp__cockpit "));
    assert!(!claude_ro.contains("mcp__cockpit__fs_patch"));

    // Codex in SafeReadOnly must never approve pc_* tools even if pc_control=true,
    // and must forward COCKPIT_PERMISSION_PROFILE="read_only".
    let mut servers = [ServerSpec {
        id: "cockpit".into(),
        transport: ServerTransport::Stdio {
            command: "orchestrator-ui".into(),
            args: vec!["--mcp-bridge".into()],
            env: Vec::new(),
        },
    }];
    let mut codex = AgentLaunchSpec::new(AgentKind::CodexCli, "audit", std::env::temp_dir());
    codex.permission_profile = PermissionProfile::SafeReadOnly;
    codex.pc_control = true;
    let codex_args = codex_bridge_args(&codex, &mut servers);
    assert!(codex_args.iter().any(|a| a.contains("COCKPIT_PERMISSION_PROFILE=\"read_only\"")));
    assert!(!codex_args.iter().any(|a| a.contains("pc_act.approval_mode")));
    assert!(!codex_args.iter().any(|a| a.contains("pc_run_command_queued.approval_mode")));
}

#[test]
fn chat_and_project_rules_on_fresh_resumed_and_delegated_turns() {
    use crate::pinned_rules as rules;
    use crate::project_config::{ProjectConfig, save_project_config};
    let dir = tempfile::tempdir().unwrap();
    let id = orchestrator_core::AgentId::new().to_string();
    let mut spec = AgentLaunchSpec::new(AgentKind::CodexCli, "hola", dir.path().to_owned());
    spec.lean_mcp = true;
    spec.env.push(("COCKPIT_THREAD_ID".into(), id.clone()));
    rules::add_thread_rule(&id, "solo-alfa-123").unwrap();
    rules::add_project_learned_rule(dir.path(), "equipo-456").unwrap();
    let mut cfg = ProjectConfig::default();
    cfg.custom_instructions = Some("instrucciones-789".into());
    save_project_config(dir.path(), &cfg).unwrap();
    let prompt = |s: &AgentLaunchSpec| build_headless_invocation(s).unwrap().1.join(" ");
    for mode in 0..3 {
        if mode == 1 { spec.resume_id = Some("resumed".into()); }
        if mode == 2 {
            spec.resume_id = None;
            spec.env.push(("COCKPIT_DELEGATE_DEPTH".into(), "1".into()));
        }
        let args = prompt(&spec);
        if mode == 2 {
            assert!(!args.contains("[Host]"));
        }
        let expected_count = if mode == 1 { 0 } else { 1 };
        for rule in ["solo-alfa-123", "equipo-456", "instrucciones-789"] {
            assert_eq!(args.matches(rule).count(), expected_count, "mode {mode}, rule {rule}");
        }
    }
    spec.env[0].1 = orchestrator_core::AgentId::new().to_string();
    let other = prompt(&spec);
    rules::remove_thread_rules(&id);
    assert!(!other.contains("solo-alfa-123"));
    assert!(other.contains("equipo-456"));
}

#[test]
fn resumed_codex_chats_keep_tool_recovery_guidance() {
    let dir = tempfile::tempdir().unwrap();
    let mut spec = AgentLaunchSpec::new(
        AgentKind::CodexCli,
        "Roblox desktop window click",
        dir.path().to_path_buf(),
    );
    spec.pc_control = true;
    spec.lean_mcp = true;
    spec.permission_profile = PermissionProfile::FullAutoBypass;
    let fresh_args = build_headless_invocation(&spec).unwrap().1.join(" ");
    for text in ["list_roblox_studios", "cloud-services/data-stores.md", "physics/assemblies.md",
        "typeof", "input_required", "Shift alone", "AX only"]
    {
        assert!(fresh_args.contains(text), "fresh missing {text}");
    }
    // Non-desktop Codex prompt omits [Computer Use] / [Windows] (~1,007 chars saved).
    let mut code_only = AgentLaunchSpec::new(AgentKind::CodexCli, "fix typo in main.rs", dir.path().to_path_buf());
    code_only.pc_control = true;
    code_only.lean_mcp = true;
    let code_args = build_headless_invocation(&code_only).unwrap().1.join(" ");
    assert!(!code_args.contains("[Computer Use]"), "non-desktop Codex prompt should omit [Computer Use]");

    spec.resume_id = Some("demo".into());
    let resumed_args = build_headless_invocation(&spec).unwrap().1.join(" ");
    assert!(!resumed_args.contains("[Studio]"));
    assert!(!resumed_args.contains("[Computer Use]"));
}

#[test]
fn resumed_bridge_guidance_uses_active_connectors_and_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let mut spec = AgentLaunchSpec::new(AgentKind::CodexCli, "continúa", dir.path().to_path_buf());
    spec.permission_profile = PermissionProfile::AcceptEdits;
    spec.allowed_bridges = Some(vec!["cockpit".into(), "canva".into(), "chrome-devtools".into()]);
    let prompt = |spec: &AgentLaunchSpec| build_headless_invocation(spec).unwrap().1.pop().unwrap();
    let text = prompt(&spec);
    for token in ["validate_edit", "page_index", "locator_id", "replace_speaker_notes", "list_pages", "select_page", "upload_file"] {
        assert!(text.contains(token), "{token}");
    }
    spec.permission_profile = PermissionProfile::SafeReadOnly;
    assert!(!prompt(&spec).contains("validate_edit"));
    spec.permission_profile = PermissionProfile::AcceptEdits;
    spec.resume_id = Some("demo".into());
    let resumed = prompt(&spec);
    assert!(!resumed.contains("[Canva]") && !resumed.contains("[Chrome DevTools]"));
    spec.resume_id = None;
    spec.allowed_bridges = Some(vec!["cockpit".into()]);
    let text = prompt(&spec);
    assert!(!text.contains("[Canva]") && !text.contains("[Chrome DevTools]"));
}

#[test]
fn compact_resumed_prompts_deduplicate_static_blocks_and_emit_parallel_plan() {
    let dir = tempfile::tempdir().unwrap();
    let mut fresh = AgentLaunchSpec::new(AgentKind::ClaudeCode, "fix typo in app.rs", dir.path().to_path_buf());
    fresh.pc_control = true;
    fresh.lean_mcp = true;
    fresh.permission_profile = PermissionProfile::AcceptEdits;
    fresh.env.push(("COCKPIT_THREAD_ID".into(), "t-compact".into()));

    let fresh_prompt = build_headless_invocation(&fresh).unwrap().1[1].clone();
    assert!(!fresh_prompt.contains("[Suite]"), "plain coding task should omit [Suite]: {fresh_prompt}");
    assert!(fresh_prompt.contains("[Progress]") && fresh_prompt.contains("evidence"));

    let mut suite_fresh = fresh.clone();
    suite_fresh.prompt = "check Cockpit Suite release version".into();
    let suite_prompt = build_headless_invocation(&suite_fresh).unwrap().1[1].clone();
    assert!(suite_prompt.contains("[Suite]"));

    // Resumed turn for unrelated coding task omits [Suite] and uses compact [Permissions: EDIT].
    let mut resumed = fresh.clone();
    resumed.resume_id = Some("ses-compact-1".into());
    let resumed_prompt_1 = build_headless_invocation(&resumed).unwrap().1[1].clone();
    let resumed_prompt_2 = build_headless_invocation(&resumed).unwrap().1[1].clone();
    assert!(!resumed_prompt_1.contains("[Suite]"));
    assert!(resumed_prompt_1.contains("[Permissions: EDIT]"));
    assert!(resumed_prompt_1.len() < fresh_prompt.len());
    // Second consecutive resumed turn with unchanged host state omits duplicate [Host] line.
    assert!(!resumed_prompt_2.contains("[Host]"));

    // Coordinator turn with multi-task prompt injects [Parallel Plan] automatically.
    let mut coord = AgentLaunchSpec::new(
        AgentKind::ClaudeCode,
        "Please do:\n1. Fix loop_guard in crates/runtime\n2. Add unit tests in crates/core\n3. Update docs",
        dir.path().to_path_buf(),
    );
    coord.lean_mcp = true;
    coord.env.push(("COCKPIT_COORDINATOR".into(), "1".into()));
    coord.env.push(("COCKPIT_THREAD_ID".into(), "t-coord".into()));
    let coord_prompt = build_headless_invocation(&coord).unwrap().1[1].clone();
    assert!(coord_prompt.contains("[Coordinator]"));
    assert!(coord_prompt.contains("[Parallel Plan]"));
}

#[test]
fn all_engines_use_the_selected_access_on_fresh_and_resumed_turns() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, flag) in [
        (AgentKind::CodexCli, "--dangerously-bypass-approvals-and-sandbox"),
        (AgentKind::ClaudeCode, "--dangerously-skip-permissions"),
        (AgentKind::Antigravity, "--dangerously-skip-permissions"),
        (AgentKind::OpenCode, "--auto"),
    ] {
        for resume in [None, Some("fake-session".to_owned())] {
            let mut spec = AgentLaunchSpec::new(kind, "test", dir.path().to_path_buf());
            spec.env.push(("COCKPIT_THREAD_ID".into(), "test-chat".into()));
            spec.env.push(("COCKPIT_INTERACTIVE_APPROVAL".into(), "high".into()));
            spec.resume_id = resume;
            for (profile, approval) in [(PermissionProfile::SafeReadOnly, "0"),
                (PermissionProfile::AcceptEdits,"high"), (PermissionProfile::FullAutoBypass,"0")] {
                spec.permission_profile = profile;
                let (_, args, _) = build_headless_invocation(&spec).unwrap();
                assert_eq!(args.iter().any(|arg| arg == flag), profile == PermissionProfile::FullAutoBypass);
                assert_eq!(super::access_env(&spec)[1].1, approval);
                if profile == PermissionProfile::AcceptEdits {
                    if kind == AgentKind::CodexCli {
                        assert!(args.iter().any(|a| a.contains("workspace-write")));
                    }
                    if kind == AgentKind::ClaudeCode {
                        assert!(args.iter().any(|a| a == "acceptEdits"));
                    }
                }
                assert_eq!(args.iter().any(|arg| arg.contains("[Permissions: TURBO]")), profile == PermissionProfile::FullAutoBypass);
            }
        }
    }
}

#[test]
fn optional_bridge_filter_keeps_local_tools_with_chat_profile() {
    for kind in [AgentKind::ClaudeCode, AgentKind::CodexCli, AgentKind::OpenCode, AgentKind::Antigravity] {
        let mut spec = AgentLaunchSpec::new(kind, "test", std::env::temp_dir());
        spec.env.push(("COCKPIT_THREAD_ID".into(),"local-fixture".into()));
        spec.allowed_bridges = Some(vec!["test-only-filter".into()]);
        spec.pc_control = true;
        for profile in [PermissionProfile::FullAutoBypass,PermissionProfile::SafeReadOnly] {
            spec.permission_profile = profile;
            let (pc, allowed) = super::turn_server_policy(&spec);
            assert_eq!(allowed.unwrap(), ["test-only-filter", "cockpit"]);
            assert_eq!(pc, profile == PermissionProfile::FullAutoBypass);
        }
        spec.permission_profile = PermissionProfile::FullAutoBypass;
        spec.env.push(("COCKPIT_REMOTE_RUN".into(), "1".into()));
        let (pc, allowed) = super::turn_server_policy(&spec);
        assert!(!pc);
        assert_eq!(allowed.unwrap(), ["test-only-filter"]);
    }
}

#[test]
fn codemode_whitelists_agy_lean_deny_and_resumed_coordinator_dedup() {
    use crate::bridges::{ServerSpec, ServerTransport};
    let dir = tempfile::tempdir().unwrap();

    // 1. Claude SafeReadOnly allows cockpit_search + cockpit_execute.
    let claude_ro_tools = super::invocation_engines::claude_readonly_allowed_tools(true, false);
    assert!(claude_ro_tools.iter().any(|t| t == "mcp__cockpit__cockpit_search"));
    assert!(claude_ro_tools.iter().any(|t| t == "mcp__cockpit__cockpit_execute"));

    // 2. Codex nested subagent approves cockpit_search + cockpit_execute and forwards COCKPIT_MCP_PROFILE.
    let mut codex_sub = AgentLaunchSpec::new(AgentKind::CodexCli, "inspect", dir.path().to_path_buf());
    codex_sub.lean_mcp = true;
    codex_sub.env.push(("COCKPIT_DELEGATE_DEPTH".into(), "1".into()));
    codex_sub.env.push(("COCKPIT_MCP_PROFILE".into(), "codemode".into()));
    let mut servers = [ServerSpec {
        id: "cockpit".into(),
        transport: ServerTransport::Stdio {
            command: "orchestrator-ui".into(),
            args: vec!["--mcp-bridge".into()],
            env: Vec::new(),
        },
    }];
    let codex_args = codex_bridge_args(&codex_sub, &mut servers).join(" ");
    assert!(codex_args.contains("mcp_servers.cockpit.tools.cockpit_search.approval_mode=\"approve\""));
    assert!(codex_args.contains("mcp_servers.cockpit.tools.cockpit_execute.approval_mode=\"approve\""));
    assert!(codex_args.contains("COCKPIT_MCP_PROFILE=\"codemode\""));

    // 3. AGY lean turn passes --settings denying external bridges while keeping cockpit,
    // and AGY SafeReadOnly scoped bridges allow cockpit_search/cockpit_execute.
    let mut agy_lean = AgentLaunchSpec::new(AgentKind::Antigravity, "fix code", dir.path().to_path_buf());
    agy_lean.lean_mcp = true;
    agy_lean.permission_profile = PermissionProfile::FullAutoBypass;
    let agy_args = build_headless_invocation(&agy_lean).unwrap().1;
    let settings_ix = agy_args.iter().position(|a| a == "--settings").expect("agy lean --settings");
    let settings_json = std::fs::read_to_string(&agy_args[settings_ix + 1]).unwrap();
    assert!(settings_json.contains("mcp(blender/*)"));
    assert!(settings_json.contains("mcp(roblox-studio/*)"));
    assert!(!settings_json.contains("mcp(cockpit/*)"));

    let ro_scoped = antigravity_session_settings_payload(None, true, Some(&["blender".into()])).unwrap();
    let allow = ro_scoped["permissions"]["allow"].to_string();
    assert!(allow.contains("mcp(cockpit/cockpit_search)"));
    assert!(allow.contains("mcp(cockpit/cockpit_execute)"));

    // 4. Resumed coordinator turn does NOT re-inject [Coordinator] boilerplate.
    let mut resumed_coord = AgentLaunchSpec::new(AgentKind::ClaudeCode, "sigue", dir.path().to_path_buf());
    resumed_coord.lean_mcp = true;
    resumed_coord.resume_id = Some("ses-coord-resume".into());
    resumed_coord.env.push(("COCKPIT_COORDINATOR".into(), "1".into()));
    resumed_coord.env.push(("COCKPIT_THREAD_ID".into(), "t-coord-resume".into()));
    let resumed_prompt = build_headless_invocation(&resumed_coord).unwrap().1[1].clone();
    assert!(!resumed_prompt.contains("[Coordinator]"));
}

#[test]
fn mcp_gate_env_emits_lean_selective_and_deny_vars() {
    use crate::bridges::mcp_gate::{ENV_ALLOWED, ENV_DENY, ENV_GATE, ENV_LEAN};

    let dir = tempfile::tempdir().unwrap();

    // 1. Lean turn -> COCKPIT_MCP_GATE=1, COCKPIT_LEAN_MCP=1, no COCKPIT_ALLOWED_BRIDGES.
    let mut lean = AgentLaunchSpec::new(AgentKind::Antigravity, "fix rust bug", dir.path().to_path_buf());
    lean.lean_mcp = true;
    let env_lean = super::invocation::mcp_gate_env(&lean);
    assert!(env_lean.iter().any(|(k, v)| *k == ENV_GATE && v == "1"));
    assert!(env_lean.iter().any(|(k, v)| *k == ENV_LEAN && v == "1"));
    assert!(!env_lean.iter().any(|(k, _)| *k == ENV_ALLOWED));

    // 2. Selective allowed_bridges -> COCKPIT_MCP_GATE=1, COCKPIT_ALLOWED_BRIDGES=cockpit,blender.
    let mut sel = AgentLaunchSpec::new(AgentKind::Antigravity, "edit mesh in blender", dir.path().to_path_buf());
    sel.env.push(("COCKPIT_THREAD_ID".into(), "t-gate-sel".into()));
    sel.allowed_bridges = Some(vec!["blender".into()]);
    let env_sel = super::invocation::mcp_gate_env(&sel);
    assert!(env_sel.iter().any(|(k, v)| *k == ENV_GATE && v == "1"));
    assert!(!env_sel.iter().any(|(k, _)| *k == ENV_LEAN));
    assert!(env_sel.iter().any(|(k, v)| *k == ENV_ALLOWED && v == "cockpit,blender"));

    // 3. Project config with enabled_bridges=["blender"] emits COCKPIT_ALLOWED_BRIDGES without COCKPIT_LEAN_MCP.
    let mut proj_cfg = crate::project_config::ProjectConfig::default();
    proj_cfg.enabled_bridges = vec!["blender".into()];
    crate::project_config::save_project_config(dir.path(), &proj_cfg).unwrap();
    let proj_spec = AgentLaunchSpec::new(AgentKind::Antigravity, "abre escena", dir.path().to_path_buf());
    let env_proj = super::invocation::mcp_gate_env(&proj_spec);
    assert!(env_proj.iter().any(|(k, v)| *k == ENV_GATE && v == "1"));
    assert!(!env_proj.iter().any(|(k, _)| *k == ENV_LEAN));
    assert!(env_proj.iter().any(|(k, v)| *k == ENV_ALLOWED && v.contains("blender")));
    assert!(!env_proj.iter().any(|(k, _)| *k == ENV_DENY));
}

#[test]
fn antigravity_never_emits_effort_flag_when_model_already_encodes_effort_suffix() {
    let dir = std::env::temp_dir();
    for (model, effort) in [
        ("gemini-4-neon-medium", "high"),
        ("gemini-4-neon-high", "medium"),
        ("gemini-helium-medium", "high"),
        ("claude-opus-5-5-high", "low"),
        ("gemini-pro-orchestrator-neon", "high"),
    ] {
        let mut spec = AgentLaunchSpec::new(AgentKind::Antigravity, "check", dir.clone());
        spec.model = Some(model.into());
        spec.effort = Some(effort.into());
        spec.env.push(("COCKPIT_COORDINATOR".into(), "1".into()));
        let (_, args, _) = super::build_headless_invocation(&spec).unwrap();
        assert!(
            args.windows(2).any(|w| w[0] == "--model" && w[1] == model),
            "expected --model {model} in {args:?}"
        );
        assert!(
            !args.iter().any(|a| a == "--effort"),
            "must omit --effort when model `{model}` already encodes effort: {args:?}"
        );
    }

    let mut bare = AgentLaunchSpec::new(AgentKind::Antigravity, "check", dir);
    bare.model = Some("gemini-4-neon".into());
    bare.effort = Some("high".into());
    let (_, args, _) = super::build_headless_invocation(&bare).unwrap();
    assert!(args.windows(2).any(|w| w[0] == "--model" && w[1] == "gemini-4-neon"));
    assert!(args.windows(2).any(|w| w[0] == "--effort" && w[1] == "high"));
}
