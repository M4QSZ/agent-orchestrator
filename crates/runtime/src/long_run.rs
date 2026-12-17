//! Motor duradero de trabajos largos (`/goal`) con persistencia en disco,
//! verificación `$0`, rotación preventiva de sesión CLI y recuperación tras cortes.

use std::path::{Path, PathBuf};

use orchestrator_core::AgentKind;
use serde::{Deserialize, Serialize};

use crate::workspace_state::atomic_write_bytes;

#[path = "long_run_liveness.rs"]
mod liveness;
pub use liveness::*;

#[path = "long_run_plan.rs"]
mod plan;
pub use plan::*;

pub const DEFAULT_MAX_ITERATIONS: u32 = 12;
pub const HARD_MAX_ITERATIONS: u32 = 40;
/// Silencio total sin eventos (sin subagentes activos) antes de considerar un turno colgado.
pub const SILENT_HANG_SECS: u64 = 420;
/// Techo ampliado cuando el turno tiene un proceso hijo vivo (`cargo`, `rustc`, `gradle`, etc.)
/// cuyo stream CLI puede quedar pausado hasta que termine el subproceso.
pub const SILENT_HANG_ACTIVE_PROC_SECS: u64 = 1200;
/// Timeout estricto para `verify_cmd` en `/goal --verify` (evita bloqueos eternos).
pub const VERIFY_CMD_TIMEOUT_SECS: u64 = 120;

/// Elimina prefijos sintéticos de recuperación/reanudación automática repetidos al reintentar un turno,
/// conservando el pedido real del usuario sin anidar encabezados `(2/2) ... (1/2) ...`.
pub fn strip_auto_recovery_prefix(prompt: &str) -> &str {
    let mut cur = prompt.trim();
    for _ in 0..8 {
        let is_auto = cur.starts_with("Recuperación automática tras hang silencioso (")
            || cur.starts_with("Reanudación automática (");
        if !is_auto {
            break;
        }
        let Some((_, rest)) = cur.split_once("\n\n") else {
            break;
        };
        let next = rest.trim();
        if next.is_empty() {
            break;
        }
        cur = next;
    }
    cur
}

fn default_ask_clarifications() -> bool {
    true
}

/// Estado persistido de una misión larga por hilo en `<working_dir>/.cockpit/runs/<thread_id>.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LongRunState {
    pub thread_id: String,
    pub goal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_cmd: Option<String>,
    pub active: bool,
    pub iteration: u32,
    pub max_iterations: u32,
    #[serde(default)]
    pub consecutive_failures: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub updated_at_utc: i64,
    /// Etapa del flujo: `Planning` -> (`AwaitingAnswers` si hubo dudas) -> `Executing` -> `Completed`.
    #[serde(default)]
    pub stage: LongRunStage,
    /// Plan Maestro concreto dividido en Partes -> Pasos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<GoalPlan>,
    /// Si es `true` (por defecto), permite a Fase 0 pausar 1 sola vez si hay dudas reales.
    #[serde(default = "default_ask_clarifications")]
    pub ask_clarifications: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoalCommand {
    Start {
        goal: String,
        verify_cmd: Option<String>,
        max_iterations: u32,
        ask_clarifications: bool,
    },
    Stop,
    Status,
}

pub fn run_state_path(working_dir: &Path, thread_id: &str) -> PathBuf {
    let safe_id: String = thread_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect();
    let filename = if safe_id.is_empty() {
        "default.json".to_string()
    } else {
        format!("{safe_id}.json")
    };
    working_dir.join(".cockpit").join("runs").join(filename)
}

