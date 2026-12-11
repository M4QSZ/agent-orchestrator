//! Scarlet-inspired Non-Destructive Video Cut-List (`cut_list.json`) & Visual Frame Annotation.
//!
//! Works identically on Windows and Linux (0 GPU required):
//! 1. Manages non-destructive JSON cut-lists (trim, reorder, speed, mute, captions) and renders
//!    them deterministically via a single `ffmpeg -filter_complex` pass without altering source media.
//! 2. Draws high-contrast visual annotations (boxes, circles, arrows) onto any JPEG/PNG frame
//!    (video keyframes, Blender renders, Roblox screenshots, UI bugs) in pure Rust (`image`).

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::workspace_state::atomic_write_bytes;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutSegment {
    pub id: String,
    pub start_secs: f64,
    pub end_secs: f64,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default)]
    pub mute: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn default_speed() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoCutList {
    pub source_video: String,
    #[serde(default = "default_resolution")]
    pub resolution: String,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default)]
    pub segments: Vec<CutSegment>,
}

fn default_resolution() -> String {
    "1080x1920".to_string()
}

fn default_fps() -> u32 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameAnnotation {
    /// `"box"`, `"circle"`, or `"arrow"`.
    pub kind: String,
    pub x: i32,
    pub y: i32,
    /// Width for box, radius for circle, target x2 for arrow.
    #[serde(default)]
    pub x2_or_w: i32,
    /// Height for box, unused for circle, target y2 for arrow.
    #[serde(default)]
    pub y2_or_h: i32,
    /// `"red"` (default), `"green"`, `"yellow"`, `"cyan"`, `"white"`.
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "default_thickness")]
    pub thickness: i32,
}

fn default_color() -> String {
    "red".to_string()
}

fn default_thickness() -> i32 {
    4
}

pub fn load_cut_list(path: &Path) -> Result<VideoCutList, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("Cannot read cut-list `{}`: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("Invalid cut-list JSON: {e}"))
}

pub fn save_cut_list(path: &Path, list: &VideoCutList) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(list)
        .map_err(|e| format!("Failed serializing cut-list: {e}"))?;
    atomic_write_bytes(path, &bytes)
}

/// Builds a deterministic non-destructive `ffmpeg -filter_complex` string for all segments.
pub fn build_ffmpeg_filter_complex(list: &VideoCutList) -> Result<String, String> {
    if list.segments.is_empty() {
        return Err("Cut-list has no segments to render.".into());
    }
    let (w, h) = list
        .resolution
        .split_once('x')
        .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)))
        .unwrap_or((1080, 1920));
    let mut parts = Vec::new();
    let mut concat_inputs = Vec::new();
    for (i, seg) in list.segments.iter().enumerate() {
        if seg.end_secs <= seg.start_secs {
            return Err(format!(
                "Segment `{}` has invalid bounds ({}..={}).",
                seg.id, seg.start_secs, seg.end_secs
            ));
        }
        let spd = seg.speed.clamp(0.25, 4.0);
        let pts_mult = 1.0 / spd;
        parts.push(format!(
            "[0:v]trim=start={:.3}:end={:.3},setpts=({:.4})*(PTS-STARTPTS),scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,fps={}[v{i}]",
            seg.start_secs, seg.end_secs, pts_mult, list.fps.clamp(15, 60)
        ));
        let audio_filter = if seg.mute {
            format!(
                "[0:a]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS,volume=0[a{i}]",
                seg.start_secs, seg.end_secs
            )
        } else {
            let atempo = build_atempo_chain(spd);
            format!(
                "[0:a]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS,{atempo}[a{i}]",
                seg.start_secs, seg.end_secs
            )
        };
        parts.push(audio_filter);
        concat_inputs.push(format!("[v{i}][a{i}]"));
    }
    let n = list.segments.len();
    parts.push(format!(
        "{}concat=n={n}:v=1:a=1[outv][outa]",
        concat_inputs.join("")
    ));
    Ok(parts.join(";"))
}

