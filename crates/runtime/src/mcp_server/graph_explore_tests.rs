//! Pruebas MCP Code Mode de `fs_graph(action:"explore" | "call_path")` en solo lectura / remoto.

use super::*;

#[test]
fn fs_graph_explore_and_call_path_work_via_codemode_in_readonly_remote() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("math.rs"),
        "pub fn double_val(n: i32) -> i32 {\n    n * 2\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("service.rs"),
        "use crate::math::double_val;\npub fn quote_price(n: i32) -> i32 {\n    double_val(n) + 1\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("main.rs"),
        "mod math;\nmod service;\nuse crate::service::quote_price;\nfn main() {\n    let _ = quote_price(5);\n}\n",
    )
    .unwrap();

    // 1. `cockpit_search` discovers `fs_graph` for `explore` and `call_path` queries.
    let s1 = handle_codemode_search(&json!({ "query": "explore call_path" }), false, 0);
    let s1_txt = s1["content"][0]["text"].as_str().unwrap();
    assert!(s1_txt.contains("fs_graph"), "s1={s1_txt}");

    // 2. Executable in SafeReadOnly + Remote session via `cockpit_execute`.
    with_permission_profile_for_test(orchestrator_core::PermissionProfile::SafeReadOnly, || {
        with_remote_run_for_test(true, || {
            let exp = handle_codemode_execute(
                &json!({
                    "tool": "fs_graph",
                    "args": {
                        "action": "explore",
                        "path": tmp.path().to_string_lossy(),
                        "symbol": "quote_price",
                        "depth": 1
                    }
                }),
                false,
                0,
            );
            assert_ne!(exp.get("isError").and_then(Value::as_bool), Some(true), "exp={exp}");
            let exp_txt = exp["content"][0]["text"].as_str().unwrap();
            assert!(exp_txt.contains("double_val"), "missing callee: {exp_txt}");
            assert!(exp_txt.contains("main"), "missing caller: {exp_txt}");
            assert!(exp_txt.contains("double_val(n) + 1"), "missing source: {exp_txt}");

            let cp = handle_codemode_execute(
                &json!({
                    "tool": "fs_graph",
                    "args": {
                        "action": "call_path",
                        "path": tmp.path().to_string_lossy(),
                        "from": "main",
                        "to": "double_val"
                    }
                }),
                false,
                0,
            );
            assert_ne!(cp.get("isError").and_then(Value::as_bool), Some(true), "cp={cp}");
            let cp_txt = cp["content"][0]["text"].as_str().unwrap();
            assert!(cp_txt.contains("2 hops, directed calls"), "cp={cp_txt}");
            assert!(cp_txt.contains("quote_price"), "cp={cp_txt}");
        });
    });
}
