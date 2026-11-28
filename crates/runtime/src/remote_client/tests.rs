//! Pruebas unitarias del cliente remoto (orígenes, OTP, configuración curl y parseo de estado).

use serde_json::json;

use super::http::{curl_config, split_status};
use super::*;

#[test]
fn origin_and_otp_validation() {
    assert_eq!(
        normalize_origin(" https://Cockpit-Relay.example.workers.dev:443/ ").as_deref(),
        Some("https://cockpit-relay.example.workers.dev")
    );
    assert_eq!(
        normalize_origin("https://cockpit-relay.example.workers.dev/n/ckpt-abc123/").as_deref(),
        Some("https://cockpit-relay.example.workers.dev/n/ckpt-abc123")
    );
    assert_eq!(
        normalize_origin("http://192.168.1.42:47823/").as_deref(),
        Some("http://192.168.1.42:47823")
    );
    let expected_default = format!("http://192.168.1.42:{}", crate::remote_server::PORT);
    assert_eq!(
        normalize_origin("192.168.1.42").as_deref(),
        Some(expected_default.as_str())
    );
    assert_eq!(
        normalize_origin("10.0.0.5:47823").as_deref(),
        Some("http://10.0.0.5:47823")
    );
    for bad in [
        "http://relay.example.dev",
        "http://8.8.8.8:47823",
        "https://relay.example.dev/x",
        "https://a@relay.example.dev",
        "https://relay..example.dev",
        "https://relay.example.dev?x",
        "https://relay.dev/bad/path",
    ] {
        assert!(normalize_origin(bad).is_none(), "{bad}");
    }
    assert_eq!(normalize_otp("0123 4567").as_deref(), Some("01234567"));
    assert!(normalize_otp("1234567").is_none());
    assert!(normalize_otp("1234567a").is_none());
}

#[test]
fn curl_config_escapes_body_and_keeps_token_in_header() {
    let cfg = curl_config(
        "https://cockpit-relay.example.workers.dev/n/pc1/v1/prompt",
        Some("tok"),
        Some(&json!({"text":"a \"b\" \\ c\nd"})),
        10,
    );
    assert!(cfg.contains("header = \"Authorization: Bearer tok\""));
    assert!(cfg.contains("proto = \"=https\""));
    let line = cfg.lines().find(|l| l.starts_with("data-binary")).unwrap();
    assert_eq!(line, r#"data-binary = "{\"text\":\"a \\\"b\\\" \\\\ c\\nd\"}""#);

    let lan_cfg = curl_config("http://192.168.1.42:47823/v1/pair", None, None, 10);
    assert!(lan_cfg.contains("proto = \"=http\""));
}

#[test]
fn status_split_and_state_parsing() {
    assert_eq!(split_status("{\"a\":1}\n202"), Some((202, "{\"a\":1}")));
    assert_eq!(split_status("\n000").map(|s| s.0), Some(0));
    let state: RemoteState = serde_json::from_str(
        r#"{"active":null,"threads":[{"id":"t","title":"Hola","project":"app","running":true,"turns":[{"id":3,"user":true,"text":"x","status":null,"error":null}]}],"resources":"ok","usage":[]}"#,
    )
    .unwrap();
    assert!(state.threads[0].running);
    assert_eq!(
        state.project_list(),
        vec![RemoteProject {
            name: "app".into(),
            path: String::new()
        }]
    );
}