fn build_atempo_chain(speed: f64) -> String {
    let mut rem = speed.clamp(0.25, 4.0);
    let mut chain = Vec::new();
    while rem > 2.0 {
        chain.push("atempo=2.0".to_string());
        rem /= 2.0;
    }
    while rem < 0.5 {
        chain.push("atempo=0.5".to_string());
        rem /= 0.5;
    }
    chain.push(format!("atempo={rem:.4}"));
    chain.join(",")
}

/// Renders a `VideoCutList` non-destructively into `output_path` via `ffmpeg`.
pub fn render_cut_list(list: &VideoCutList, output_path: &Path) -> Result<String, String> {
    if !Path::new(&list.source_video).is_file() {
        return Err(format!("Source video not found: `{}`", list.source_video));
    }
    let filter = build_ffmpeg_filter_complex(list)?;
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    let ffmpeg_bin = crate::bridges::find_ffmpeg_exe()
        .unwrap_or_else(|| std::path::PathBuf::from("ffmpeg"));
    let mut cmd = Command::new(ffmpeg_bin);
    cmd.args(["-hide_banner", "-y", "-i", &list.source_video])
        .args([
            "-filter_complex",
            &filter,
            "-map",
            "[outv]",
            "-map",
            "[outa]",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "20",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-movflags",
            "+faststart",
        ])
        .arg(output_path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| {
        format!(
            "ffmpeg no disponible ({e}). Instala FFmpeg con `{}`.",
            crate::bridges::ffmpeg_install_hint()
        )
    })?;
    if out.status.success() {
        Ok(format!(
            "Rendered {} segment(s) -> `{}`",
            list.segments.len(),
            output_path.display()
        ))
    } else {
        Err(format!(
            "ffmpeg render failed: {}",
            String::from_utf8_lossy(&out.stderr)
                .lines()
                .rev()
                .take(5)
                .collect::<Vec<_>>()
                .join(" | ")
        ))
    }
}

fn color_rgb(name: &str) -> image::Rgb<u8> {
    match name.trim().to_ascii_lowercase().as_str() {
        "green" => image::Rgb([40, 230, 110]),
        "yellow" => image::Rgb([255, 220, 40]),
        "cyan" => image::Rgb([40, 225, 255]),
        "white" => image::Rgb([255, 255, 255]),
        _ => image::Rgb([255, 55, 55]),
    }
}

fn put_thick_pixel(img: &mut image::RgbImage, cx: i32, cy: i32, r: i32, col: image::Rgb<u8>) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let rad = r.clamp(1, 12) / 2;
    for dy in -rad..=rad {
        for dx in -rad..=rad {
            let x = cx + dx;
            let y = cy + dy;
            if x >= 0 && y >= 0 && x < w && y < h {
                img.put_pixel(x as u32, y as u32, col);
            }
        }
    }
}

fn draw_line(
    img: &mut image::RgbImage,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    thick: i32,
    col: image::Rgb<u8>,
) {
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let x = (x0 as f64 + (x1 - x0) as f64 * t).round() as i32;
        let y = (y0 as f64 + (y1 - y0) as f64 * t).round() as i32;
        put_thick_pixel(img, x, y, thick, col);
    }
}

