//! Ejecutor headless del Unity Test Framework (`EditMode` / `PlayMode`).

use std::fs;
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
use super::toolchain::CREATE_NO_WINDOW;
use super::toolchain::{find_unity_editor_exe, is_unity_project, read_unity_version};

/// Ejecuta los tests de Unity en modo `-batchmode -nographics` y devuelve un resumen en Markdown.
pub fn run_unity_tests(root: &Path, test_platform: &str) -> Result<String, String> {
    if !is_unity_project(root) {
        return Err(format!(
            "`{}` no es un proyecto Unity válido (falta ProjectSettings/ProjectVersion.txt).",
            root.display()
        ));
    }
    let version = read_unity_version(root);
    let Some(unity_exe) = find_unity_editor_exe(version.as_deref()) else {
        return Err(format!(
            "No se encontró Unity Editor para versión {:?}. Abre Unity Hub o instala esa versión.",
            version
        ));
    };
    let platform = match test_platform.to_ascii_lowercase().as_str() {
        "playmode" | "play" => "PlayMode",
        _ => "EditMode",
    };
    let results_path =
        std::env::temp_dir().join(format!("cockpit_unity_tests_{}.xml", std::process::id()));
    let _ = fs::remove_file(&results_path);

    let mut cmd = Command::new(&unity_exe);
    cmd.args([
        "-batchmode",
        "-nographics",
        "-projectPath",
        &root.to_string_lossy(),
        "-runTests",
        "-testPlatform",
        platform,
        "-testResults",
        &results_path.to_string_lossy(),
        "-logFile",
        "-",
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .map_err(|e| format!("Error ejecutando Unity Editor: {e}"))?;
    let status_code = output.status.code().unwrap_or(-1);
    let xml_summary = fs::read_to_string(&results_path).ok().map(|xml| {
        let first_tag = xml
            .lines()
            .find(|l| l.contains("<test-run"))
            .unwrap_or("")
            .trim()
            .to_string();
        let _ = fs::remove_file(&results_path);
        first_tag
    });

    let stdout = String::from_utf8_lossy(&output.stdout);
    let tail: Vec<&str> = stdout
        .lines()
        .rev()
        .take(25)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Ok(format!(
        "# Unity {platform} Tests (exit={status_code})\nEditor: {}\nResults: {}\n\n```text\n{}\n```",
        unity_exe.display(),
        xml_summary.unwrap_or_else(|| "(sin XML de resultados)".into()),
        tail.join("\n")
    ))
}
