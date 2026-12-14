//! Herramientas MCP de edición audiovisual local, extracción de keyframes y cortes no destructivos.

use super::*;

fn eleven_request(action: &str, args: &Value) -> Result<(String, Value), String> {
    let text = args.get("audio_text").and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty()).ok_or("Missing audio_text")?;
    match action {
        "elevenlabs_tts" => {
            let voice = args.get("voice").and_then(Value::as_str)
                .filter(|s| !s.is_empty() && s.len() <= 128 &&
                    s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
                .ok_or("Missing or invalid ElevenLabs voice ID")?;
            Ok((format!("text-to-speech/{voice}"), json!({"text":text,"model_id":"eleven_multilingual_v2"})))
        }
        "elevenlabs_sfx" => Ok(("sound-generation".into(),
            json!({"text":text,"model_id":"eleven_text_to_sound_v2"}))),
        _ => Err("Unexpected audio action".into()),
    }
}

fn eleven_audio(action: &str, args: &Value) -> Result<String, String> {
    use std::io::Read;
    let (route, body) = eleven_request(action, args)?;
    let key = std::env::var("ELEVENLABS_API_KEY").ok()
        .filter(|s| !s.trim().is_empty()).ok_or("Missing ELEVENLABS_API_KEY. MCP OAuth is separate.")?;
    let name = args.get("output").and_then(Value::as_str).ok_or("Missing output")?;
    let root = std::env::var_os("COCKPIT_PROJECT_ROOT").filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from).unwrap_or_else(|| resolve_fs_path(None))
        .canonicalize().map_err(|e| e.to_string())?;
    let path = root.join(name);
    let parent = path.parent().ok_or("Invalid output")?.canonicalize().map_err(|e| e.to_string())?;
    if !parent.starts_with(&root) || path.extension().is_none_or(|s| s != "mp3")
        || path.symlink_metadata().is_ok() {
        return Err("Choose a new .mp3 file in this project".into());
    }
    let dest = parent.join(path.file_name().ok_or("Missing filename")?);
    let mut temp = tempfile::NamedTempFile::new_in(&parent).map_err(|e| e.to_string())?;
    let agent = ureq::AgentBuilder::new().redirects(0)
        .timeout(std::time::Duration::from_secs(90)).build();
    let reply = agent.post(&format!("https://api.elevenlabs.io/v1/{route}?output_format=mp3_44100_128"))
        .set("Content-Type", "application/json").set("Accept","audio/mpeg")
        .set("xi-api-key",key.trim()).send_string(&body.to_string()).map_err(|e| match e {
            ureq::Error::Status(code,_) => format!("ElevenLabs HTTP {code}"),
            _ => "ElevenLabs connection failed".to_owned(),
        })?;
    if reply.status()!=200 || !reply.header("content-type").is_some_and(|h| h.starts_with("audio/")) {
        return Err("Expected audio from ElevenLabs".into());
    }
    let limit = 64 * 1024 * 1024;
    let size = std::io::copy(&mut reply.into_reader().take(limit+1), &mut temp).map_err(|e|e.to_string())?;
    if size==0 || size>limit {return Err("Invalid ElevenLabs audio size".into());}
    temp.persist_noclobber(&dest).map_err(|e|e.error.to_string())?;
    Ok(dest.display().to_string())
}

#[cfg(test)]
#[test]
fn elevenlabs_requests_are_scoped_and_do_not_include_credentials() {
    let mut args = json!({"audio_text":"test","voice":"demo_001","api_key":"ignored"});
    let (route,body) = eleven_request("elevenlabs_tts",&args).unwrap();
    assert_eq!(route,"text-to-speech/demo_001");
    assert_eq!(body,json!({"text":"test","model_id":"eleven_multilingual_v2"}));
    assert_eq!(eleven_request("elevenlabs_sfx",&args).unwrap().0,"sound-generation");
    args["voice"]=json!("../voice?unsafe=1");
    assert!(eleven_request("elevenlabs_tts",&args).is_err());
    assert!(eleven_request("elevenlabs_sfx",&json!({})).is_err());
    assert!(eleven_request("edge_tts",&args).is_err());
}