/// Draws visual boxes, circles, and arrows onto `input_image` and saves to `output_image`.
pub fn annotate_frame(
    input_image: &Path,
    output_image: &Path,
    annotations: &[FrameAnnotation],
) -> Result<String, String> {
    let dyn_img = image::open(input_image)
        .map_err(|e| format!("Cannot open image `{}`: {e}", input_image.display()))?;
    let mut rgb = dyn_img.to_rgb8();
    for ann in annotations {
        let col = color_rgb(&ann.color);
        let thick = ann.thickness.clamp(2, 12);
        match ann.kind.trim().to_ascii_lowercase().as_str() {
            "circle" => {
                let rad = ann.x2_or_w.max(8) as f64;
                let samples = (rad * 6.5).clamp(36.0, 720.0) as usize;
                for i in 0..samples {
                    let theta = (i as f64 / samples as f64) * std::f64::consts::TAU;
                    let px = ann.x + (rad * theta.cos()).round() as i32;
                    let py = ann.y + (rad * theta.sin()).round() as i32;
                    put_thick_pixel(&mut rgb, px, py, thick, col);
                }
            }
            "arrow" => {
                draw_line(&mut rgb, ann.x, ann.y, ann.x2_or_w, ann.y2_or_h, thick, col);
                let dx = (ann.x2_or_w - ann.x) as f64;
                let dy = (ann.y2_or_h - ann.y) as f64;
                let angle = dy.atan2(dx);
                let head_len = 18.0;
                for offset in [2.6_f64, -2.6_f64] {
                    let hx = ann.x2_or_w + (head_len * (angle + offset).cos()).round() as i32;
                    let hy = ann.y2_or_h + (head_len * (angle + offset).sin()).round() as i32;
                    draw_line(&mut rgb, ann.x2_or_w, ann.y2_or_h, hx, hy, thick, col);
                }
            }
            _ => {
                // Default: box (x, y, width, height)
                let x2 = ann.x + ann.x2_or_w.max(8);
                let y2 = ann.y + ann.y2_or_h.max(8);
                draw_line(&mut rgb, ann.x, ann.y, x2, ann.y, thick, col);
                draw_line(&mut rgb, x2, ann.y, x2, y2, thick, col);
                draw_line(&mut rgb, x2, y2, ann.x, y2, thick, col);
                draw_line(&mut rgb, ann.x, y2, ann.x, ann.y, thick, col);
            }
        }
    }
    if let Some(parent) = output_image.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    rgb.save(output_image)
        .map_err(|e| format!("Failed saving annotated image `{}`: {e}", output_image.display()))?;
    Ok(format!(
        "Annotated {} mark(s) -> `{}`",
        annotations.len(),
        output_image.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_ffmpeg_filter_complex_and_annotates_png_frame() {
        let list = VideoCutList {
            source_video: "raw.mp4".into(),
            resolution: "1080x1920".into(),
            fps: 30,
            segments: vec![
                CutSegment {
                    id: "hook".into(),
                    start_secs: 0.0,
                    end_secs: 3.5,
                    speed: 1.25,
                    mute: false,
                    caption: Some("Hook".into()),
                    note: None,
                },
                CutSegment {
                    id: "body".into(),
                    start_secs: 6.0,
                    end_secs: 12.0,
                    speed: 1.0,
                    mute: true,
                    caption: None,
                    note: None,
                },
            ],
        };
        let fc = build_ffmpeg_filter_complex(&list).expect("filter_complex");
        assert!(fc.contains("trim=start=0.000:end=3.500"));
        assert!(fc.contains("atempo=1.2500"));
        assert!(fc.contains("volume=0[a1]"));
        assert!(fc.contains("concat=n=2:v=1:a=1[outv][outa]"));

        let dir = tempfile::tempdir().expect("tempdir");
        let src = dir.path().join("frame.png");
        let dst = dir.path().join("annotated.png");
        image::RgbImage::from_pixel(120, 120, image::Rgb([10, 10, 10]))
            .save(&src)
            .unwrap();
        let msg = annotate_frame(
            &src,
            &dst,
            &[
                FrameAnnotation {
                    kind: "box".into(),
                    x: 10,
                    y: 10,
                    x2_or_w: 40,
                    y2_or_h: 30,
                    color: "red".into(),
                    thickness: 3,
                },
                FrameAnnotation {
                    kind: "circle".into(),
                    x: 80,
                    y: 80,
                    x2_or_w: 16,
                    y2_or_h: 0,
                    color: "green".into(),
                    thickness: 3,
                },
                FrameAnnotation {
                    kind: "arrow".into(),
                    x: 20,
                    y: 90,
                    x2_or_w: 65,
                    y2_or_h: 75,
                    color: "yellow".into(),
                    thickness: 3,
                },
            ],
        )
        .expect("annotate");
        assert!(msg.contains("3 mark(s)"));
        let out_img = image::open(&dst).unwrap().to_rgb8();
        assert_eq!(out_img.get_pixel(10, 10), &image::Rgb([255, 55, 55]));
    }
}
