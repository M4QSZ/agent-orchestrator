//! Pruebas unitarias de `resource_guard` (umbrales, hardware dinámico, bloqueos y procesos).

use std::path::Path;

use super::host_limits::{parse_nvidia_smi_vram_gb, parse_windows_reg_vram_bytes};
use super::process_helpers::{
    compact_command_label, is_excluded_process, is_workspace_script_runner,
};
use super::subagent::try_lock_exclusive_bridges_in;
use super::*;

#[test]
fn thresholds_fail_closed_and_respect_actual_disk_space() {
    let limits = Thresholds::default();
    let mut r = Resources {
        sampled_at: chrono::Utc::now().timestamp(),
        cpu_pct: 15.,
        ram_used_pct: 50.,
        disk_free_gb: Some(12.),
        ..Default::default()
    };
    assert!(!r.blocked(&limits));
    r.ram_used_pct = 90.;
    assert!(r.blocked(&limits));
    r.ram_used_pct = 50.;
    r.disk_free_gb = None;
    assert!(r.blocked(&limits));
    r.disk_free_gb = Some(1.9);
    assert!(r.blocked(&limits));
    r.disk_free_gb = Some(10.);
    r.cpu_pct = 92.;
    assert!(r.blocked(&limits));
}

#[test]
fn compact_command_label_strips_shell_boilerplate_and_long_paths() {
    let py = compact_command_label(
        "python.exe",
        &[
            r"C:\Users\Developer\AppData\Local\Programs\Python\Python312\python.exe".into(),
            r"C:\Users\Developer\Documents\Project\scripts\simular_vida.py".into(),
            "--epochs".into(),
            "50".into(),
        ],
    );
    assert_eq!(py, "python simular_vida.py --epochs 50");

    let ps = compact_command_label(
        "powershell.exe",
        &[
            "powershell.exe".into(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-Command".into(),
            "python train.py".into(),
        ],
    );
    assert_eq!(ps, "python train.py");

    assert!(is_excluded_process(
        "orchestrator-ui",
        "orchestrator-ui.exe --mcp-bridge"
    ));
    assert!(is_excluded_process("python", "python.exe windows-mcp"));
    assert!(is_excluded_process(
        "node",
        r#"node.exe C:\Program Files\nodejs\node_modules\npm\bin\npx-cli.js -y @playwright/mcp@latest"#
    ));
    assert!(is_excluded_process(
        "node",
        r#"node C:\Users\u\AppData\Local\npm-cache\_npx\abc\node_modules\@playwright\mcp\cli.js"#
    ));
    assert!(is_excluded_process(
        "cockpit-mcp",
        r#"cockpit-mcp.exe --exec-hidden uvx.exe mcp-for-blender"#
    ));
    assert!(is_excluded_process(
        "node",
        "node sidecars/curated_dataset_viewer/dist/mcp_entry.cjs"
    ));
    assert!(is_excluded_process(
        "node",
        "node sidecars/citations_viewer/dist/mcp_entry.cjs"
    ));
    assert!(is_excluded_process(
        "cmd",
        r#"cmd.exe /c "cd /d C:\Users\u\AppData\Local\Roblox && .\mcp.bat""#
    ));
    assert!(is_excluded_process(
        "node_repl",
        r#"C:\Users\u\AppData\Local\OpenAI\Codex\runtimes\cua_node\bin\node_repl.exe"#
    ));
    assert!(!is_excluded_process("python", "python.exe train.py"));
    assert!(is_workspace_script_runner("python"));
    assert!(is_workspace_script_runner("link"));
    assert!(is_workspace_script_runner("gradle"));
    assert!(is_workspace_script_runner("ffmpeg"));
    assert!(is_workspace_script_runner("blender"));
}

#[test]
fn path_within_workspace_scopes_scripts_to_project() {
    assert!(path_within_workspace(
        Path::new(r"C:\Projects\Alpha\scripts"),
        Path::new(r"C:\Projects\Alpha"),
    ));
    assert!(path_within_workspace(
        Path::new(r"C:\Projects\Alpha"),
        Path::new(r"C:\Projects\Alpha"),
    ));
    assert!(!path_within_workspace(
        Path::new(r"C:\Projects\Alpha2\scripts"),
        Path::new(r"C:\Projects\Alpha"),
    ));
    assert!(!path_within_workspace(
        Path::new(r"C:\Projects\Beta"),
        Path::new(r"C:\Projects\Alpha"),
    ));
}

#[test]
fn compute_host_limits_adapts_dynamically_by_cores_ram_and_vram() {
    let low = compute_host_limits(2, 6.0, 16.0, 4.0);
    assert_eq!(low.max_parallel_text, 2);
    assert_eq!(low.max_parallel_heavy_3d, 1);
    assert_eq!(
        low.exclusive_bridges,
        vec!["roblox-studio", "blender", "unity-mcp"]
    );

    let mid = compute_host_limits(6, 14.0, 32.0, 8.0);
    assert_eq!(mid.max_parallel_text, 6);
    assert_eq!(mid.max_parallel_heavy_3d, 2);

    let mid_low_ram = compute_host_limits(12, 9.5, 16.0, 12.0);
    assert_eq!(mid_low_ram.max_parallel_text, 8);
    assert_eq!(mid_low_ram.max_parallel_heavy_3d, 1);

    let high = compute_host_limits(16, 28.0, 64.0, 24.0);
    assert_eq!(high.max_parallel_text, 8);
    assert_eq!(high.max_parallel_heavy_3d, 3);
}

#[test]
fn parses_nvidia_smi_and_windows_reg_vram_outputs() {
    assert_eq!(parse_nvidia_smi_vram_gb("8192\n16384\n"), Some(16.0));
    assert_eq!(
        parse_windows_reg_vram_bytes(
            "HKEY_LOCAL_MACHINE\\...\\0000\n    HardwareInformation.qwMemorySize    REG_QWORD    0x100000000\n"
        ),
        Some(4_294_967_296)
    );
}

#[test]
fn exclusive_bridge_lock_serializes_same_bridge_and_allows_distinct_bridges() {
    let dir = tempfile::tempdir().unwrap();
    let first = try_lock_exclusive_bridges_in(dir.path(), &["roblox-studio".into()]).unwrap();
    assert_eq!(first.len(), 1);
    let second = try_lock_exclusive_bridges_in(dir.path(), &["roblox-studio".into()]);
    assert_eq!(second.unwrap_err(), "roblox-studio");
    let blender = try_lock_exclusive_bridges_in(dir.path(), &["blender".into()]).unwrap();
    assert_eq!(blender.len(), 1);
    drop(first);
    let again = try_lock_exclusive_bridges_in(dir.path(), &["roblox-studio".into()]).unwrap();
    assert_eq!(again.len(), 1);
}

#[test]
fn read_only_scouts_never_consume_heavy_3d_slots() {
    assert!(!is_heavy_local_task_for_spec(
        true,
        &["blender".into()],
        "Scout read_only Categoría: 3D/Espacial/CAD Blender EEVEE"
    ));
    assert!(!is_heavy_local_task_for_spec(
        true,
        &[],
        "Lee el script de Blender y resume qué piezas faltan"
    ));
    assert!(!is_heavy_local_task_for_spec(
        false,
        &[],
        "Actualiza el README mencionando Blender y Roblox"
    ));
    assert!(is_heavy_local_task_for_spec(
        false,
        &["blender".into()],
        "Revisa la malla y exporta GLB"
    ));
    assert!(is_heavy_local_task_for_spec(
        false,
        &[],
        r#"Ejecuta blender.exe -b --python generar_escena_demo.py y sube GLB"#
    ));
    assert!(is_heavy_local_task_for_spec(
        false,
        &[],
        "Renderiza vista EEVEE del edificio"
    ));
}

#[test]
fn exclusive_bridges_reserved_only_when_explicitly_requested() {
    assert!(
        exclusive_bridges_for_spec_with_mode(
            false,
            None,
            "Do NOT touch Roblox Studio or .rbxlx; only rebuild Blender GLB",
            false
        )
        .is_empty()
    );
    assert!(
        exclusive_bridges_for_spec_with_mode(
            false,
            Some(&[]),
            "Do NOT touch Roblox Studio",
            false
        )
        .is_empty()
    );
    assert_eq!(
        exclusive_bridges_for_spec_with_mode(
            false,
            Some(&["roblox-studio".into()]),
            "Inspect scene",
            false
        ),
        vec!["roblox-studio"]
    );
    assert_eq!(
        exclusive_bridges_for_spec_with_mode(
            true,
            Some(&["blender".into(), "cockpit".into()]),
            "Check mesh",
            false
        ),
        vec!["blender"]
    );
}

#[test]
fn wait_permit_retries_until_heavy_lock_is_released() {
    let dir = tempfile::tempdir().unwrap();
    let lock_dir = dir.path().to_path_buf();
    let held = super::queue::try_lock_heavy_in(&lock_dir).unwrap();
    assert!(matches!(
        super::queue::try_lock_heavy_in(&lock_dir),
        Err(PermitDenied::LockBusy)
    ));

    let releaser = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(60));
        drop(held);
    });

    let acquired = super::queue::wait_permit_with(
        std::time::Duration::from_secs(2),
        std::time::Duration::from_millis(20),
        || super::queue::try_lock_heavy_in(&lock_dir),
    );
    releaser.join().unwrap();
    assert!(acquired.is_ok());
}

#[test]
fn heavy_work_reserves_memory_and_cpu() {
    let mut r = Resources {
        sampled_at: chrono::Utc::now().timestamp(), cpu_pct: 75.,
        ram_free_gb: 8., disk_free_gb: Some(10.), ..Default::default()
    };
    assert_eq!(r.build_slots(8), 2);
    assert_eq!(r.build_slots(1), 1);
    assert!(!r.heavy_blocked(&Thresholds::default()));
    r.ram_free_gb = 0.5;
    assert!(r.heavy_blocked(&Thresholds::default()));
    r.ram_free_gb = 2.;
    assert_eq!(r.build_slots(16), 1);
    r.sampled_at -= 26;
    assert!(r.heavy_blocked(&Thresholds::default()));
}
