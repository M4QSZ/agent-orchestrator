//! Pruebas unitarias del módulo de puentes MCP (`bridges`).

use std::collections::BTreeMap;

use super::tools::{sync_stable_mcp_binary, BLENDER_AUTOSTART_SCRIPT};
#[cfg(windows)]
use super::sync::find_windows_node_and_npx;
use super::*;

#[test]
fn builds_claude_and_codex_config_from_state() {
    let mut st = State::new();
    st.insert("playwright".into(), BridgeState { enabled: true, value: String::new() });
    st.insert("supabase".into(), BridgeState { enabled: true, value: "tok".into() });
    st.insert("database".into(), BridgeState { enabled: true, value: String::new() });
    let custom = vec![CustomBridge {
        id: "my-api".into(),
        name: "My API".into(),
        description: "Remote MCP".into(),
        kind: "http".into(),
        command_or_url: "https://example.com/mcp".into(),
        args: Vec::new(),
        env: BTreeMap::new(),
        enabled: true,
    }];
    let servers = build_all_servers(&st, &custom, false, false, false);
    let ids: Vec<&str> = servers.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, vec!["playwright", "supabase", "my-api"]);
    let json = servers_to_claude_json(&servers);
    assert!(json.contains("SUPABASE_ACCESS_TOKEN") && json.contains("https://example.com/mcp"));
    let codex = codex_overrides(&servers);
    assert!(codex.iter().any(|a| a.starts_with("mcp_servers.supabase.env={SUPABASE_ACCESS_TOKEN=\"tok\"")));
    assert!(codex.iter().any(|a| a.starts_with("mcp_servers.my_api.url=\"https://example.com/mcp\"")));
    let oc = servers_to_opencode_json(&servers);
    assert!(oc.contains("\"servers\"") && oc.contains("\"type\":\"local\"") && oc.contains("\"type\":\"remote\""));
}

#[test]
fn modernized_http_office_godot_and_work_browser_bridges_build_cleanly() {
    let mut st = State::new();
    st.insert("canva".into(), BridgeState { enabled: true, value: String::new() });
    st.insert("supabase".into(), BridgeState { enabled: true, value: String::new() });
    st.insert("github".into(), BridgeState { enabled: true, value: "ghp_test123".into() });
    st.insert("godot-mcp".into(), BridgeState { enabled: true, value: String::new() });
    st.insert("chrome-devtools".into(), BridgeState { enabled: true, value: String::new() });
    st.insert("google-workspace".into(), BridgeState { enabled: true, value: "cid:csec".into() });

    let servers = build_all_servers(&st, &[], false, false, false);
    let by_id = |id: &str| servers.iter().find(|s| s.id == id).unwrap();

    assert!(matches!(
        &by_id("canva").transport,
        ServerTransport::Http { url, headers } if url == "https://mcp.canva.com/mcp" && headers.is_empty()
    ));
    assert!(matches!(
        &by_id("supabase").transport,
        ServerTransport::Http { url, .. } if url == "https://mcp.supabase.com/mcp"
    ));
    assert!(matches!(
        &by_id("github").transport,
        ServerTransport::Http { url, headers }
            if url == "https://api.githubcopilot.com/mcp/"
                && headers.iter().any(|(k, v)| k == "Authorization" && v == "Bearer ghp_test123")
    ));
    if let ServerTransport::Stdio { args, .. } = &by_id("chrome-devtools").transport {
        assert!(!args.iter().any(|a| a.eq_ignore_ascii_case("--autoConnect")));
        assert!(args.iter().any(|a| a == "--userDataDir"));
    } else {
        panic!("chrome-devtools should be stdio");
    }
    if let ServerTransport::Stdio { env, .. } = &by_id("google-workspace").transport {
        assert!(env.iter().any(|(k, v)| k == "GOOGLE_OAUTH_CLIENT_ID" && v == "cid"));
        assert!(env.iter().any(|(k, v)| k == "GOOGLE_OAUTH_CLIENT_SECRET" && v == "csec"));
    } else {
        panic!("google-workspace should be stdio");
    }
    assert_eq!(normalize_bridge_id("godot"), "godot-mcp");
    assert_eq!(normalize_bridge_id("gmail"), "google-workspace");
}

#[test]
fn lean_mcp_skips_optional_bridges_and_keeps_cockpit() {
    let lean = active_servers_scoped(true, false, true);
    let ids: Vec<&str> = lean.iter().map(|s| s.id.as_str()).collect();
    assert!(ids.iter().all(|id| *id == "cockpit"));
    assert!(active_servers_scoped(false, false, true).is_empty());
    assert_eq!(normalize_bridge_id("roblox"), "roblox-studio");
    assert_eq!(normalize_bridge_id("chrome"), "chrome-devtools");
    assert!(active_bridge_guardrail_hint(false, false, false, 1).is_none());
    let all = active_bridge_guardrail_hint(true, true, true, 2).unwrap();
    assert!(all.lines().count() <= 5, "guardrail hint must be <= 5 lines: {all}");
    assert!(all.contains(".rbxlx") && all.contains("<=175") && all.contains("<=10k"));
    assert!(all.contains("host_limits.max_parallel_heavy_3d=2"));
    assert!(all.contains("browser-work-profile") && all.contains("127.0.0.1:9222"));
}