/// Official manual handoff URL for Google Flow (never automated or scraped).
pub const GOOGLE_FLOW_URL: &str = "https://labs.google/fx/tools/flow";

/// Allowed official Veo 3.1 Gemini/Vertex models.
pub const VEO_31_MODELS: &[&str] = &[
    "veo-3.1-generate-001",
    "veo-3.1-fast-generate-001",
];

fn veo_request(args: &Value) -> Result<(String, String, Value), String> {
    let prompt = args
        .get("prompt")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("Missing `prompt` for veo_generate")?;
    let model = args
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("veo-3.1-generate-001");
    if !VEO_31_MODELS.contains(&model) {
        return Err(format!(
            "Unsupported Veo model `{model}`. Allowed: {}",
            VEO_31_MODELS.join(", ")
        ));
    }
    let aspect_ratio = args
        .get("aspect_ratio")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| matches!(*s, "16:9" | "9:16" | "1:1"))
        .unwrap_or("16:9");
    let duration_secs = args
        .get("duration")
        .and_then(Value::as_u64)
        .unwrap_or(6)
        .clamp(4, 8);
    let mut params = json!({
        "aspectRatio": aspect_ratio,
        "durationSeconds": duration_secs,
    });
    if let Some(neg) = args
        .get("negative_prompt")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        params["negativePrompt"] = json!(neg);
    }
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:predictLongRunning"
    );
    let body = json!({
        "instances": [{ "prompt": prompt }],
        "parameters": params,
    });
    Ok((model.to_string(), url, body))
}

fn veo_generate(args: &Value) -> Result<Value, String> {
    if args.get("open_browser").and_then(Value::as_bool) == Some(true) {
        let _ = crate::browser_open::open_url(GOOGLE_FLOW_URL);
    }
    let (model, url, body) = veo_request(args)?;
    let key = crate::provider_api::resolve_gemini_api_key_any()
        .or_else(|_| {
            std::env::var("VERTEX_API_KEY")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    "Missing GEMINI_API_KEY / VERTEX_API_KEY. Set your BYOK key or open Google Flow manually."
                        .to_string()
                })
        })?;
    let body_str = body.to_string();
    let headers = [("x-goog-api-key", key.trim())];
    let req = crate::http_client::HttpRequest {
        method: "POST",
        url: &url,
        headers: &headers,
        body: Some(body_str.as_bytes()),
        content_type: Some("application/json"),
        timeout_secs: 60,
        connect_timeout_secs: 8,
        max_bytes: 2 * 1024 * 1024,
        allow_http: false,
        proxy: None,
    };
    let resp = crate::http_client::send(&req)?;
    if resp.status >= 400 {
        let snippet = String::from_utf8_lossy(&resp.body);
        return Err(format!(
            "Veo 3.1 HTTP {}: {}",
            resp.status,
            snippet.chars().take(320).collect::<String>()
        ));
    }
    let parsed: Value = serde_json::from_slice(&resp.body).unwrap_or_else(|_| json!({}));
    Ok(json!({
        "ok": true,
        "provider": "gemini_veo_3.1",
        "model": model,
        "operation": parsed.get("name").cloned().unwrap_or(Value::Null),
        "response": parsed,
        "flow_url": GOOGLE_FLOW_URL,
        "flow_label": "Abrir en Google Flow",
    }))
}

fn google_flow_handoff(args: &Value) -> Value {
    let opened = if args.get("open_browser").and_then(Value::as_bool).unwrap_or(false) {
        crate::browser_open::open_url(GOOGLE_FLOW_URL).is_ok()
    } else {
        false
    };
    let prompt = args
        .get("prompt")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    json!({
        "ok": true,
        "mode": "manual_handoff",
        "flow_url": GOOGLE_FLOW_URL,
        "label_es": "Abrir en Google Flow",
        "label_en": "Open in Google Flow",
        "opened_in_browser": opened,
        "prompt": prompt,
    })
}

