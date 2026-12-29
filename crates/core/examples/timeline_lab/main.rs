//! Local zero-dependency Rust web lab comparing Cockpit's Antes vs Después chat timeline.
//! Runs `orchestrator_core::chat_timeline::TimelineAnimator` live over zero-lag localhost SSE.
//!
//! Run: `cargo run -p orchestrator-core --example timeline_lab` -> http://127.0.0.1:4178

mod scenario;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use scenario::{InputPatch, LabWorld};

const UI_HTML: &str = include_str!("ui.html");
const APP_CSS: &str = include_str!("app.css");
const APP_JS: &str = include_str!("app.js");
const MIC_JS: &str = include_str!("mic.js");
const RAIL_JS: &str = include_str!("rail.js");

type SharedWorld = Arc<(Mutex<LabWorld>, Condvar)>;

fn main() {
    let port: u16 = std::env::var("TIMELINE_LAB_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4178);
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr).expect("bind timeline_lab server");
    let world: SharedWorld = Arc::new((Mutex::new(LabWorld::new()), Condvar::new()));
    println!("Cockpit Chat Timeline Lab (Rust) -> http://{addr}");

    for stream in listener.incoming().flatten() {
        let state = Arc::clone(&world);
        thread::spawn(move || handle_client(stream, state));
    }
}

fn handle_client(mut stream: TcpStream, world: SharedWorld) {
    let _ = stream.set_nodelay(true);
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).is_err() || req_line.is_empty() {
        return;
    }
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let target = parts.next().unwrap_or("/");
    let path = target.split_once('?').map_or(target, |(p, _)| p);

    let mut content_len = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            content_len = v.trim().parse().unwrap_or(0).min(64 * 1024);
        }
    }

    if method == "GET" && path == "/api/stream" {
        serve_sse(stream, world);
        return;
    }

    let (status, content_type, body) = match (method, path) {
        ("GET", "/" | "/index.html") => ("200 OK", "text/html; charset=utf-8", UI_HTML.to_string()),
        ("GET", "/app.css") => ("200 OK", "text/css; charset=utf-8", APP_CSS.to_string()),
        ("GET", "/app.js") => ("200 OK", "application/javascript; charset=utf-8", APP_JS.to_string()),
        ("GET", "/mic.js") => ("200 OK", "application/javascript; charset=utf-8", MIC_JS.to_string()),
        ("GET", "/rail.js") => ("200 OK", "application/javascript; charset=utf-8", RAIL_JS.to_string()),
        ("GET", "/favicon.ico") => ("204 No Content", "image/x-icon", String::new()),
        ("GET", "/api/init") => {
            let (lock, _) = &*world;
            let mut guard = lock.lock().unwrap();
            let frame = guard.step(0.0);
            let payload = serde_json::json!({ "turns": guard.turns, "frame": frame }).to_string();
            ("200 OK", "application/json; charset=utf-8", payload)
        }
        ("POST", "/api/input") => {
            let mut buf = vec![0u8; content_len];
            if content_len > 0 && reader.read_exact(&mut buf).is_err() {
                return;
            }
            match serde_json::from_slice::<InputPatch>(&buf) {
                Ok(patch) => {
                    let (lock, cvar) = &*world;
                    {
                        let mut guard = lock.lock().unwrap();
                        guard.apply_patch(patch);
                    }
                    // Wake SSE stream immediately (<0.2ms) with zero out-of-order POST frame races.
                    cvar.notify_all();
                    ("200 OK", "application/json; charset=utf-8", r#"{"ok":true}"#.to_string())
                }
                Err(e) => ("400 Bad Request", "application/json; charset=utf-8", serde_json::json!({ "error": e.to_string() }).to_string()),
            }
        }
        _ => ("404 Not Found", "text/plain; charset=utf-8", "not found".to_string()),
    };

    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

fn serve_sse(mut stream: TcpStream, world: SharedWorld) {
    let header = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\n\r\n";
    if stream.write_all(header.as_bytes()).is_err() {
        return;
    }
    let (lock, cvar) = &*world;
    let mut last = Instant::now();
    loop {
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().clamp(0.001, 0.05);
        last = now;
        let (json, animating) = {
            let mut guard = lock.lock().unwrap();
            let frame = guard.step(dt);
            let active = !guard.paused && (frame.after.animating || frame.before.animating);
            (serde_json::to_string(&frame).unwrap_or_default(), active)
        };
        let chunk = format!("data: {json}\n\n");
        if stream.write_all(chunk.as_bytes()).is_err() || stream.flush().is_err() {
            break;
        }
        let wait_dur = Duration::from_millis(if animating { 14 } else { 85 });
        let guard = lock.lock().unwrap();
        let _ = cvar.wait_timeout(guard, wait_dur);
    }
}

#[cfg(test)]
mod tests {
    use super::scenario::{InputPatch, LabWorld};

    #[test]
    fn hover_and_voice_note_null_patches_collapse_cleanly() {
        let mut world = LabWorld::new();
        let enter: InputPatch = serde_json::from_str(r#"{"after_hovered":true,"after_cursor":5.5}"#).unwrap();
        world.apply_patch(enter);
        let mut frame = world.step(1.0 / 60.0);
        for _ in 0..45 { frame = world.step(1.0 / 60.0); }
        assert!(frame.after.expand > 0.94, "expected expanded: {}", frame.after.expand);

        let leave: InputPatch = serde_json::from_str(
            r#"{"before_hovered":false,"before_cursor":null,"after_hovered":false,"after_cursor":null}"#,
        ).unwrap();
        world.apply_patch(leave);
        assert_eq!(world.after_cursor, None);
        for _ in 0..75 { frame = world.step(1.0 / 60.0); }
        assert!(frame.after.expand < 0.03, "expected collapsed: {}", frame.after.expand);

        world.apply_patch(serde_json::from_str(r#"{"playing_voice_slot":8}"#).unwrap());
        assert_eq!(world.playing_voice_slot, Some(8));
        world.apply_patch(serde_json::from_str(r#"{"playing_voice_slot":null}"#).unwrap());
        assert_eq!(world.playing_voice_slot, None);
    }
}