#[cfg(windows)]
#[test]
fn windows_npx_bridges_avoid_cmd_exe_when_node_installed() {
    if find_windows_node_and_npx().is_none() {
        return;
    }
    let mut st = State::new();
    st.insert("chrome-devtools".into(), BridgeState { enabled: true, value: String::new() });
    st.insert("playwright".into(), BridgeState { enabled: true, value: String::new() });
    let servers = build_all_servers(&st, &[], false, false, false);
    for s in servers {
        if let ServerTransport::Stdio { command, args, .. } = s.transport {
            assert!(
                !command.eq_ignore_ascii_case("cmd.exe") && !command.eq_ignore_ascii_case("cmd"),
                "bridge `{}` still uses cmd.exe: {command}",
                s.id
            );
            if s.id == "playwright" {
                let is_direct_or_npx = args
                    .first()
                    .is_some_and(|a| a.ends_with("cli.js") || a.ends_with("npx-cli.js"));
                assert!(is_direct_or_npx, "unexpected playwright args: {args:?}");
            }
        }
    }
}

#[test]
fn parses_standard_mcp_servers_json_cleanly() {
    let sample = r#"{
      "mcpServers": {
        "filesystem": {
          "command": "npx",
          "args": ["-y", "@modelcontextprotocol/server-filesystem", "."]
        },
        "remote-docs": {
          "url": "https://mcp.example.com/sse"
        }
      }
    }"#;
    let parsed = parse_mcp_servers_json(sample).unwrap();
    assert_eq!(parsed.len(), 2);
    assert!(parsed.iter().any(|b| b.id == "filesystem" && b.kind == "stdio" && b.command_or_url == "npx"));
    assert!(parsed.iter().any(|b| b.id == "remote-docs" && b.kind == "http" && b.command_or_url == "https://mcp.example.com/sse"));
}

#[test]
fn live_bridge_status_flags_disabled_and_redundant_windows_bridge() {
    assert_eq!(live_bridge_status("blender", false), "-");
    assert_eq!(live_bridge_status("windows", true), "redundant(usa cockpit pc_*)");
    assert_eq!(live_bridge_status("chrome-devtools", true), "ready");
    assert!(BLENDER_AUTOSTART_SCRIPT.contains("_blendermcp_ensure_server_running"));
    assert!(BLENDER_AUTOSTART_SCRIPT.contains("bpy.app.background"));
}

#[test]
fn sync_stable_mcp_binary_copies_and_updates_atomically() {
    let dir = std::env::temp_dir().join(format!(
        "cockpit_mcp_sync_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("orchestrator-ui.exe");
    let dst = dir.join("bin").join("cockpit-mcp.exe");
    std::fs::write(&src, b"v1-binary").unwrap();

    let got1 = sync_stable_mcp_binary(&src, &dst);
    assert_eq!(got1, dst);
    assert_eq!(std::fs::read(&dst).unwrap(), b"v1-binary");

    std::fs::write(&src, b"v2-updated-binary").unwrap();
    let got2 = sync_stable_mcp_binary(&src, &dst);
    assert_eq!(got2, dst);
    assert_eq!(std::fs::read(&dst).unwrap(), b"v2-updated-binary");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_anything_discovery_and_self_config_hints_are_lazy() {
    let dir = std::env::temp_dir().join(format!(
        "cockpit_cli_anything_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("cli-anything-gimp.exe"), b"").unwrap();
    std::fs::write(dir.join("cli-anything-obs"), b"").unwrap();
    std::fs::write(dir.join("cli-anything-hub.exe"), b"").unwrap();
    std::fs::write(dir.join("unrelated.exe"), b"").unwrap();

    let found = discover_cli_anything_in_dirs(&[dir.clone()]);
    assert_eq!(
        found,
        vec![
            ("gimp".into(), "cli-anything-gimp".into()),
            ("obs".into(), "cli-anything-obs".into()),
        ]
    );
    assert!(cli_anything_prompt_hint_from_list("corrige este bug en rust", &found).is_none());
    let gimp_hint = cli_anything_prompt_hint_from_list("recorta el sprite con gimp", &found).unwrap();
    assert!(gimp_hint.contains("cli-anything-gimp --json"));

    assert!(cockpit_self_config_hint("explica cómo funciona serde en rust").is_none());
    assert!(cockpit_self_config_hint("activa el puente de blender").is_some());
    assert!(cockpit_self_config_hint("cambia el tema a dracula y pon modo simple").is_some());

    let _ = std::fs::remove_dir_all(&dir);
}
