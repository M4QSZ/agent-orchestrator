//! Pruebas unitarias de `code_intel` (esqueletos, delimitadores, repomap, blast radius y TDAD).

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use super::repomap::collect_source_symbols;
use super::*;

#[test]
fn rust_skeleton_extracts_signatures_with_ranges_and_reduces_bytes() {
    let mut src = String::from(
        "use std::collections::HashMap;\nuse std::path::Path;\n\npub struct Demo {\n    pub a: usize,\n    pub b: String,\n}\n\npub fn compute(x: usize) -> usize {\n",
    );
    for i in 0..80 {
        src.push_str(&format!("    let v{i} = x.wrapping_add({i});\n"));
    }
    src.push_str("    x + 1\n}\n");

    let skel = extract_skeleton(Path::new("demo.rs"), &src, false, None);
    assert!(
        skel.len() * 100 <= src.len() * 30,
        "expected >=70% reduction, got {} -> {}",
        src.len(),
        skel.len()
    );
    assert!(skel.contains("pub struct Demo"));
    assert!(skel.contains("[L9-L91] pub fn compute(x: usize) -> usize"));
}

#[test]
fn enclosing_symbol_resolves_innermost_function() {
    let src = "struct App;\nimpl App {\n    fn helper(&self) {\n        let x = 1;\n        let y = x + 2;\n    }\n}\n";
    let spans = symbol_ranges_for_file(Path::new("app.rs"), src);
    let hit = enclosing_symbol(&spans, 4).expect("should find enclosing fn");
    assert!(hit.signature.contains("fn helper"), "got {}", hit.signature);
    assert_eq!(hit.start_line, 3);
    assert_eq!(hit.end_line, 6);
}

#[test]
fn delimiter_balance_detects_broken_braces_and_ignores_comments_and_lifetimes() {
    let ok_src =
        "fn f<'a>(x: &'a str) -> usize {\n    // {\n    let s = \"(\";\n    x.len()\n}\n";
    assert_eq!(
        check_delimiter_balance(ok_src),
        DelimiterBalance {
            brace_diff: 0,
            paren_diff: 0
        }
    );
    let broken = "fn f(x: usize {\n    x + 1\n";
    assert_eq!(
        check_delimiter_balance(broken),
        DelimiterBalance {
            brace_diff: 1,
            paren_diff: 1
        }
    );
}

