//! KTV / AKS Video Keyframe Extractor (#57): Chain-of-Frames compression (10x–50x fewer tokens).
//!
//! Uses `ffprobe` + `ffmpeg` scene-change detection (`select='gt(scene,T)'`) with uniform
//! interval fallback to extract only visually distinct keyframes + exact timestamps, optionally
//! aligned with a sidecar `.srt`, `.vtt`, or `.ass` transcript.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoKeyframe {
    pub index: usize,
    pub timestamp_secs: f64,
    pub timestamp_fmt: String,
    pub image_path: String,
    pub size_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transcript_excerpt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoKeyframeReport {
    pub video_path: String,
    pub output_dir: String,
    pub duration_secs: f64,
    pub resolution: String,
    pub method: String,
    pub frames: Vec<VideoKeyframe>,
}

#[derive(Debug, Clone)]
pub struct SubtitleCue {
    pub start_secs: f64,
    pub end_secs: f64,
    pub text: String,
}

fn hidden_command(bin: &str) -> Command {
    let resolved = match bin {
        "ffmpeg" => crate::bridges::find_ffmpeg_exe(),
        "ffprobe" => crate::bridges::find_ffprobe_exe(),
        _ => None,
    };
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cmd = match resolved {
        Some(path) => Command::new(path),
        None => Command::new(bin),
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn format_timestamp(secs: f64) -> String {
    let total = secs.max(0.0);
    let mins = (total / 60.0).floor() as u64;
    let rem = total - (mins as f64 * 60.0);
    format!("{mins:02}:{rem:05.2}")
}

fn parse_hms_timestamp(raw: &str) -> Option<f64> {
    let clean = raw.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    match parts.as_slice() {
        [h, m, s] => {
            let hh: f64 = h.parse().ok()?;
            let mm: f64 = m.parse().ok()?;
            let ss: f64 = s.parse().ok()?;
            Some(hh * 3600.0 + mm * 60.0 + ss)
        }
        [m, s] => {
            let mm: f64 = m.parse().ok()?;
            let ss: f64 = s.parse().ok()?;
            Some(mm * 60.0 + ss)
        }
        _ => None,
    }
}

/// Parses `.srt` or `.vtt` subtitle cues so keyframes can be aligned with spoken narration.
pub fn parse_subtitles(raw: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let lines: Vec<&str> = raw.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if let Some((left, right)) = line.split_once("-->") {
            let start = parse_hms_timestamp(left);
            let end_token = right.split_whitespace().next().unwrap_or(right);
            let end = parse_hms_timestamp(end_token);
            i += 1;
            let mut text_parts = Vec::new();
            while i < lines.len() && !lines[i].trim().is_empty() {
                let cleaned = lines[i].trim();
                if !cleaned.is_empty() {
                    text_parts.push(cleaned);
                }
                i += 1;
            }
            if let (Some(start_secs), Some(end_secs)) = (start, end)
                && !text_parts.is_empty()
            {
                cues.push(SubtitleCue {
                    start_secs,
                    end_secs,
                    text: text_parts.join(" "),
                });
            }
        } else if let Some(rest) = line.strip_prefix("Dialogue:") {
            // Basic ASS line: Layer,Start,End,Style,Name,MarginL,MarginR,MarginV,Effect,Text
            let fields: Vec<&str> = rest.splitn(10, ',').collect();
            if fields.len() == 10
                && let (Some(start_secs), Some(end_secs)) =
                    (parse_hms_timestamp(fields[1]), parse_hms_timestamp(fields[2]))
            {
                let text = strip_ass_tags(fields[9]);
                if !text.is_empty() {
                    cues.push(SubtitleCue {
                        start_secs,
                        end_secs,
                        text,
                    });
                }
            }
            i += 1;
        } else {
            i += 1;
        }
    }
    cues
}

fn strip_ass_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_brace = false;
    for ch in s.chars() {
        match ch {
            '{' => in_brace = true,
            '}' => in_brace = false,
            _ if !in_brace => out.push(ch),
            _ => {}
        }
    }
    out.replace("\\N", " ").trim().to_string()
}

