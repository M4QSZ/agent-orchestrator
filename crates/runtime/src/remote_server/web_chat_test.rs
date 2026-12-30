//! Real HTTP routes and temporary persistence. Only the agent's reply is a fixture.
use super::{
    Action, AgentId, Arc, Duration, HashSet, Mutex, Remote, StatusCode, Value, empty_state, json,
};
use crate::remote_server::{security::reply, types::load};

#[tokio::test(flavor = "current_thread")]
async fn browser_chat_round_trip() {
    let data = crate::skills::app_data_dir();
    assert!(data.starts_with(std::env::temp_dir()));
    assert!(
        data.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("cockpit-runtime-test-")
    );
    let secret = [AgentId::new().0.into_bytes(), AgentId::new().0.into_bytes()].concat();
    let remote = Remote(Arc::new(Mutex::new(empty_state(secret))));
    let thread = AgentId::new();
    let publish = |turns: Value| {
        remote.publish(json!({
            "host":"QA", "active":thread,
            "threads":[{"id":thread,"title":"QA","running":false,"queued":0,"turns":turns}]
        }))
    };
    publish(json!([]));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = remote.clone();
    let task = tokio::spawn(async move {
        while let Ok((stream, addr)) = listener.accept().await {
            let server = server.clone();
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(
                    move |req: hyper::Request<hyper::body::Incoming>| {
                        let server = server.clone();
                        async move {
                            let result = match req.uri().path() {
                                "/" | "/v1/pair" | "/v1/state" | "/v1/performance" | "/v1/prompt" | "/v1/logout" => {
                                    server.route(req, addr.ip()).await
                                }
                                "/favicon.ico" => reply(StatusCode::NO_CONTENT, Value::Null),
                                _ => reply(StatusCode::NOT_FOUND, Value::Null),
                            };
                            Ok::<_, std::convert::Infallible>(result)
                        }
                    },
                );
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(stream), svc)
                    .await;
            });
        }
    });

    let code = remote.pairing_code();
    let manual = std::env::var("COCKPIT_TEST_WEB_BROWSER").as_deref() == Ok("1");
    let client = if manual {
        // An ephemeral pairing code for a disposable test device. No relay or LAN.
        println!("QA {origin}/ {code}");
        None
    } else {
        Some(tokio::task::spawn_blocking(move || {
            exercise(&origin, code, thread)
        }))
    };
    let exchange = async {
        let mut received = false;
        loop {
            while let Some(action) = remote.next(&HashSet::new()) {
                let Action::Prompt(prompt) = action else {
                    panic!("unexpected action")
                };
                assert!(!received, "a duplicate UUID reached the agent twice");
                assert_eq!(prompt.thread, thread);
                assert_eq!(prompt.text, "QA");
                let pending: Vec<super::Prompt> = load("remote_inbox.json").unwrap();
                assert_eq!(pending.len(), 1);
                assert_eq!(pending[0].id, prompt.id);
                remote.acknowledge(prompt.id).unwrap();
                assert!(
                    load::<Vec<super::Prompt>>("remote_inbox.json")
                        .unwrap()
                        .is_empty()
                );
                publish(json!([
                    {"id":prompt.id,"user":true,"text":"QA"},
                    {"id":AgentId::new(),"user":false,"text":"QA OK"}
                ]));
                received = true;
            }
            if received && remote.devices().is_empty() {
                break;
            }
            if client.as_ref().is_some_and(|job| job.is_finished()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        received
    };
    let received =
        tokio::time::timeout(Duration::from_secs(if manual { 120 } else { 12 }), exchange)
            .await
            .unwrap();
    if let Some(client) = client {
        client.await.unwrap();
    }
    assert!(received);
    assert!(remote.devices().is_empty());
    assert_eq!(load::<Value>("remote_devices.json").unwrap(), json!([]));
    assert!(remote.pending_counts().is_empty());
    task.abort();
}

fn exercise(origin: &str, code: String, thread: AgentId) {
    let http = ureq::AgentBuilder::new()
        .try_proxy_from_env(false)
        .timeout(Duration::from_secs(4))
        .build();
    let req = |verb: &str, path: &str| {
        http.request(verb, &format!("{origin}{path}"))
            .set("Origin", origin)
            .set("Content-Type", "application/json")
    };
    let parse =
        |r: ureq::Response| serde_json::from_str::<Value>(&r.into_string().unwrap()).unwrap();
    assert_eq!(
        req("GET", "/").call().unwrap().into_string().unwrap(),
        super::WEB_CLIENT_HTML
    );
    let session = parse(
        req("POST", "/v1/pair")
            .send_string(&json!({"otp":code,"label":"QA"}).to_string())
            .unwrap(),
    );
    let auth = format!("Bearer {}", session["token"].as_str().unwrap());
    let state = || req("GET", "/v1/state").set("Authorization", &auth);
    let performance = || req("GET", "/v1/performance");
    assert!(matches!(performance().call(), Err(ureq::Error::Status(401, _))));
    let sample = parse(performance().set("Authorization", &auth).call().unwrap());
    assert!(sample["cpu_pct"].is_number());
    assert!(sample["ram_used_pct"].is_number());
    assert!(sample.get("disk_used_pct").is_some());
    assert!(sample.get("gpu_pct").is_some());
    let first = state().call().unwrap();
    let etag = first.header("ETag").unwrap().to_owned();
    assert_eq!(parse(first)["active"], json!(thread));
    assert_eq!(
        state().set("If-None-Match", &etag).call().unwrap().status(),
        304
    );
    let body = json!({"thread":thread,"text":"QA","id":AgentId::new()}).to_string();
    let send = || {
        req("POST", "/v1/prompt")
            .set("Authorization", &auth)
            .send_string(&body)
            .unwrap()
            .status()
    };
    assert_eq!(send(), 202);
    assert_eq!(send(), 202);
    for _ in 0..100 {
        let next = state().set("If-None-Match", &etag).call().unwrap();
        if next.status() == 200 {
            assert_eq!(parse(next)["threads"][0]["turns"][1]["text"], "QA OK");
            assert_eq!(send(), 202);
            assert_eq!(
                req("POST", "/v1/logout")
                    .set("Authorization", &auth)
                    .send_string("{}")
                    .unwrap()
                    .status(),
                200
            );
            assert!(matches!(state().call(), Err(ureq::Error::Status(401, _))));
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("reply never arrived");
}

#[test]
fn web_client_wallpaper_stacking_and_picker_invariants() {
    let html = super::WEB_CLIENT_HTML;
    assert!(
        html.contains("body.has-wp{background:transparent}"),
        "body must become transparent when wallpaper is active so body background never hides .wp-layer"
    );
    assert!(
        !html.contains(".wp-layer{position:fixed;inset:0;z-index:-2"),
        ".wp-layer must not use negative z-index behind body background"
    );
    assert!(
        html.contains(".wp-layer{position:fixed;inset:0;z-index:0;")
            && html.contains(".wp-scrim{position:fixed;inset:0;z-index:0;"),
        ".wp-layer and .wp-scrim must sit at z-index:0 under .app (z-index:1)"
    );
    assert!(
        html.contains("id=\"wpInput\" type=\"file\" accept=\"image/*\" class=\"sr-only\"")
            && html.contains("<label for=\"wpInput\" id=\"wpPickBtn\""),
        "wpInput must use .sr-only paired with native <label for=\"wpInput\"> for mobile Safari picker reliability"
    );
    assert!(
        !html.contains("max-width:780px;margin:0 auto;background:var(--bg);"),
        ".app must span full viewport width without left/right invisible sidebars"
    );
    assert!(
        html.contains("c.toDataURL(\"image/jpeg\",0.84)"),
        "web wallpaper loader must downscale large phone photos before persisting in localStorage"
    );
}

#[test]
fn web_client_working_indicators_use_three_rounded_bars() {
    let html = super::WEB_CLIENT_HTML;
    assert!(html.contains(r#"id="headerEq" class="cockpit-eq hide""#));
    assert!(html.contains("<i></i><i></i><i></i>"));
    assert!(html.contains("border-radius:999px"));
    assert!(!html.contains("cockpit-ripple") && !html.contains("cockpit-orbital"));
    for delay in ["", ".22s ", ".44s "] {
        let timing = format!("cockpit-eq-bar 1.05s ease-in-out {delay}infinite");
        assert!(html.contains(&timing));
    }
}
