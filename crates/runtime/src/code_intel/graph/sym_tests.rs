//! Pruebas unitarias del grafo de símbolos cacheado (`explore` y `call_path`).

use super::*;

#[test]
fn explore_returns_source_calls_callers_and_disambiguates_via_imports() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("crates/app/src")).unwrap();
    std::fs::create_dir_all(root.join("crates/other/src")).unwrap();
    std::fs::write(
        root.join("crates/app/Cargo.toml"),
        "[package]\nname = \"demo-app\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("crates/other/Cargo.toml"),
        "[package]\nname = \"demo-other\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    // Two unrelated modules both define `normalize` — import-guided resolution must pick the imported one!
    std::fs::write(
        root.join("crates/app/src/pricing.rs"),
        "pub fn normalize(v: i32) -> i32 {\n    v.max(0)\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("crates/other/src/noise.rs"),
        "pub fn normalize(v: i32) -> i32 {\n    v + 1\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("crates/app/src/billing.rs"),
        "use crate::pricing::normalize;\n\npub fn compute_total(raw: i32) -> i32 {\n    // fake_comment_call() \"string_call\"\n    normalize(raw) * 2\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("crates/app/src/main.rs"),
        "mod pricing;\nmod billing;\nuse crate::billing::compute_total;\n\nfn handle_order() -> i32 {\n    compute_total(42)\n}\n",
    )
    .unwrap();

    let packet = graph_explore(root, "compute_total", None, 2, 15, 40, true).unwrap();
    assert!(packet.contains("# fs_graph explore `compute_total`"), "{packet}");
    assert!(packet.contains("[Source crates/app/src/billing.rs:"), "{packet}");
    assert!(packet.contains("normalize(raw) * 2"), "{packet}");
    assert!(packet.contains("[Calls ->]"), "{packet}");
    assert!(packet.contains("crates/app/src/pricing.rs"), "must resolve imported normalize: {packet}");
    assert!(
        !packet.contains("crates/other/src/noise.rs"),
        "must not link unrelated normalize: {packet}"
    );
    assert!(packet.contains("[Called by <-]"), "{packet}");
    assert!(packet.contains("handle_order"), "{packet}");
    assert!(packet.contains("[File graph]"), "{packet}");
    assert!(packet.contains("cargo test -p demo-app"), "{packet}");

    // `max_lines: 0` omits verbatim source for ultra-low-token graph-only checks.
    let no_src = graph_explore(root, "compute_total", None, 1, 15, 0, true).unwrap();
    assert!(!no_src.contains("[Source "), "{no_src}");
    assert!(no_src.contains("handle_order"), "{no_src}");
}

#[test]
fn call_path_traces_multi_hop_chain_and_ignores_comments_and_strings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/leaf.ts"),
        "export function persistRecord(x: number) {\n  return x;\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/mid.ts"),
        "import { persistRecord } from './leaf';\nexport function saveOrder(x: number) {\n  return persistRecord(x);\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/top.ts"),
        "import { saveOrder } from './mid';\nexport function runCheckout() {\n  return saveOrder(7);\n}\nexport function decoyCommentOnly() {\n  // persistRecord()\n  const msg = \"persistRecord\";\n  return msg;\n}\n",
    )
    .unwrap();

    let chain = graph_call_path(root, "runCheckout", "persistRecord", None).unwrap();
    assert!(chain.contains("2 hops, directed calls"), "{chain}");
    assert!(chain.contains("runCheckout (src/top.ts:L2) -> saveOrder (src/mid.ts:L2) [calls]"), "{chain}");
    assert!(chain.contains("saveOrder (src/mid.ts:L2) -> persistRecord (src/leaf.ts:L1) [calls]"), "{chain}");

    let fake = graph_call_path(root, "decoyCommentOnly", "persistRecord", None).unwrap();
    assert!(fake.contains("no call connection found"), "comments/strings must not create edges: {fake}");
}

#[test]
fn explore_disambiguates_with_file_prefix_and_file_hint() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("a")).unwrap();
    std::fs::create_dir_all(root.join("b")).unwrap();
    std::fs::write(root.join("a/one.py"), "def process():\n    return 1\n").unwrap();
    std::fs::write(root.join("b/two.py"), "def process():\n    return 2\n").unwrap();

    let picked = graph_explore(root, "b/two.py::process", None, 1, 10, 20, false).unwrap();
    assert!(picked.contains("-> b/two.py:L1-L2"), "{picked}");
    assert!(picked.contains("return 2"), "{picked}");
}
