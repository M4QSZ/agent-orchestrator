//! Ephemeral Colab jobs. The user selects the input and only that file is uploaded.
use std::path::{Path, PathBuf};

use super::cli::{query_colab_usage_with_capabilities, run_colab_cli, run_colab_exec_script};
use super::types::*;
use super::{load_state, save_state};

const AUDIO: &str = include_str!("../../../../scripts/colab/audio.py");
const MESH: &str = include_str!("../../../../scripts/colab/mesh.py");
const MEDIA: &str = include_str!("../../../../scripts/colab/media.py");

// A JSON string literal is also a Python string literal. Keep paths and user
// prompts as data and preserve the exact indentation of the checked-in scripts.
fn py(s: &str) -> String {
    serde_json::to_string(s).expect("string literal")
}

pub fn build_3d_remote_command(
    model: Colab3dModel,
    remote_input_image: Option<&str>,
    prompt: Option<&str>,
    remote_output_glb: &str,
) -> String {
    format!(
        "model = {}\ninp = {}\nprompt = {}\nout_glb = {}\n{}",
        py(model.id()),
        py(remote_input_image.unwrap_or_default()),
        py(prompt.unwrap_or_default()),
        py(remote_output_glb),
        MESH.replace("\r\n", "\n")
    )
}

pub fn build_audio_remote_command(
    task: ColabAudioTask,
    model: ColabAudioModel,
    prompt: Option<&str>,
    remote_input_audio: Option<&str>,
    remote_output_path: &str,
    duration_secs: u32,
) -> String {
    format!(
        "task = {}\nmodel = {}\nprompt = {}\ninp = {}\nout_path = {}\ndur = {}\n{}",
        py(&format!("{task:?}").to_ascii_lowercase()),
        py(model.id()),
        py(prompt.unwrap_or_default()),
        py(remote_input_audio.unwrap_or_default()),
        py(remote_output_path),
        duration_secs.clamp(1, 180),
        AUDIO.replace("\r\n", "\n")
    )
}

pub fn build_media_remote_command(task: &str, input: &str, out: &str) -> String {
    format!(
        "task = {}\ninp = {}\nout_path = {}\n{}",
        py(task),
        py(input),
        py(out),
        MEDIA.replace("\r\n", "\n")
    )
}

/// Construye la lista de comandos efímeros para un job 3D (útil para verificación unitaria sin red).
pub fn plan_ephemeral_3d_commands(
    gpu: ColabGpu,
    session_id: &str,
    local_input: Option<&str>,
    local_output: &str,
) -> Vec<Vec<String>> {
    let mut cmds = vec![vec![
        "new".into(),
        "-s".into(),
        session_id.into(),
        "--gpu".into(),
        gpu.cli_flag().into(),
    ]];
    if let Some(inp) = local_input.filter(|s| !s.trim().is_empty()) {
        cmds.push(vec![
            "upload".into(),
            "-s".into(),
            session_id.into(),
            inp.into(),
            "/content/cockpit_input.png".into(),
        ]);
    }
    cmds.push(vec![
        "download".into(),
        "-s".into(),
        session_id.into(),
        "/content/cockpit_out.glb".into(),
        local_output.into(),
    ]);
    cmds.push(vec!["stop".into(), "-s".into(), session_id.into()]);
    cmds
}

fn resolve_output_path(working_dir: Option<&str>, raw_out: &str) -> PathBuf {
    let p = PathBuf::from(raw_out);
    if p.is_absolute() {
        return p;
    }
    let base = working_dir
        .map(PathBuf::from)
        .filter(|d| d.exists())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(p)
}

struct Job {
    name: &'static str,
    profile: ColabProfile,
    gpu: Option<ColabGpu>,
    input: Option<PathBuf>,
    output: PathBuf,
    extension: String,
}

// This guard owns only the unique session that we successfully created.
// Stop even on an early return or a failed upload/download.
struct RunningJob(String);

impl Drop for RunningJob {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            let _ = run_colab_cli(&["stop".into(), "-s".into(), self.0.clone()]);
        }
    }
}

fn optional_input(dir: Option<&str>, path: Option<&str>) -> Option<PathBuf> {
    path.filter(|p| !p.trim().is_empty())
        .map(|p| resolve_output_path(dir, p))
}

fn choose_gpu(requested: Option<ColabGpu>, preferred: &[ColabGpu]) -> Result<ColabGpu, String> {
    let usage = query_colab_usage_with_capabilities()?;
    resolve_adaptive_gpu(
        requested,
        preferred,
        &usage.eligible_gpus,
        &usage.ineligible_gpus,
        ColabGpu::T4,
    )
}

const LIGHT: &[ColabGpu] = &[
    ColabGpu::T4,
    ColabGpu::L4,
    ColabGpu::A100,
    ColabGpu::G4,
    ColabGpu::H100,
];