pub fn load_run(working_dir: &Path, thread_id: &str) -> Option<LongRunState> {
    let raw = std::fs::read_to_string(run_state_path(working_dir, thread_id)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_run(working_dir: &Path, state: &LongRunState) -> Result<(), String> {
    let path = run_state_path(working_dir, &state.thread_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("No se pudo crear .cockpit/runs: {e}"))?;
    }
    let bytes = serde_json::to_vec_pretty(state).map_err(|e| format!("Serialización long_run: {e}"))?;
    atomic_write_bytes(&path, &bytes)
}

pub fn stop_run(working_dir: &Path, thread_id: &str) -> Option<LongRunState> {
    let mut state = load_run(working_dir, thread_id)?;
    state.active = false;
    state.updated_at_utc = chrono::Utc::now().timestamp();
    let _ = save_run(working_dir, &state);
    Some(state)
}

/// Migra el estado persistido de `/goal` cuando un hilo cambia de carpeta de trabajo.
pub fn move_run(from_dir: &Path, to_dir: &Path, thread_id: &str) -> Result<bool, String> {
    if from_dir == to_dir {
        return Ok(false);
    }
    let old_path = run_state_path(from_dir, thread_id);
    if !old_path.is_file() {
        return Ok(false);
    }
    let Some(mut state) = load_run(from_dir, thread_id) else {
        return Ok(false);
    };
    state.updated_at_utc = chrono::Utc::now().timestamp();
    save_run(to_dir, &state)?;
    let _ = save_plan_markdown(to_dir, &state);
    let _ = std::fs::remove_file(&old_path);
    let old_plan = plan_markdown_path(from_dir, thread_id);
    if old_plan.is_file() {
        let _ = std::fs::remove_file(&old_plan);
    }
    Ok(true)
}

/// Parsea los argumentos de `/goal [--max N] [--verify "cmd"] <objetivo> | stop | status`.
pub fn parse_goal_args(raw: &str) -> GoalCommand {
    let trimmed = raw.trim();
    if trimmed.is_empty() || matches!(trimmed.to_ascii_lowercase().as_str(), "status" | "estado") {
        return GoalCommand::Status;
    }
    if matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "stop" | "parar" | "detener" | "cancel" | "cancelar" | "off"
    ) {
        return GoalCommand::Stop;
    }

    let mut verify_cmd: Option<String> = None;
    let mut max_iterations = DEFAULT_MAX_ITERATIONS;
    let mut ask_clarifications = true;
    let mut rest = trimmed;

    loop {
        let s = rest.trim_start();
        if let Some(after) = s
            .strip_prefix("--no-ask")
            .filter(|r| r.is_empty() || r.starts_with(char::is_whitespace))
        {
            ask_clarifications = false;
            rest = after;
            continue;
        }
        if let Some(after) = s.strip_prefix("--max").filter(|r| r.starts_with(char::is_whitespace) || r.starts_with('=')) {
            let after = after.trim_start_matches(['=', ' ', '\t']);
            let (num_tok, tail) = after.split_once(char::is_whitespace).unwrap_or((after, ""));
            if let Ok(n) = num_tok.parse::<u32>() {
                max_iterations = n.clamp(2, HARD_MAX_ITERATIONS);
                rest = tail;
                continue;
            }
        }
        if let Some(after) = s.strip_prefix("--verify").filter(|r| r.starts_with(char::is_whitespace) || r.starts_with('=')) {
            let after = after.trim_start_matches(['=', ' ', '\t']);
            if let Some(quoted) = after.strip_prefix('"').or_else(|| after.strip_prefix('\'')) {
                let quote = after.chars().next().unwrap_or('"');
                if let Some(end_ix) = quoted.find(quote) {
                    let cmd = quoted[..end_ix].trim();
                    if !cmd.is_empty() {
                        verify_cmd = Some(cmd.to_string());
                    }
                    rest = &quoted[end_ix + quote.len_utf8()..];
                    continue;
                }
            } else {
                let (tok, tail) = after.split_once(char::is_whitespace).unwrap_or((after, ""));
                if !tok.is_empty() {
                    verify_cmd = Some(tok.to_string());
                    rest = tail;
                    continue;
                }
            }
        }
        rest = s;
        break;
    }

    let goal = rest.trim();
    if goal.is_empty() {
        GoalCommand::Status
    } else {
        GoalCommand::Start {
            goal: goal.to_string(),
            verify_cmd,
            max_iterations,
            ask_clarifications,
        }
    }
}

