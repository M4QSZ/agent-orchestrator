use super::cargo::{CargoPackage, CargoWorkspace, plan_cargo_files, strip_prefix_cross_platform};
use super::*;
use std::path::PathBuf;

fn sample_inertia_workspace() -> CargoWorkspace {
    CargoWorkspace {
        workspace_root: PathBuf::from("C:/repo/Agenda-Equipo/inertia"),
        packages: vec![
            CargoPackage {
                name: "inertia-mcp".into(),
                manifest_dir: "crates/inertia-mcp".into(),
                has_lib: true,
                lib_src_dir: Some("crates/inertia-mcp/src".into()),
                integration_tests: vec![
                    ("f0_dsl".into(), "crates/inertia-mcp/tests/f0_dsl.rs".into()),
                    ("native_sculpt".into(), "crates/inertia-mcp/tests/native_sculpt.rs".into()),
                ],
                bins: vec![],
                examples: vec![],
                reverse_deps: vec!["inertia-app".into()],
            },
            CargoPackage {
                name: "inertia-anim".into(),
                manifest_dir: "crates/inertia-anim".into(),
                has_lib: true,
                lib_src_dir: Some("crates/inertia-anim/src".into()),
                integration_tests: vec![("f0_ik".into(), "crates/inertia-anim/tests/f0_ik.rs".into())],
                bins: vec![],
                examples: vec![],
                reverse_deps: vec!["inertia-runtime".into(), "inertia-app".into()],
            },
            CargoPackage {
                name: "inertia-ir".into(),
                manifest_dir: "crates/inertia-ir".into(),
                has_lib: true,
                lib_src_dir: Some("crates/inertia-ir/src".into()),
                integration_tests: vec![],
                bins: vec![],
                examples: vec![],
                reverse_deps: vec!["inertia-mcp".into(), "inertia-anim".into()],
            },
            CargoPackage {
                name: "inertia-app".into(),
                manifest_dir: "crates/inertia-app".into(),
                has_lib: true,
                lib_src_dir: Some("crates/inertia-app/src".into()),
                integration_tests: vec![],
                bins: vec![("inertia-cli".into(), "crates/inertia-app/src/bin/inertia_cli.rs".into())],
                examples: vec![("perf_baseline".into(), "crates/inertia-app/examples/perf_baseline.rs".into())],
                reverse_deps: vec![],
            },
        ],
    }
}

#[test]
fn maps_rust_python_and_luau_files_to_targeted_checks() {
    let plan = plan_for_files(&[
        "crates/runtime/src/hooks.rs".into(),
        "crates/runtime/src/toon.rs".into(),
        "crates/ui/src/app.rs".into(),
        "herramientas/test_gen.py".into(),
        "herramientas/builder.py".into(),
        "scripts/combat.luau".into(),
    ]);
    assert!(plan.commands.contains(&"cargo test -p orchestrator-runtime --lib hooks".to_string()));
    assert!(plan.commands.contains(&"cargo test -p orchestrator-runtime --lib toon".to_string()));
    assert!(plan.commands.contains(&"cargo check -p orchestrator-ui".to_string()));
    assert!(plan.commands.contains(&"pytest -q herramientas/test_gen.py".to_string()));
    let expected_py = if cfg!(windows) {
        "python -m py_compile herramientas/builder.py"
    } else {
        "python3 -m py_compile herramientas/builder.py"
    };
    assert!(plan.commands.contains(&expected_py.to_string()));
    assert_eq!(plan.lsp_targets, vec!["scripts/combat.luau".to_string()]);
}

#[test]
fn never_returns_empty_for_unmapped_rust_or_manifest() {
    let plan = plan_for_files(&["crates/unknown-crate/src/foo.rs".into()]);
    assert_eq!(plan.commands, vec!["cargo check --workspace".to_string()]);

    let plan_lock = plan_for_files(&["Cargo.lock".into()]);
    assert_eq!(plan_lock.commands, vec!["cargo check --workspace".to_string()]);
}

#[test]
fn maps_f0_dsl_f0_ik_dependents_and_manifests_in_inertia_workspace() {
    let ws = sample_inertia_workspace();

    let dsl_cmds = plan_cargo_files(&ws, &["crates/inertia-mcp/tests/f0_dsl.rs".into()]);
    assert!(dsl_cmds.contains("cargo test -p inertia-mcp --test f0_dsl"));

    let ik_cmds = plan_cargo_files(&ws, &["crates/inertia-anim/tests/f0_ik.rs".into()]);
    assert!(ik_cmds.contains("cargo test -p inertia-anim --test f0_ik"));

    let ir_cmds = plan_cargo_files(&ws, &["crates/inertia-ir/src/lib.rs".into()]);
    assert!(ir_cmds.contains("cargo test -p inertia-ir --lib"));
    assert!(ir_cmds.contains("cargo check -p inertia-anim -p inertia-mcp"));

    let manifest_cmds = plan_cargo_files(&ws, &["crates/inertia-app/Cargo.toml".into()]);
    assert!(manifest_cmds.contains("cargo test -p inertia-app --lib"));

    let root_cfg = plan_cargo_files(&ws, &[".cargo/config.toml".into(), "Cargo.lock".into()]);
    assert!(root_cfg.contains("cargo check --workspace"));

    let ex_cmds = plan_cargo_files(&ws, &["crates/inertia-app/examples/perf_baseline.rs".into()]);
    assert!(ex_cmds.contains("cargo check -p inertia-app --example perf_baseline"));
}