#[test]
fn collect_source_symbols_includes_private_fn_and_impl() {
    let dir = std::env::temp_dir().join(format!("cockpit_code_intel_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("sample.rs"),
        "struct Engine;\nimpl Engine {\n    fn private_step() {}\n}\n",
    )
    .unwrap();
    let mut map = BTreeMap::new();
    collect_source_symbols(&dir, &dir, 0, &mut map);
    let syms = map.get("sample.rs").expect("sample.rs indexed");
    assert!(syms.iter().any(|s| s == "impl Engine"), "syms={syms:?}");
    assert!(syms.iter().any(|s| s == "private_step"), "syms={syms:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn blast_radius_separates_definitions_and_callers_with_word_boundaries() {
    let dir = std::env::temp_dir().join(format!("cockpit_blast_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("core.rs"),
        "pub fn compute_fee(x: u32) -> u32 {\n    x * 2\n}\npub fn compute_fee_extra() {}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app.rs"),
        "// compute_fee comment ignored\nfn checkout() {\n    let f = compute_fee(10);\n}\n",
    )
    .unwrap();

    let report = blast_radius(&dir, "compute_fee", 40);
    assert!(report.contains("[Definiciones]"), "report={report}");
    assert!(report.contains("core.rs:1: pub fn compute_fee"), "report={report}");
    assert!(!report.contains("compute_fee_extra"), "word boundary failed: {report}");
    assert!(report.contains("[Referencias / Llamadores]"), "report={report}");
    assert!(report.contains("app.rs:3 [en fn checkout()"), "report={report}");
    assert!(!report.contains("comment ignored"), "comments should be skipped: {report}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn extract_skeleton_focused_keeps_matching_methods_and_enclosing_impl() {
    let src = "\
struct App;
impl App {
    fn render_sidebar(&self) {
        let a = 1;
    }
    fn quota_refresh_timer(&self) {
        let b = 2;
    }
    fn unrelated_helper(&self) {
        let c = 3;
    }
}
pub fn standalone_unrelated() { let z = 0; }
";
    let focused = extract_skeleton_focused(Path::new("app.rs"), src, false, None, Some("quota"));
    assert!(focused.contains("impl App"), "should retain enclosing impl: {focused}");
    assert!(focused.contains("quota_refresh_timer"), "should keep matching fn: {focused}");
    assert!(!focused.contains("render_sidebar"), "should omit unrelated method: {focused}");
    assert!(!focused.contains("standalone_unrelated"), "should omit unrelated fn: {focused}");
}

#[test]
fn cochange_mining_ranks_historically_coupled_files_and_skips_bulk_commits() {
    let dir = std::env::temp_dir().join(format!("cockpit_cochange_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run_git = |args: &[&str]| {
        let mut c = Command::new("git");
        c.args(args).current_dir(&dir);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        assert!(c.output().unwrap().status.success(), "git {:?} failed", args);
    };
    run_git(&["init"]);
    run_git(&["config", "user.email", "test@cockpit.local"]);
    run_git(&["config", "user.name", "Cockpit Test"]);

    for i in 1..=3 {
        std::fs::write(dir.join("router.rs"), format!("pub fn r() -> u32 {{ {i} }}\n")).unwrap();
        std::fs::write(dir.join("mcp.rs"), format!("pub fn m() -> u32 {{ {i} }}\n")).unwrap();
        run_git(&["add", "-A"]);
        run_git(&["commit", "-m", &format!("coupled {i}")]);
    }
    std::fs::write(dir.join("router.rs"), "pub fn r() -> u32 { 99 }\n").unwrap();
    std::fs::write(dir.join("noise.rs"), "pub fn n() {}\n").unwrap();
    run_git(&["add", "-A"]);
    run_git(&["commit", "-m", "single touch"]);

    let peers = cochange_neighbors(&dir, "router.rs", 50, 5);
    assert_eq!(peers.first(), Some(&("mcp.rs".to_string(), 3)), "peers={peers:?}");
    assert!(!peers.iter().any(|(f, _)| f == "noise.rs"), "noise should stay below threshold");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn impacted_tests_hint_resolves_crate_and_module_for_rust_and_python() {
    let dir = std::env::temp_dir().join(format!("cockpit_tdad_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let crate_dir = dir.join("crates").join("demo");
    std::fs::create_dir_all(crate_dir.join("src")).unwrap();
    std::fs::write(
        crate_dir.join("Cargo.toml"),
        "[package]\nname = \"demo-runtime\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let rs_file = crate_dir.join("src").join("router.rs");
    std::fs::write(&rs_file, "pub fn pick() {}\n").unwrap();
    let hint = impacted_tests_hint(&dir, &rs_file).expect("rust hint");
    assert!(hint.contains("cargo test -p demo-runtime router"), "hint={hint}");

    std::fs::create_dir_all(dir.join("tests")).unwrap();
    let py_file = dir.join("parser.py");
    std::fs::write(&py_file, "def parse(): pass\n").unwrap();
    std::fs::write(dir.join("tests").join("test_parser.py"), "def test_ok(): pass\n").unwrap();
    let py_hint = impacted_tests_hint(&dir, &py_file).expect("py hint");
    assert!(py_hint.contains("pytest -q tests/test_parser.py"), "py_hint={py_hint}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn extracts_luau_go_and_highlights_syntax_tokens() {
    let luau = r#"local Players = game:GetService("Players")
export type PlayerData = {
    coins: number,
}
local function awardCoins(player: Player, amount: number)
    if amount > 0 then
        print("ok")
    end
end
"#;
    let skel = extract_skeleton(Path::new("server/economy.luau"), luau, false, None);
    assert!(skel.contains("export type PlayerData"), "skel={skel}");
    assert!(skel.contains("[L5-L9] local function awardCoins"), "skel={skel}");

    let go = "package main\nfunc Serve(port int) error {\n    return nil\n}\n";
    let go_skel = extract_skeleton(Path::new("main.go"), go, false, None);
    assert!(go_skel.contains("[L2-L4] func Serve(port int) error"), "go_skel={go_skel}");

    let spans = highlight_code_line("demo.rs", "pub fn run(x: usize) -> String { \"ok\" } // hi");
    assert!(spans.iter().any(|s| s.kind == TokenKind::Keyword && s.text.contains("pub")));
    assert!(spans.iter().any(|s| s.kind == TokenKind::Function && s.text == "run"));
    assert!(spans.iter().any(|s| s.kind == TokenKind::Type && s.text == "String"));
    assert!(spans.iter().any(|s| s.kind == TokenKind::String && s.text == "\"ok\""));
    assert!(spans.iter().any(|s| s.kind == TokenKind::Comment && s.text.contains("// hi")));

    // Multiline stateful highlighting: block comment + Rust raw string + JS template literal.
    let mut st = HighlightState::Normal;
    let l1 = highlight_code_line_stateful("demo.rs", "/* start comment", &mut st);
    assert_eq!(st, HighlightState::BlockComment);
    assert!(l1.iter().all(|s| s.kind == TokenKind::Comment));
    let l2 = highlight_code_line_stateful("demo.rs", "middle */ let s = r#\"raw", &mut st);
    assert_eq!(st, HighlightState::RustRawString(1));
    assert!(l2.iter().any(|s| s.kind == TokenKind::Keyword && s.text == "let"));
    let l3 = highlight_code_line_stateful("demo.rs", "line2\"#; // done", &mut st);
    assert_eq!(st, HighlightState::Normal);
    assert!(l3.iter().any(|s| s.kind == TokenKind::String && s.text.contains("line2\"#")));
}

#[test]
fn code_graph_resolves_real_rust_cross_crate_ts_py_imports_without_false_edges() {
    let dir = std::env::temp_dir().join(format!(
        "cockpit_code_graph_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);

    // Multi-crate Rust workspace: two unrelated `types.rs` files in separate crates must NOT cross-link.
    std::fs::create_dir_all(dir.join("crates/core/src")).unwrap();
    std::fs::create_dir_all(dir.join("crates/app/src/net")).unwrap();
    std::fs::create_dir_all(dir.join("web/src/components")).unwrap();
    std::fs::create_dir_all(dir.join("pypkg/sub")).unwrap();

    std::fs::write(
        dir.join("crates/core/Cargo.toml"),
        "[package]\nname = \"demo-core\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("crates/core/src/lib.rs"), "pub mod types;\n").unwrap();
    std::fs::write(dir.join("crates/core/src/types.rs"), "pub struct CoreId;\n").unwrap();

    std::fs::write(
        dir.join("crates/app/Cargo.toml"),
        "[package]\nname = \"demo-app\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("crates/app/src/main.rs"),
        "mod types;\nmod net;\nuse demo_core::types::CoreId;\nfn main() {}\n",
    )
    .unwrap();
    std::fs::write(dir.join("crates/app/src/types.rs"), "pub struct AppState;\n").unwrap();
    std::fs::write(
        dir.join("crates/app/src/net/mod.rs"),
        "use crate::types::AppState;\npub mod client;\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("crates/app/src/net/client.rs"),
        "use super::super::types::AppState;\nuse demo_core::types::CoreId;\n",
    )
    .unwrap();

    // TypeScript relative imports.
    std::fs::write(dir.join("web/src/api.ts"), "export const ping = () => 1;\n").unwrap();
    std::fs::write(
        dir.join("web/src/components/Panel.tsx"),
        "import { ping } from '../api';\nexport const Panel = () => ping();\n",
    )
    .unwrap();

    // Python relative + package imports.
    std::fs::write(dir.join("pypkg/__init__.py"), "").unwrap();
    std::fs::write(dir.join("pypkg/utils.py"), "def helper(): return 1\n").unwrap();
    std::fs::write(dir.join("pypkg/sub/__init__.py"), "").unwrap();
    std::fs::write(
        dir.join("pypkg/sub/worker.py"),
        "from ..utils import helper\n",
    )
    .unwrap();

    // 1. hubs: core/types.rs and app/types.rs should show real fan-in.
    let hubs = graph_query(&dir, "hubs", None, None, None, 1, 15, true).unwrap();
    assert!(hubs.contains("crates/core/src/types.rs"), "hubs={hubs}");
    assert!(hubs.contains("crates/app/src/types.rs"), "hubs={hubs}");

    // 2. neighbors on app/net/mod.rs: MUST import app/types.rs, NOT core/types.rs!
    let net_nbrs = graph_query(
        &dir,
        "neighbors",
        Some("crates/app/src/net/mod.rs"),
        None,
        None,
        1,
        15,
        true,
    )
    .unwrap();
    assert!(net_nbrs.contains("crates/app/src/types.rs"), "nbrs={net_nbrs}");
    assert!(net_nbrs.contains("crates/app/src/net/client.rs"), "nbrs={net_nbrs}");
    assert!(
        !net_nbrs.contains("crates/core/src/types.rs"),
        "must not falsely link unrelated crate types.rs: {net_nbrs}"
    );

    // 3. depth=2 neighbors from main.rs reaches net/client.rs via net/mod.rs.
    let d2 = graph_query(
        &dir,
        "neighbors",
        Some("crates/app/src/main.rs"),
        None,
        None,
        2,
        20,
        true,
    )
    .unwrap();
    assert!(d2.contains("d2 crates/app/src/net/client.rs"), "d2={d2}");

    // 4. shortest path across crates: main.rs -> net/mod.rs -> net/client.rs -> core/types.rs (or direct main -> core/types).
    let path_rs = graph_query(
        &dir,
        "path",
        None,
        Some("crates/app/src/net/mod.rs"),
        Some("crates/core/src/types.rs"),
        1,
        15,
        true,
    )
    .unwrap();
    assert!(path_rs.contains("2 hops, directed imports"), "path={path_rs}");
    assert!(path_rs.contains("crates/app/src/net/client.rs -> crates/core/src/types.rs"), "path={path_rs}");

    // 5. TS & Python shortest paths.
    let path_ts = graph_query(&dir, "path", None, Some("Panel.tsx"), Some("api.ts"), 1, 15, true).unwrap();
    assert!(path_ts.contains("1 hops, directed imports"), "path_ts={path_ts}");
    let path_py = graph_query(&dir, "path", None, Some("worker.py"), Some("utils.py"), 1, 15, true).unwrap();
    assert!(path_py.contains("1 hops, directed imports"), "path_py={path_py}");

    // 6. Ambiguous short name returns helpful error listing candidates.
    let ambig = graph_query(&dir, "neighbors", Some("types.rs"), None, None, 1, 15, true)
        .expect_err("two types.rs files should be ambiguous");
    assert!(ambig.contains("Ambiguous node"), "ambig={ambig}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn code_graph_includes_git_cochanges_and_persists_user_cache_outside_repo() {
    let dir = std::env::temp_dir().join(format!(
        "cockpit_code_graph_git_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let git = |args: &[&str]| {
        let mut cmd = Command::new("git");
        cmd.args(args).current_dir(&dir);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.output().map(|o| o.status.success()).unwrap_or(false)
    };
    if !git(&["init"]) {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    git(&["config", "user.email", "test@cockpit.local"]);
    git(&["config", "user.name", "Cockpit Test"]);

    std::fs::write(dir.join("alpha.py"), "x = 1\n").unwrap();
    std::fs::write(dir.join("beta.py"), "y = 1\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-m", "c1"]);

    std::fs::write(dir.join("alpha.py"), "x = 2\n").unwrap();
    std::fs::write(dir.join("beta.py"), "y = 2\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-m", "c2"]);

    let nbrs = graph_query(&dir, "neighbors", Some("alpha.py"), None, None, 1, 10, true).unwrap();
    assert!(nbrs.contains("[Co-changes ~]"), "nbrs={nbrs}");
    assert!(nbrs.contains("beta.py (2x)"), "nbrs={nbrs}");

    let co_path = graph_query(&dir, "path", None, Some("alpha.py"), Some("beta.py"), 1, 10, true).unwrap();
    assert!(co_path.contains("imports+cochange"), "co_path={co_path}");
    assert!(co_path.contains("alpha.py ~ beta.py [cochange 2x]"), "co_path={co_path}");

    // Repo must NEVER be polluted with `.cockpit/code_graph.json`.
    assert!(!dir.join(".cockpit").exists(), "graph cache must live in user cache, not repo");

    let _ = std::fs::remove_dir_all(&dir);
}