/// Detecta si el motor debe rotar a una sesión CLI fresca con cápsula compacta
/// ANTES de alcanzar límites internos (como el corte `exit 2` >1000 pasos de Antigravity).
pub fn should_rotate_session(
    kind: AgentKind,
    turns_in_epoch: usize,
    tool_steps_in_epoch: usize,
) -> bool {
    match kind {
        AgentKind::Antigravity => turns_in_epoch >= 16 || tool_steps_in_epoch >= 420,
        AgentKind::ClaudeCode | AgentKind::CodexCli | AgentKind::OpenCode => {
            turns_in_epoch >= 28 || tool_steps_in_epoch >= 650
        }
    }
}

/// Clasifica si un fallo de turno es recuperable automáticamente en trabajos largos.
pub fn is_recoverable_long_run_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    [
        "código 2",
        "code 2",
        "exit 2",
        "server restart",
        "background tasks have been stopped",
        "se cerró la app",
        "sin completar la respuesta",
        "timeout",
        "timed out",
        "connection reset",
        "connection closed",
        "broken pipe",
        "unexpected eof",
        "econnreset",
        "etimedout",
        "502",
        "503",
        "504",
        "overloaded",
        "temporarily unavailable",
        "stream ended",
        "hang silencioso",
    ]
    .iter()
    .any(|needle| low.contains(needle))
}

/// Comprueba si la respuesta del agente marcó explícitamente el objetivo como completado.
pub fn response_signals_completion(text: &str) -> bool {
    text.contains("[LONG_RUN_DONE]") || text.contains("[GOAL_COMPLETE]")
}

/// Ejecuta `verify_cmd` en segundo plano oculto (`0x0800_0000` en Windows) a `$0` tokens
/// con timeout estricto (`VERIFY_CMD_TIMEOUT_SECS`) y lectura concurrente de stdout/stderr.
pub fn run_verify_cmd(working_dir: &Path, cmd_str: &str) -> Result<(), String> {
    run_verify_cmd_with_timeout(working_dir, cmd_str, VERIFY_CMD_TIMEOUT_SECS)
}

/// Variante parametrizable de `run_verify_cmd` con timeout estricto en segundos.
pub fn run_verify_cmd_with_timeout(
    working_dir: &Path,
    cmd_str: &str,
    timeout_secs: u64,
) -> Result<(), String> {
    use std::io::Read as _;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", cmd_str]);
        c
    } else {
        let mut c = std::process::Command::new("sh");
        c.args(["-c", cmd_str]);
        c
    };
    cmd.current_dir(working_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar verify_cmd `{cmd_str}`: {e}"))?;
    let pid = child.id();

    let stdout_handle = child.stdout.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });
    let stderr_handle = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(1));
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    if pid != 0 {
                        let _ = crate::resource_guard::kill_pid_tree(pid);
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(h) = stdout_handle {
                        let _ = h.join();
                    }
                    if let Some(h) = stderr_handle {
                        let _ = h.join();
                    }
                    return Err(format!(
                        "verify_cmd excedió el timeout de {}s y fue terminado: `{cmd_str}`",
                        timeout_secs.max(1)
                    ));
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => {
                if pid != 0 {
                    let _ = crate::resource_guard::kill_pid_tree(pid);
                }
                let _ = child.kill();
                return Err(format!("Error esperando verify_cmd `{cmd_str}`: {e}"));
            }
        }
    };

    let stdout_bytes = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr_bytes = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    if status.success() {
        Ok(())
    } else {
        let stdout = String::from_utf8_lossy(&stdout_bytes);
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let combined = format!("{}\n{}", stdout.trim(), stderr.trim());
        let filtered = crate::cli_filter::filter_cli_output(Some(cmd_str), &combined, Some(1_200));
        Err(format!("exit {:?}: {}", status.code(), filtered.text.trim()))
    }
}