#[test]
fn rebases_git_paths_across_win_linux_macos_and_handles_renames() {
    let porcelain = concat!(
        " M inertia/crates/inertia-mcp/tests/f0_dsl.rs\n",
        "R  inertia/crates/inertia-ir/src/old.rs -> inertia/crates/inertia-anim/src/new.rs\n",
        " M other-project/README.md\n",
    );
    let parsed = parse_git_porcelain(porcelain);
    assert_eq!(
        parsed,
        vec![
            "inertia/crates/inertia-mcp/tests/f0_dsl.rs",
            "inertia/crates/inertia-ir/src/old.rs",
            "inertia/crates/inertia-anim/src/new.rs",
            "other-project/README.md",
        ]
    );

    // Windows (verbatim + mixed case + backslashes)
    let win = rebase_git_paths(
        r"\\?\C:\Users\Dev\Agenda-Equipo",
        r"c:\users\dev\Agenda-Equipo\inertia",
        &parsed,
    );
    assert_eq!(
        win,
        vec![
            "crates/inertia-mcp/tests/f0_dsl.rs",
            "crates/inertia-ir/src/old.rs",
            "crates/inertia-anim/src/new.rs",
        ]
    );

    // Linux & macOS
    let linux = rebase_git_paths("/home/dev/Agenda-Equipo", "/home/dev/Agenda-Equipo/inertia", &parsed);
    assert_eq!(linux, win);
    let mac = rebase_git_paths("/Users/dev/Agenda-Equipo", "/Users/dev/Agenda-Equipo/inertia", &parsed);
    assert_eq!(mac, win);
    assert_eq!(strip_prefix_cross_platform("/a/b", "/a/b"), Some(String::new()));
}

#[test]
fn loads_workspace_metadata_cold_and_warm_and_maps_real_targets() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let t0 = std::time::Instant::now();
    let ws1 = super::cargo::load_workspace(&manifest_dir).expect("cockpit workspace metadata");
    let cold_ms = t0.elapsed().as_millis();

    let t1 = std::time::Instant::now();
    let ws2 = super::cargo::load_workspace(&manifest_dir).expect("cached workspace metadata");
    let warm_us = t1.elapsed().as_micros();

    assert_eq!(ws1.packages.len(), ws2.packages.len());
    assert!(ws1.packages.iter().any(|p| p.name == "orchestrator-runtime"));
    // Warm cache lookup must be sub-50ms (typically <1ms).
    assert!(warm_us < 50_000, "cold={cold_ms}ms warm={warm_us}us");

    let plan = plan_for_files_in(&manifest_dir, &["crates/runtime/src/rts/cargo.rs".into()]);
    assert!(plan.commands.contains(&"cargo test -p orchestrator-runtime --lib rts".to_string()));
    eprintln!("cockpit metadata cold={cold_ms}ms warm={warm_us}us");

    // If Inertia workspace exists in the repo checkout, verify real f0_dsl/f0_ik and cold/warm timing.
    let inertia_root = manifest_dir.join("../../Agenda-Equipo/inertia");
    if inertia_root.join("Cargo.toml").is_file() {
        let t_cold = std::time::Instant::now();
        let i_plan_cold = plan_for_files_in(
            &inertia_root,
            &[
                "crates/inertia-mcp/tests/f0_dsl.rs".into(),
                "crates/inertia-anim/tests/f0_ik.rs".into(),
            ],
        );
        let i_cold_ms = t_cold.elapsed().as_millis();

        let t_warm = std::time::Instant::now();
        let i_plan_warm = select_tests_for_diff(&inertia_root).expect("inertia select_tests_for_diff");
        let i_warm_ms = t_warm.elapsed().as_millis();

        assert!(i_plan_cold.commands.contains(&"cargo test -p inertia-mcp --test f0_dsl".to_string()));
        assert!(i_plan_cold.commands.contains(&"cargo test -p inertia-anim --test f0_ik".to_string()));
        if i_plan_warm.changed_files.iter().any(|f| super::cargo::is_rust_or_cargo_file(f)) {
            assert!(!i_plan_warm.commands.is_empty(), "Rust changes in Inertia must never yield empty RTS commands");
        }
        eprintln!(
            "inertia rts cold={i_cold_ms}ms warm_diff={i_warm_ms}ms changed={} cmds={}",
            i_plan_warm.changed_files.len(),
            i_plan_warm.commands.len()
        );
    }
}
