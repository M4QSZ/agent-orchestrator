//! Perfiles efímeros `3d` y `audio` en Google Colab (`colab new` -> `colab exec` -> `colab download` -> `colab stop` garantizado).

use std::path::{Path, PathBuf};

use super::cli::{
    extract_session_id, query_colab_usage_with_capabilities, run_colab_cli, run_colab_exec_script,
    sh_quote,
};
use super::types::{
    Colab3dJobRequest, Colab3dModel, ColabAudioJobRequest, ColabAudioModel, ColabAudioTask,
    ColabGpu, ColabJobResult, ColabProfile, ColabStatePhase, ColabUsageSnapshot,
    resolve_adaptive_gpu,
};
use super::{load_state, save_state};

/// Guardia RAII que asegura `colab stop -s <session_id>` incluso ante errores intermedios.
struct EphemeralStopGuard {
    session_id: Option<String>,
}

impl EphemeralStopGuard {
    fn new(session_id: String) -> Self {
        Self {
            session_id: Some(session_id),
        }
    }

    fn stop_now(&mut self) -> (bool, ColabUsageSnapshot) {
        if let Some(sid) = self.session_id.take() {
            let _ = run_colab_cli(&["stop".into(), "-s".into(), sid]);
        }
        let usage = query_colab_usage_with_capabilities().unwrap_or_default();
        (usage.is_zero_burn(), usage)
    }
}

impl Drop for EphemeralStopGuard {
    fn drop(&mut self) {
        if let Some(sid) = self.session_id.take() {
            let _ = run_colab_cli(&["stop".into(), "-s".into(), sid]);
        }
    }
}

/// Construye el script Python efímero en `/content` para generar un `.glb` 3D con modelos open-source.
pub fn build_3d_remote_command(
    model: Colab3dModel,
    remote_input_image: Option<&str>,
    prompt: Option<&str>,
    remote_output_glb: &str,
) -> String {
    let prompt_clean = prompt.unwrap_or("").replace('\n', " ");
    let input_arg = remote_input_image.unwrap_or("");
    let model_id = model.id();
    format!(
        "import os, subprocess, sys\n\
model = {model_id:?}\n\
inp = {input_arg:?}\n\
prompt = {prompt_clean:?}\n\
out_glb = {remote_output_glb:?}\n\
os.makedirs(os.path.dirname(out_glb) or '/content', exist_ok=True)\n\
if model == 'hunyuan3d2':\n\
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'trimesh', 'diffusers', 'transformers', 'accelerate'])\n\
    if not os.path.isdir('/content/Hunyuan3D-2'):\n\
        subprocess.check_call(['git', 'clone', '--depth', '1', 'https://github.com/Tencent/Hunyuan3D-2.git', '/content/Hunyuan3D-2'])\n\
    sys.path.insert(0, '/content/Hunyuan3D-2')\n\
    from hy3dgen.shapegen import Hunyuan3DDiTFlowMatchingPipeline\n\
    pipe = Hunyuan3DDiTFlowMatchingPipeline.from_pretrained('tencent/Hunyuan3D-2')\n\
    mesh = pipe(image=inp if inp else None, prompt=prompt if not inp else None)[0]\n\
    mesh.export(out_glb)\n\
elif model == 'trellis':\n\
    if not os.path.isdir('/content/TRELLIS'):\n\
        subprocess.check_call(['git', 'clone', '--depth', '1', '--recurse-submodules', 'https://github.com/microsoft/TRELLIS.git', '/content/TRELLIS'])\n\
    sys.path.insert(0, '/content/TRELLIS')\n\
    from PIL import Image\n\
    from trellis.pipelines import TrellisImageTo3DPipeline\n\
    from trellis.utils import postprocessing_utils\n\
    pipe = TrellisImageTo3DPipeline.from_pretrained('JeffreyXiang/TRELLIS-image-large')\n\
    pipe.cuda()\n\
    outputs = pipe.run(Image.open(inp))\n\
    glb = postprocessing_utils.to_glb(outputs['gaussian'][0], outputs['mesh'][0], simplify=0.95, texture_size=1024)\n\
    glb.export(out_glb)\n\
else:\n\
    if not os.path.isdir('/content/TripoSG'):\n\
        subprocess.check_call(['git', 'clone', '--depth', '1', 'https://github.com/VAST-AI-Research/TripoSG.git', '/content/TripoSG'])\n\
    subprocess.check_call([sys.executable, '/content/TripoSG/scripts/inference_triposg.py', '--image-input', inp, '--output-path', out_glb])\n\
print('COCKPIT_COLAB_3D_OK:' + out_glb)\n"
    )
}

