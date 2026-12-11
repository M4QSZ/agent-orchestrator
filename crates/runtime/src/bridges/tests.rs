//! Pruebas unitarias del módulo de puentes MCP (`bridges`).

use std::collections::BTreeMap;

use super::sync::{reconcile_chrome_devtools_args, reconcile_playwright_args};
use super::tools::{
    BLENDER_AUTOSTART_SCRIPT, is_cdp_http_live_on_port, parse_devtools_active_port,
    personal_chrome_remote_debugging_port_from, sync_stable_mcp_binary,
};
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
    assert!(
        all.contains("browser-work-profile")
            && all.contains(&format!("127.0.0.1:{CHROME_WORK_CDP_PORT}"))
    );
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

#[test]
fn cdp_http_probe_validates_json_version_and_rejects_404() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    // 1. Mock real Chrome Trabajo CDP HTTP 200 with webSocketDebuggerUrl.
    let ok_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ok_port = ok_listener.local_addr().unwrap().port();
    let ok_thread = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = ok_listener.accept() {
            let mut req = [0u8; 256];
            let _ = stream.read(&mut req);
            let body = r#"{"Browser":"Chrome/145","webSocketDebuggerUrl":"ws://127.0.0.1/devtools/browser/abc"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    assert!(is_cdp_http_live_on_port(ok_port));
    let _ = ok_thread.join();

    // 2. Mock Chrome 144+ personal `chrome://inspect/#remote-debugging` returning HTTP 404.
    let err_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let err_port = err_listener.local_addr().unwrap().port();
    let err_thread = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = err_listener.accept() {
            let mut req = [0u8; 256];
            let _ = stream.read(&mut req);
            let _ = stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    assert!(!is_cdp_http_live_on_port(err_port));
    let _ = err_thread.join();

    // 3. Closed loopback port must return false.
    let closed_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let closed_port = closed_listener.local_addr().unwrap().port();
    drop(closed_listener);
    assert!(!is_cdp_http_live_on_port(closed_port));
}

#[test]
fn personal_chrome_devtools_active_port_validates_format_and_live_socket() {
    use std::net::TcpListener;

    assert_eq!(
        parse_devtools_active_port("9222\n/devtools/browser/abc-123\n"),
        Some((9222, "/devtools/browser/abc-123".to_string()))
    );
    assert_eq!(parse_devtools_active_port("0\n/devtools/browser/abc\n"), None);
    assert_eq!(parse_devtools_active_port("9222\n/not-devtools\n"), None);
    assert_eq!(parse_devtools_active_port(""), None);

    let dir = std::env::temp_dir().join(format!(
        "cockpit_chrome_dtap_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Live loopback socket -> detected.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let live_port = listener.local_addr().unwrap().port();
    std::fs::write(
        dir.join("DevToolsActivePort"),
        format!("{live_port}\n/devtools/browser/11111111-2222-3333-4444-555555555555\n"),
    )
    .unwrap();
    assert_eq!(personal_chrome_remote_debugging_port_from(&dir), Some(live_port));

    // Stale file after Chrome closes -> rejected (poll briefly in case macOS kernel
    // keeps the dropped loopback socket's half-open backlog alive for a few ms).
    drop(listener);
    let mut closed_detected = false;
    for _ in 0..10 {
        if personal_chrome_remote_debugging_port_from(&dir).is_none() {
            closed_detected = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(closed_detected, "stale DevToolsActivePort should be rejected after listener closes");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reconcile_browser_mcp_args_handles_isolated_personal_and_work_modes() {
    let work_dir = std::path::Path::new(r"C:\Users\Test\AppData\Local\agent-orchestrator\browser-work-profile");
    let pw_dir = std::path::Path::new(r"C:\Users\Test\AppData\Local\agent-orchestrator\playwright-work-profile");

    // 1. Stale `:9222` + unsupported `--disable-blink-features=AutomationControlled` heal cleanly.
    let mut cd_args = vec![
        "--exec-hidden".into(),
        "node.exe".into(),
        "chrome-devtools-mcp.js".into(),
        "--autoConnect".into(),
        "--browserUrl=http://127.0.0.1:9222".into(),
        "--chrome-arg=--disable-blink-features=AutomationControlled".into(),
    ];
    assert!(reconcile_chrome_devtools_args(
        &mut cd_args,
        ChromeAttachMode::IsolatedProfile,
        work_dir
    ));
    assert!(!cd_args.iter().any(|a| a.contains("9222") || a.contains("autoConnect")));
    assert!(cd_args.iter().any(|a| a == "--userDataDir"));
    assert!(cd_args.iter().any(|a| a == "--ignore-default-chrome-arg=--enable-automation"));
    assert!(!cd_args.iter().any(|a| a.contains("AutomationControlled")));
    assert!(cd_args.iter().any(|a| a == "--no-usage-statistics"));
    assert!(cd_args.iter().any(|a| a == "--no-page-id-routing"));
    assert!(cd_args.iter().any(|a| a == "--allow-unrestricted-paths"));

    // 2. Switches to `--autoConnect` when user's open Chrome has `chrome://inspect/#remote-debugging` ON.
    assert!(reconcile_chrome_devtools_args(
        &mut cd_args,
        ChromeAttachMode::PersonalAutoConnect(9222),
        work_dir
    ));
    assert!(cd_args.iter().any(|a| a == "--autoConnect"));
    assert!(cd_args.iter().any(|a| a == "--no-page-id-routing"));
    assert!(cd_args.iter().any(|a| a == "--allow-unrestricted-paths"));
    assert!(!cd_args.iter().any(|a| {
        a == "--userDataDir"
            || a.starts_with("--browserUrl")
            || a == "--ignore-default-chrome-arg=--enable-automation"
            || a.contains("AutomationControlled")
    }));

    // 3. Switches cleanly to live `:9223` when Work Chrome is live.
    assert!(reconcile_chrome_devtools_args(
        &mut cd_args,
        ChromeAttachMode::WorkCdp,
        work_dir
    ));
    assert!(cd_args.iter().any(|a| a == &format!("--browserUrl=http://127.0.0.1:{CHROME_WORK_CDP_PORT}")));
    assert!(cd_args.iter().any(|a| a == "--no-page-id-routing"));
    assert!(cd_args.iter().any(|a| a == "--allow-unrestricted-paths"));
    assert!(!cd_args.iter().any(|a| a == "--userDataDir" || a == "--autoConnect"));

    // 4. Custom remote CDP URL and explicit routing/workspace flags configured by the user are preserved untouched.
    let mut custom_cd = vec![
        "chrome-devtools-mcp.js".into(),
        "--no-usage-statistics".into(),
        "--no-page-id-routing".into(),
        "--allow-unrestricted-paths".into(),
        "--browserUrl=http://192.168.1.50:9222".into(),
    ];
    assert!(!reconcile_chrome_devtools_args(
        &mut custom_cd,
        ChromeAttachMode::IsolatedProfile,
        work_dir
    ));
    let mut explicit_routing_cd = vec![
        "chrome-devtools-mcp.js".into(),
        "--no-usage-statistics".into(),
        "--page-id-routing".into(),
        "--workspace=/tmp".into(),
        "--browserUrl=http://192.168.1.50:9222".into(),
    ];
    assert!(!reconcile_chrome_devtools_args(
        &mut explicit_routing_cd,
        ChromeAttachMode::IsolatedProfile,
        work_dir
    ));
    assert!(!ffmpeg_install_hint().is_empty());

    // 5. Playwright: stale `:9222` heals to `--browser chrome --user-data-dir`.
    let mut pw_args = vec![
        "--exec-hidden".into(),
        "node.exe".into(),
        "cli.js".into(),
        "--cdp-endpoint".into(),
        "http://127.0.0.1:9222".into(),
    ];
    assert!(reconcile_playwright_args(
        &mut pw_args,
        ChromeAttachMode::IsolatedProfile,
        pw_dir,
        true
    ));
    assert!(!pw_args.iter().any(|a| a.contains("9222") || a == "--cdp-endpoint"));
    assert!(pw_args.windows(2).any(|w| w == ["--browser", "chrome"]));
    assert!(pw_args.iter().any(|a| a == "--user-data-dir"));

    // 6. Playwright: attaches to user's open Chrome via `--cdp-endpoint chrome` (reads `DevToolsActivePort`).
    assert!(reconcile_playwright_args(
        &mut pw_args,
        ChromeAttachMode::PersonalAutoConnect(9222),
        pw_dir,
        true
    ));
    assert!(pw_args.windows(2).any(|w| w == ["--cdp-endpoint", "chrome"]));
    assert!(!pw_args.iter().any(|a| a == "--user-data-dir" || a == "--browser"));

    // 7. Playwright: switches cleanly from `chrome` to Work Chrome `:9223`.
    assert!(reconcile_playwright_args(
        &mut pw_args,
        ChromeAttachMode::WorkCdp,
        pw_dir,
        true
    ));
    assert!(pw_args.windows(2).any(|w| w[0] == "--cdp-endpoint" && w[1] == format!("http://127.0.0.1:{CHROME_WORK_CDP_PORT}")));
    assert!(!pw_args.iter().any(|a| a == "--user-data-dir" || a == "--browser"));
}

#[test]
fn scarlet_bridge_builds_stdio_mcp_and_parses_remote_url_token() {
    let mut st = State::new();
    st.insert(
        "scarlet".to_string(),
        BridgeState {
            enabled: true,
            value: "http://127.0.0.1:4123 | secret-tok".to_string(),
        },
    );
    let specs = build_servers(&st, false);
    let spec = specs.iter().find(|s| s.id == "scarlet").expect("scarlet spec");
    match &spec.transport {
        ServerTransport::Stdio { command, args, env } => {
            assert!(command.to_ascii_lowercase().contains("scarlet-engine"));
            assert_eq!(args, &vec!["mcp".to_string()]);
            assert!(env.contains(&("SCARLET_SERVER".to_string(), "http://127.0.0.1:4123".to_string())));
            assert!(env.contains(&("SCARLET_TOKEN".to_string(), "secret-tok".to_string())));
        }
        other => panic!("expected stdio transport for scarlet, got {other:?}"),
    }
    let hint = token_saving_bridge_hint(&st, false).expect("scarlet hint");
    assert!(hint.contains("Scarlet["));
    assert!(hint.contains("project_list"));
}