pub fn build_initial_goal_prompt(state: &LongRunState) -> String {
    let verify_note = state
        .verify_cmd
        .as_deref()
        .map(|c| format!("\nVerificación automática al cerrar cada fase: `{c}`."))
        .unwrap_or_default();
    format!(
        "[Modo Trabajo Largo Duradero · iteración 1/{} · persistido en .cockpit/runs/]\n\
         Objetivo completo:\n{}\n{}\n\
         Reglas de ejecución autónoma:\n\
         - Avanza por fases cortas verificables sin detenerte a pedir permiso entre pasos.\n\
         - Mantén tu plan actualizado en `cockpit_tasks` para sobrevivir reinicios.\n\
         - Solo cuando el objetivo esté 100% terminado y verificado, incluye el marcador `[LONG_RUN_DONE]` al final de tu respuesta.",
        state.max_iterations, state.goal, verify_note
    )
}

pub fn build_continuation_prompt(
    state: &LongRunState,
    plan_summary: Option<&str>,
    modified_files: &[String],
    verify_err: Option<&str>,
    last_err: Option<&str>,
) -> String {
    let mut out = format!(
        "[Trabajo Largo Duradero · continuación automática {}/{}]\nObjetivo: {}\n",
        state.iteration, state.max_iterations, state.goal
    );
    if !modified_files.is_empty() {
        let sample: Vec<&str> = modified_files.iter().take(10).map(String::as_str).collect();
        out.push_str(&format!("Archivos ya tocados: {}\n", sample.join(", ")));
    }
    if let Some(plan) = plan_summary.filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("\n{plan}\n"));
    }
    if let Some(verr) = verify_err.filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("\nVerificación falló (corrige antes de cerrar):\n{verr}\n"));
    }
    if let Some(lerr) = last_err.filter(|s| !s.trim().is_empty()) {
        out.push_str(&format!("\nCorte recuperado del turno anterior: {lerr}\n"));
    }
    out.push_str(
        "\nContinúa directamente con el siguiente paso pendiente verificando el estado real en disco (conserva lo ya avanzado). No pidas confirmación. Cuando TODO esté completo y verificado, termina con `[LONG_RUN_DONE]`.",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_goal_flags_and_persists_state_atomically() {
        assert_eq!(parse_goal_args(""), GoalCommand::Status);
        assert_eq!(parse_goal_args("stop"), GoalCommand::Stop);
        assert_eq!(
            parse_goal_args(r#"--max 20 --verify "cargo test" migrar todo el motor"#),
            GoalCommand::Start {
                goal: "migrar todo el motor".into(),
                verify_cmd: Some("cargo test".into()),
                max_iterations: 20,
                ask_clarifications: true,
            }
        );
        assert_eq!(
            parse_goal_args(r#"--no-ask --max 15 correr overnight"#),
            GoalCommand::Start {
                goal: "correr overnight".into(),
                verify_cmd: None,
                max_iterations: 15,
                ask_clarifications: false,
            }
        );

        let dir = tempfile::tempdir().unwrap();
        let state = LongRunState {
            thread_id: "thread-abc".into(),
            goal: "Completar refactor".into(),
            verify_cmd: Some("echo ok".into()),
            active: true,
            iteration: 1,
            max_iterations: 10,
            consecutive_failures: 0,
            last_error: None,
            updated_at_utc: 100,
            stage: LongRunStage::Planning,
            plan: None,
            ask_clarifications: true,
        };
        save_run(dir.path(), &state).unwrap();
        assert_eq!(load_run(dir.path(), "thread-abc"), Some(state));
        let stopped = stop_run(dir.path(), "thread-abc").unwrap();
        assert!(!stopped.active);
        assert!(should_rotate_session(AgentKind::Antigravity, 16, 10));
        assert!(!should_rotate_session(AgentKind::Antigravity, 4, 80));
        assert!(is_recoverable_long_run_error("Antigravity cerró con código 2 sin texto final"));
        assert!(response_signals_completion("Todo listo.\n[LONG_RUN_DONE]"));

        // Move persisted run when thread working_dir changes
        let dir2 = tempfile::tempdir().unwrap();
        assert!(move_run(dir.path(), dir2.path(), "thread-abc").unwrap());
        assert!(load_run(dir.path(), "thread-abc").is_none());
        assert!(load_run(dir2.path(), "thread-abc").is_some());
    }

    #[test]
    fn verify_cmd_enforces_strict_timeout_and_captures_success() {
        let dir = tempfile::tempdir().unwrap();
        assert!(run_verify_cmd_with_timeout(dir.path(), "echo verify_ok", 10).is_ok());
        let sleep_cmd = if cfg!(windows) {
            "ping -n 6 127.0.0.1 >nul"
        } else {
            "sleep 5"
        };
        let err = run_verify_cmd_with_timeout(dir.path(), sleep_cmd, 1).unwrap_err();
        assert!(err.contains("timeout"), "expected timeout error, got: {err}");
    }

    #[test]
    fn strip_auto_recovery_prefix_unwraps_nested_watchdog_headers() {
        assert!(SILENT_HANG_ACTIVE_PROC_SECS > SILENT_HANG_SECS);
        let original = "sube los cambios a git y compila release";
        let once = format!(
            "Recuperación automática tras hang silencioso (1/2). Verifica lo ya escrito en disco y continúa sin repetir trabajo hecho:\n\n{original}"
        );
        let twice = format!(
            "Recuperación automática tras hang silencioso (2/2). Verifica lo ya escrito en disco y continúa sin repetir trabajo hecho:\n\n{once}"
        );
        let mixed = format!(
            "Reanudación automática (1/2) tras corte interno (exit 2). Verifica el estado actual en disco y continúa sin perder avance:\n\n{twice}"
        );
        assert_eq!(strip_auto_recovery_prefix(&once), original);
        assert_eq!(strip_auto_recovery_prefix(&twice), original);
        assert_eq!(strip_auto_recovery_prefix(&mixed), original);
        assert_eq!(strip_auto_recovery_prefix(original), original);
    }

    #[test]
    fn goal_plan_extracts_parts_steps_handoff_and_advances_in_order() {
        let md = "\
# Plan Maestro: Sistema de Pagos

## Parte 1: Modelo y DB
> Alcance: crates/core/src/billing.rs
> Verificar: `cargo test -p orchestrator-core`
- [ ] Crear tablas y structs
- [ ] Agregar tests de serialización

## Parte 2: Webhooks y API
> Alcance: crates/runtime/src/webhooks.rs
- [ ] Validar firma HMAC
- [ ] Manejar reintentos idempotentes

## Preguntas antes de arrancar
1. ¿Usamos Stripe o MercadoPago?

[NEED_CLARIFICATION]
";
        assert!(response_needs_clarification(md));
        let mut plan = GoalPlan::extract_from_response("pagos", md, None).expect("goal plan");
        assert_eq!(plan.parts.len(), 2);
        assert_eq!(plan.parts[0].title, "Parte 1: Modelo y DB");
        assert_eq!(plan.parts[0].scope.as_deref(), Some("crates/core/src/billing.rs"));
        assert_eq!(
            plan.parts[0].verify_cmd.as_deref(),
            Some("cargo test -p orchestrator-core")
        );
        assert_eq!(plan.parts[0].steps.len(), 2);
        assert_eq!(plan.parts[0].status, GoalPartStatus::InProgress);
        assert_eq!(plan.parts[1].status, GoalPartStatus::Pending);

        let tp = plan.to_task_plan();
        assert_eq!(tp.tasks.len(), 2);
        assert_eq!(tp.leaf_counts(), (0, 4));

        // Advance Part 1 -> Part 2
        let has_more = plan.advance_current_part(extract_part_handoff_summary(
            "Listo.\nResumen parte: Tablas y tests verdes.\n[PART_DONE]",
        ));
        assert!(has_more);
        assert_eq!(plan.parts[0].status, GoalPartStatus::Done);
        assert_eq!(
            plan.parts[0].handoff_summary.as_deref(),
            Some("Tablas y tests verdes.")
        );
        assert_eq!(plan.current_part_ix, 1);
        assert_eq!(plan.parts[1].status, GoalPartStatus::InProgress);
        assert!(plan.has_unfinished_parts());

        // Advance Part 2 -> Done
        let has_more2 = plan.advance_current_part(Some("Webhooks verificados.".into()));
        assert!(!has_more2);
        assert!(!plan.has_unfinished_parts());
        assert_eq!(plan.parts_counts(), (2, 2));
        assert_eq!(plan.steps_counts(), (4, 4));
    }
}
