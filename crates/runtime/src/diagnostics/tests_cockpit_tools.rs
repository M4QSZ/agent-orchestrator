//! Regresión de los 15 eventos reales de `Cockpit · Bugs` (fs_tree, fs_search, fs_patch, Suite IPC).

use super::*;

fn sample_cockpit_entry(tool: &str, message: &str) -> Entry {
    Entry {
        timestamp: "2026-12-28 21:05:19".into(),
        category: Category::Agent,
        engine: "AGY".into(),
        model: "Gemini Neon".into(),
        mode: "Manual · Coordinador · Turbo".into(),
        project: "/workspace/agent-orchestrator".into(),
        tool: Some(tool.into()),
        arguments: None,
        message: message.into(),
        turn_prompt: "Test".into(),
        exit_code: None,
        raw_tail: Vec::new(),
    }
}

#[test]
fn filters_ordinary_fs_tree_fs_search_and_fs_patch_feedback() {
    let cases = [
        (
            "cockpit/cockpit_execute",
            "# fs_tree (err · 49c) Path does not exist: crates/runtime/src/ui_sounds",
        ),
        (
            "cockpit/fs_tree",
            "Path does not exist: C:/Users/Miguel/Agenda-Equipo/kepler",
        ),
        (
            "cockpit/cockpit_execute",
            "# fs_search (err · 15c) Missing `query`",
        ),
        (
            "cockpit/cockpit_execute",
            "# fs_search (err · 79c) Missing `query` (received `start_line`/`end_line` — did you mean `fs_read_range`?)",
        ),
        (
            "cockpit/cockpit_execute",
            "# fs_patch (err · 447c) C:\\repo\\backups.rs exceeds 500 lines. [Source size] Aim for 150 lines per source file.",
        ),
        (
            "cockpit/fs_patch",
            "crates/runtime/src/mcp_server/dispatch.rs exceeds 500 lines. [Source size] Aim for 150 lines per source file.",
        ),
        (
            "cockpit/cockpit_execute",
            "# fs_patch (err · 70c) `target` not found verbatim in file; inspect with fs_read_range first.",
        ),
        (
            "cockpit/fs_patch",
            "Atomic multi-edit aborted at hunk #1/2 (file unchanged): `target` matched 3 times; provide more surrounding context or set replace_all=true.",
        ),
        (
            "cockpit/cockpit_execute",
            "# fs_read_range (err · 345c) Cannot read `docs/INERTIA_HELIUM_NEON.txt`: El sistema no puede encontrar el archivo especificado.",
        ),
        (
            "cockpit/cockpit_execute",
            "# cockpit_self_rebuild (err · 1824c) Compilación UI falló (no se reinicia la app): cargo check -p orchestrator-ui -j 2 exited Some(101)",
        ),
        (
            "cockpit/cockpit_execute",
            "# cockpit_self_rebuild (err · 2072c) Pruebas fallaron (no se reinicia la app): cargo test -p orchestrator-core exited Some(101)",
        ),
        (
            "cockpit/cockpit_execute",
            "# pc_screenshot (err · 116c) Control PC detenido por el usuario (Usuario presionó Escape). Detén cualquier herramienta pc_* y avisa al usuario.",
        ),
        (
            "cockpit/cockpit_execute",
            "# pc_list_windows (err · 116c) Control PC detenido por el usuario (Usuario presionó Escape). Detén cualquier herramienta pc_* y avisa al usuario.",
        ),
        (
            "cockpit/cockpit_execute",
            "# cockpit_security_scan (err · 56c) Pass `command` and/or `text` to `cockpit_security_scan`.",
        ),
    ];
    for (tool, msg) in cases {
        let entry = sample_cockpit_entry(tool, msg);
        assert_eq!(reclassify(&entry), None, "expected noise filter for: {tool} -> {msg}");
    }

    // Real fs_patch lock/IO errors and self_rebuild infra failures remain visible as Agent bugs.
    for msg in [
        "# fs_patch (err · 90c) File locked by thread `t-1` (Claude) for 90s more.",
        "# fs_patch (err · 40c) Cannot read `crates/foo.rs`",
        "# cockpit_self_rebuild (err · 60c) No se encontró la raíz del repositorio Cockpit.",
    ] {
        let entry = sample_cockpit_entry("cockpit/cockpit_execute", msg);
        assert_eq!(reclassify(&entry), Some(Category::Agent), "{msg}");
    }
}

#[test]
fn classifies_workspace_security_block_as_permission_with_recovery() {
    let mut entry = sample_cockpit_entry(
        "cockpit/cockpit_execute",
        "# fs_patch (err · 253c) Escritura bloqueada por seguridad: `C:\\repo\\crates\\ui\\src\\app\\modal_cockpit_suite.rs` queda fuera del workspace activo `C:\\repo\\Agenda-Equipo`.",
    );
    let cat = reclassify(&entry);
    assert_eq!(cat, Some(Category::Permission));
    entry.category = cat.unwrap();
    let summary = humanize_entry(&entry);
    assert_eq!(summary.tag, "Workspace · Seguridad");
    assert_eq!(recovery::for_entry(&entry), Some(recovery::Recovery::WorkspaceBoundary));
    assert!(is_workspace_boundary(&entry));
    let report = format_compact_report(&[entry]);
    assert!(report.starts_with("### Cockpit · Permisos del proyecto"));
    assert!(report.contains("[Workspace · Seguridad]"), "{report}");
    assert!(report.contains("workspace activo"), "{report}");

    // Protected internal path also classifies as Permission with dedicated tag.
    let mut protected = sample_cockpit_entry(
        "cockpit/fs_patch",
        "Escritura bloqueada por seguridad: `app_settings.json` es un archivo de seguridad protegido de Cockpit.",
    );
    protected.category = reclassify(&protected).unwrap();
    assert_eq!(protected.category, Category::Permission);
    assert!(!is_workspace_boundary(&protected));
    assert_eq!(humanize_entry(&protected).tag, "Seguridad · Escritura");
    assert_eq!(recovery::for_entry(&protected), None);
}

#[test]
fn recognizes_spanish_windows_suite_live_timeout_and_socket_errors() {
    let mut suite = sample_cockpit_entry(
        "cockpit/cockpit_execute",
        "# cockpit_suite_live (err · 276c) key value error Se produjo un error durante el intento de conexión ya que la parte conectada no respondió adecuadamente tras un periodo de tiempo, o bien se produjo un error en la conexión establecida",
    );
    assert_eq!(reclassify(&suite), Some(Category::Agent));
    assert_eq!(recovery::for_entry(&suite), Some(recovery::Recovery::SuiteLiveTimeout));
    let summary = humanize_entry(&suite);
    assert_eq!(summary.tag, "Suite IPC · Timeout");
    assert!(summary.hint.contains("timeout_ms"), "{summary:?}");
    let report = format_compact_report(&[suite.clone()]);
    assert!(report.contains("[Suite IPC · Timeout]"), "{report}");
    assert!(report.contains("timeout_ms"), "{report}");

    // Generic Spanish Windows socket timeout/refused/reset humanizes as Red / Conexión.
    for msg in [
        "Se produjo un error durante el intento de conexión ya que la parte conectada no respondió adecuadamente tras un periodo de tiempo (os error 10060)",
        "No se puede establecer una conexión ya que el equipo de destino denegó expresamente dicha conexión (os error 10061)",
        "Se ha forzado la interrupción de una conexión existente por el host remoto (os error 10054)",
    ] {
        suite.tool = Some("mcp/request".into());
        suite.message = msg.into();
        assert_eq!(humanize_entry(&suite).tag, "Red / Conexión", "{msg}");
    }
}