fn find_sidecar_subtitles(video_path: &Path) -> Vec<SubtitleCue> {
    let Some(stem) = video_path.file_stem() else {
        return Vec::new();
    };
    let Some(parent) = video_path.parent() else {
        return Vec::new();
    };
    for ext in ["srt", "vtt", "ass"] {
        let mut candidate = PathBuf::from(parent);
        candidate.push(format!("{}.{ext}", stem.to_string_lossy()));
        if let Ok(raw) = std::fs::read_to_string(&candidate) {
            let cues = parse_subtitles(&raw);
            if !cues.is_empty() {
                return cues;
            }
        }
    }
    Vec::new()
}

fn transcript_at(cues: &[SubtitleCue], ts: f64) -> Option<String> {
    let window_start = (ts - 1.5).max(0.0);
    let window_end = ts + 2.5;
    let joined: Vec<&str> = cues
        .iter()
        .filter(|c| c.end_secs >= window_start && c.start_secs <= window_end)
        .map(|c| c.text.as_str())
        .collect();
    if joined.is_empty() {
        None
    } else {
        let s = joined.join(" ");
        Some(s.chars().take(180).collect())
    }
}

fn probe_video(video_path: &Path) -> Result<(f64, String), String> {
    let out = hidden_command("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height:format=duration",
            "-of",
            "json",
        ])
        .arg(video_path)
        .output()
        .map_err(|e| {
            format!(
                "ffprobe no disponible ({e}). Instala FFmpeg con `{}` y reinicia la sesión.",
                crate::bridges::ffmpeg_install_hint()
            )
        })?;
    if !out.status.success() {
        return Err(format!(
            "ffprobe falló: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let val: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Error parseando salida de ffprobe: {e}"))?;
    let duration = val["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| val["format"]["duration"].as_f64())
        .unwrap_or(0.0);
    let w = val["streams"][0]["width"].as_u64().unwrap_or(0);
    let h = val["streams"][0]["height"].as_u64().unwrap_or(0);
    let res = if w > 0 && h > 0 {
        format!("{w}x{h}")
    } else {
        "unknown".into()
    };
    Ok((duration, res))
}

fn parse_showinfo_pts(stderr: &str) -> Vec<f64> {
    let mut pts = Vec::new();
    for line in stderr.lines() {
        if let Some(idx) = line.find("pts_time:") {
            let tail = &line[idx + "pts_time:".len()..];
            let token = tail.split_whitespace().next().unwrap_or("");
            if let Ok(sec) = token.parse::<f64>() {
                pts.push(sec);
            }
        }
    }
    pts
}

/// Extracts scene-change keyframes (falling back to uniform interval if scene detection yields <2 frames).
pub fn extract_keyframes(
    video_path: &Path,
    out_dir: Option<&Path>,
    scene_threshold: f32,
    max_frames: usize,
    max_width: u32,
) -> Result<VideoKeyframeReport, String> {
    if !video_path.is_file() {
        return Err(format!("Video no encontrado: `{}`", video_path.display()));
    }
    let (duration_secs, resolution) = probe_video(video_path)?;
    let threshold = scene_threshold.clamp(0.05, 0.85);
    let cap = max_frames.clamp(1, 32);
    let width = max_width.clamp(240, 1280);

    let target_dir = match out_dir {
        Some(d) => d.to_path_buf(),
        None => {
            let stem = video_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("video");
            std::env::temp_dir()
                .join("cockpit_keyframes")
                .join(format!("{stem}_{}", chrono::Utc::now().timestamp()))
        }
    };
    std::fs::create_dir_all(&target_dir)
        .map_err(|e| format!("No se pudo crear carpeta de keyframes: {e}"))?;

    let pattern = target_dir.join("kf_%03d.jpg");
    let vf_scene = format!(
        "select='eq(n\\,0)+gt(scene\\,{threshold:.2})',showinfo,scale='min({width},iw)':-2"
    );
    let run_scene = hidden_command("ffmpeg")
        .args(["-hide_banner", "-y", "-i"])
        .arg(video_path)
        .args([
            "-vf",
            &vf_scene,
            "-vsync",
            "vfr",
            "-frames:v",
            &cap.to_string(),
            "-q:v",
            "5",
        ])
        .arg(&pattern)
        .output()
        .map_err(|e| {
            format!(
                "ffmpeg no disponible ({e}). Instala FFmpeg con `{}`.",
                crate::bridges::ffmpeg_install_hint()
            )
        })?;

    let mut method = format!("scene_detect(gt={threshold:.2})");
    let mut pts = parse_showinfo_pts(&String::from_utf8_lossy(&run_scene.stderr));
    let mut files = collect_frame_files(&target_dir);

    // Fallback to uniform sampling if scene-detect yielded fewer than 2 keyframes on a >3s video.
    if files.len() < 2 && duration_secs > 3.0 {
        for f in &files {
            let _ = std::fs::remove_file(f);
        }
        let interval = (duration_secs / (cap.min(10) as f64)).max(1.0);
        let vf_uniform = format!(
            "fps=1/{interval:.2},showinfo,scale='min({width},iw)':-2"
        );
        let run_uni = hidden_command("ffmpeg")
            .args(["-hide_banner", "-y", "-i"])
            .arg(video_path)
            .args([
                "-vf",
                &vf_uniform,
                "-frames:v",
                &cap.to_string(),
                "-q:v",
                "5",
            ])
            .arg(&pattern)
            .output()
            .map_err(|e| format!("ffmpeg fallback falló: {e}"))?;
        method = format!("uniform_fallback(every={interval:.1}s)");
        pts = parse_showinfo_pts(&String::from_utf8_lossy(&run_uni.stderr));
        files = collect_frame_files(&target_dir);
    }

    if files.is_empty() {
        return Err(format!(
            "ffmpeg no extrajo ningún frame. Stderr: {}",
            String::from_utf8_lossy(&run_scene.stderr)
                .lines()
                .rev()
                .take(4)
                .collect::<Vec<_>>()
                .join(" | ")
        ));
    }

    let cues = find_sidecar_subtitles(video_path);
    let mut frames = Vec::with_capacity(files.len());
    for (idx, path) in files.into_iter().enumerate() {
        let ts = pts.get(idx).copied().unwrap_or_else(|| {
            if duration_secs > 0.0 && cap > 1 {
                (idx as f64) * (duration_secs / (cap as f64))
            } else {
                0.0
            }
        });
        let size_bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
        frames.push(VideoKeyframe {
            index: idx + 1,
            timestamp_secs: (ts * 100.0).round() / 100.0,
            timestamp_fmt: format_timestamp(ts),
            image_path: path.to_string_lossy().into_owned(),
            size_bytes,
            transcript_excerpt: transcript_at(&cues, ts),
        });
    }

    Ok(VideoKeyframeReport {
        video_path: video_path.to_string_lossy().into_owned(),
        output_dir: target_dir.to_string_lossy().into_owned(),
        duration_secs: (duration_secs * 100.0).round() / 100.0,
        resolution,
        method,
        frames,
    })
}

fn collect_frame_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("jpg"))
        })
        .collect();
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_srt_and_ass_subtitles_and_formats_timestamps() {
        let srt = "1\n00:00:01,500 --> 00:00:04,200\nSi cayeras a la Fosa\n\n2\n00:00:05,000 --> 00:00:08,000\nde las Marianas\n";
        let cues = parse_subtitles(srt);
        assert_eq!(cues.len(), 2);
        assert!((cues[0].start_secs - 1.5).abs() < 0.01);
        assert_eq!(
            transcript_at(&cues, 2.0).as_deref(),
            Some("Si cayeras a la Fosa")
        );

        let ass = "Dialogue: 0,0:00:10.00,0:00:12.50,Default,,0,0,0,,{\\b1}Hola\\Nmundo";
        let ass_cues = parse_subtitles(ass);
        assert_eq!(ass_cues.len(), 1);
        assert_eq!(ass_cues[0].text, "Hola mundo");

        assert_eq!(format_timestamp(65.42), "01:05.42");
    }

    #[test]
    fn parses_showinfo_pts_from_ffmpeg_stderr() {
        let stderr = "[Parsed_showinfo_1] n:   0 pts: 0 pts_time:0.04 pos: 123\n[Parsed_showinfo_1] n:   1 pts: 120 pts_time:4.125 pos: 456\n";
        let pts = parse_showinfo_pts(stderr);
        assert_eq!(pts, vec![0.04, 4.125]);
    }
}