fn leonardo_request(args: &Value) -> Result<(String, Value), String> {
    let mode = args
        .get("mode")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("image")
        .to_ascii_lowercase();
    match mode.as_str() {
        "image" => {
            let prompt = args
                .get("prompt")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("Missing `prompt` for leonardo_generate")?;
            let width = args.get("width").and_then(Value::as_u64).unwrap_or(1024).clamp(512, 1536);
            let height = args.get("height").and_then(Value::as_u64).unwrap_or(1024).clamp(512, 1536);
            let num_images = args.get("num_images").and_then(Value::as_u64).unwrap_or(1).clamp(1, 4);
            let mut body = json!({
                "prompt": prompt,
                "width": width,
                "height": height,
                "num_images": num_images,
            });
            if let Some(model_id) = args
                .get("model")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if model_id.len() > 128
                    || !model_id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                {
                    return Err("Invalid Leonardo `model` ID".into());
                }
                body["modelId"] = json!(model_id);
            }
            if let Some(neg) = args
                .get("negative_prompt")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                body["negative_prompt"] = json!(neg);
            }
            Ok((
                "https://cloud.leonardo.ai/api/rest/v1/generations".into(),
                body,
            ))
        }
        "motion" => {
            let image_id = args
                .get("image_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| {
                    !s.is_empty()
                        && s.len() <= 128
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                })
                .ok_or("Missing or invalid `image_id` for leonardo_generate(mode:'motion')")?;
            Ok((
                "https://cloud.leonardo.ai/api/rest/v1/generations-motion-svd".into(),
                json!({ "imageId": image_id }),
            ))
        }
        other => Err(format!(
            "Unsupported Leonardo mode `{other}`. Use `image` or `motion`."
        )),
    }
}