impl Job {
    fn run(
        self,
        script: impl FnOnce(Option<&str>, &str) -> String,
    ) -> Result<ColabJobResult, String> {
        if let Some(file) = &self.input
            && (!file.is_file() || file.metadata().map_or(true, |m| m.len() == 0))
        {
            return Err(format!("Revisa el archivo de entrada: {}", file.display()));
        }
        if self.output.exists() {
            return Err(format!(
                "Elige otro destino. Ya existe {}",
                self.output.display()
            ));
        }
        if let Some(parent) = self.output.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let _reservation = super::reserve_runner()?;
        let mut state = load_state();
        if state.phase.is_active() || state.session_id.is_some() {
            return Err("Ya hay una sesión de Cockpit. Consulta /colab status.".into());
        }
        let id = format!(
            "cockpit-{}-{}",
            self.name,
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        );
        let mut args = vec!["new".into(), "-s".into(), id.clone()];
        if let Some(gpu) = self.gpu {
            args.extend(["--gpu".into(), gpu.cli_flag().into()]);
        }
        let label = self.gpu.map(|g| g.label()).unwrap_or("CPU").to_string();
        let ext = self
            .input
            .as_deref()
            .and_then(Path::extension)
            .and_then(|x| x.to_str())
            .filter(|x| x.len() <= 12 && x.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or("bin");
        let remote_input = self
            .input
            .as_ref()
            .map(|_| format!("/content/cockpit_input.{ext}"));
        let remote_out = format!("/content/cockpit_out.{}", self.extension);
        let program = script(remote_input.as_deref(), &remote_out);
        let temp = tempfile::NamedTempFile::new_in(self.output.parent().unwrap_or(Path::new(".")))
            .map_err(|e| e.to_string())?;
        run_colab_cli(&args)?;
        let mut guard = RunningJob(id.clone());
        state.phase = ColabStatePhase::Ready;
        state.active_profile = Some(self.profile);
        state.gpu = Some(label.clone());
        state.session_id = Some(id.clone());
        state.last_activity_utc = chrono::Utc::now().timestamp();
        state.started_at_utc = Some(state.last_activity_utc);
        state.last_error = None;
        let result = (|| -> Result<(), String> {
            save_state(&state)?;
            if let (Some(local), Some(remote)) = (&self.input, remote_input) {
                run_colab_cli(&[
                    "upload".into(),
                    "-s".into(),
                    id.clone(),
                    local.to_string_lossy().into_owned(),
                    remote,
                ])?;
            }
            let log = run_colab_exec_script(&id, &program)?;
            let expected = format!("COCKPIT_COLAB_{}_OK:{remote_out}", self.name.to_uppercase());
            if !log.contains(&expected) {
                return Err(format!("Colab no confirmó el resultado de {}.", self.name));
            }
            run_colab_cli(&[
                "download".into(),
                "-s".into(),
                id.clone(),
                remote_out,
                temp.path().to_string_lossy().into_owned(),
            ])?;
            if temp.path().metadata().map_or(true, |m| m.len() == 0) {
                return Err("La descarga de Colab está vacía.".into());
            }
            temp.persist_noclobber(&self.output)
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        let stopped = run_colab_cli(&["stop".into(), "-s".into(), id.clone()]);
        if stopped.is_ok() {
            guard.0.clear();
        }
        drop(guard);
        let usage = query_colab_usage_with_capabilities();
        let verified = usage.as_ref().is_ok_and(|u| u.is_zero_burn());
        let closed = stopped.is_ok() || verified;
        let mut current = load_state();
        if current.session_id.as_deref() == Some(&id) {
            if closed {
                current.phase = ColabStatePhase::Stopped;
                current.session_id = None;
                current.gpu = None;
                current.active_profile = None;
                current.started_at_utc = None;
            } else {
                current.phase = ColabStatePhase::Error;
            }
            current.last_error = stopped.as_ref().err().or(result.as_ref().err()).cloned();
            current.last_usage = usage.as_ref().ok().cloned();
            save_state(&current)?;
        }
        if !closed {
            return Err(format!(
                "Comprueba /colab stop {id}. {}",
                stopped.unwrap_err()
            ));
        }
        result?;
        let usage_after = usage
            .map_err(|e| format!("Archivo descargado. No se pudo verificar el consumo: {e}"))?;
        let summary = format!(
            "{} · {label} · {} · {id} cerrada · cuenta {:.2} CU/hr",
            self.name,
            self.output.display(),
            usage_after.cu_per_hour
        );
        Ok(ColabJobResult {
            ok: true,
            profile: state.active_profile.unwrap().short_label(),
            session_id: Some(id),
            gpu: label,
            output_path: self.output.to_string_lossy().into_owned(),
            stopped_verified: verified,
            usage_after,
            polished_path: None,
            summary,
        })
    }
}

pub fn run_3d_job(req: Colab3dJobRequest) -> Result<ColabJobResult, String> {
    let dir = req.working_dir.as_deref();
    let input = optional_input(dir, req.input_image.as_deref());
    if input.is_none() && req.prompt.as_deref().unwrap_or_default().trim().is_empty() {
        return Err("Indica la imagen o la descripción del modelo 3D.".into());
    }
    let output = resolve_output_path(dir, &req.output_path);
    if !req.output_path.to_lowercase().ends_with(".glb") {
        return Err("La salida 3D debe ser .glb".into());
    }
    let gpu = choose_gpu(
        req.gpu,
        &[
            ColabGpu::L4,
            ColabGpu::A100,
            ColabGpu::G4,
            ColabGpu::H100,
            ColabGpu::T4,
        ],
    )?;
    let mut job = Job {
        name: "3d",
        profile: ColabProfile::Job3d {
            model: req.model,
            gpu,
        },
        gpu: Some(gpu),
        input,
        output: output.clone(),
        extension: "glb".into(),
    }
    .run(|i, o| build_3d_remote_command(req.model, i, req.prompt.as_deref(), o))?;
    if req.polish_roblox {
        job.polished_path = try_local_roblox_polish(&output);
    }
    Ok(job)
}

fn try_local_roblox_polish(raw_glb: &Path) -> Option<String> {
    let repo_root = crate::bridges::detect_cockpit_repo_root()?;
    let stem = raw_glb.file_stem()?.to_string_lossy();
    let polished = raw_glb.with_file_name(format!("{stem}_roblox.glb"));
    if polished.exists() {
        return None;
    }
    let opts = crate::blender_audit::BlenderAuditOptions {
        mode: "polish".into(),
        import_mesh: Some(raw_glb.to_string_lossy().into_owned()),
        export_path: Some(polished.to_string_lossy().into_owned()),
        max_tris: 10_000,
        ..Default::default()
    };
    crate::blender_audit::run_headless(&repo_root, &opts)
        .ok()
        .filter(|_| polished.is_file())
        .map(|_| polished.display().to_string())
}

pub fn run_audio_job(req: ColabAudioJobRequest) -> Result<ColabJobResult, String> {
    let model = req.model.unwrap_or_else(|| req.task.default_model());
    let stems = matches!(req.task, ColabAudioTask::Stems) || model == ColabAudioModel::Demucs;
    let dir = req.working_dir.as_deref();
    let input = optional_input(dir, req.input_path.as_deref());
    if stems && input.is_none() {
        return Err("El modo stems requiere un archivo de audio.".into());
    }
    if !stems && req.prompt.as_deref().unwrap_or_default().trim().is_empty() {
        return Err("Indica la descripción o el texto del audio.".into());
    }
    let path = req.output_path.to_lowercase();
    let extension = match stems {
        true if path.ends_with(".tar.gz") => "tar.gz",
        false if path.ends_with(".ogg") => "ogg",
        false if path.ends_with(".wav") => "wav",
        _ => return Err("Usa .tar.gz para stems y .wav o .ogg para el resto del audio.".into()),
    };
    let gpu = choose_gpu(req.gpu, LIGHT)?;
    let duration = req.duration_secs.unwrap_or(match req.task {
        ColabAudioTask::Sfx => 5,
        ColabAudioTask::Music => 20,
        ColabAudioTask::Tts => 15,
        ColabAudioTask::Stems => 60,
    });
    Job {
        name: "audio",
        profile: ColabProfile::JobAudio {
            task: req.task,
            model,
            gpu,
        },
        gpu: Some(gpu),
        input,
        output: resolve_output_path(dir, &req.output_path),
        extension: extension.into(),
    }
    .run(|i, o| build_audio_remote_command(req.task, model, req.prompt.as_deref(), i, o, duration))
}

pub fn run_media_job(
    task: &str,
    input: &str,
    output: Option<&str>,
    requested: Option<ColabGpu>,
    dir: Option<&str>,
) -> Result<ColabJobResult, String> {
    let extension = match task {
        "upscale" | "cutout" => "png",
        "transcribe" => "srt",
        "video" => "mp4",
        _ => return Err("Selecciona upscale, cutout, transcribe o video.".into()),
    };
    let input = optional_input(dir, Some(input)).ok_or("Falta la ruta del archivo de entrada.")?;
    let output = if let Some(p) = output {
        resolve_output_path(dir, p)
    } else {
        let stem = input.file_stem().unwrap_or_default().to_string_lossy();
        input.with_file_name(format!("{stem}-{task}.{extension}"))
    };
    if !output
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        return Err(format!("Usa .{extension} como extensión de salida."));
    }
    let gpu = if requested.is_some() || task == "transcribe" || task == "video" {
        Some(choose_gpu(requested, LIGHT)?)
    } else {
        None
    };
    Job {
        name: "media",
        profile: ColabProfile::JobMedia {
            task: task.into(),
            gpu,
        },
        gpu,
        input: Some(input),
        output,
        extension: extension.into(),
    }
    .run(|i, o| build_media_remote_command(task, i.unwrap(), o))
}
