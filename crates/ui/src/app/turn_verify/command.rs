use super::*;

/// Keep resource locking, hidden processes and diagnostic filtering identical for every check.
pub(super) fn run(
    prog: &str,
    args: Vec<String>,
    hint: String,
    needs_heavy_lock: bool,
    run_cwd: PathBuf,
) -> (TurnCheckState, bool) {
    let _permit = if needs_heavy_lock {
        match orchestrator_runtime::resource_guard::wait_permit(
            &run_cwd,
            std::time::Duration::from_secs(45),
        ) {
            Ok(p) => Some(p),
            Err(orchestrator_runtime::resource_guard::PermitDenied::LockBusy) => {
                return (
                    TurnCheckState::Busy(
                        "Otro proceso pesado sigue activo (heavy-work.lock); pulsa para reintentar.".into(),
                    ),
                    false,
                );
            }
            Err(orchestrator_runtime::resource_guard::PermitDenied::ResourcePressure(label)) => {
                return (
                    TurnCheckState::Busy(format!(
                        "Recursos del equipo al límite ({label}); pulsa para reintentar."
                    )),
                    false,
                );
            }
            Err(orchestrator_runtime::resource_guard::PermitDenied::Io(e)) => {
                return (
                    TurnCheckState::Busy(format!(
                        "No se pudo adquirir heavy-work.lock ({e}); pulsa para reintentar."
                    )),
                    false,
                );
            }
        }
    } else {
        None
    };

    let home_dir = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let (resolved_prog, augmented_path) = resolve_verify_program_and_path(
        prog,
        std::env::var_os("PATH").as_deref(),
        home_dir.as_deref(),
    );
    let mut cmd = std::process::Command::new(&resolved_prog);
    cmd.args(&args).current_dir(&run_cwd);
    if let Some(path_env) = augmented_path {
        cmd.env("PATH", path_env);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(out) => {
            let combined = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr),
            );
            let ok = out.status.success();
            orchestrator_runtime::cli_filter::record_compiler_outcome(&run_cwd, &combined, ok);
            if ok {
                (TurnCheckState::Passed, false)
            } else {
                let filtered = orchestrator_runtime::cli_filter::filter_cli_output(
                    Some(hint.as_str()),
                    &combined,
                    Some(900),
                );
                let detail = if !filtered.text.trim().is_empty() {
                    filtered.text
                } else {
                    clip_chars(combined.trim(), 900)
                };
                if detail.trim().is_empty() {
                    let code_txt = out
                        .status
                        .code()
                        .map(|c| format!("exit {c}"))
                        .unwrap_or_else(|| "exit ?".into());
                    (
                        TurnCheckState::Failed(format!(
                            "`{hint}` terminó con error ({code_txt}) sin salida diagnóstica."
                        )),
                        false,
                    )
                } else {
                    (TurnCheckState::Failed(detail), true)
                }
            }
        }
        Err(e) => (
            TurnCheckState::Failed(format!("No se pudo ejecutar `{prog}`: {e}")),
            false,
        ),
    }
}
