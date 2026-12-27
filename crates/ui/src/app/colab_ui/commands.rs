use super::*;

impl AgentCockpitApp {
    /// Intérprete del comando de chat `/colab ...`.
    pub(in crate::app) fn execute_colab_slash(&mut self, args: &str, cx: &mut Context<Self>) {
        let trimmed = args.trim();
        if trimmed.is_empty() {
            self.modal_standalone = true;
            self.active_modal = Some(ActiveModal::Colab);
            self.refresh_colab_status_async(cx);
            cx.notify();
            return;
        }
        let Some(parts) = colab_words(trimmed) else {
            self.command_result(crate::i18n::t("Close the quote in the file path.", "Cierra las comillas de la ruta.").into(), cx);
            return;
        };
        let sub = parts.first().copied().unwrap_or("help").to_ascii_lowercase();
        let ws = self.current_project().display().to_string();

        match sub.as_str() {
            "" | "help" | "ayuda" | "guia" | "guía" => {
                let help = colab_runner::format_help_markdown(&self.colab_status);
                self.command_result(help, cx);
                self.refresh_colab_status_async(cx);
            }
            "status" | "estado" => {
                self.command_result("Consultando `colab sessions` y `colab usage`…".into(), cx);
                self.colab_busy = true;
                cx.notify();
                cx.spawn(async move |weak, cx| {
                    let snap = cx
                        .background_executor()
                        .spawn(async { colab_runner::refresh_status_snapshot() })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        this.colab_busy = false;
                        let summary = format_colab_status_report(&snap);
                        this.colab_status = snap;
                        this.command_result(summary, cx);
                        cx.notify();
                    });
                })
                .detach();
            }
            "start" | "iniciar" => {
                let mut size = self.colab_status.state.preferred_llm_size;
                let mut tier = self.colab_status.state.preferred_glm53_tier;
                let mut gpu_override: Option<ColabGpu> = None;
                let rest = parts.get(1..).unwrap_or(&[]);
                let mut i = 0;
                while i < rest.len() {
                    if rest[i] == "--gpu" && i + 1 < rest.len() {
                        gpu_override = ColabGpu::parse(rest[i + 1]);
                        i += 2;
                        continue;
                    }
                    if let Some(s) = ColabLlmSize::parse(rest[i]) {
                        size = s;
                    } else if let Some(t) = Glm53Tier::parse(rest[i]) {
                        tier = t;
                    } else if let Some(g) = ColabGpu::parse(rest[i]) {
                        gpu_override = Some(g);
                    }
                    i += 1;
                }
                self.start_colab_llm_async(size, tier, gpu_override, None, true, cx);
            }
            "stop" | "detener" | "parar" => {
                let sid = parts.get(1).map(|s| (*s).to_string());
                self.stop_colab_async(sid, true, cx);
            }
            "idle" | "timeout" | "autostop" => {
                let Some(mins) = parts.get(1).and_then(|s| s.parse::<u32>().ok()) else {
                    self.command_result(
                        format!(
                            "Auto-stop actual: **{} min**. Cambia con `/colab idle 15` (rango 5–120 min).",
                            self.colab_status.state.idle_timeout_mins
                        ),
                        cx,
                    );
                    return;
                };
                self.set_colab_idle_timeout(mins, cx);
                self.command_result(
                    format!(
                        "Auto-stop de Google Colab actualizado a **{} min** sin actividad.",
                        self.colab_status.state.idle_timeout_mins
                    ),
                    cx,
                );
            }
            "run" => {
                let Some(kind) = parts.get(1).map(|s| s.to_ascii_lowercase()) else {
                    self.command_result(
                        "Usa `/colab run media <upscale|cutout|transcribe|video> archivo`, `/colab run 3d foto.png` o `/colab run audio stems mezcla.wav`.".into(),
                        cx,
                    );
                    return;
                };
                let rest = parts.get(2..).unwrap_or(&[]);
                if kind == "3d" {
                    if rest.is_empty() {
                        self.command_result(
                            "Uso: `/colab run 3d <imagen.png|prompt> [salida.glb] [--model hunyuan3d2|trellis|triposg] [--gpu auto|t4|l4|a100|h100|g4]`".into(),
                            cx,
                        );
                        return;
                    }
                    let req = parse_slash_3d_args(rest, ws);
                    let gpu_label = req.gpu.map(|g| g.label()).unwrap_or("Auto");
                    self.command_result(
                        format!(
                            "Lanzando job 3D efímero en Colab ({} · {}) -> `{}`. La VM se apagará sola al terminar.",
                            req.model.label(),
                            gpu_label,
                            req.output_path
                        ),
                        cx,
                    );
                    self.colab_busy = true;
                    cx.notify();
                    cx.spawn(async move |weak, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move { colab_runner::run_3d_job(req) })
                            .await;
                        let _ = weak.update(cx, |this, cx| {
                            this.colab_busy = false;
                            this.colab_status = colab_runner::cached_status_snapshot();
                            match res {
                                Ok(r) => this.command_result(r.summary, cx),
                                Err(e) => this.command_result(format!("Error en Colab 3D: {e}"), cx),
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                } else if kind == "media" {
                    if !(2..=3).contains(&rest.len()) {
                        self.command_result("/colab run media <upscale|cutout|transcribe|video> input [output]".into(), cx);
                        return;
                    }
                    let task = rest[0].to_ascii_lowercase();
                    let input = rest[1].to_owned();
                    let output = rest.get(2).map(|s| s.to_string());
                    self.colab_busy = true;
                    cx.notify();
                    cx.spawn(async move |weak, cx| {
                        let res = cx.background_executor().spawn(async move {
                            colab_runner::run_media_job(&task, &input, output.as_deref(), None, Some(&ws))
                        }).await;
                        let _ = weak.update(cx, |this, cx| {
                            this.colab_busy = false;
                            this.colab_status = colab_runner::cached_status_snapshot();
                            this.command_result(match res {
                                Ok(job) => job.summary,
                                Err(e) => format!("Colab: {e}"),
                            }, cx);
                            cx.notify();
                        });
                    }).detach();
                } else if kind == "audio" {
                    if rest.len() < 2 {
                        self.command_result(
                            "Uso: `/colab run audio <sfx|music|tts|stems> <prompt o ruta> [salida.wav]`".into(),
                            cx,
                        );
                        return;
                    }
                    let req = parse_slash_audio_args(rest, ws);
                    let gpu_label = req.gpu.map(|g| g.label()).unwrap_or("Auto");
                    self.command_result(
                        format!(
                            "Lanzando job Audio efímero en Colab ({:?} · {}) -> `{}`. La VM se apagará sola al terminar.",
                            req.task,
                            gpu_label,
                            req.output_path
                        ),
                        cx,
                    );
                    self.colab_busy = true;
                    cx.notify();
                    cx.spawn(async move |weak, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move { colab_runner::run_audio_job(req) })
                            .await;
                        let _ = weak.update(cx, |this, cx| {
                            this.colab_busy = false;
                            this.colab_status = colab_runner::cached_status_snapshot();
                            match res {
                                Ok(r) => this.command_result(r.summary, cx),
                                Err(e) => {
                                    this.command_result(format!("Error en Colab Audio: {e}"), cx)
                                }
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                } else {
                    self.command_result(
                        format!(
                            "Perfil `{kind}` no reconocido en `/colab run`. Usa `3d`, `audio` o `media`."
                        ),
                        cx,
                    );
                }
            }
            _ => {
                let help = colab_runner::format_help_markdown(&self.colab_status);
                self.command_result(help, cx);
            }
        }
    }
}

fn format_colab_status_report(snap: &colab_runner::ColabStatusSnapshot) -> String {
    let sessions_txt = if snap.sessions.is_empty() {
        "ninguna".to_string()
    } else {
        snap.sessions
            .iter()
            .map(|s| format!("{} ({}, {})", s.id, s.gpu, s.status))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let rem = snap
        .usage
        .remaining_cu
        .map(|v| format!("{v:.1} CU"))
        .unwrap_or_else(|| "—".into());
    format!(
        "### Google Colab GPU · Estado\n\
         - Fase: **{}** · CLI `colab`: **{}** (`{}`)\n\
         - GPUs habilitadas: **{}**\n\
         - Tamaño LLM preferido: **{}**\n\
         - Sesiones activas: {}\n\
         - Consumo: **{:.2} CU/hr** · Balance: **{}** · Verificado 0.00/hr: **{}**\n\
         - Auto-stop por inactividad: **{} min**{}",
        snap.state.phase.label_es(),
        if snap.cli_available { "disponible" } else { "no detectado" },
        snap.cli_mode,
        snap.usage.eligible_gpus_summary(),
        snap.state.preferred_llm_size.detail_label(),
        sessions_txt,
        snap.usage.cu_per_hour,
        rem,
        if snap.zero_burn_verified { "sí" } else { "no" },
        snap.state.idle_timeout_mins,
        if !snap.cli_available {
            format!("\n- Instalación: {}", snap.cli_install_hint)
        } else {
            String::new()
        }
    )
}

// Quoted paths can contain spaces, including on Windows. No shell evaluation.
fn colab_words(mut line: &str) -> Option<Vec<&str>> {
    let mut words = Vec::new();
    while !line.trim_start().is_empty() {
        line = line.trim_start();
        if let Some(quote) = line.chars().next().filter(|c| matches!(c, '\'' | '"')) {
            let (word, tail) = line[1..].split_once(quote)?;
            if !tail.is_empty() && !tail.starts_with(char::is_whitespace) { return None; }
            words.push(word);
            line = tail;
        } else {
            let end = line.find(char::is_whitespace).unwrap_or(line.len());
            words.push(&line[..end]);
            line = &line[end..];
        }
    }
    Some(words)
}

fn parse_slash_3d_args(rest: &[&str], working_dir: String) -> Colab3dJobRequest {
    let mut model = Colab3dModel::Hunyuan3d2;
    let mut gpu: Option<ColabGpu> = None;
    let mut positional = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "--model" if i + 1 < rest.len() => {
                if let Some(m) = Colab3dModel::parse(rest[i + 1]) {
                    model = m;
                }
                i += 2;
            }
            "--gpu" if i + 1 < rest.len() => {
                gpu = ColabGpu::parse(rest[i + 1]);
                i += 2;
            }
            tok => {
                positional.push(tok);
                i += 1;
            }
        }
    }
    let first = positional.first().copied().unwrap_or("");
    let looks_like_image = [".png", ".jpg", ".jpeg", ".webp"]
        .iter()
        .any(|ext| first.to_ascii_lowercase().ends_with(ext));
    let output_path = positional
        .iter()
        .rev()
        .find(|t| t.to_ascii_lowercase().ends_with(".glb"))
        .map(|s| (*s).to_string())
        .unwrap_or_else(|| "colab_3d_out.glb".into());
    let (input_image, prompt) = if looks_like_image {
        (Some(first.to_string()), None)
    } else {
        let p = positional
            .iter()
            .filter(|t| !t.to_ascii_lowercase().ends_with(".glb"))
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        (None, (!p.is_empty()).then_some(p))
    };
    Colab3dJobRequest {
        input_image,
        prompt,
        output_path,
        model,
        gpu,
        polish_roblox: true,
        working_dir: Some(working_dir),
    }
}

fn parse_slash_audio_args(rest: &[&str], working_dir: String) -> ColabAudioJobRequest {
    let task = ColabAudioTask::parse(rest[0]).unwrap_or(ColabAudioTask::Sfx);
    let mut model: Option<ColabAudioModel> = None;
    let mut gpu: Option<ColabGpu> = None;
    let mut positional = Vec::new();
    let mut i = 1;
    while i < rest.len() {
        match rest[i] {
            "--model" if i + 1 < rest.len() => {
                model = ColabAudioModel::parse(rest[i + 1]);
                i += 2;
            }
            "--gpu" if i + 1 < rest.len() => {
                gpu = ColabGpu::parse(rest[i + 1]);
                i += 2;
            }
            tok => {
                positional.push(tok);
                i += 1;
            }
        }
    }
    let output_path = positional
        .iter()
        .rev()
        .find(|t| {
            let low = t.to_ascii_lowercase();
            if task == ColabAudioTask::Stems {
                low.ends_with(".tar.gz")
            } else {
                low.ends_with(".wav") || low.ends_with(".ogg")
            }
        })
        .map(|s| (*s).to_string())
        .unwrap_or_else(|| {
            if matches!(task, ColabAudioTask::Stems) {
                "colab_stems.tar.gz".into()
            } else {
                "colab_audio.wav".into()
            }
        });
    let payload: Vec<&str> = positional
        .into_iter()
        .filter(|t| *t != output_path.as_str())
        .collect();
    let joined = payload.join(" ");
    let (input_path, prompt) = if matches!(task, ColabAudioTask::Stems) {
        (Some(joined), None)
    } else {
        (None, Some(joined))
    };
    ColabAudioJobRequest {
        task,
        model,
        prompt,
        input_path,
        output_path,
        duration_secs: None,
        gpu,
        working_dir: Some(working_dir),
    }
}

#[cfg(test)]
mod colab_command_tests {
    use super::*;

    #[test]
    fn paths_and_stems() {
        let words = colab_words(r#"stems "my file.wav" "four tracks.tar.gz""#).unwrap();
        let req = parse_slash_audio_args(&words, String::new());
        assert_eq!(req.input_path.as_deref(), Some("my file.wav"));
        assert_eq!(req.output_path, "four tracks.tar.gz");
        assert_eq!(colab_words(r#"media video "my file.mp4""#).unwrap()[2], "my file.mp4");
        assert!(colab_words(r#"media video "unfinished"#).is_none());
    }
}