/// Construye el script Python efímero en `/content` para generar SFX, música, voz TTS o stems Demucs.
pub fn build_audio_remote_command(
    task: ColabAudioTask,
    model: ColabAudioModel,
    prompt: Option<&str>,
    remote_input_audio: Option<&str>,
    remote_output_path: &str,
    duration_secs: u32,
) -> String {
    let prompt_clean = prompt.unwrap_or("").replace('\n', " ");
    let inp = remote_input_audio.unwrap_or("");
    let task_s = format!("{task:?}").to_ascii_lowercase();
    let model_s = model.id();
    let dur = duration_secs.clamp(1, 180);
    format!(
        "import os, subprocess, sys\n\
task = {task_s:?}\n\
model = {model_s:?}\n\
prompt = {prompt_clean:?}\n\
inp = {inp:?}\n\
out_path = {remote_output_path:?}\n\
dur = {dur}\n\
os.makedirs(os.path.dirname(out_path) or '/content', exist_ok=True)\n\
if task == 'stems' or model == 'demucs':\n\
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'demucs'])\n\
    subprocess.check_call([sys.executable, '-m', 'demucs', '-n', 'htdemucs', '-o', '/content/stems_out', inp])\n\
    subprocess.check_call(['tar', '-czf', out_path, '-C', '/content/stems_out', '.'])\n\
elif model == 'chatterbox':\n\
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'chatterbox-tts', 'torchaudio'])\n\
    import torchaudio as ta\n\
    from chatterbox.tts import ChatterboxTTS\n\
    tts = ChatterboxTTS.from_pretrained(device='cuda')\n\
    wav = tts.generate(prompt, audio_prompt_path=inp if inp else None)\n\
    ta.save(out_path, wav, tts.sr)\n\
elif model == 'f5_tts':\n\
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'f5-tts'])\n\
    cmd = ['f5-tts_infer-cli', '--gen_text', prompt, '--output_file', out_path]\n\
    if inp:\n\
        cmd += ['--ref_audio', inp]\n\
    subprocess.check_call(cmd)\n\
elif model == 'ace_step':\n\
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'ace-step'])\n\
    subprocess.check_call(['acestep', '--prompt', prompt, '--audio_duration', str(dur), '--output_path', out_path])\n\
elif model == 'audiogen':\n\
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'audiocraft', 'torchaudio'])\n\
    import torchaudio\n\
    from audiocraft.models import AudioGen\n\
    ag = AudioGen.get_pretrained('facebook/audiogen-medium')\n\
    ag.set_generation_params(duration=dur)\n\
    wav = ag.generate([prompt])[0].cpu()\n\
    torchaudio.save(out_path, wav, ag.sample_rate)\n\
else:\n\
    subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'diffusers', 'transformers', 'accelerate', 'soundfile'])\n\
    import soundfile as sf, torch\n\
    from diffusers import StableAudioPipeline\n\
    pipe = StableAudioPipeline.from_pretrained('stabilityai/stable-audio-open-1.0', torch_dtype=torch.float16).to('cuda')\n\
    audio = pipe(prompt, audio_end_in_s=float(dur), num_inference_steps=100).audios[0].T.float().cpu().numpy()\n\
    sf.write(out_path, audio, pipe.vae.sampling_rate)\n\
print('COCKPIT_COLAB_AUDIO_OK:' + out_path)\n"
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

/// Ejecuta un job efímero 3D en Google Colab (`L4`/`A100`/`G4`), descarga `.glb` y apaga la VM al terminar.
pub fn run_3d_job(req: Colab3dJobRequest) -> Result<ColabJobResult, String> {
    if req.input_image.as_deref().unwrap_or("").trim().is_empty()
        && req.prompt.as_deref().unwrap_or("").trim().is_empty()
    {
        return Err("Debes indicar `input_image` o `prompt` para el job 3D en Colab.".into());
    }
    let out_path = resolve_output_path(req.working_dir.as_deref(), &req.output_path);
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut state = load_state();
    let live_usage = query_colab_usage_with_capabilities()
        .ok()
        .or_else(|| state.last_usage.clone())
        .unwrap_or_default();
    let gpu = resolve_adaptive_gpu(
        req.gpu,
        &[
            ColabGpu::L4,
            ColabGpu::A100,
            ColabGpu::G4,
            ColabGpu::H100,
            ColabGpu::T4,
        ],
        &live_usage.eligible_gpus,
        &live_usage.ineligible_gpus,
        ColabGpu::T4,
    )?;

    state.phase = ColabStatePhase::Provisioning;
    state.active_profile = Some(ColabProfile::Job3d {
        model: req.model,
        gpu,
    });
    state.gpu = Some(gpu.label().into());
    state.last_activity_utc = chrono::Utc::now().timestamp();
    let _ = save_state(&state);

    let default_sid = format!("cockpit-3d-{}", chrono::Utc::now().timestamp() % 100_000);
    let start_out = run_colab_cli(&[
        "new".into(),
        "-s".into(),
        default_sid.clone(),
        "--gpu".into(),
        gpu.cli_flag().into(),
    ])?;
    let sid = extract_session_id(&start_out).unwrap_or(default_sid);
    state.session_id = Some(sid.clone());
    state.phase = ColabStatePhase::Ready;
    let _ = save_state(&state);

    let mut guard = EphemeralStopGuard::new(sid.clone());

    let remote_input = if let Some(img) = req.input_image.as_deref().filter(|s| !s.trim().is_empty())
    {
        let resolved_img = resolve_output_path(req.working_dir.as_deref(), img);
        let ext = resolved_img
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("png");
        let remote = format!("/content/cockpit_input.{ext}");
        run_colab_cli(&[
            "upload".into(),
            "-s".into(),
            sid.clone(),
            resolved_img.to_string_lossy().into_owned(),
            remote.clone(),
        ])?;
        Some(remote)
    } else {
        None
    };

    let remote_out = "/content/cockpit_out.glb";
    let remote_cmd = build_3d_remote_command(
        req.model,
        remote_input.as_deref(),
        req.prompt.as_deref(),
        remote_out,
    );
    run_colab_exec_script(&sid, &remote_cmd)?;
    run_colab_cli(&[
        "download".into(),
        "-s".into(),
        sid.clone(),
        remote_out.into(),
        out_path.to_string_lossy().into_owned(),
    ])?;

    let (stopped_verified, usage_after) = guard.stop_now();

    state.phase = ColabStatePhase::Stopped;
    state.active_profile = None;
    state.session_id = None;
    state.gpu = None;
    state.last_usage = Some(usage_after.clone());
    let _ = save_state(&state);

    // Polish local opcional para Roblox (`<10k tris` + pivote `Z=0`) reutilizando `blender_audit`.
    let polished_path = if req.polish_roblox && out_path.is_file() {
        try_local_roblox_polish(&out_path)
    } else {
        None
    };

    Ok(ColabJobResult {
        ok: true,
        profile: format!("3d:{}", req.model.id()),
        session_id: Some(sid),
        gpu: gpu.label().into(),
        output_path: out_path.display().to_string(),
        stopped_verified,
        usage_after,
        polished_path,
        summary: format!(
            "3D generado con {} ({}) -> `{}` · VM apagada (0.00/hr verificado: {}).",
            req.model.label(),
            gpu.label(),
            out_path.display(),
            stopped_verified
        ),
    })
}

fn try_local_roblox_polish(raw_glb: &Path) -> Option<String> {
    let repo_root = crate::bridges::detect_cockpit_repo_root()?;
    let stem = raw_glb.file_stem()?.to_string_lossy();
    let polished = raw_glb.with_file_name(format!("{stem}_roblox.glb"));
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

/// Ejecuta un job efímero de Audio en Google Colab (`T4`/`L4`), descarga `.wav`/`.ogg`/`.tar.gz` y apaga la VM.
pub fn run_audio_job(req: ColabAudioJobRequest) -> Result<ColabJobResult, String> {
    let model = req.model.unwrap_or_else(|| req.task.default_model());
    let needs_input = matches!(req.task, ColabAudioTask::Stems)
        || matches!(model, ColabAudioModel::Demucs);
    if needs_input && req.input_path.as_deref().unwrap_or("").trim().is_empty() {
        return Err("El modo `stems` / Demucs requiere `input_path` con el audio a separar.".into());
    }
    if !needs_input && req.prompt.as_deref().unwrap_or("").trim().is_empty() {
        return Err("Debes indicar `prompt` (descripción SFX/música o texto TTS) para Colab audio.".into());
    }

    let out_path = resolve_output_path(req.working_dir.as_deref(), &req.output_path);
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut state = load_state();
    let live_usage = query_colab_usage_with_capabilities()
        .ok()
        .or_else(|| state.last_usage.clone())
        .unwrap_or_default();
    let gpu = resolve_adaptive_gpu(
        req.gpu,
        &[
            ColabGpu::T4,
            ColabGpu::L4,
            ColabGpu::A100,
            ColabGpu::G4,
            ColabGpu::H100,
        ],
        &live_usage.eligible_gpus,
        &live_usage.ineligible_gpus,
        ColabGpu::T4,
    )?;

    state.phase = ColabStatePhase::Provisioning;
    state.active_profile = Some(ColabProfile::JobAudio {
        task: req.task,
        model,
        gpu,
    });
    state.gpu = Some(gpu.label().into());
    state.last_activity_utc = chrono::Utc::now().timestamp();
    let _ = save_state(&state);

    let default_sid = format!("cockpit-audio-{}", chrono::Utc::now().timestamp() % 100_000);
    let start_out = run_colab_cli(&[
        "new".into(),
        "-s".into(),
        default_sid.clone(),
        "--gpu".into(),
        gpu.cli_flag().into(),
    ])?;
    let sid = extract_session_id(&start_out).unwrap_or(default_sid);
    state.session_id = Some(sid.clone());
    state.phase = ColabStatePhase::Ready;
    let _ = save_state(&state);

    let mut guard = EphemeralStopGuard::new(sid.clone());

    let remote_input = if let Some(inp) = req.input_path.as_deref().filter(|s| !s.trim().is_empty()) {
        let resolved = resolve_output_path(req.working_dir.as_deref(), inp);
        let ext = resolved
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("wav");
        let remote = format!("/content/cockpit_in.{ext}");
        run_colab_cli(&[
            "upload".into(),
            "-s".into(),
            sid.clone(),
            resolved.to_string_lossy().into_owned(),
            remote.clone(),
        ])?;
        Some(remote)
    } else {
        None
    };

    let out_ext = out_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or(if needs_input { "tar.gz" } else { "wav" });
    let remote_out = format!("/content/cockpit_audio.{out_ext}");
    let duration_secs = req.duration_secs.unwrap_or(match req.task {
        ColabAudioTask::Sfx => 5,
        ColabAudioTask::Music => 20,
        ColabAudioTask::Tts => 15,
        ColabAudioTask::Stems => 60,
    });
    let remote_cmd = build_audio_remote_command(
        req.task,
        model,
        req.prompt.as_deref(),
        remote_input.as_deref(),
        &remote_out,
        duration_secs,
    );
    let _ = sh_quote(&remote_out);
    run_colab_exec_script(&sid, &remote_cmd)?;
    run_colab_cli(&[
        "download".into(),
        "-s".into(),
        sid.clone(),
        remote_out,
        out_path.to_string_lossy().into_owned(),
    ])?;

    let (stopped_verified, usage_after) = guard.stop_now();

    state.phase = ColabStatePhase::Stopped;
    state.active_profile = None;
    state.session_id = None;
    state.gpu = None;
    state.last_usage = Some(usage_after.clone());
    let _ = save_state(&state);

    Ok(ColabJobResult {
        ok: true,
        profile: format!("audio:{:?}:{}", req.task, model.id()),
        session_id: Some(sid),
        gpu: gpu.label().into(),
        output_path: out_path.display().to_string(),
        stopped_verified,
        usage_after,
        polished_path: None,
        summary: format!(
            "Audio ({:?} · {}) en {} -> `{}` · VM apagada (0.00/hr verificado: {}).",
            req.task,
            model.id(),
            gpu.label(),
            out_path.display(),
            stopped_verified
        ),
    })
}
