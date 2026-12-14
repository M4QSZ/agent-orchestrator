//! Standalone companion for macOS file actions, also usable without a running desktop.
use orchestrator_runtime::colab_runner as colab;
use std::path::Path;

fn process(task: &str, path: &str) -> Result<String, String> {
    let input = Path::new(path);
    if !input.is_file() {
        return Err(format!("Revisa el archivo {path}"));
    }
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Nombre de archivo no válido")?;
    let out = |suffix: &str| {
        input
            .with_file_name(format!("{stem}-{suffix}"))
            .to_string_lossy()
            .into_owned()
    };
    let result = match task {
        "stems" => colab::run_audio_job(colab::ColabAudioJobRequest {
            task: colab::ColabAudioTask::Stems,
            model: None,
            prompt: None,
            input_path: Some(path.to_owned()),
            output_path: out("stems.tar.gz"),
            duration_secs: None,
            gpu: None,
            working_dir: None,
        })?,
        "3d" => colab::run_3d_job(colab::Colab3dJobRequest {
            input_image: Some(path.to_owned()),
            prompt: None,
            output_path: out("3d.glb"),
            model: colab::Colab3dModel::Hunyuan3d2,
            gpu: None,
            polish_roblox: false,
            working_dir: None,
        })?,
        _ => colab::run_media_job(task, path, None, None, None)?,
    };
    Ok(result.output_path)
}

fn execute(args: &[String]) -> Result<(), String> {
    match args {
        [action] if action == "status" => {
            let usage = colab::query_colab_usage_with_capabilities()?;
            println!(
                "Saldo de Colab   {} CU\nConsumo   {:.2} CU/h\nSesiones activas   {}\nGPU habilitadas   {}",
                usage
                    .remaining_cu
                    .map(|n| format!("{n:.2}"))
                    .unwrap_or("sin datos".into()),
                usage.cu_per_hour,
                usage.active_sessions,
                usage.eligible_gpus_summary()
            );
        }
        [action] if action == "stop" => {
            colab::stop_session(None)?;
            println!("Sesión de Cockpit cerrada.");
        }
        [task, paths @ ..] if !paths.is_empty() => {
            for input in paths {
                println!("{}", process(task, input)?);
            }
        }
        _ => return Err(
            "pit-colab status | stop | <upscale|cutout|transcribe|video|stems|3d> <archivo> [...]"
                .into(),
        ),
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match execute(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
