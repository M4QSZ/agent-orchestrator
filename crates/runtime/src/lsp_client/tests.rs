//! Pruebas unitarias del cliente LSP.

use std::io::BufReader;
use std::path::Path;

use serde_json::json;

use super::language::LspLanguage;
use super::query::format_locations;
use super::transport::read_lsp_frame;

#[test]
fn detects_supported_languages_and_formats_locations() {
    assert_eq!(LspLanguage::from_path(Path::new("combat.luau")), Some(LspLanguage::Luau));
    assert_eq!(LspLanguage::from_path(Path::new("init.lua")), Some(LspLanguage::Luau));
    assert_eq!(LspLanguage::from_path(Path::new("gen.py")), Some(LspLanguage::Python));
    assert_eq!(LspLanguage::from_path(Path::new("main.rs")), Some(LspLanguage::Rust));
    assert_eq!(LspLanguage::from_path(Path::new("notes.md")), None);

    let loc = json!([
        {
            "uri": "file:///C:/repo/scripts/player.luau",
            "range": { "start": { "line": 41, "character": 4 } }
        },
        {
            "uri": "file:///Users/dev/my%20repo/player.luau",
            "range": { "start": { "line": 9, "character": 0 } }
        }
    ]);
    assert_eq!(
        format_locations(&loc, 10),
        vec![
            "C:/repo/scripts/player.luau:42:5".to_string(),
            "/Users/dev/my repo/player.luau:10:1".to_string(),
        ]
    );
}

#[test]
fn lsp_frame_parser_reads_content_length_payload() {
    let body = r#"{"jsonrpc":"2.0","id":1,"result":{"ok":true}}"#;
    let raw = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
    let mut cursor = BufReader::new(raw.as_bytes());
    let parsed = read_lsp_frame(&mut cursor).unwrap();
    assert_eq!(parsed["id"], 1);
    assert_eq!(parsed["result"]["ok"], true);
}