fn leonardo_generate(args: &Value) -> Result<Value, String> {
    let (url, body) = leonardo_request(args)?;
    let key = std::env::var("LEONARDO_API_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or("Missing LEONARDO_API_KEY (BYOK). Set LEONARDO_API_KEY in your environment.")?;
    let auth = format!("Bearer {}", key.trim());
    let body_str = body.to_string();
    let headers = [("Authorization", auth.as_str()), ("Accept", "application/json")];
    let req = crate::http_client::HttpRequest {
        method: "POST",
        url: &url,
        headers: &headers,
        body: Some(body_str.as_bytes()),
        content_type: Some("application/json"),
        timeout_secs: 60,
        connect_timeout_secs: 8,
        max_bytes: 2 * 1024 * 1024,
        allow_http: false,
        proxy: None,
    };
    let resp = crate::http_client::send(&req)?;
    if resp.status >= 400 {
        let snippet = String::from_utf8_lossy(&resp.body);
        return Err(format!(
            "Leonardo.ai HTTP {}: {}",
            resp.status,
            snippet.chars().take(320).collect::<String>()
        ));
    }
    let parsed: Value = serde_json::from_slice(&resp.body).unwrap_or_else(|_| json!({}));
    Ok(json!({
        "ok": true,
        "provider": "leonardo_rest_api",
        "response": parsed,
    }))
}

#[cfg(test)]
#[test]
fn veo_and_leonardo_requests_are_validated_and_byok_safe() {
    let (model, url, body) = veo_request(&json!({
        "prompt": "Aerial drone shot over snowy mountains",
        "model": "veo-3.1-fast-generate-001",
        "aspect_ratio": "9:16",
        "duration": 8,
        "api_key": "ignored"
    }))
    .unwrap();
    assert_eq!(model, "veo-3.1-fast-generate-001");
    assert_eq!(
        url,
        "https://generativelanguage.googleapis.com/v1beta/models/veo-3.1-fast-generate-001:predictLongRunning"
    );
    assert_eq!(body["parameters"]["aspectRatio"], "9:16");
    assert_eq!(body["parameters"]["durationSeconds"], 8);
    assert!(body.get("api_key").is_none());

    let (default_model, _, _) = veo_request(&json!({ "prompt": "Sunset timelapse" })).unwrap();
    assert_eq!(default_model, "veo-3.1-generate-001");
    assert!(veo_request(&json!({ "prompt": "x", "model": "../evil" })).is_err());
    assert!(veo_request(&json!({ "prompt": "" })).is_err());

    let flow = google_flow_handoff(&json!({ "prompt": "Cinema scene" }));
    assert_eq!(flow["flow_url"], GOOGLE_FLOW_URL);
    assert_eq!(flow["opened_in_browser"], false);

    let (leo_url, leo_body) = leonardo_request(&json!({
        "prompt": "Product hero photo on marble",
        "width": 1024,
        "height": 1024,
        "num_images": 2,
        "model": "6bef9f1b-29cb-40c7-b9df-32b51c1f67d3",
        "api_key": "ignored"
    }))
    .unwrap();
    assert_eq!(leo_url, "https://cloud.leonardo.ai/api/rest/v1/generations");
    assert_eq!(leo_body["num_images"], 2);
    assert!(leo_body.get("api_key").is_none());

    let (motion_url, motion_body) = leonardo_request(&json!({
        "mode": "motion",
        "image_id": "img_123-abc"
    }))
    .unwrap();
    assert_eq!(
        motion_url,
        "https://cloud.leonardo.ai/api/rest/v1/generations-motion-svd"
    );
    assert_eq!(motion_body["imageId"], "img_123-abc");
    assert!(leonardo_request(&json!({ "mode": "motion", "image_id": "../bad" })).is_err());
    assert!(leonardo_request(&json!({})).is_err());
}

pub(super) fn handle_media_studio(args: &Value) -> Value {
    let Some(action) = args.get("action").and_then(Value::as_str) else {
        return err_text("Missing `action`".into());
    };
    if matches!(action, "elevenlabs_tts" | "elevenlabs_sfx") {
        return match eleven_audio(action, args) {
            Ok(path) => ok_text(path),
            Err(error) => err_text(error),
        };
    }
    if action == "veo_generate" {
        return match veo_generate(args) {
            Ok(val) => ok_text(val.to_string()),
            Err(error) => err_text(error),
        };
    }
    if action == "google_flow" {
        return ok_text(google_flow_handoff(args).to_string());
    }
    if action == "leonardo_generate" {
        return match leonardo_generate(args) {
            Ok(val) => ok_text(val.to_string()),
            Err(error) => err_text(error),
        };
    }
    let scripts_dir = if let Ok(custom) = std::env::var("COCKPIT_MEDIA_STUDIO_DIR")
        && !custom.trim().is_empty()
    {
        std::path::PathBuf::from(custom).join("scripts")
    } else if let Some(repo_root) = bridges::detect_cockpit_repo_root() {
        repo_root.join("media-studio").join("scripts")
    } else if let Some(bundled) = std::env::current_exe().ok().and_then(|exe| {
        let dir = exe.parent()?;
        let direct = dir.join("media-studio").join("scripts");
        if direct.is_dir() {
            return Some(direct);
        }
        let mac_res = dir.parent()?.join("Resources").join("media-studio").join("scripts");
        mac_res.is_dir().then_some(mac_res)
    }) {
        bundled
    } else {
        return err_text("Cannot locate Cockpit repo root for `media-studio/scripts` (or set `COCKPIT_MEDIA_STUDIO_DIR` / `COCKPIT_REPO_DIR`).".into());
    };
    if !scripts_dir.is_dir() {
        return err_text(format!("`{}` not found.", scripts_dir.display()));
    }

    let mut py_args: Vec<String> = vec!["run".into(), "python".into()];
    let push_opt = |vec: &mut Vec<String>, flag: &str, key: &str| {
        if let Some(v) = args.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
            vec.push(flag.into());
            vec.push(v.to_string());
        }
    };
    let push_num = |vec: &mut Vec<String>, flag: &str, key: &str| {
        if let Some(v) = args.get(key).and_then(Value::as_f64) {
            vec.push(flag.into());
            vec.push(v.to_string());
        }
    };

    match action {
        "env_check" => {
            py_args.push("media_studio.py".into());
            py_args.push("--check-env".into());
        }
        "list_options" => {
            py_args.push("media_studio.py".into());
            py_args.push("--list-options".into());
        }
        "probe" => {
            let Some(inp) = args.get("input").and_then(Value::as_str) else {
                return err_text("Missing `input` for action=probe".into());
            };
            py_args.push("media_studio.py".into());
            py_args.push("--probe".into());
            py_args.push(inp.into());
        }
        "generate_visuals" => {
            let Some(ep) = args.get("episode").and_then(Value::as_str) else {
                return err_text("Missing `episode` for action=generate_visuals".into());
            };
            py_args.push("generate_visuals.py".into());
            py_args.push("--episode".into());
            py_args.push(ep.into());
            push_opt(&mut py_args, "--engine", "visual_engine");
            push_opt(&mut py_args, "--preset", "preset");
            push_opt(&mut py_args, "--lang", "lang");
            push_opt(&mut py_args, "--tts", "tts");
            push_opt(&mut py_args, "--voice", "voice");
        }
        "transcribe_ass" => {
            py_args.push("transcribe_to_ass.py".into());
            push_opt(&mut py_args, "--episode", "episode");
            push_opt(&mut py_args, "--audio", "input");
            push_opt(&mut py_args, "--lang", "lang");
            push_opt(&mut py_args, "--backend", "subtitle_backend");
            push_opt(&mut py_args, "--style", "subtitle_style");
            push_opt(&mut py_args, "--preset", "preset");
            push_opt(&mut py_args, "--output", "output");
        }
        "render" => {
            let Some(ep) = args.get("episode").and_then(Value::as_str) else {
                return err_text("Missing `episode` for action=render".into());
            };
            py_args.push("render_short.py".into());
            py_args.push("--episode".into());
            py_args.push(ep.into());
            push_opt(&mut py_args, "--lang", "lang");
            push_opt(&mut py_args, "--preset", "preset");
            push_opt(&mut py_args, "--transition", "transition");
            push_opt(&mut py_args, "--audio-mode", "audio_mode");
            push_opt(&mut py_args, "--subtitles", "subtitles");
            push_opt(&mut py_args, "--quality", "quality");
            push_opt(&mut py_args, "--output", "output");
        }
        "quick_edit" => {
            let Some(q) = args.get("quick").and_then(Value::as_str) else {
                return err_text("Missing `quick` operation for action=quick_edit".into());
            };
            py_args.push("render_short.py".into());
            py_args.push("--quick".into());
            py_args.push(q.into());
            push_opt(&mut py_args, "--input", "input");
            push_opt(&mut py_args, "--output", "output");
            push_opt(&mut py_args, "--preset", "preset");
            push_opt(&mut py_args, "--subtitles", "subtitles");
            push_opt(&mut py_args, "--quality", "quality");
            push_num(&mut py_args, "--start", "start");
            push_num(&mut py_args, "--end", "end");
            push_num(&mut py_args, "--factor", "factor");
            if let Some(arr) = args.get("inputs").and_then(Value::as_array) {
                let items: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect();
                if !items.is_empty() {
                    py_args.push("--inputs".into());
                    py_args.extend(items);
                }
            }
        }
        "silence_cut" => {
            let Some(inp) = args.get("input").and_then(Value::as_str) else {
                return err_text("Missing `input` for action=silence_cut".into());
            };
            py_args.push("dialogue_editor.py".into());
            py_args.push("silence_cut".into());
            py_args.push("--input".into());
            py_args.push(inp.into());
            push_opt(&mut py_args, "--output", "output");
            push_opt(&mut py_args, "--export", "export");
            push_num(&mut py_args, "--margin", "margin");
        }
        "dialogue_cut" => {
            py_args.push("dialogue_editor.py".into());
            py_args.push("dialogue_cut".into());
            push_opt(&mut py_args, "--input", "input");
            push_opt(&mut py_args, "--edl", "edl");
            push_opt(&mut py_args, "--output", "output");
            push_opt(&mut py_args, "--lang", "lang");
            push_opt(&mut py_args, "--backend", "subtitle_backend");
            push_num(&mut py_args, "--max-silence", "max_silence");
            if args.get("plan_only").and_then(Value::as_bool).unwrap_or(false) {
                py_args.push("--plan-only".into());
            }
        }
        "preview_cut" => {
            py_args.push("dialogue_editor.py".into());
            py_args.push("preview_cut".into());
            push_opt(&mut py_args, "--edl", "edl");
            push_opt(&mut py_args, "--input", "input");
            push_opt(&mut py_args, "--output", "output");
            push_num(&mut py_args, "--at", "start");
            if let Some(idx) = args.get("cut_index").and_then(Value::as_u64) {
                py_args.push("--cut-index".into());
                py_args.push(idx.to_string());
            }
        }
        "record_screen" => {
            py_args.push("dialogue_editor.py".into());
            py_args.push("record_screen".into());
            push_opt(&mut py_args, "--output", "output");
            push_opt(&mut py_args, "--window-title", "window_title");
            push_opt(&mut py_args, "--region", "region");
            push_num(&mut py_args, "--duration", "duration");
            if let Some(fps) = args.get("fps").and_then(Value::as_u64) {
                py_args.push("--fps".into());
                py_args.push(fps.to_string());
            }
        }
        other => return err_text(format!("Unknown cockpit_media_studio action: `{other}`")),
    }

    let mut cmd = std::process::Command::new(resolve_uv_binary());
    cmd.args(&py_args)
        .current_dir(&scripts_dir)
        .env_remove("ELEVENLABS_API_KEY")
        .env_remove("LEONARDO_API_KEY");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            ok_text(if stdout.is_empty() { "OK".into() } else { stdout })
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            err_text(format!(
                "cockpit_media_studio({action}) failed ({}): {}",
                out.status,
                if stderr.is_empty() { stdout } else { stderr }
            ))
        }
        Err(e) => err_text(format!("Failed to launch uv for cockpit_media_studio: {e}")),
    }
}


