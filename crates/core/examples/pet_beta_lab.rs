//! Local zero-dependency Rust web lab for testing `orchestrator_core::pet_beta`.
//! Serves both Beta collections: Flat Geometric Glyph (10) & Dark Glass + Neon (10).
//! Run: `cargo run -p orchestrator-core --example pet_beta_lab` -> http://127.0.0.1:4177

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

use orchestrator_core::pet_beta::{
    BetaEyes, BetaPet, BetaShape, BetaState, COLORS, GlassShape,
    glass_svg::render_glass_svg, svg::render_svg,
};

const INDEX_HTML: &str = include_str!("pet_beta_lab_ui.html");

fn main() {
    let port: u16 = std::env::var("PET_LAB_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4177);
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr).expect("bind pet_beta_lab server");
    println!("Cockpit Beta Pets Lab (Rust) -> http://{addr}");
    for stream in listener.incoming().flatten() {
        handle_client(stream);
    }
}

fn handle_client(mut stream: TcpStream) {
    let mut reader = BufReader::new(&stream);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).is_err() {
        return;
    }
    let target = req_line.split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let params = parse_query(query);

    let (status, content_type, body) = match path {
        "/" | "/index.html" => ("200 OK", "text/html; charset=utf-8", INDEX_HTML.to_string()),
        "/api/catalog" => ("200 OK", "application/json; charset=utf-8", catalog_json()),
        "/api/grid" => ("200 OK", "application/json; charset=utf-8", grid_json(&params)),
        "/api/svg" => ("200 OK", "image/svg+xml; charset=utf-8", single_svg(&params)),
        _ => ("404 Not Found", "text/plain; charset=utf-8", "not found".to_string()),
    };

    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

fn parse_query(q: &str) -> HashMap<String, String> {
    q.split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn parse_hex(raw: Option<&str>) -> Option<u32> {
    let clean = raw?.trim().trim_start_matches('#');
    if clean.len() == 6 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        u32::from_str_radix(clean, 16).ok()
    } else {
        None
    }
}

fn single_svg(params: &HashMap<String, String>) -> String {
    let collection = params.get("collection").map(String::as_str).unwrap_or("glass");
    let eyes = params.get("eyes").and_then(|s| BetaEyes::from_slug(s)).unwrap_or(BetaEyes::Capsules);
    let state = params.get("state").and_then(|s| BetaState::from_slug(s)).unwrap_or(BetaState::Idle);
    let color = parse_hex(params.get("color").map(String::as_str)).unwrap_or(COLORS[6]);
    let micro = params.get("micro").map(|v| v == "1").unwrap_or(false);
    if collection == "flat" {
        let shape = params.get("shape").and_then(|s| BetaShape::from_slug(s)).unwrap_or(BetaShape::Kitsu);
        let bevel = params.get("bevel").map(|v| v != "0").unwrap_or(true);
        render_svg(BetaPet::new(shape, eyes, color), state, bevel)
    } else {
        let shape = params.get("shape").and_then(|s| GlassShape::from_slug(s)).unwrap_or(GlassShape::Pod);
        render_glass_svg(shape, eyes, color, state, micro)
    }
}

fn catalog_json() -> String {
    let flat_shapes: Vec<_> = BetaShape::ALL.iter().map(|s| {
        let (en, es) = s.labels();
        serde_json::json!({ "slug": s.slug(), "en": en, "es": es, "index": s.index() })
    }).collect();
    let glass_shapes: Vec<_> = GlassShape::ALL.iter().map(|s| {
        let (en, es) = s.labels();
        serde_json::json!({ "slug": s.slug(), "en": en, "es": es, "index": s.index() })
    }).collect();
    let eyes: Vec<_> = BetaEyes::ALL.iter().map(|e| {
        let (en, es) = e.labels();
        serde_json::json!({ "slug": e.slug(), "en": en, "es": es, "index": e.index() })
    }).collect();
    let states: Vec<_> = BetaState::ALL.iter().map(|s| s.slug()).collect();
    let colors: Vec<_> = COLORS.iter().map(|c| format!("{c:06x}")).collect();
    serde_json::json!({
        "collections": { "glass": glass_shapes, "flat": flat_shapes },
        "eyes": eyes, "states": states, "colors": colors
    }).to_string()
}

fn grid_json(params: &HashMap<String, String>) -> String {
    let collection = params.get("collection").map(String::as_str).unwrap_or("glass");
    let eyes = params.get("eyes").and_then(|s| BetaEyes::from_slug(s)).unwrap_or(BetaEyes::Capsules);
    let state = params.get("state").and_then(|s| BetaState::from_slug(s)).unwrap_or(BetaState::Idle);
    let color = parse_hex(params.get("color").map(String::as_str)).unwrap_or(COLORS[6]);
    let bevel = params.get("bevel").map(|v| v != "0").unwrap_or(true);
    let mut svgs = serde_json::Map::new();
    let mut micros = serde_json::Map::new();
    if collection == "flat" {
        for shape in BetaShape::ALL {
            let s = render_svg(BetaPet::new(shape, eyes, color), state, bevel);
            micros.insert(shape.slug().to_string(), serde_json::Value::String(s.clone()));
            svgs.insert(shape.slug().to_string(), serde_json::Value::String(s));
        }
    } else {
        for shape in GlassShape::ALL {
            let full = render_glass_svg(shape, eyes, color, state, false);
            let micro = render_glass_svg(shape, eyes, color, state, true);
            svgs.insert(shape.slug().to_string(), serde_json::Value::String(full));
            micros.insert(shape.slug().to_string(), serde_json::Value::String(micro));
        }
    }
    serde_json::json!({ "svgs": svgs, "micros": micros }).to_string()
}
