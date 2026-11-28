//! Auditor estático de 10 reglas para scripts C#, escenas y Assembly Definitions en Unity.
//!
//! Reglas cubiertas:
//! - `UNITY001`: `GetComponent` / `Find*` en loops por frame (`Update`, `FixedUpdate`, `LateUpdate`).
//! - `UNITY002`: `Camera.main` en loops por frame.
//! - `UNITY003`: `new WaitForSeconds(...)` dentro de corrutinas.
//! - `UNITY004`: suscripciones a eventos (`+=`) sin desuscripción (`-=`).
//! - `UNITY005`: uso de `Resources.Load`.
//! - `UNITY006`: `Debug.Log*` dentro de loops por frame.
//! - `UNITY007`: uso de `SendMessage` / `BroadcastMessage`.
//! - `UNITY008`: escenas temporales `InitTestScene*` o `_Recovery/`.
//! - `UNITY009`: proyecto con >=5 scripts `.cs` sin ningún `.asmdef`.
//! - `UNITY010`: uso de `Input.*` legacy con `com.unity.inputsystem` instalado.

use std::fs;
use std::path::Path;

use super::toolchain::{read_manifest_packages, walk_assets};
use super::{UnityAuditReport, UnityFinding};

/// Ejecuta la auditoría estática sobre `root` limitando la salida a `max_findings` (1..=300).
pub fn audit_unity_project(root: &Path, max_findings: usize) -> UnityAuditReport {
    let max_findings = max_findings.clamp(1, 300);
    let mut cs_files = Vec::new();
    let mut asmdefs = 0usize;
    let mut scenes = Vec::new();
    let assets_dir = root.join("Assets");
    if assets_dir.is_dir() {
        walk_assets(&assets_dir, &mut cs_files, &mut asmdefs, &mut scenes);
    }
    let packages = read_manifest_packages(root);
    let has_input_system = packages.iter().any(|p| p == "com.unity.inputsystem");

    let mut findings = Vec::new();
    let push_finding = |findings: &mut Vec<UnityFinding>,
                        rule: &'static str,
                        severity: &'static str,
                        file: String,
                        line: usize,
                        message: String| {
        if findings.len() < max_findings {
            findings.push(UnityFinding {
                rule,
                severity,
                file,
                line,
                message,
            });
        }
    };

    // UNITY008: escenas temporales InitTestScene* o _Recovery
    for scene in &scenes {
        let rel = scene
            .strip_prefix(root)
            .unwrap_or(scene)
            .to_string_lossy()
            .replace('\\', "/");
        let fname = scene.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if fname.starts_with("InitTestScene") || rel.contains("/_Recovery/") {
            push_finding(
                &mut findings,
                "UNITY008",
                "medium",
                rel,
                1,
                "Escena temporal de test/recovery (`InitTestScene*` o `_Recovery/`) en Assets/; limpiar para evitar bloat en builds.".into(),
            );
        }
    }

    // UNITY009: ausencia de archivos .asmdef en proyectos medianos/grandes
    if cs_files.len() >= 5 && asmdefs == 0 {
        push_finding(
            &mut findings,
            "UNITY009",
            "low",
            "Assets/".into(),
            1,
            format!(
                "{} scripts C# sin ningún `.asmdef`; crear Assembly Definitions acelera compilación y tests.",
                cs_files.len()
            ),
        );
    }

    for cs in &cs_files {
        let Ok(content) = fs::read_to_string(cs) else {
            continue;
        };
        let rel = cs
            .strip_prefix(root)
            .unwrap_or(cs)
            .to_string_lossy()
            .replace('\\', "/");
        audit_cs_file(&rel, &content, has_input_system, max_findings, &mut findings);
    }

    let total_findings = findings.len();
    UnityAuditReport {
        project_root: root.to_string_lossy().into_owned(),
        files_scanned: cs_files.len(),
        total_findings,
        findings,
    }
}

