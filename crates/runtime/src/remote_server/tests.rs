//! Pruebas unitarias de seguridad, emparejamiento, anti-CSRF y Cockpit Mesh E2EE.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::Mac;
use http_body_util::BodyExt;
use hyper::body::Bytes;
use hyper::{Method, StatusCode};
use orchestrator_core::{AgentId, PermissionProfile};
use serde_json::{Value, json};

use super::lifecycle::next_action;
use super::pairing::{exchange_peer_link_inbound, pair, sanitize_prompt};
use super::routes_get::WEB_CLIENT_HTML;
use super::routes_post::parse_public_https_webhook;
use super::security::{
    ct_eq, etag_matches, is_allowed_browser_origin, is_allowed_local_host, mac, rate_limit_key,
};
use super::types::{Device, Pairing, PendingPeerLink, State};
use super::*;

fn mock_device(client: &str, trusted: bool) -> Device {
    Device {
        id: AgentId::new(),
        label: "x".into(),
        signature: String::new(),
        expires_at: i64::MAX,
        client: client.into(),
        trusted,
        mesh_key_enc: String::new(),
    }
}

fn mock_prompt(extra: Value) -> Prompt {
    let mut body = json!({"id":AgentId::new(),"thread":AgentId::new(),"text":"hola"});
    if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        body.extend(extra.clone());
    }
    serde_json::from_value(body).unwrap()
}

#[path = "web_chat_test.rs"]
mod web_chat_test;

fn empty_state(secret: Vec<u8>) -> State {
    let (action_wake_tx, action_wake_rx) = flume::bounded(1);
    State {
        secret,
        pairing: None,
        previous_pairing: None,
        failed_pairs_by_ip: HashMap::new(),
        devices: Vec::new(),
        peer_links: Vec::new(),
        actions: VecDeque::new(),
        device_requests: VecDeque::new(),
        device_responses: VecDeque::new(),
        snapshot: Arc::new(Bytes::from_static(b"{\"rev\":0}")),
        snapshot_hash: 0,
        rev: 0,
        event_seq: 0,
        event_log: VecDeque::new(),
        event_notify: Arc::new(tokio::sync::Notify::new()),
        action_wake_tx,
        action_wake_rx,
        recent: VecDeque::new(),
        mesh_replay: crate::mesh_crypto::ReplayCache::default(),
        wallpaper_path: None,
    }
}

#[test]
fn busy_chat_does_not_block_other_devices_or_consume_a_prompt() {
    let busy = AgentId::new();
    let ready = AgentId::new();
    let waiting = mock_prompt(json!({"thread": busy}));
    let eligible = mock_prompt(json!({"thread": ready}));
    let mut inbox = VecDeque::from([
        Action::Stop(busy),
        Action::Prompt(waiting.clone()),
        Action::Prompt(eligible.clone()),
    ]);
    let deferred = HashSet::from([busy]);
    assert!(matches!(next_action(&mut inbox, &deferred), Some(Action::Stop(id)) if id == busy));
    assert!(matches!(next_action(&mut inbox, &deferred), Some(Action::Prompt(p)) if p.id == eligible.id));
    assert_eq!(inbox.len(), 2);
    assert!(matches!(next_action(&mut inbox, &HashSet::new()), Some(Action::Prompt(p)) if p.id == waiting.id));
}

