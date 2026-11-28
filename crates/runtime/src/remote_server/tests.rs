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
use super::pairing::{pair, sanitize_prompt};
use super::routes_get::WEB_CLIENT_HTML;
use super::security::{ct_eq, etag_matches, is_allowed_browser_origin, mac};
use super::types::{Device, Pairing, State};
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

fn empty_state(secret: Vec<u8>) -> State {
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
        recent: VecDeque::new(),
        mesh_replay: crate::mesh_crypto::ReplayCache::default(),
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
        MeshResponseEnvelope, generate_mesh_key, open_json, req_aad, res_aad, seal_json,
        wrap_key_at_rest,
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
    let aad = req_aad(&node_id, &dev_id.to_string(), now);
    let (nonce, ct) = seal_json(&mesh_key, aad.as_bytes(), &inner).unwrap();
    let env_bytes = serde_json::to_vec(&MeshRequestEnvelope {
        v: MESH_VERSION,
        dev: dev_id.to_string(),
        ts: now,
        nonce: nonce.clone(),
        ct,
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

    let replayed = remote.handle_mesh_envelope(&env_bytes, lan_ip).await;
    assert_eq!(replayed.status(), StatusCode::UNAUTHORIZED);

    remote.0.lock().unwrap().devices.clear();
    let (nonce2, ct2) = seal_json(&mesh_key, aad.as_bytes(), &inner).unwrap();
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
