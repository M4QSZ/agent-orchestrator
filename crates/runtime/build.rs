//! Embed the mobile client as one response for the relay and its inline-only CSP.
//! The local QA and screenshot tools expand the same markers in scripts/web-client.mjs.
use std::{env, fs, path::PathBuf};

fn main() {
    let template = "src/web_client.html";
    println!("cargo:rerun-if-changed={template}");
    let mut html = String::new();
    for line in fs::read_to_string(template).expect("read web client template").lines() {
        if let Some(name) = line.strip_prefix("/* @inline ").and_then(|s| s.strip_suffix(" */")) {
            assert!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b)));
            let path = format!("src/web_client/{name}");
            println!("cargo:rerun-if-changed={path}");
            let source = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
            html.push_str(source.trim_end_matches(['\r', '\n']));
        } else {
            html.push_str(line);
        }
        html.push('\n');
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    fs::write(out.join("web_client.html"), html).expect("write embedded web client");
}