pub(super) fn handle_video_keyframes(args: &Value) -> Value {
    let Some(video_path) = args
        .get("video_path")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    else {
        return err_text("Missing `video_path` for `cockpit_video_keyframes`.".into());
    };
    let out_dir = args
        .get("out_dir")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(std::path::PathBuf::from);
    let threshold = args
        .get("scene_threshold")
        .and_then(Value::as_f64)
        .unwrap_or(0.30) as f32;
    let max_frames = args.get("max_frames").and_then(Value::as_u64).unwrap_or(12) as usize;
    let max_width = args.get("max_width").and_then(Value::as_u64).unwrap_or(640) as u32;
    match crate::video_frames::extract_keyframes(
        std::path::Path::new(video_path),
        out_dir.as_deref(),
        threshold,
        max_frames,
        max_width,
    ) {
        Ok(report) => {
            let rows: Vec<Vec<String>> = report
                .frames
                .iter()
                .map(|f| {
                    vec![
                        f.index.to_string(),
                        f.timestamp_fmt.clone(),
                        f.image_path.clone(),
                        f.transcript_excerpt.clone().unwrap_or_default(),
                    ]
                })
                .collect();
            let table = crate::toon::encode_table(
                "video_keyframes",
                &["idx", "ts", "image_path", "transcript"],
                &rows,
            );
            ok_text(format!(
                "# Video Keyframes `{}` ({}s, {}, {}, {} frames)\n{table}",
                report.video_path,
                report.duration_secs,
                report.resolution,
                report.method,
                report.frames.len()
            ))
        }
        Err(e) => err_text(e),
    }
}