/// Audita un único archivo C# línea por línea buscando patrones de rendimiento y memoria.
fn audit_cs_file(
    rel: &str,
    content: &str,
    has_input_system: bool,
    max_findings: usize,
    findings: &mut Vec<UnityFinding>,
) {
    let is_editor_or_test = rel.contains("/Editor/") || rel.contains("/Tests/");
    let mut in_hot_loop = false;
    let mut hot_brace_depth: i32 = 0;
    let mut has_subscribe = false;
    let mut first_subscribe_line = 0usize;
    let mut has_unsubscribe = false;

    let mut push = |rule: &'static str, severity: &'static str, line: usize, message: String| {
        if findings.len() < max_findings {
            findings.push(UnityFinding {
                rule,
                severity,
                file: rel.to_string(),
                line,
                message,
            });
        }
    };

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.starts_with("//") {
            continue;
        }

        if !in_hot_loop
            && (trimmed.contains("void Update(")
                || trimmed.contains("void FixedUpdate(")
                || trimmed.contains("void LateUpdate("))
        {
            in_hot_loop = true;
            hot_brace_depth = 0;
        }

        if in_hot_loop {
            hot_brace_depth += trimmed.chars().filter(|&c| c == '{').count() as i32;
            hot_brace_depth -= trimmed.chars().filter(|&c| c == '}').count() as i32;

            if !is_editor_or_test
                && (trimmed.contains("GetComponent")
                    || trimmed.contains("FindObjectOfType")
                    || trimmed.contains("FindObjectsOfType")
                    || trimmed.contains("FindFirstObjectByType")
                    || trimmed.contains("GameObject.Find(")
                    || trimmed.contains("FindWithTag("))
            {
                push(
                    "UNITY001",
                    "high",
                    line_no,
                    "Llamada costosa `GetComponent`/`Find*` dentro de Update/FixedUpdate/LateUpdate; cachear en Awake/Start.".into(),
                );
            }
            if !is_editor_or_test && trimmed.contains("Camera.main") {
                push(
                    "UNITY002",
                    "high",
                    line_no,
                    "`Camera.main` dentro de loop por frame; cachear referencia de cámara en Awake/Start.".into(),
                );
            }
            if !is_editor_or_test && trimmed.contains("Debug.Log") {
                push(
                    "UNITY006",
                    "medium",
                    line_no,
                    "`Debug.Log*` dentro de Update/FixedUpdate/LateUpdate genera GC y caída de FPS.".into(),
                );
            }

            if hot_brace_depth <= 0 && trimmed.contains('}') {
                in_hot_loop = false;
            }
        }

        if !is_editor_or_test && trimmed.contains("yield return new WaitForSeconds(") {
            push(
                "UNITY003",
                "medium",
                line_no,
                "`new WaitForSeconds(...)` en corrutina; si está en loop, cachear instancia para evitar GC.".into(),
            );
        }
        if !is_editor_or_test && trimmed.contains("Resources.Load") {
            push(
                "UNITY005",
                "medium",
                line_no,
                "`Resources.Load` aumenta tamaño/memoria inicial; preferir referencias `[SerializeField]` o Addressables.".into(),
            );
        }
        if !is_editor_or_test
            && (trimmed.contains("SendMessage(") || trimmed.contains("BroadcastMessage("))
        {
            push(
                "UNITY007",
                "low",
                line_no,
                "`SendMessage`/`BroadcastMessage` usa reflexión; preferir eventos C# o interfaces directas.".into(),
            );
        }
        if has_input_system
            && !is_editor_or_test
            && (trimmed.contains("Input.GetKey")
                || trimmed.contains("Input.GetAxis")
                || trimmed.contains("Input.GetButton")
                || trimmed.contains("Input.GetMouseButton"))
        {
            push(
                "UNITY010",
                "medium",
                line_no,
                "Uso de `Input.*` legacy con `com.unity.inputsystem` instalado; migrar a InputAction.".into(),
            );
        }

        if !is_editor_or_test
            && (trimmed.contains(".performed +=")
                || trimmed.contains(".canceled +=")
                || trimmed.contains(".started +=")
                || trimmed.contains("Action +="))
        {
            if !has_subscribe {
                first_subscribe_line = line_no;
            }
            has_subscribe = true;
        }
        if trimmed.contains("-=") {
            has_unsubscribe = true;
        }
    }

    if has_subscribe && !has_unsubscribe {
        push(
            "UNITY004",
            "high",
            first_subscribe_line,
            "Suscripción a evento (`+=`) sin desuscripción (`-=`) en `OnDisable`/`OnDestroy` (posible memory/callback leak).".into(),
        );
    }
}
