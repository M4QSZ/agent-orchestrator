//! Herramienta MCP `cockpit_colab` para gestionar Google Colab GPU (LLM G4, 3D/Audio efímeros y auto-stop).

use super::*;
use crate::colab_runner::{
    Colab3dJobRequest, Colab3dModel, ColabAudioJobRequest, ColabAudioModel, ColabAudioTask,
    ColabGpu, ColabLlmSize, Glm53Tier,
};

fn colab_err(raw: String) -> Value {
    let diag = crate::colab_runner::diagnose_colab_error(&raw);
    let retryable = !matches!(
        diag.kind,
        crate::colab_runner::ColabErrorKind::AuthRequired
            | crate::colab_runner::ColabErrorKind::CliMissing
            | crate::colab_runner::ColabErrorKind::QuotaExhausted
    );
    err_text(
        json!({
            "ok": false,
            "error_kind": diag.kind,
            "retryable": retryable,
            "error": raw,
            "remediation": diag.remediation,
        })
        .to_string(),
    )
}

pub(super) fn handle_colab(args: &Value) -> Value {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("status");
    let working_dir = args
        .get("working_dir")
        .and_then(Value::as_str)
        .map(|p| resolve_fs_path(Some(p)).display().to_string());

    match action {
        "status" => {
            let live = args.get("live").and_then(Value::as_bool).unwrap_or(true);
            let snap = if live {
                crate::colab_runner::refresh_status_snapshot()
            } else {
                crate::colab_runner::cached_status_snapshot()
            };
            ok_text(serde_json::to_string_pretty(&snap).unwrap_or_default())
        }
        "connect" => {
            let session_id = args.get("session_id").and_then(Value::as_str);
            let gpu = args
                .get("gpu")
                .and_then(Value::as_str)
                .and_then(ColabGpu::parse);
            match crate::colab_runner::connect_session(session_id, gpu) {
                Ok(snap) => ok_text(serde_json::to_string_pretty(&snap).unwrap_or_default()),
                Err(e) => colab_err(e),
            }
        }
        "run" | "exec" => {
            let inline_code = args
                .get("code")
                .or_else(|| args.get("python"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let script_code = if inline_code.as_deref().is_none_or(|s| s.trim().is_empty()) {
                args.get("script_path")
                    .and_then(Value::as_str)
                    .map(|p| resolve_fs_path(Some(p)))
                    .map(|p| {
                        std::fs::read_to_string(&p)
                            .map_err(|e| format!("No se pudo leer script {}: {e}", p.display()))
                    })
                    .transpose()
            } else {
                Ok(None)
            };
            let code = match script_code {
                Ok(Some(src)) => src,
                Ok(None) => inline_code.unwrap_or_default(),
                Err(e) => return colab_err(e),
            };
            let session_id = args.get("session_id").and_then(Value::as_str);
            let gpu = args
                .get("gpu")
                .and_then(Value::as_str)
                .and_then(ColabGpu::parse);
            let timeout_secs = args
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(180) as u32;
            let ephemeral = args
                .get("ephemeral")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match crate::colab_runner::run_python_code(
                &code,
                session_id,
                gpu,
                timeout_secs,
                ephemeral,
            ) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => colab_err(e),
            }
        }
        "upload" => {
            let local = args
                .get("local_path")
                .or_else(|| args.get("input_path"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let remote = args.get("remote_path").and_then(Value::as_str);
            let session_id = args.get("session_id").and_then(Value::as_str);
            match crate::colab_runner::upload_file(local, remote, session_id, working_dir.as_deref()) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => colab_err(e),
            }
        }
        "download" => {
            let remote = args
                .get("remote_path")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let local = args
                .get("local_path")
                .or_else(|| args.get("output_path"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let session_id = args.get("session_id").and_then(Value::as_str);
            match crate::colab_runner::download_file(remote, local, session_id, working_dir.as_deref()) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => colab_err(e),
            }
        }
        "start_llm" => {
            let size = args
                .get("size")
                .and_then(Value::as_str)
                .and_then(ColabLlmSize::parse)
                .unwrap_or_else(|| crate::colab_runner::load_state().preferred_llm_size);
            let tier = args
                .get("tier")
                .and_then(Value::as_str)
                .and_then(Glm53Tier::parse)
                .unwrap_or_default();
            let gpu_override = args
                .get("gpu")
                .and_then(Value::as_str)
                .and_then(ColabGpu::parse);
            let ctx = args.get("ctx").and_then(Value::as_u64).map(|v| v as u32);
            let local_port = args
                .get("local_port")
                .and_then(Value::as_u64)
                .map(|v| v as u16);
            match crate::colab_runner::start_llm_adaptive(size, tier, gpu_override, ctx, local_port)
            {
                Ok(snap) => ok_text(serde_json::to_string_pretty(&snap).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "run_3d" => {
            let input_image = args
                .get("input_image")
                .or_else(|| args.get("input_path"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let prompt = args.get("prompt").and_then(Value::as_str).map(str::to_string);
            let output_path = args
                .get("output_path")
                .or_else(|| args.get("export_path"))
                .and_then(Value::as_str)
                .unwrap_or("colab_3d_out.glb")
                .to_string();
            let model = args
                .get("model")
                .and_then(Value::as_str)
                .and_then(Colab3dModel::parse)
                .unwrap_or_default();
            let gpu = args
                .get("gpu")
                .and_then(Value::as_str)
                .and_then(ColabGpu::parse);
            let polish_roblox = args
                .get("polish_roblox")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let req = Colab3dJobRequest {
                input_image,
                prompt,
                output_path,
                model,
                gpu,
                polish_roblox,
                working_dir,
            };
            match crate::colab_runner::run_3d_job(req) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "run_media" => {
            let task = args.get("task").and_then(Value::as_str).unwrap_or_default();
            let input = args.get("input_path").and_then(Value::as_str).unwrap_or_default();
            let output = args.get("output_path").and_then(Value::as_str);
            let gpu = args.get("gpu").and_then(Value::as_str).and_then(ColabGpu::parse);
            match crate::colab_runner::run_media_job(task, input, output, gpu, working_dir.as_deref()) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "run_audio" => {
            let task = args
                .get("task")
                .and_then(Value::as_str)
                .and_then(ColabAudioTask::parse)
                .unwrap_or_default();
            let model = args
                .get("model")
                .and_then(Value::as_str)
                .and_then(ColabAudioModel::parse);
            let prompt = args.get("prompt").and_then(Value::as_str).map(str::to_string);
            let input_path = args
                .get("input_path")
                .and_then(Value::as_str)
                .map(str::to_string);
            let default_out = if matches!(task, ColabAudioTask::Stems) {
                "colab_stems.tar.gz"
            } else {
                "colab_audio.wav"
            };
            let output_path = args
                .get("output_path")
                .and_then(Value::as_str)
                .unwrap_or(default_out)
                .to_string();
            let duration_secs = args
                .get("duration_secs")
                .and_then(Value::as_u64)
                .map(|v| v as u32);
            let gpu = args
                .get("gpu")
                .and_then(Value::as_str)
                .and_then(ColabGpu::parse);
            let req = ColabAudioJobRequest {
                task,
                model,
                prompt,
                input_path,
                output_path,
                duration_secs,
                gpu,
                working_dir,
            };
            match crate::colab_runner::run_audio_job(req) {
                Ok(res) => ok_text(serde_json::to_string_pretty(&res).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "stop" => {
            let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
            let session_id = args.get("session_id").and_then(Value::as_str);
            let res = if force {
                crate::colab_runner::force_stop_all()
            } else {
                crate::colab_runner::stop_session(session_id)
            };
            match res {
                Ok(snap) => ok_text(serde_json::to_string_pretty(&snap).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "set_idle" => {
            let mins = args
                .get("idle_timeout_mins")
                .and_then(Value::as_u64)
                .unwrap_or(crate::colab_runner::DEFAULT_IDLE_TIMEOUT_MINS as u64)
                as u32;
            match crate::colab_runner::set_idle_timeout_mins(mins) {
                Ok(st) => ok_text(serde_json::to_string_pretty(&st).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        other => err_text(format!(
            "Acción desconocida `{other}` en `cockpit_colab`. Usa: status, connect, run, upload, download, start_llm, run_3d, run_audio, run_media, stop, set_idle."
        )),
    }
}
