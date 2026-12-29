//! Hilo lazy de salida de audio (`cpal`) y mezclador con soft limiter.

use std::collections::VecDeque;
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};

use super::{SoundCue, SoundPack, synthesize_pitched};

const MAX_VOICES: usize = 5;
const IDLE_SHUTDOWN: Duration = Duration::from_secs(3);
const MAX_QUEUED_CHUNKS: usize = 10;

static WORKER: LazyLock<Mutex<Option<WorkerHandle>>> = LazyLock::new(|| Mutex::new(None));

struct WorkerHandle {
    tx: flume::Sender<WorkerCmd>,
    thread: Option<JoinHandle<()>>,
}

enum WorkerCmd {
    Play {
        pack: SoundPack,
        cue: SoundCue,
        gain: f32,
        pitch_scale: f32,
    },
    Stop,
}

struct ActiveVoice {
    samples: Vec<f32>,
    pos: usize,
}

pub(super) fn stop_worker() {
    let handle = WORKER.lock().ok().and_then(|mut g| g.take());
    if let Some(mut h) = handle {
        let _ = h.tx.try_send(WorkerCmd::Stop);
        drop(h.tx);
        if let Some(t) = h.thread.take() {
            let _ = t.join();
        }
    }
}

pub(super) fn enqueue_play(pack: SoundPack, cue: SoundCue, gain: f32, pitch_scale: f32) -> bool {
    let Ok(mut guard) = WORKER.lock() else {
        return false;
    };
    if let Some(ref existing) = *guard {
        match existing.tx.try_send(WorkerCmd::Play {
            pack,
            cue,
            gain,
            pitch_scale,
        }) {
            Ok(()) => return true,
            Err(flume::TrySendError::Full(_)) => return false,
            Err(flume::TrySendError::Disconnected(_)) => {}
        }
    }
    if let Some(mut old) = guard.take()
        && let Some(t) = old.thread.take()
        && t.is_finished()
    {
        let _ = t.join();
    }
    let (tx, rx) = flume::bounded::<WorkerCmd>(MAX_QUEUED_CHUNKS);
    let _ = tx.try_send(WorkerCmd::Play {
        pack,
        cue,
        gain,
        pitch_scale,
    });
    let spawned = std::thread::Builder::new()
        .name("cockpit-ui-sfx".into())
        .spawn(move || run_audio_worker(rx));
    match spawned {
        Ok(thread) => {
            *guard = Some(WorkerHandle {
                tx,
                thread: Some(thread),
            });
            true
        }
        Err(_) => false,
    }
}

fn run_audio_worker(rx: flume::Receiver<WorkerCmd>) {
    let host = cpal::default_host();
    let Some(out_dev) = host.default_output_device() else {
        return;
    };
    let Ok(out_sup) = out_dev.default_output_config() else {
        return;
    };
    let out_fmt = out_sup.sample_format();
    let out_cfg: StreamConfig = out_sup.into();
    let out_channels = out_cfg.channels as usize;
    let out_rate = out_cfg.sample_rate.0.max(8_000);

    let voices: Arc<Mutex<VecDeque<ActiveVoice>>> =
        Arc::new(Mutex::new(VecDeque::with_capacity(MAX_VOICES)));
    let err_out = |e| tracing::debug!(target: "ui_sounds", "output stream error: {e}");

    let stream = match out_fmt {
        SampleFormat::F32 => {
            let v = Arc::clone(&voices);
            out_dev.build_output_stream(
                &out_cfg,
                move |out: &mut [f32], _| mix_output(out, out_channels, &v, |s| s),
                err_out,
                None,
            )
        }
        SampleFormat::I16 => {
            let v = Arc::clone(&voices);
            out_dev.build_output_stream(
                &out_cfg,
                move |out: &mut [i16], _| {
                    mix_output(out, out_channels, &v, |s| (s * i16::MAX as f32) as i16)
                },
                err_out,
                None,
            )
        }
        SampleFormat::I32 => {
            let v = Arc::clone(&voices);
            out_dev.build_output_stream(
                &out_cfg,
                move |out: &mut [i32], _| {
                    mix_output(out, out_channels, &v, |s| (s * i32::MAX as f32) as i32)
                },
                err_out,
                None,
            )
        }
        SampleFormat::U16 => {
            let v = Arc::clone(&voices);
            out_dev.build_output_stream(
                &out_cfg,
                move |out: &mut [u16], _| {
                    mix_output(out, out_channels, &v, |s| {
                        ((s + 1.0) * 0.5 * u16::MAX as f32) as u16
                    })
                },
                err_out,
                None,
            )
        }
        _ => return,
    };
    let Ok(stream) = stream else {
        return;
    };
    if stream.play().is_err() {
        return;
    }

    let mut last_activity = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(WorkerCmd::Play {
                pack,
                cue,
                gain,
                pitch_scale,
            }) => {
                let mut pcm = synthesize_pitched(pack, cue, out_rate, pitch_scale);
                for s in &mut pcm {
                    *s = (*s * gain).clamp(-1.0, 1.0);
                }
                if let Ok(mut q) = voices.lock() {
                    while q.len() >= MAX_VOICES {
                        q.pop_front();
                    }
                    q.push_back(ActiveVoice {
                        samples: pcm,
                        pos: 0,
                    });
                }
                last_activity = Instant::now();
            }
            Ok(WorkerCmd::Stop) => break,
            Err(flume::RecvTimeoutError::Disconnected) => break,
            Err(flume::RecvTimeoutError::Timeout) => {
                let active = voices.lock().is_ok_and(|q| !q.is_empty());
                if active {
                    last_activity = Instant::now();
                } else if last_activity.elapsed() >= IDLE_SHUTDOWN {
                    break;
                }
            }
        }
    }
    drop(stream);
}

fn mix_output<T: Copy>(
    out: &mut [T],
    channels: usize,
    voices: &Mutex<VecDeque<ActiveVoice>>,
    conv: impl Fn(f32) -> T,
) {
    let ch = channels.max(1);
    let Ok(mut q) = voices.lock() else {
        out.fill(conv(0.0));
        return;
    };
    if q.is_empty() {
        out.fill(conv(0.0));
        return;
    }
    for frame in out.chunks_mut(ch) {
        let mut sum = 0.0_f32;
        for voice in q.iter_mut() {
            if let Some(&s) = voice.samples.get(voice.pos) {
                sum += s;
                voice.pos += 1;
            }
        }
        let sample = if sum.is_finite() {
            sum.tanh().clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let converted = conv(sample);
        for slot in frame.iter_mut() {
            *slot = converted;
        }
    }
    q.retain(|v| v.pos < v.samples.len());
}