#[test]
fn android_prompt_shape_is_unchanged_and_never_escalates() {
    let untrusted = mock_device("", false);
    let p = sanitize_prompt(
        mock_prompt(json!({"profile":"FullAutoBypass","project":"x","via":"desktop"})),
        &untrusted,
    )
    .unwrap();
    assert_eq!(p.profile, None);
    assert_eq!(p.project, None);
    assert!(!p.from_desktop());
    let stored = serde_json::to_value(&p).unwrap();
    let mut keys = stored.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    keys.sort();
    assert_eq!(keys, ["id", "text", "thread"]);
    assert!(sanitize_prompt(mock_prompt(json!({"text":"  "})), &untrusted).is_none());

    let trusted_phone = mock_device("", true);
    let p2 = sanitize_prompt(
        mock_prompt(json!({"profile":"AcceptEdits","project":"cockpit","model":"claude-sonnet-5-5","effort":"high"})),
        &trusted_phone,
    )
    .unwrap();
    assert_eq!(p2.profile, Some(PermissionProfile::AcceptEdits));
    assert_eq!(p2.project.as_deref(), Some("cockpit"));
    assert_eq!(p2.model.as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(p2.effort.as_deref(), Some("high"));
}

#[test]
fn only_trusted_desktop_peers_keep_a_profile() {
    let untrusted = sanitize_prompt(
        mock_prompt(json!({"profile":"AcceptEdits","project":" app "})),
        &mock_device(DESKTOP_CLIENT, false),
    )
    .unwrap();
    assert!(untrusted.from_desktop());
    assert_eq!(untrusted.profile, None);
    assert_eq!(untrusted.project.as_deref(), Some("app"));
    let trusted = sanitize_prompt(
        mock_prompt(json!({"profile":"AcceptEdits"})),
        &mock_device(DESKTOP_CLIENT, true),
    )
    .unwrap();
    assert_eq!(trusted.profile, Some(PermissionProfile::AcceptEdits));
}

#[test]
fn devices_file_without_new_fields_loads_as_android() {
    let old = r#"[{"id":"7f1c1c1e-1111-4111-8111-111111111111","label":"Pixel","signature":"s","expires_at":1}]"#;
    let devices: Vec<Device> = serde_json::from_str(old).unwrap();
    assert_eq!(devices[0].client, "");
    assert!(!devices[0].trusted);
}

#[test]
fn etag_matching_handles_quoted_weak_and_bare_revs() {
    assert!(etag_matches(Some("\"rev-42\""), "\"rev-42\"", 42));
    assert!(etag_matches(Some("W/\"rev-42\""), "\"rev-42\"", 42));
    assert!(etag_matches(Some("rev-42"), "\"rev-42\"", 42));
    assert!(!etag_matches(Some("\"rev-41\""), "\"rev-42\"", 42));
    assert!(!etag_matches(None, "\"rev-42\"", 42));
}

#[test]
fn pairing_otp_normalization_uri_and_verification_digits_match() {
    assert_eq!(normalize_otp("48291034").as_deref(), Some("48291034"));
    assert_eq!(normalize_otp("4829 1034").as_deref(), Some("48291034"));
    assert_eq!(normalize_otp("4829-1034").as_deref(), Some("48291034"));
    assert_eq!(normalize_otp("1234567"), None);
    assert_eq!(normalize_otp("1234abcd"), None);
    assert_eq!(format_otp("48291034"), "4829 1034");
    assert_eq!(format_otp("4829-1034"), "4829 1034");

    let uri = pairing_uri("http://192.168.1.42:47823", "4829 1034");
    assert_eq!(
        uri,
        "cockpit://pair?v=1&url=http%3A%2F%2F192.168.1.42%3A47823&otp=48291034"
    );

    let mut state = empty_state(vec![7u8; 32]);
    state.pairing = Some(Pairing {
        otp: "48291034".into(),
        until: Instant::now() + Duration::from_secs(120),
        attempts: 0,
        trusted: false,
    });
    state.previous_pairing = Some(Pairing {
        otp: "11223344".into(),
        until: Instant::now() + Duration::from_secs(30),
        attempts: 0,
        trusted: false,
    });
    let lan_ip: IpAddr = "192.168.1.50".parse().unwrap();

    let wrong = pair(&mut state, &json!({"otp": "00000000", "label": "Phone"}), lan_ip);
    assert_eq!(wrong.status(), StatusCode::FORBIDDEN);

    state.pairing = Some(Pairing {
        otp: "48291034".into(),
        until: Instant::now() - Duration::from_secs(1),
        attempts: 0,
        trusted: false,
    });
    state.previous_pairing = None;
    let expired = pair(&mut state, &json!({"otp": "4829 1034", "label": "Phone"}), lan_ip);
    assert_eq!(expired.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[test]
fn security_blocks_public_ips_cross_origin_csrf_and_brute_force_ip_lockout() {
    assert!(is_allowed_remote_ip("127.0.0.1".parse().unwrap()));
    assert!(is_allowed_remote_ip("192.168.1.10".parse().unwrap()));
    assert!(is_allowed_remote_ip("100.88.12.34".parse().unwrap()));
    assert!(!is_allowed_remote_ip("8.8.8.8".parse().unwrap()));
    assert!(!is_allowed_remote_ip("185.220.101.1".parse().unwrap()));

    assert!(is_allowed_browser_origin(&Method::GET, "/", Some("192.168.1.5:47823"), None, Some("none")));
    assert!(is_allowed_browser_origin(&Method::POST, "/v1/prompt", Some("192.168.1.5:47823"), Some("http://192.168.1.5:47823"), Some("same-origin")));
    assert!(!is_allowed_browser_origin(&Method::POST, "/v1/prompt", Some("192.168.1.5:47823"), Some("https://evil.example"), Some("cross-site")));
    assert!(!is_allowed_browser_origin(&Method::POST, "/v1/pair", Some("192.168.1.5:47823"), None, Some("cross-site")));

    assert!(ct_eq("48291034", "48291034"));
    assert!(!ct_eq("48291034", "48291035"));
    assert!(WEB_CLIENT_HTML.contains("Cockpit Web"));

    let mut state = empty_state(vec![2u8; 32]);
    state.pairing = Some(Pairing {
        otp: "99887766".into(),
        until: Instant::now() + Duration::from_secs(120),
        attempts: 0,
        trusted: false,
    });
    let attacker: IpAddr = "192.168.1.99".parse().unwrap();
    for _ in 0..5 {
        let _ = pair(&mut state, &json!({"otp": "11111111"}), attacker);
    }
    state.pairing = Some(Pairing {
        otp: "12345678".into(),
        until: Instant::now() + Duration::from_secs(120),
        attempts: 0,
        trusted: false,
    });
    let locked = pair(&mut state, &json!({"otp": "12345678"}), attacker);
    assert_eq!(locked.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn mesh_e2ee_round_trip_blocks_replay_and_revocation() {
    use crate::mesh_crypto::{
        MESH_VERSION, MeshInnerRequest, MeshInnerResponse, MeshRequestEnvelope,
        MeshResponseEnvelope, generate_mesh_key, generate_nonce, open_json, req_aad, res_aad,
        seal_json_with_nonce, wrap_key_at_rest,
    };
    let host_secret = vec![9u8; 32];
    let dev_id = AgentId::new();
    let token = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let sig = URL_SAFE_NO_PAD.encode(mac(&host_secret, &token).finalize().into_bytes());
    let (mesh_key, _) = generate_mesh_key();
    let mesh_key_enc = wrap_key_at_rest(&host_secret, &dev_id.to_string(), &mesh_key).unwrap();
    let now = chrono::Utc::now().timestamp();
    let mut st = empty_state(host_secret);
    st.rev = 1;
    st.snapshot = Arc::new(Bytes::from_static(b"{\"rev\":1}"));
    st.devices.push(Device {
        id: dev_id,
        label: "Pixel E2EE".into(),
        signature: sig,
        expires_at: now + 3600,
        client: String::new(),
        trusted: true,
        mesh_key_enc,
    });
    let remote = Remote(Arc::new(Mutex::new(st)));
    let node_id = crate::p2p_iroh::load_or_create_identity().node_id;
    let lan_ip: IpAddr = "127.0.0.1".parse().unwrap();

    let inner = MeshInnerRequest {
        method: "GET".into(),
        path: "/v1/hello".into(),
        token: token.clone(),
        body: None,
    };
    let (nonce_raw, nonce_b64) = generate_nonce();
    let aad = req_aad(&node_id, &dev_id.to_string(), now, &nonce_b64);
    let (nonce, ct) = seal_json_with_nonce(&mesh_key, aad.as_bytes(), &nonce_raw, &inner).unwrap();
    let env_bytes = serde_json::to_vec(&MeshRequestEnvelope {
        v: MESH_VERSION,
        dev: dev_id.to_string(),
        ts: now,
        nonce: nonce.clone(),
        ct: ct.clone(),
    })
    .unwrap();

    let resp = remote.handle_mesh_envelope(&env_bytes, lan_ip).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let resp_raw = resp.into_body().collect().await.unwrap().to_bytes();
    let resp_env: MeshResponseEnvelope = serde_json::from_slice(&resp_raw).unwrap();
    let r_aad = res_aad(&node_id, &dev_id.to_string(), resp_env.ts, &nonce);
    let opened: MeshInnerResponse =
        open_json(&mesh_key, r_aad.as_bytes(), &resp_env.nonce, &resp_env.ct).unwrap();
    assert_eq!(opened.status, 200);
    let hello_json: Value = serde_json::from_str(opened.body.as_deref().unwrap()).unwrap();
    assert_eq!(hello_json["label"], "Pixel E2EE");
    assert_eq!(hello_json["mesh"], true);

    // Exact replay rejected.
    let replayed = remote.handle_mesh_envelope(&env_bytes, lan_ip).await;
    assert_eq!(replayed.status(), StatusCode::UNAUTHORIZED);

    // Whitespace-padded nonce replay bypass attempt MUST be rejected.
    let padded_env = serde_json::to_vec(&MeshRequestEnvelope {
        v: MESH_VERSION,
        dev: dev_id.to_string(),
        ts: now,
        nonce: format!(" {nonce} "),
        ct,
    })
    .unwrap();
    let padded_resp = remote.handle_mesh_envelope(&padded_env, lan_ip).await;
    assert_eq!(padded_resp.status(), StatusCode::UNAUTHORIZED);

    // Las apps móviles publicadas firman sin el nonce en el AAD: deben seguir conectando.
    let (old_raw, _) = generate_nonce();
    let old_aad = crate::mesh_crypto::req_aad_mobile_legacy(&node_id, &dev_id.to_string(), now);
    let (old_nonce, old_ct) =
        seal_json_with_nonce(&mesh_key, old_aad.as_bytes(), &old_raw, &inner).unwrap();
    let old_env = serde_json::to_vec(&MeshRequestEnvelope {
        v: MESH_VERSION,
        dev: dev_id.to_string(),
        ts: now,
        nonce: old_nonce,
        ct: old_ct,
    })
    .unwrap();
    let old_resp = remote.handle_mesh_envelope(&old_env, lan_ip).await;
    assert_eq!(old_resp.status(), StatusCode::OK);

    remote.0.lock().unwrap().devices.clear();
    let (nonce2_raw, nonce2_b64) = generate_nonce();
    let aad2 = req_aad(&node_id, &dev_id.to_string(), now, &nonce2_b64);
    let (nonce2, ct2) = seal_json_with_nonce(&mesh_key, aad2.as_bytes(), &nonce2_raw, &inner).unwrap();
    let env2 = serde_json::to_vec(&MeshRequestEnvelope {
        v: MESH_VERSION,
        dev: dev_id.to_string(),
        ts: now,
        nonce: nonce2,
        ct: ct2,
    })
    .unwrap();
    let revoked = remote.handle_mesh_envelope(&env2, lan_ip).await;
    assert_eq!(revoked.status(), StatusCode::UNAUTHORIZED);
}

#[test]
fn dns_rebinding_host_allowlist_blocks_external_domains() {
    assert!(is_allowed_local_host("127.0.0.1:47823"));
    assert!(is_allowed_local_host("localhost:47823"));
    assert!(is_allowed_local_host("localhost"));
    assert!(is_allowed_local_host("[::1]:47823"));
    assert!(is_allowed_local_host("192.168.1.42:47823"));
    assert!(is_allowed_local_host("10.0.0.5:47823"));
    assert!(is_allowed_local_host("172.16.0.9:47823"));

    assert!(!is_allowed_local_host("attacker.example:47823"));
    assert!(!is_allowed_local_host("169.254.169.254:47823"));
    assert!(!is_allowed_local_host("8.8.8.8:47823"));
    assert!(!is_allowed_local_host("localhost.attacker.example:47823"));
    assert!(!is_allowed_local_host("127.0.0.1:0"));

    // Even when Origin matches Host (classic DNS rebinding) or Origin is absent, external Host is blocked.
    assert!(!is_allowed_browser_origin(
        &Method::POST,
        "/mcp",
        Some("attacker.example:47823"),
        Some("http://attacker.example:47823"),
        Some("same-origin"),
    ));
    assert!(!is_allowed_browser_origin(
        &Method::GET,
        "/.well-known/mcp.json",
        Some("attacker.example:47823"),
        None,
        None,
    ));
}

#[tokio::test]
async fn untrusted_device_blocked_from_privileged_routes_and_logout_revokes_self() {
    let host_secret = vec![5u8; 32];
    let now = chrono::Utc::now().timestamp();
    let untrusted_tok = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let trusted_tok = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let mut st = empty_state(host_secret.clone());
    st.devices.push(Device {
        id: AgentId::new(),
        label: "Untrusted Phone".into(),
        signature: URL_SAFE_NO_PAD.encode(mac(&host_secret, &untrusted_tok).finalize().into_bytes()),
        expires_at: now + 3600,
        client: String::new(),
        trusted: false,
        mesh_key_enc: String::new(),
    });
    st.devices.push(Device {
        id: AgentId::new(),
        label: "Trusted Phone".into(),
        signature: URL_SAFE_NO_PAD.encode(mac(&host_secret, &trusted_tok).finalize().into_bytes()),
        expires_at: now + 3600,
        client: String::new(),
        trusted: true,
        mesh_key_enc: String::new(),
    });
    let remote = Remote(Arc::new(Mutex::new(st)));
    let ip: IpAddr = "192.168.1.20".parse().unwrap();

    for (token, status) in [(None, StatusCode::UNAUTHORIZED),
        (Some(untrusted_tok.as_str()), StatusCode::FORBIDDEN)] {
        let result = remote.dispatch_api(Method::POST, "/v1/assistant", "", token,
            Some(json!({"op":"save"})), None, ip).await;
        assert_eq!(result.status(), status);
        assert!(remote.lock_state().actions.is_empty());
    }
    let worker = async {
        tokio::task::yield_now().await;
        let Some(Action::Assistant { request, respond, .. }) = remote.next(&HashSet::new()) else {
            panic!("expected a trusted profile request");
        };
        assert_eq!(request["op"], "catalog");
        respond.send(Ok(json!({"pets":[]}))).unwrap();
    };
    let (result, _) = tokio::join!(remote.dispatch_api(Method::POST, "/v1/assistant", "",
        Some(&trusted_tok), Some(json!({"op":"catalog"})), None, ip), worker);
    assert_eq!(result.status(), StatusCode::OK);

    // Untrusted device MUST be denied on approvals/decide, peers/dispatch, sync/push, push/register.
    let r_ap = remote
        .dispatch_api(
            Method::POST,
            "/v1/approvals/decide",
            "",
            Some(&untrusted_tok),
            Some(json!({"id":"abc","decision":"allow_once"})),
            None,
            ip,
        )
        .await;
    assert_eq!(r_ap.status(), StatusCode::FORBIDDEN);

    let r_disp = remote
        .dispatch_api(
            Method::POST,
            "/v1/peers/dispatch",
            "",
            Some(&untrusted_tok),
            Some(json!({"peer_id":"p1","text":"hi"})),
            None,
            ip,
        )
        .await;
    assert_eq!(r_disp.status(), StatusCode::FORBIDDEN);

    let r_sync = remote
        .dispatch_api(
            Method::POST,
            "/v1/sync/push",
            "",
            Some(&untrusted_tok),
            Some(json!({"threads":[]})),
            None,
            ip,
        )
        .await;
    assert_eq!(r_sync.status(), StatusCode::FORBIDDEN);

    let r_push = remote
        .dispatch_api(
            Method::POST,
            "/v1/push/register",
            "",
            Some(&untrusted_tok),
            Some(json!({"platform":"ios","push_token":"tok"})),
            None,
            ip,
        )
        .await;
    assert_eq!(r_push.status(), StatusCode::FORBIDDEN);

    // Even a trusted remote device MUST NOT be able to grant allow_forever or allow_all_forever.
    for perm in ["allow_forever", "allow_all_forever"] {
        let r_perm = remote
            .dispatch_api(
                Method::POST,
                "/v1/approvals/decide",
                "",
                Some(&trusted_tok),
                Some(json!({"id":"abc","decision":perm})),
                None,
                ip,
            )
            .await;
        assert_eq!(r_perm.status(), StatusCode::FORBIDDEN, "decision={perm}");
    }

    // /v1/steer enforces 48-action queue cap.
    {
        let mut guard = remote.lock_state();
        for _ in 0..48 {
            guard.actions.push_back(Action::Stop(AgentId::new()));
        }
    }
    let r_steer = remote
        .dispatch_api(
            Method::POST,
            "/v1/steer",
            "",
            Some(&trusted_tok),
            Some(json!({"thread": AgentId::new(), "text": "slow down"})),
            None,
            ip,
        )
        .await;
    assert_eq!(r_steer.status(), StatusCode::TOO_MANY_REQUESTS);

    // /v1/logout revokes calling device immediately.
    let r_out = remote
        .dispatch_api(
            Method::POST,
            "/v1/logout",
            "",
            Some(&untrusted_tok),
            Some(json!({})),
            None,
            ip,
        )
        .await;
    assert_eq!(r_out.status(), StatusCode::OK);
    let saved: Vec<Device> = super::types::load("remote_devices.json").unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].label, "Trusted Phone");
    let r_after = remote
        .dispatch_api(Method::GET, "/v1/hello", "", Some(&untrusted_tok), None, None, ip)
        .await;
    assert_eq!(r_after.status(), StatusCode::UNAUTHORIZED);
    // Other device stays valid.
    let r_trusted = remote
        .dispatch_api(Method::GET, "/v1/hello", "", Some(&trusted_tok), None, None, ip)
        .await;
    assert_eq!(r_trusted.status(), StatusCode::OK);
}

#[tokio::test]
async fn attachment_blocks_chat_referenced_bypass_outside_allowed_roots() {
    let host_secret = vec![3u8; 32];
    let now = chrono::Utc::now().timestamp();
    let tok = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let temp = tempfile::tempdir().unwrap();
    let outside_png = temp.path().join("secret.png");
    std::fs::write(&outside_png, b"\x89PNG\r\n\x1a\nfake").unwrap();
    let outside_str = outside_png.to_string_lossy().to_string();

    let mut st = empty_state(host_secret.clone());
    // Even if the path appears verbatim in the chat snapshot, /v1/attachment MUST reject it.
    let snap = json!({
        "rev": 1,
        "threads": [{"id": "t1", "turns": [{"text": outside_str}]}]
    });
    st.snapshot = Arc::new(Bytes::from(snap.to_string()));
    st.devices.push(Device {
        id: AgentId::new(),
        label: "Phone".into(),
        signature: URL_SAFE_NO_PAD.encode(mac(&host_secret, &tok).finalize().into_bytes()),
        expires_at: now + 3600,
        client: String::new(),
        trusted: true,
        mesh_key_enc: String::new(),
    });
    let remote = Remote(Arc::new(Mutex::new(st)));
    let query = format!("path={outside_str}&download=1");
    let resp = remote
        .dispatch_get("/v1/attachment", &query, Some(&tok), None)
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[test]
fn peer_link_exchange_enforces_origin_match_rate_limit_cap_and_mesh_key() {
    let mut state = empty_state(vec![8u8; 32]);
    let secret = "super-secret-peer-link-token-0123456789";
    let peer_token = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    state.peer_links.push(PendingPeerLink {
        secret: secret.into(),
        peer_url: "http://192.168.1.50:47823".into(),
        peer_host: "Laptop".into(),
        requested_by: "Phone".into(),
        trusted: true,
        accepted: true,
        until: Instant::now() + Duration::from_secs(300),
    });
    let rl_ip: IpAddr = "192.168.1.50".parse().unwrap();

    // Mismatched origin MUST be rejected without consuming the pending link.
    let mismatch = exchange_peer_link_inbound(
        &mut state,
        &json!({
            "secret": secret,
            "origin": "http://192.168.1.99:47823",
            "peer_token": peer_token,
            "host": "Evil"
        }),
        rl_ip,
    );
    assert_eq!(mismatch.status(), StatusCode::FORBIDDEN);
    assert_eq!(state.peer_links.len(), 1);

    // Rate limit kicks in after 5 failed attempts.
    let bad_ip: IpAddr = "192.168.1.77".parse().unwrap();
    for _ in 0..5 {
        let _ = exchange_peer_link_inbound(
            &mut state,
            &json!({
                "secret": "wrong-secret-01234567890123456789",
                "origin": "http://192.168.1.50:47823",
                "peer_token": peer_token,
            }),
            bad_ip,
        );
    }
    let locked = exchange_peer_link_inbound(
        &mut state,
        &json!({
            "secret": secret,
            "origin": "http://192.168.1.50:47823",
            "peer_token": peer_token,
        }),
        bad_ip,
    );
    assert_eq!(locked.status(), StatusCode::TOO_MANY_REQUESTS);

    // 20-device cap enforced before consuming pending link.
    let now = chrono::Utc::now().timestamp();
    for _ in 0..20 {
        state.devices.push(Device {
            id: AgentId::new(),
            label: "D".into(),
            signature: "s".into(),
            expires_at: now + 3600,
            client: String::new(),
            trusted: false,
            mesh_key_enc: String::new(),
        });
    }
    let capped = exchange_peer_link_inbound(
        &mut state,
        &json!({
            "secret": secret,
            "origin": "http://192.168.1.50:47823",
            "peer_token": peer_token,
            "host": "Laptop"
        }),
        rl_ip,
    );
    assert_eq!(capped.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(state.peer_links.len(), 1);
}

#[test]
fn tunneled_rate_limit_keys_isolate_remote_clients_from_loopback() {
    let lo: IpAddr = "127.0.0.1".parse().unwrap();
    let k_a = rate_limit_key(lo, true, Some("aaaaaaaaaaaaaaaa"));
    let k_b = rate_limit_key(lo, true, Some("bbbbbbbbbbbbbbbb"));
    let k_direct = rate_limit_key(lo, false, None);
    assert_eq!(k_direct, lo);
    assert_ne!(k_a, lo);
    assert_ne!(k_a, k_b);
    assert!(!is_allowed_remote_ip(k_a));
}

#[test]
fn webhook_url_validation_and_web_client_hardening() {
    assert!(parse_public_https_webhook("https://hooks.example.com/notify").is_some());
    assert!(parse_public_https_webhook("http://hooks.example.com/notify").is_none());
    assert!(parse_public_https_webhook("https://user:pass@hooks.example.com/notify").is_none());
    assert!(parse_public_https_webhook("https://169.254.169.254/latest").is_none());
    assert!(parse_public_https_webhook("https://127.0.0.1/hook").is_none());
    assert!(parse_public_https_webhook("https://8.8.8.8/hook").is_none());
    assert!(parse_public_https_webhook("https://localhost/hook").is_none());
    assert!(parse_public_https_webhook("https://printer.local/hook").is_none());

    assert!(WEB_CLIENT_HTML.contains("\"cockpit_web_token_v1:\"+BASE"));
    assert!(WEB_CLIENT_HTML.contains("crypto.getRandomValues"));
    assert!(WEB_CLIENT_HTML.contains("/v1/logout"));
}

#[tokio::test]
async fn mcp_route_enforces_auth_blocks_tunneled_and_dns_rebinding() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let host_secret = vec![4u8; 32];
    let now = chrono::Utc::now().timestamp();
    let untrusted_tok = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let trusted_tok = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let mut st = empty_state(host_secret.clone());
    st.devices.push(Device {
        id: AgentId::new(),
        label: "Untrusted".into(),
        signature: URL_SAFE_NO_PAD.encode(mac(&host_secret, &untrusted_tok).finalize().into_bytes()),
        expires_at: now + 3600,
        client: String::new(),
        trusted: false,
        mesh_key_enc: String::new(),
    });
    st.devices.push(Device {
        id: AgentId::new(),
        label: "Trusted".into(),
        signature: URL_SAFE_NO_PAD.encode(mac(&host_secret, &trusted_tok).finalize().into_bytes()),
        expires_at: now + 3600,
        client: String::new(),
        trusted: true,
        mesh_key_enc: String::new(),
    });
    let remote = Remote(Arc::new(Mutex::new(st)));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = remote.clone();
    let srv_handle = tokio::spawn(async move {
        for _ in 0..8 {
            let Ok((stream, peer_addr)) = listener.accept().await else {
                break;
            };
            let r = srv.clone();
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(move |req| {
                    let r = r.clone();
                    async move { Ok::<_, std::convert::Infallible>(r.route(req, peer_addr.ip()).await) }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .keep_alive(false)
                    .serve_connection(hyper_util::rt::TokioIo::new(stream), svc)
                    .await;
            });
        }
    });

    let send_raw = |raw_req: String| async move {
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        s.write_all(raw_req.as_bytes()).await.unwrap();
        let mut resp = Vec::new();
        s.read_to_end(&mut resp).await.unwrap();
        let text = String::from_utf8_lossy(&resp).to_string();
        let code: u16 = text
            .lines()
            .next()
            .unwrap_or("")
            .split_whitespace()
            .nth(1)
            .unwrap_or("0")
            .parse()
            .unwrap_or(0);
        (code, text)
    };

    let init_body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    let port = addr.port();

    // 1. Unauthenticated loopback POST /mcp MUST be rejected (401).
    let (code, _) = send_raw(format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{init_body}",
        init_body.len()
    ))
    .await;
    assert_eq!(code, 401);

    // 2. DNS rebinding Host MUST be rejected (403).
    let (code, _) = send_raw(format!(
        "POST /mcp HTTP/1.1\r\nHost: attacker.example:{port}\r\nAuthorization: Bearer {trusted_tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{init_body}",
        init_body.len()
    ))
    .await;
    assert_eq!(code, 403);

    // 3. Tunneled POST /mcp MUST ALWAYS be rejected (403), even with trusted Bearer token.
    let (code, _) = send_raw(format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Cockpit-Tunneled: 1\r\nAuthorization: Bearer {trusted_tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{init_body}",
        init_body.len()
    ))
    .await;
    assert_eq!(code, 403);

    // 4. Untrusted paired device POST /mcp MUST be rejected (403).
    let (code, _) = send_raw(format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {untrusted_tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{init_body}",
        init_body.len()
    ))
    .await;
    assert_eq!(code, 403);

    // 5. Trusted paired device POST /mcp succeeds (200).
    let (code, _) = send_raw(format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {trusted_tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{init_body}",
        init_body.len()
    ))
    .await;
    assert_eq!(code, 200);

    // 6. Direct loopback with local_mcp_token() succeeds (200).
    let mcp_tok = local_mcp_token();
    let (code, _) = send_raw(format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {mcp_tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{init_body}",
        init_body.len()
    ))
    .await;
    assert_eq!(code, 200);

    // 7. Tunneled GET /.well-known/mcp.json MUST be rejected (403).
    let (code, _) = send_raw(format!(
        "GET /.well-known/mcp.json HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Cockpit-Tunneled: 1\r\nConnection: close\r\n\r\n"
    ))
    .await;
    assert_eq!(code, 403);

    // 8. Direct loopback GET /.well-known/mcp.json succeeds (200).
    let (code, body) = send_raw(format!(
        "GET /.well-known/mcp.json HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    ))
    .await;
    assert_eq!(code, 200);
    assert!(body.contains(&format!("http://127.0.0.1:{port}/mcp")));

    let _ = srv_handle.await;
}

#[tokio::test]
async fn mesh_e2ee_honors_if_none_match_and_returns_304_with_etag() {
    use crate::mesh_crypto::{
        MESH_VERSION, MeshRequestEnvelope, MeshResponseEnvelope, generate_mesh_key,
        generate_nonce, open_json, req_aad, res_aad, seal_json_with_nonce, wrap_key_at_rest,
    };
    let host_secret = vec![7u8; 32];
    let dev_id = AgentId::new();
    let token = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let sig = URL_SAFE_NO_PAD.encode(mac(&host_secret, &token).finalize().into_bytes());
    let (mesh_key, _) = generate_mesh_key();
    let mesh_key_enc = wrap_key_at_rest(&host_secret, &dev_id.to_string(), &mesh_key).unwrap();
    let now = chrono::Utc::now().timestamp();
    let mut st = empty_state(host_secret);
    st.rev = 7;
    st.snapshot = Arc::new(Bytes::from_static(b"{\"rev\":7}"));
    st.devices.push(Device {
        id: dev_id,
        label: "Phone".into(),
        signature: sig,
        expires_at: now + 3600,
        client: String::new(),
        trusted: true,
        mesh_key_enc,
    });
    let remote = Remote(Arc::new(Mutex::new(st)));
    let node_id = crate::p2p_iroh::load_or_create_identity().node_id;
    let lan_ip: IpAddr = "127.0.0.1".parse().unwrap();

    // 1. First request without if_none_match -> 200 with ETag + trusted + pending_device_requests.
    let (nonce_raw, nonce_b64) = generate_nonce();
    let inner1 = json!({
        "method": "GET",
        "path": "/v1/state",
        "token": token,
    });
    let aad1 = req_aad(&node_id, &dev_id.to_string(), now, &nonce_b64);
    let (n1, ct1) = seal_json_with_nonce(&mesh_key, aad1.as_bytes(), &nonce_raw, &inner1).unwrap();
    let env1 = serde_json::to_vec(&MeshRequestEnvelope {
        v: MESH_VERSION,
        dev: dev_id.to_string(),
        ts: now,
        nonce: n1,
        ct: ct1,
    })
    .unwrap();
    let resp1 = remote.handle_mesh_envelope(&env1, lan_ip).await;
    assert_eq!(resp1.status(), StatusCode::OK);
    let env_res1: MeshResponseEnvelope =
        serde_json::from_slice(&resp1.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let r_aad1 = res_aad(&node_id, &dev_id.to_string(), env_res1.ts, &nonce_b64);
    let dec1: Value = open_json(&mesh_key, r_aad1.as_bytes(), &env_res1.nonce, &env_res1.ct).unwrap();
    assert_eq!(dec1["status"], 200);
    let etag = dec1["etag"].as_str().expect("etag must be present").to_string();
    assert_eq!(etag, "\"rev-7-t1-p0\"");
    let state_json: Value = serde_json::from_str(dec1["body"].as_str().unwrap()).unwrap();
    assert_eq!(state_json["trusted"], true);
    assert_eq!(state_json["pending_device_requests"], 0);

    // 2. Second request with matching if_none_match -> 304 Not Modified with same ETag.
    let (nonce_raw2, nonce_b642) = generate_nonce();
    let inner2 = json!({
        "method": "GET",
        "path": "/v1/state",
        "token": token,
        "if_none_match": etag,
    });
    let aad2 = req_aad(&node_id, &dev_id.to_string(), now, &nonce_b642);
    let (n2, ct2) = seal_json_with_nonce(&mesh_key, aad2.as_bytes(), &nonce_raw2, &inner2).unwrap();
    let env2 = serde_json::to_vec(&MeshRequestEnvelope {
        v: MESH_VERSION,
        dev: dev_id.to_string(),
        ts: now,
        nonce: n2,
        ct: ct2,
    })
    .unwrap();
    let resp2 = remote.handle_mesh_envelope(&env2, lan_ip).await;
    assert_eq!(resp2.status(), StatusCode::OK);
    let env_res2: MeshResponseEnvelope =
        serde_json::from_slice(&resp2.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let r_aad2 = res_aad(&node_id, &dev_id.to_string(), env_res2.ts, &nonce_b642);
    let dec2: Value = open_json(&mesh_key, r_aad2.as_bytes(), &env_res2.nonce, &env_res2.ct).unwrap();
    assert_eq!(dec2["status"], 304);
    assert_eq!(dec2["etag"], "\"rev-7-t1-p0\"");
}

#[tokio::test]
async fn remote_events_since_seq_and_thread_turns_pagination() {
    let secret = vec![7u8; 32];
    let dev_id = AgentId::new();
    let tok = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let sig = URL_SAFE_NO_PAD.encode(mac(&secret, &tok).finalize().into_bytes());
    let mut st = empty_state(secret);
    st.devices.push(Device {
        id: dev_id,
        label: "Phone".into(),
        signature: sig,
        expires_at: chrono::Utc::now().timestamp() + 3600,
        client: "ios".into(),
        trusted: true,
        mesh_key_enc: String::new(),
    });
    let remote = Remote(Arc::new(Mutex::new(st)));
    remote.publish(json!({
        "threads": [{
            "id": "th-page-1",
            "turns": [{"id": 1}, {"id": 2}, {"id": 3}, {"id": 4}]
        }]
    }));
    let seq2 = remote.push_event("turn_delta", Some("th-page-1"), json!({"delta": "hi"}));
    assert!(seq2 >= 2);

    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let ev_resp = remote
        .dispatch_api(Method::GET, "/v1/events", "since_seq=1&limit=10", Some(&tok), None, None, ip)
        .await;
    assert_eq!(ev_resp.status(), StatusCode::OK);
    let ev_json: Value = serde_json::from_slice(&ev_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(ev_json["latest_seq"], seq2);
    assert_eq!(ev_json["resync_required"], false);
    assert_eq!(ev_json["events"].as_array().unwrap().len(), 1);
    assert_eq!(ev_json["events"][0]["kind"], "turn_delta");

    let page_resp = remote
        .dispatch_api(Method::GET, "/v1/threads/th-page-1/turns", "offset=1&limit=2", Some(&tok), None, None, ip)
        .await;
    assert_eq!(page_resp.status(), StatusCode::OK);
    let page_json: Value = serde_json::from_slice(&page_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(page_json["total_turns"], 4);
    assert_eq!(page_json["has_more"], true);
    assert_eq!(page_json["turns"].as_array().unwrap().len(), 2);
    assert_eq!(page_json["turns"][0]["id"], 2);
    assert_eq!(page_json["turns"][1]["id"], 3);
}

#[tokio::test]
async fn attachment_uses_cached_roots_from_publish_and_allows_project_images() {
    let secret = vec![6u8; 32];
    let tok = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let sig = URL_SAFE_NO_PAD.encode(mac(&secret, &tok).finalize().into_bytes());
    let mut st = empty_state(secret);
    st.devices.push(Device {
        id: AgentId::new(),
        label: "Phone".into(),
        signature: sig,
        expires_at: chrono::Utc::now().timestamp() + 3600,
        client: String::new(),
        trusted: true,
        mesh_key_enc: String::new(),
    });
    let remote = Remote(Arc::new(Mutex::new(st)));

    let allowed_dir = tempfile::tempdir().unwrap();
    let denied_dir = tempfile::tempdir().unwrap();
    let ok_png = allowed_dir.path().join("shot.png");
    let attached_png = denied_dir.path().join("generated.png");
    let bad_png = denied_dir.path().join("other.png");
    std::fs::write(&ok_png, b"\x89PNG\r\n\x1a\nok").unwrap();
    std::fs::write(&attached_png, b"\x89PNG\r\n\x1a\ngen").unwrap();
    std::fs::write(&bad_png, b"\x89PNG\r\n\x1a\nno").unwrap();

    remote.publish(json!({
        "projects": [{"path": allowed_dir.path().to_string_lossy()}],
        "threads": [{
            "id": AgentId::new().to_string(),
            "turns": [{"attachments": [attached_png.to_string_lossy()]}]
        }]
    }));

    // Verify publish() pre-populated the cached attachment roots and exact snapshot file allowlist.
    {
        let guard = remote.lock_state();
        let (cached_roots, cached_files) = super::lifecycle::lookup_cached_attachment_allowlist(
            &guard.snapshot,
            guard.rev,
            guard.snapshot_hash,
        )
        .expect("publish() must populate cached attachment allowlist");
        assert_eq!(cached_roots.len(), 1);
        assert_eq!(cached_roots[0], allowed_dir.path());
        assert_eq!(cached_files.len(), 1);
        assert_eq!(cached_files[0], attached_png);
    }

    let ok_query = format!("path={}", ok_png.to_string_lossy());
    let ok_resp = remote
        .dispatch_get("/v1/attachment", &ok_query, Some(&tok), None)
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), StatusCode::OK);
    let ok_body = ok_resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(ok_body.as_ref(), b"\x89PNG\r\n\x1a\nok");

    let att_query = format!("path={}", attached_png.to_string_lossy());
    let att_resp = remote
        .dispatch_get("/v1/attachment", &att_query, Some(&tok), None)
        .await
        .unwrap();
    assert_eq!(att_resp.status(), StatusCode::OK);
    let att_body = att_resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(att_body.as_ref(), b"\x89PNG\r\n\x1a\ngen");

    let bad_query = format!("path={}", bad_png.to_string_lossy());
    let bad_resp = remote
        .dispatch_get("/v1/attachment", &bad_query, Some(&tok), None)
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn thread_config_syncs_model_effort_and_gates_profile_by_trust() {
    let secret = vec![7u8; 32];
    let tok_trusted = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let tok_untrusted = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let mut st = empty_state(secret.clone());
    st.devices.push(Device {
        id: AgentId::new(),
        label: "TrustedPhone".into(),
        signature: URL_SAFE_NO_PAD.encode(mac(&secret, &tok_trusted).finalize().into_bytes()),
        expires_at: chrono::Utc::now().timestamp() + 3600,
        client: String::new(),
        trusted: true,
        mesh_key_enc: String::new(),
    });
    st.devices.push(Device {
        id: AgentId::new(),
        label: "ReadOnlyPhone".into(),
        signature: URL_SAFE_NO_PAD.encode(mac(&secret, &tok_untrusted).finalize().into_bytes()),
        expires_at: chrono::Utc::now().timestamp() + 3600,
        client: String::new(),
        trusted: false,
        mesh_key_enc: String::new(),
    });
    let remote = Remote(Arc::new(Mutex::new(st)));
    let tid = AgentId::new();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();

    // Untrusted phone may sync model + effort, but profile change must be stripped.
    let resp1 = remote
        .dispatch_api(
            Method::POST,
            "/v1/thread/config",
            "",
            Some(&tok_untrusted),
            Some(json!({
                "thread": tid.to_string(),
                "model": "gemini-4-neon",
                "effort": "xhigh",
                "profile": "FullAutoBypass"
            })),
            None,
            ip,
        )
        .await;
    assert_eq!(resp1.status(), StatusCode::OK);
    let act1 = remote.next(&Default::default()).expect("queued action");
    match act1 {
        Action::ThreadConfig { thread, model, effort, profile } => {
            assert_eq!(thread, tid);
            assert_eq!(model.as_deref(), Some("gemini-4-neon"));
            assert_eq!(effort.as_deref(), Some("xhigh"));
            assert!(profile.is_none(), "untrusted device must not change permission profile");
        }
        other => panic!("unexpected action: {other:?}"),
    }

    // Trusted phone may sync model + effort + permission profile.
    let resp2 = remote
        .dispatch_api(
            Method::POST,
            "/v1/thread/config",
            "",
            Some(&tok_trusted),
            Some(json!({
                "thread": tid.to_string(),
                "model": "auto",
                "effort": "high",
                "profile": "AcceptEdits"
            })),
            None,
            ip,
        )
        .await;
    assert_eq!(resp2.status(), StatusCode::OK);
    let act2 = remote.next(&Default::default()).expect("queued action");
    match act2 {
        Action::ThreadConfig { thread, model, effort, profile } => {
            assert_eq!(thread, tid);
            assert_eq!(model.as_deref(), Some("auto"));
            assert_eq!(effort.as_deref(), Some("high"));
            assert_eq!(profile, Some(orchestrator_core::PermissionProfile::AcceptEdits));
        }
        other => panic!("unexpected action: {other:?}"),
    }
}

#[tokio::test]
async fn loopback_server_supports_http1_keep_alive_while_lan_disables_it() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let remote = Remote(Arc::new(Mutex::new(empty_state(vec![9u8; 32]))));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = remote.clone();
    let srv_task = tokio::spawn(async move {
        let Ok((stream, peer_addr)) = listener.accept().await else {
            return;
        };
        let svc = hyper::service::service_fn(move |req| {
            let r = srv.clone();
            async move { Ok::<_, std::convert::Infallible>(r.route(req, peer_addr.ip()).await) }
        });
        let (builder, _) = super::lifecycle::http1_builder_for_peer(peer_addr.ip());
        let _ = builder
            .serve_connection(hyper_util::rt::TokioIo::new(stream), svc)
            .await;
    });

    // Two sequential HTTP/1.1 requests over ONE TCP connection to loopback must both succeed.
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let port = addr.port();
    let req1 = format!(
        "GET /v1/hello HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: keep-alive\r\n\r\n"
    );
    let req2 = format!(
        "GET /v1/hello HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req1.as_bytes()).await.unwrap();
    stream.write_all(req2.as_bytes()).await.unwrap();
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).await.unwrap();
    let text = String::from_utf8_lossy(&resp);
    assert_eq!(text.matches("HTTP/1.1 401").count(), 2, "got: {text}");
    let _ = srv_task.await;

    // Non-loopback LAN peer policy uses shorter timeout and closes after 1 request.
    let (_, lan_timeout) =
        super::lifecycle::http1_builder_for_peer("192.168.1.42".parse().unwrap());
    let (_, lo_timeout) =
        super::lifecycle::http1_builder_for_peer("127.0.0.1".parse().unwrap());
    assert!(lo_timeout > lan_timeout);
}

#[tokio::test]
async fn remote_actions_trigger_instant_wakeup_channel() {
    let secret = vec![11u8; 32];
    let tok = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_string();
    let sig = URL_SAFE_NO_PAD.encode(mac(&secret, &tok).finalize().into_bytes());
    let mut st = empty_state(secret);
    st.devices.push(Device {
        id: AgentId::new(),
        label: "Phone".into(),
        signature: sig,
        expires_at: chrono::Utc::now().timestamp() + 3600,
        client: "android".into(),
        trusted: true,
        mesh_key_enc: String::new(),
    });
    let remote = Remote(Arc::new(Mutex::new(st)));
    let rx = remote.action_wakeup_rx();
    assert!(rx.try_recv().is_err(), "channel starts empty");

    let tid = AgentId::new();
    let ip: IpAddr = "127.0.0.1".parse().unwrap();
    let resp = remote
        .dispatch_api(
            Method::POST,
            "/v1/stop",
            "",
            Some(&tok),
            Some(json!({ "thread": tid.to_string() })),
            None,
            ip,
        )
        .await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    tokio::time::timeout(Duration::from_millis(200), rx.recv_async())
        .await
        .expect("wakeup arrives immediately")
        .expect("channel stays open");

    // Burst coalescing: two consecutive actions do not block and leave 1 pending wakeup.
    let resp2 = remote
        .dispatch_api(
            Method::POST,
            "/v1/thread/config",
            "",
            Some(&tok),
            Some(json!({ "thread": tid.to_string(), "effort": "high" })),
            None,
            ip,
        )
        .await;
    assert_eq!(resp2.status(), StatusCode::OK);
    let resp3 = remote
        .dispatch_api(
            Method::POST,
            "/v1/stop",
            "",
            Some(&tok),
            Some(json!({ "thread": tid.to_string() })),
            None,
            ip,
        )
        .await;
    assert_eq!(resp3.status(), StatusCode::ACCEPTED);
    assert!(rx.try_recv().is_ok());
    assert!(rx.try_recv().is_err(), "bounded(1) coalesces bursts");
}

#[tokio::test]
async fn state_long_poll_wakes_immediately_on_publish() {
    let secret = vec![12u8; 32];
    let tok = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB".to_string();
    let sig = URL_SAFE_NO_PAD.encode(mac(&secret, &tok).finalize().into_bytes());
    let mut st = empty_state(secret);
    st.devices.push(Device {
        id: AgentId::new(),
        label: "Phone".into(),
        signature: sig,
        expires_at: chrono::Utc::now().timestamp() + 3600,
        client: "ios".into(),
        trusted: true,
        mesh_key_enc: String::new(),
    });
    let remote = Remote(Arc::new(Mutex::new(st)));
    remote.publish(json!({ "threads": [{ "id": "t1", "running": false }] }));
    let ip: IpAddr = "127.0.0.1".parse().unwrap();

    // First fetch obtains ETag.
    let first = remote
        .dispatch_api(Method::GET, "/v1/state", "", Some(&tok), None, None, ip)
        .await;
    assert_eq!(first.status(), StatusCode::OK);
    let etag1 = first
        .headers()
        .get("etag")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    // Long-poll with matching ETag wakes as soon as a new snapshot is published (~40ms, not 5s).
    let publisher = remote.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(40)).await;
        publisher.publish(json!({ "threads": [{ "id": "t1", "running": true }] }));
    });
    let started = Instant::now();
    let waited = remote
        .dispatch_api(
            Method::GET,
            "/v1/state",
            "wait=5",
            Some(&tok),
            None,
            Some(&etag1),
            ip,
        )
        .await;
    let elapsed = started.elapsed();
    assert_eq!(waited.status(), StatusCode::OK);
    assert!(
        elapsed < Duration::from_secs(2),
        "long-poll should wake immediately on publish, took {elapsed:?}"
    );
    let etag2 = waited
        .headers()
        .get("etag")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert_ne!(etag1, etag2);

    // Without changes, wait=1 expires cleanly with 304 Not Modified.
    let unchanged = remote
        .dispatch_api(
            Method::GET,
            "/v1/state",
            "wait=1",
            Some(&tok),
            None,
            Some(&etag2),
            ip,
        )
        .await;
    assert_eq!(unchanged.status(), StatusCode::NOT_MODIFIED);
}

#[tokio::test]
async fn file_endpoint_serves_allowlisted_docs_and_blocks_sensitive_or_outside_files() {
    let secret = vec![9u8; 32];
    let tok = URL_SAFE_NO_PAD
        .encode([AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat());
    let sig = URL_SAFE_NO_PAD.encode(mac(&secret, &tok).finalize().into_bytes());
    let mut st = empty_state(secret);
    st.devices.push(Device {
        id: AgentId::new(),
        label: "Phone".into(),
        signature: sig,
        expires_at: chrono::Utc::now().timestamp() + 3600,
        client: "android".into(),
        trusted: true,
        mesh_key_enc: String::new(),
    });
    let remote = Remote(Arc::new(Mutex::new(st)));

    let proj_dir = tempfile::tempdir().unwrap();
    let other_dir = tempfile::tempdir().unwrap();
    let notes_md = proj_dir.path().join("notes.md");
    let env_file = proj_dir.path().join(".env");
    let attached_pdf = other_dir.path().join("report.pdf");
    let outside_pdf = other_dir.path().join("secret.pdf");
    let svg_file = proj_dir.path().join("diagram.svg");
    std::fs::write(&notes_md, b"# Plan\nHola").unwrap();
    std::fs::write(&env_file, b"SECRET=123").unwrap();
    std::fs::write(&attached_pdf, b"%PDF-1.4\nfake").unwrap();
    std::fs::write(&outside_pdf, b"%PDF-1.4\nno").unwrap();
    std::fs::write(&svg_file, b"<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();

    remote.publish(json!({
        "projects": [{"path": proj_dir.path().to_string_lossy()}],
        "threads": [{
            "id": AgentId::new().to_string(),
            "turns": [{
                "attachment_files": [
                    {"name": "report.pdf", "path": attached_pdf.to_string_lossy(), "is_image": false, "size_bytes": 13}
                ]
            }]
        }]
    }));

    // Markdown in opened project works.
    let md_resp = remote
        .dispatch_get("/v1/file", &format!("path={}", notes_md.to_string_lossy()), Some(&tok), None)
        .await
        .unwrap();
    assert_eq!(md_resp.status(), StatusCode::OK);
    assert!(md_resp.headers()["content-type"].to_str().unwrap().starts_with("text/markdown"));

    // Attached PDF via `attachment_files` works on /v1/file, blocked on /v1/attachment.
    let pdf_resp = remote
        .dispatch_get("/v1/file", &format!("path={}&download=1", attached_pdf.to_string_lossy()), Some(&tok), None)
        .await
        .unwrap();
    assert_eq!(pdf_resp.status(), StatusCode::OK);
    assert_eq!(pdf_resp.headers()["content-type"], "application/pdf");
    assert!(pdf_resp.headers()["content-disposition"].to_str().unwrap().contains("report.pdf"));

    let pdf_on_att = remote
        .dispatch_get("/v1/attachment", &format!("path={}", attached_pdf.to_string_lossy()), Some(&tok), None)
        .await
        .unwrap();
    assert_eq!(pdf_on_att.status(), StatusCode::FORBIDDEN);

    // SVG includes sandbox CSP header to prevent script execution.
    let svg_resp = remote
        .dispatch_get("/v1/attachment", &format!("path={}", svg_file.to_string_lossy()), Some(&tok), None)
        .await
        .unwrap();
    assert_eq!(svg_resp.status(), StatusCode::OK);
    assert_eq!(svg_resp.headers()["content-security-policy"], "sandbox");

    // Sensitive `.env` and non-allowlisted outside PDF are blocked.
    let env_resp = remote
        .dispatch_get("/v1/file", &format!("path={}", env_file.to_string_lossy()), Some(&tok), None)
        .await
        .unwrap();
    assert_eq!(env_resp.status(), StatusCode::FORBIDDEN);

    let out_resp = remote
        .dispatch_get("/v1/file", &format!("path={}", outside_pdf.to_string_lossy()), Some(&tok), None)
        .await
        .unwrap();
    assert_eq!(out_resp.status(), StatusCode::FORBIDDEN);
}