pub(super) fn handle_video_edit(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("load");
    match action {
        "annotate_frame" => {
            let Some(inp) = args.get("input_image").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `input_image` for `annotate_frame`.".into());
            };
            let Some(out) = args.get("output_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `output_path` for `annotate_frame`.".into());
            };
            let anns: Vec<crate::video_edit::FrameAnnotation> = args
                .get("annotations")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            if anns.is_empty() {
                return err_text("Missing non-empty `annotations` array.".into());
            }
            match crate::video_edit::annotate_frame(std::path::Path::new(inp), std::path::Path::new(out), &anns) {
                Ok(msg) => ok_text(msg),
                Err(e) => err_text(e),
            }
        }
        "create" => {
            let Some(cl_path) = args.get("cut_list_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `cut_list_path`.".into());
            };
            let Some(src) = args.get("source_video").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `source_video`.".into());
            };
            let list = crate::video_edit::VideoCutList {
                source_video: src.to_string(),
                resolution: args
                    .get("resolution")
                    .and_then(Value::as_str)
                    .unwrap_or("1080x1920")
                    .to_string(),
                fps: args.get("fps").and_then(Value::as_u64).unwrap_or(30) as u32,
                segments: Vec::new(),
            };
            match crate::video_edit::save_cut_list(std::path::Path::new(cl_path), &list) {
                Ok(()) => ok_text(format!("Created cut-list `{cl_path}` for `{src}`.")),
                Err(e) => err_text(e),
            }
        }
        "load" => {
            let Some(cl_path) = args.get("cut_list_path").and_then(Value::as_str) else {
                return err_text("Missing `cut_list_path`.".into());
            };
            match crate::video_edit::load_cut_list(std::path::Path::new(cl_path)) {
                Ok(list) => ok_text(serde_json::to_string_pretty(&list).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "add_cut" => {
            let Some(cl_path) = args.get("cut_list_path").and_then(Value::as_str) else {
                return err_text("Missing `cut_list_path`.".into());
            };
            let Ok(mut list) = crate::video_edit::load_cut_list(std::path::Path::new(cl_path)) else {
                return err_text(format!("Cannot load cut-list `{cl_path}`; run action='create' first."));
            };
            let Some(seg_val) = args.get("segment") else {
                return err_text("Missing `segment` object.".into());
            };
            let Ok(seg) = serde_json::from_value::<crate::video_edit::CutSegment>(seg_val.clone()) else {
                return err_text("Invalid `segment` JSON (requires id, start_secs, end_secs).".into());
            };
            let seg_id = seg.id.clone();
            if let Some(existing) = list.segments.iter_mut().find(|s| s.id == seg_id) {
                *existing = seg;
            } else {
                list.segments.push(seg);
            }
            match crate::video_edit::save_cut_list(std::path::Path::new(cl_path), &list) {
                Ok(()) => ok_text(format!("Saved segment `{seg_id}` ({} total segments).", list.segments.len())),
                Err(e) => err_text(e),
            }
        }
        "remove_cut" => {
            let Some(cl_path) = args.get("cut_list_path").and_then(Value::as_str) else {
                return err_text("Missing `cut_list_path`.".into());
            };
            let Some(seg_id) = args.get("segment_id").and_then(Value::as_str) else {
                return err_text("Missing `segment_id`.".into());
            };
            let Ok(mut list) = crate::video_edit::load_cut_list(std::path::Path::new(cl_path)) else {
                return err_text(format!("Cannot load cut-list `{cl_path}`."));
            };
            let before = list.segments.len();
            list.segments.retain(|s| s.id != seg_id);
            match crate::video_edit::save_cut_list(std::path::Path::new(cl_path), &list) {
                Ok(()) => ok_text(format!("Removed `{seg_id}` ({before} -> {} segments).", list.segments.len())),
                Err(e) => err_text(e),
            }
        }
        "render" => {
            let Some(cl_path) = args.get("cut_list_path").and_then(Value::as_str) else {
                return err_text("Missing `cut_list_path`.".into());
            };
            let Some(out) = args.get("output_path").and_then(Value::as_str) else {
                return err_text("Missing `output_path`.".into());
            };
            let Ok(list) = crate::video_edit::load_cut_list(std::path::Path::new(cl_path)) else {
                return err_text(format!("Cannot load cut-list `{cl_path}`."));
            };
            let _sleep_guard = crate::watchdog::SleepGuard::acquire("Cockpit ffmpeg render");
            match crate::video_edit::render_cut_list(&list, std::path::Path::new(out)) {
                Ok(msg) => ok_text(msg),
                Err(e) => err_text(e),
            }
        }
        other => err_text(format!("Unknown action `{other}` for `cockpit_video_edit`.")),
    }
}

