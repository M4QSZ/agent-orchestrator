//! Cross-platform streaming video frame decoder for animated desktop wallpapers.
//! Uses `ffprobe` + `ffmpeg` (Windows, macOS, Linux) with hidden process flags on Windows
//! and constant ~4 MB RAM footprint regardless of video duration.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use gpui::RenderImage;

const MAX_VIDEO_W: u32 = 1280;
const MAX_VIDEO_H: u32 = 720;
const FALLBACK_W: u32 = 960;
const FALLBACK_H: u32 = 540;
const VIDEO_FPS: u32 = 24;

#[derive(Default)]
pub(crate) struct VideoFrameSlot {
    pub(crate) current: Option<Arc<RenderImage>>,
    pub(crate) pending_drops: Vec<Arc<RenderImage>>,
    pub(crate) error: Option<String>,
}

pub(crate) struct ActiveVideoStream {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl ActiveVideoStream {
    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut child) = guard.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ActiveVideoStream {
    fn drop(&mut self) {
        self.stop();
    }
}

fn hidden_command(bin: &Path) -> Command {
    let mut cmd = Command::new(bin);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Computes even `(width, height)` fitting within `(max_w, max_h)` while preserving aspect ratio.
pub(crate) fn fit_even_dimensions(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (FALLBACK_W, FALLBACK_H);
    }
    let scale = (max_w as f64 / w as f64)
        .min(max_h as f64 / h as f64)
        .min(1.0);
    let tw = ((w as f64 * scale).round() as u32).max(2) & !1;
    let th = ((h as f64 * scale).round() as u32).max(2) & !1;
    (tw.max(2), th.max(2))
}

fn probe_video_dimensions(path: &Path) -> Option<(u32, u32)> {
    let ffprobe = orchestrator_runtime::bridges::find_ffprobe_exe()?;
    let out = hidden_command(&ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=s=x:p=0",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next()?.trim();
    let (w_str, h_str) = line.split_once('x')?;
    let w: u32 = w_str.trim().parse().ok()?;
    let h: u32 = h_str.trim().parse().ok()?;
    (w > 0 && h > 0).then_some((w, h))
}

/// Spawns a looping background `ffmpeg` decoder streaming raw BGRA frames into `slot`.
pub(crate) fn spawn_video_stream(
    path: PathBuf,
    slot: Arc<Mutex<VideoFrameSlot>>,
    notify: flume::Sender<()>,
) -> ActiveVideoStream {
    let stop = Arc::new(AtomicBool::new(false));
    let child_holder: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

    let stop_bg = stop.clone();
    let child_bg = child_holder.clone();

    std::thread::Builder::new()
        .name("cockpit-wp-video".into())
        .spawn(move || {
            let Some(ffmpeg) = orchestrator_runtime::bridges::find_ffmpeg_exe() else {
                if let Ok(mut st) = slot.lock() {
                    st.error = Some(orchestrator_runtime::bridges::ffmpeg_install_hint().to_string());
                }
                let _ = notify.try_send(());
                return;
            };

            let (tw, th, vf) = if let Some((iw, ih)) = probe_video_dimensions(&path) {
                let (tw, th) = fit_even_dimensions(iw, ih, MAX_VIDEO_W, MAX_VIDEO_H);
                (tw, th, format!("scale={tw}:{th},fps={VIDEO_FPS}"))
            } else {
                (
                    FALLBACK_W,
                    FALLBACK_H,
                    format!(
                        "scale={FALLBACK_W}:{FALLBACK_H}:force_original_aspect_ratio=increase,crop={FALLBACK_W}:{FALLBACK_H},fps={VIDEO_FPS}"
                    ),
                )
            };

            let mut cmd = hidden_command(&ffmpeg);
            cmd.args(["-nostdin", "-loglevel", "error", "-re", "-stream_loop", "-1", "-i"])
                .arg(&path)
                .args([
                    "-an",
                    "-sn",
                    "-dn",
                    "-vf",
                    &vf,
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "bgra",
                    "pipe:1",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(err) => {
                    if let Ok(mut st) = slot.lock() {
                        st.error = Some(format!("ffmpeg failed: {err}"));
                    }
                    let _ = notify.try_send(());
                    return;
                }
            };

            let Some(mut stdout) = child.stdout.take() else {
                let _ = child.kill();
                let _ = child.wait();
                return;
            };

            if stop_bg.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            if let Ok(mut guard) = child_bg.lock() {
                *guard = Some(child);
            }

            let frame_bytes = (tw as usize) * (th as usize) * 4;
            while !stop_bg.load(Ordering::SeqCst) {
                let mut buf = vec![0u8; frame_bytes];
                if stdout.read_exact(&mut buf).is_err() {
                    break;
                }
                if stop_bg.load(Ordering::SeqCst) {
                    break;
                }
                let Some(rgba) = image::RgbaImage::from_raw(tw, th, buf) else {
                    break;
                };
                let frame = Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]));
                if let Ok(mut st) = slot.lock() {
                    st.error = None;
                    if let Some(old) = st.current.replace(frame) {
                        st.pending_drops.push(old);
                        if st.pending_drops.len() > 8 {
                            st.pending_drops.remove(0);
                        }
                    }
                }
                let _ = notify.try_send(());
            }

            if let Ok(mut guard) = child_bg.lock()
                && let Some(mut c) = guard.take()
            {
                let _ = c.kill();
                let _ = c.wait();
            }
        })
        .ok();

    ActiveVideoStream {
        stop,
        child: child_holder,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_even_dimensions_preserves_aspect_and_even_bounds() {
        assert_eq!(fit_even_dimensions(1920, 1080, 1280, 720), (1280, 720));
        assert_eq!(fit_even_dimensions(1080, 1920, 1280, 720), (404, 720));
        assert_eq!(fit_even_dimensions(641, 361, 1280, 720), (640, 360));
        assert_eq!(fit_even_dimensions(0, 100, 1280, 720), (FALLBACK_W, FALLBACK_H));
    }
}
