//! Real-time system audio capture & 22-band FFT spectrum analyzer for the chat timeline.
//!
//! - **macOS 14.2+**: Native CoreAudio Process Tap (`CATapDescription` +
//!   `AudioHardwareCreateProcessTap` + private Aggregate Device + HAL IOProc). Captures
//!   global system output audio with zero virtual drivers and zero muting (`CATapUnmuted`).
//! - **Windows**: WASAPI loopback via `cpal` default output device.
//! - **Linux**: PulseAudio/PipeWire `.monitor` input device via `cpal`.
//!
//! All DSP runs lock-free on the audio callback thread using a zero-allocation 512-point
//! radix-2 FFT and publishes smoothed perceptual bands into `AtomicU32` slots.

use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// Number of perceptual log-spaced frequency bands (index 0 = sub-bass, 21 = treble).
pub const BAND_COUNT: usize = 22;

const FFT_SIZE: usize = 512;
const DEFAULT_SAMPLE_RATE: f32 = 48_000.0;

static BANDS_BITS: [AtomicU32; BAND_COUNT] = [const { AtomicU32::new(0) }; BAND_COUNT];
static ENERGY_BITS: AtomicU32 = AtomicU32::new(0);
static LAST_AUDIO_MS: AtomicU64 = AtomicU64::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Zero-allocation 512-point radix-2 FFT + 22-band perceptual spectrum analyzer.
pub struct SpectrumAnalyzer {
    sample_rate: f32,
    ring: [f32; FFT_SIZE],
    ring_pos: usize,
    hop_count: usize,
    hann: [f32; FFT_SIZE],
    band_edges: [(usize, usize); BAND_COUNT],
    re: [f32; FFT_SIZE],
    im: [f32; FFT_SIZE],
    smoothed: [f32; BAND_COUNT],
    agc_peak: f32,
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: f32) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate
        } else {
            DEFAULT_SAMPLE_RATE
        };
        let mut hann = [0.0_f32; FFT_SIZE];
        let denom = (FFT_SIZE - 1) as f32;
        for (i, w) in hann.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (2.0 * PI * (i as f32) / denom).cos());
        }
        let band_edges = compute_log_band_edges(sr);
        Self {
            sample_rate: sr,
            ring: [0.0; FFT_SIZE],
            ring_pos: 0,
            hop_count: 0,
            hann,
            band_edges,
            re: [0.0; FFT_SIZE],
            im: [0.0; FFT_SIZE],
            smoothed: [0.0; BAND_COUNT],
            agc_peak: 0.04,
        }
    }

    /// Feeds mono PCM samples (`-1.0..=1.0`). Returns `true` when bands were updated.
    pub fn push_mono(&mut self, samples: &[f32]) -> bool {
        let mut updated = false;
        const HOP: usize = 256;
        for &raw in samples {
            let s = if raw.is_finite() { raw.clamp(-2.0, 2.0) } else { 0.0 };
            self.ring[self.ring_pos] = s;
            self.ring_pos = (self.ring_pos + 1) % FFT_SIZE;
            self.hop_count += 1;
            if self.hop_count >= HOP {
                self.hop_count = 0;
                self.compute_frame();
                updated = true;
            }
        }
        updated
    }

    pub fn bands(&self) -> [f32; BAND_COUNT] {
        self.smoothed
    }

    pub fn energy(&self) -> f32 {
        let sum: f32 = self.smoothed.iter().copied().sum();
        (sum / BAND_COUNT as f32).clamp(0.0, 1.0)
    }

    fn compute_frame(&mut self) {
        let _ = self.sample_rate;
        let mut rms_sq = 0.0_f32;
        for i in 0..FFT_SIZE {
            let idx = (self.ring_pos + i) % FFT_SIZE;
            let s = self.ring[idx];
            rms_sq += s * s;
            self.re[i] = s * self.hann[i];
            self.im[i] = 0.0;
        }
        let rms = (rms_sq / FFT_SIZE as f32).sqrt();

        // Noise gate: decay cleanly to zero when system output is silent.
        if rms < 0.0008 {
            for b in &mut self.smoothed {
                *b *= 0.72;
                if *b < 0.004 {
                    *b = 0.0;
                }
            }
            self.agc_peak = (self.agc_peak * 0.992).max(0.03);
            return;
        }

        fft_in_place(&mut self.re, &mut self.im);

        let mut raw_bands = [0.0_f32; BAND_COUNT];
        let mut frame_max = 0.0_f32;
        let inv_n = 2.0 / (FFT_SIZE as f32);

        for (b, &(lo, hi)) in self.band_edges.iter().enumerate() {
            let mut acc = 0.0_f32;
            let mut peak = 0.0_f32;
            let count = (hi - lo).max(1) as f32;
            for k in lo..hi {
                let mag = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * inv_n;
                acc += mag;
                if mag > peak {
                    peak = mag;
                }
            }
            let mean = acc / count;
            // Blend bin peak + average so transient percussion and tonal vocals both pop.
            let combined = peak * 0.65 + mean * 0.35;
            // Pink-noise perceptual tilt: boost upper mids & highs gently.
            let frac = b as f32 / (BAND_COUNT - 1) as f32;
            let tilted = combined * (1.0 + 2.2 * frac.powf(1.15));
            raw_bands[b] = tilted;
            if tilted > frame_max {
                frame_max = tilted;
            }
        }

        // Smooth decaying AGC so quiet playback stays lively without clipping loud tracks.
        self.agc_peak = (self.agc_peak * 0.992).max(frame_max).max(0.025);
        let norm = 1.0 / self.agc_peak;

        for b in 0..BAND_COUNT {
            let x = (raw_bands[b] * norm).max(0.0);
            // Perceptual log compression -> natural dynamic range [0..1]
            let target = ((1.0 + x * 4.5).ln() / (1.0_f32 + 4.5).ln()).clamp(0.0, 1.0);
            let prev = self.smoothed[b];
            let coeff = if target > prev { 0.56 } else { 0.22 };
            let next = prev + (target - prev) * coeff;
            self.smoothed[b] = if next < 0.004 { 0.0 } else { next.clamp(0.0, 1.0) };
        }
    }
}

fn compute_log_band_edges(sample_rate: f32) -> [(usize, usize); BAND_COUNT] {
    let min_hz = 50.0_f32;
    let max_hz = (sample_rate * 0.44).min(11_500.0).max(4_000.0);
    let ratio = max_hz / min_hz;
    let bin_hz = sample_rate / FFT_SIZE as f32;
    let max_bin = FFT_SIZE / 2;

    let mut edges = [(1usize, 2usize); BAND_COUNT];
    for (i, edge) in edges.iter_mut().enumerate() {
        let f0 = min_hz * ratio.powf(i as f32 / BAND_COUNT as f32);
        let f1 = min_hz * ratio.powf((i + 1) as f32 / BAND_COUNT as f32);
        let lo = ((f0 / bin_hz).floor() as usize).clamp(1, max_bin - 1);
        let hi = ((f1 / bin_hz).ceil() as usize).clamp(lo + 1, max_bin);
        *edge = (lo, hi);
    }
    edges
}

/// Iterative in-place radix-2 Cooley-Tukey FFT (`N` must be a power of 2).
fn fft_in_place(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE]) {
    let n = FFT_SIZE;
    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    // Butterfly stages
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = -2.0 * PI / (len as f32);
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut i = 0usize;
        while i < n {
            let mut w_re = 1.0_f32;
            let mut w_im = 0.0_f32;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                let next_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
                w_im = next_im;
            }
            i += len;
        }
        len <<= 1;
    }
}

fn publish_spectrum(bands: &[f32; BAND_COUNT], energy: f32) {
    for (slot, &val) in BANDS_BITS.iter().zip(bands.iter()) {
        slot.store(val.to_bits(), Ordering::Relaxed);
    }
    ENERGY_BITS.store(energy.to_bits(), Ordering::Relaxed);
    if energy > 0.008 {
        LAST_AUDIO_MS.store(now_ms(), Ordering::Relaxed);
    }
}

/// Starts system-audio capture once (non-blocking, safe if denied or unavailable).
pub fn ensure_started() {
    if STARTED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    std::thread::Builder::new()
        .name("cockpit-sys-audio".into())
        .spawn(|| {
            platform::start_capture();
        })
        .ok();
}

/// Stops any active system-audio tap cleanly before exit.
pub fn stop() {
    if !RUNNING.swap(false, Ordering::SeqCst) {
        return;
    }
    platform::stop_capture();
}

/// Returns `(bands, overall_energy, is_active)` lock-free for the UI thread.
///
/// Automatically fades to zero if no live audio frames arrived within the last 450 ms.
pub fn snapshot() -> ([f32; BAND_COUNT], f32, bool) {
    let last = LAST_AUDIO_MS.load(Ordering::Relaxed);
    if last == 0 {
        return ([0.0; BAND_COUNT], 0.0, false);
    }
    let elapsed = now_ms().saturating_sub(last);
    if elapsed > 450 {
        return ([0.0; BAND_COUNT], 0.0, false);
    }
    let fade = if elapsed > 180 {
        1.0 - ((elapsed - 180) as f32 / 270.0).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let mut bands = [0.0_f32; BAND_COUNT];
    for (dst, src) in bands.iter_mut().zip(BANDS_BITS.iter()) {
        *dst = (f32::from_bits(src.load(Ordering::Relaxed)) * fade).clamp(0.0, 1.0);
    }
    let energy = (f32::from_bits(ENERGY_BITS.load(Ordering::Relaxed)) * fade).clamp(0.0, 1.0);
    (bands, energy, energy > 0.006)
}

/// Maps a vertical timeline slot (`0` = top, `slot_count - 1` = bottom) to a smoothly
/// interpolated spectrum band (sub-bass anchored at the bottom, treble at the top).
pub fn sample_band_for_slot(bands: &[f32; BAND_COUNT], slot_idx: usize, slot_count: usize) -> f32 {
    if slot_count == 0 {
        return 0.0;
    }
    if slot_count == 1 {
        let avg: f32 = bands.iter().copied().sum::<f32>() / BAND_COUNT as f32;
        return avg.clamp(0.0, 1.0);
    }
    // slot 0 (top) -> high treble (BAND_COUNT - 1); slot last (bottom) -> sub-bass (0)
    let norm_from_bottom =
        1.0 - (slot_idx.min(slot_count - 1) as f32 / (slot_count - 1) as f32);
    let pos = norm_from_bottom * (BAND_COUNT - 1) as f32;
    let lo = (pos.floor() as usize).min(BAND_COUNT - 1);
    let hi = (lo + 1).min(BAND_COUNT - 1);
    let frac = pos - lo as f32;
    (bands[lo] * (1.0 - frac) + bands[hi] * frac).clamp(0.0, 1.0)
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::ffi::{c_char, c_void};
    use std::sync::Mutex;

    type AudioObjectID = u32;
    type OSStatus = i32;
    type AudioDeviceIOProcID = *mut c_void;

    #[repr(C)]
    struct AudioBuffer {
        m_number_channels: u32,
        m_data_byte_size: u32,
        m_data: *mut c_void,
    }

    #[repr(C)]
    struct AudioBufferList {
        m_number_buffers: u32,
        m_buffers: [AudioBuffer; 1],
    }

    #[repr(C)]
    struct AudioObjectPropertyAddress {
        m_selector: u32,
        m_scope: u32,
        m_element: u32,
    }

    type AudioDeviceIOProc = unsafe extern "C" fn(
        in_device: AudioObjectID,
        in_now: *const c_void,
        in_input_data: *const AudioBufferList,
        in_input_time: *const c_void,
        out_output_data: *mut AudioBufferList,
        in_output_time: *const c_void,
        in_client_data: *mut c_void,
    ) -> OSStatus;

    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioHardwareCreateProcessTap(
            in_description: *mut c_void,
            out_tap_id: *mut AudioObjectID,
        ) -> OSStatus;
        fn AudioHardwareDestroyProcessTap(in_tap_id: AudioObjectID) -> OSStatus;
        fn AudioHardwareCreateAggregateDevice(
            in_description: *const c_void,
            out_device_id: *mut AudioObjectID,
        ) -> OSStatus;
        fn AudioHardwareDestroyAggregateDevice(in_device_id: AudioObjectID) -> OSStatus;
        fn AudioDeviceCreateIOProcID(
            in_device: AudioObjectID,
            in_proc: AudioDeviceIOProc,
            in_client_data: *mut c_void,
            out_io_proc_id: *mut AudioDeviceIOProcID,
        ) -> OSStatus;
        fn AudioDeviceDestroyIOProcID(
            in_device: AudioObjectID,
            in_io_proc_id: AudioDeviceIOProcID,
        ) -> OSStatus;
        fn AudioDeviceStart(
            in_device: AudioObjectID,
            in_proc_id: AudioDeviceIOProcID,
        ) -> OSStatus;
        fn AudioDeviceStop(
            in_device: AudioObjectID,
            in_proc_id: AudioDeviceIOProcID,
        ) -> OSStatus;
        fn AudioObjectGetPropertyData(
            in_object_id: AudioObjectID,
            in_address: *const AudioObjectPropertyAddress,
            in_qualifier_data_size: u32,
            in_qualifier_data: *const c_void,
            io_data_size: *mut u32,
            out_data: *mut c_void,
        ) -> OSStatus;
    }

    struct MacTapHandle {
        tap_id: AudioObjectID,
        agg_id: AudioObjectID,
        io_proc_id: usize,
        analyzer_ptr: usize,
    }

    static TAP_HANDLE: OnceLock<Mutex<Option<MacTapHandle>>> = OnceLock::new();

    unsafe extern "C" fn io_proc(
        _in_device: AudioObjectID,
        _in_now: *const c_void,
        in_input_data: *const AudioBufferList,
        _in_input_time: *const c_void,
        _out_output_data: *mut AudioBufferList,
        _in_output_time: *const c_void,
        in_client_data: *mut c_void,
    ) -> OSStatus {
        if in_input_data.is_null() || in_client_data.is_null() {
            return 0;
        }
        unsafe {
            let num_bufs = (*in_input_data).m_number_buffers;
            if num_bufs == 0 {
                return 0;
            }
            let buf = &(*in_input_data).m_buffers[0];
            if buf.m_data.is_null() || buf.m_data_byte_size < 4 {
                return 0;
            }
            let count = (buf.m_data_byte_size as usize) / 4;
            let raw = std::slice::from_raw_parts(buf.m_data as *const f32, count);
            let analyzer = &mut *(in_client_data as *mut SpectrumAnalyzer);
            let ch = buf.m_number_channels.max(1) as usize;
            let updated = if ch == 1 {
                analyzer.push_mono(raw)
            } else {
                let mut mono_stack = [0.0_f32; 512];
                let mut any = false;
                let mut offset = 0usize;
                let total_frames = count / ch;
                while offset < total_frames {
                    let n = (total_frames - offset).min(mono_stack.len());
                    for f in 0..n {
                        let base = (offset + f) * ch;
                        let mut sum = 0.0_f32;
                        for c in 0..ch {
                            sum += raw[base + c];
                        }
                        mono_stack[f] = sum / ch as f32;
                    }
                    if analyzer.push_mono(&mono_stack[..n]) {
                        any = true;
                    }
                    offset += n;
                }
                any
            };
            if updated {
                publish_spectrum(&analyzer.bands(), analyzer.energy());
            }
        }
        0
    }

    pub(super) fn start_capture() {
        unsafe {
            let tap_desc_cls = objc_getClass(c"CATapDescription".as_ptr());
            let ns_array_cls = objc_getClass(c"NSArray".as_ptr());
            let ns_string_cls = objc_getClass(c"NSString".as_ptr());
            let ns_number_cls = objc_getClass(c"NSNumber".as_ptr());
            let ns_dict_cls = objc_getClass(c"NSMutableDictionary".as_ptr());
            if tap_desc_cls.is_null()
                || ns_array_cls.is_null()
                || ns_string_cls.is_null()
                || ns_number_cls.is_null()
                || ns_dict_cls.is_null()
            {
                return;
            }

            let send_0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_ptr_ret: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_cstr: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_isize: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_bool_ret: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_obj_key: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());

            let ns_str = |s: &std::ffi::CStr| -> *mut c_void {
                send_cstr(
                    ns_string_cls,
                    sel_registerName(c"stringWithUTF8String:".as_ptr()),
                    s.as_ptr(),
                )
            };

            let empty_arr = send_0(ns_array_cls, sel_registerName(c"array".as_ptr()));
            let alloc_desc = send_0(tap_desc_cls, sel_registerName(c"alloc".as_ptr()));
            let tap_desc = send_ptr_ret(
                alloc_desc,
                sel_registerName(c"initMonoGlobalTapButExcludeProcesses:".as_ptr()),
                empty_arr,
            );
            if tap_desc.is_null() {
                return;
            }

            // CATapUnmuted = 0 (never mutes system playback); private = YES (invisible)
            send_set_isize(tap_desc, sel_registerName(c"setMuteBehavior:".as_ptr()), 0);
            send_set_bool(tap_desc, sel_registerName(c"setPrivate:".as_ptr()), 1);

            let tap_uuid = send_0(tap_desc, sel_registerName(c"UUID".as_ptr()));
            let tap_uid_str = if tap_uuid.is_null() {
                send_void(tap_desc, sel_registerName(c"release".as_ptr()));
                return;
            } else {
                send_0(tap_uuid, sel_registerName(c"UUIDString".as_ptr()))
            };

            let mut tap_id: AudioObjectID = 0;
            let status = AudioHardwareCreateProcessTap(tap_desc, &mut tap_id);
            send_void(tap_desc, sel_registerName(c"release".as_ptr()));
            if status != 0 || tap_id == 0 {
                tracing::debug!(status, "CoreAudio Process Tap unavailable or not authorized");
                return;
            }

            let ns_yes = send_bool_ret(
                ns_number_cls,
                sel_registerName(c"numberWithBool:".as_ptr()),
                1,
            );
            let set_obj_sel = sel_registerName(c"setObject:forKey:".as_ptr());

            let sub_tap = send_0(ns_dict_cls, sel_registerName(c"dictionary".as_ptr()));
            send_set_obj_key(sub_tap, set_obj_sel, tap_uid_str, ns_str(c"uid"));
            send_set_obj_key(sub_tap, set_obj_sel, ns_yes, ns_str(c"drift"));

            let tap_list = send_ptr_ret(
                ns_array_cls,
                sel_registerName(c"arrayWithObject:".as_ptr()),
                sub_tap,
            );

            let agg_uid_c = std::ffi::CString::new(format!(
                "com.cockpit.desktop.timeline-tap.{}",
                std::process::id()
            ))
            .unwrap();
            let agg_desc = send_0(ns_dict_cls, sel_registerName(c"dictionary".as_ptr()));
            send_set_obj_key(agg_desc, set_obj_sel, ns_str(&agg_uid_c), ns_str(c"uid"));
            send_set_obj_key(
                agg_desc,
                set_obj_sel,
                ns_str(c"Cockpit Timeline Audio Tap"),
                ns_str(c"name"),
            );
            send_set_obj_key(agg_desc, set_obj_sel, ns_yes, ns_str(c"private"));
            send_set_obj_key(agg_desc, set_obj_sel, ns_yes, ns_str(c"tapautostart"));
            send_set_obj_key(agg_desc, set_obj_sel, tap_list, ns_str(c"taps"));

            let mut agg_id: AudioObjectID = 0;
            let agg_status = AudioHardwareCreateAggregateDevice(agg_desc, &mut agg_id);
            if agg_status != 0 || agg_id == 0 {
                tracing::debug!(agg_status, "Failed to create private aggregate device for audio tap");
                let _ = AudioHardwareDestroyProcessTap(tap_id);
                return;
            }

            // Query nominal sample rate ('nsrt', global scope 'glob', main element 0)
            let mut sr_f64: f64 = DEFAULT_SAMPLE_RATE as f64;
            let mut sr_size: u32 = std::mem::size_of::<f64>() as u32;
            let addr = AudioObjectPropertyAddress {
                m_selector: u32::from_be_bytes(*b"nsrt"),
                m_scope: u32::from_be_bytes(*b"glob"),
                m_element: 0,
            };
            let _ = AudioObjectGetPropertyData(
                agg_id,
                &addr,
                0,
                std::ptr::null(),
                &mut sr_size,
                (&mut sr_f64 as *mut f64).cast(),
            );

            let analyzer = Box::new(SpectrumAnalyzer::new(sr_f64 as f32));
            let analyzer_ptr = Box::into_raw(analyzer);

            let mut io_proc_id: AudioDeviceIOProcID = std::ptr::null_mut();
            let io_status = AudioDeviceCreateIOProcID(
                agg_id,
                io_proc,
                analyzer_ptr.cast(),
                &mut io_proc_id,
            );
            if io_status != 0 || io_proc_id.is_null() {
                drop(Box::from_raw(analyzer_ptr));
                let _ = AudioHardwareDestroyAggregateDevice(agg_id);
                let _ = AudioHardwareDestroyProcessTap(tap_id);
                return;
            }

            let start_status = AudioDeviceStart(agg_id, io_proc_id);
            if start_status != 0 {
                let _ = AudioDeviceDestroyIOProcID(agg_id, io_proc_id);
                drop(Box::from_raw(analyzer_ptr));
                let _ = AudioHardwareDestroyAggregateDevice(agg_id);
                let _ = AudioHardwareDestroyProcessTap(tap_id);
                return;
            }

            let store = TAP_HANDLE.get_or_init(|| Mutex::new(None));
            if let Ok(mut guard) = store.lock() {
                *guard = Some(MacTapHandle {
                    tap_id,
                    agg_id,
                    io_proc_id: io_proc_id as usize,
                    analyzer_ptr: analyzer_ptr as usize,
                });
            }
            RUNNING.store(true, Ordering::SeqCst);
        }
    }

    pub(super) fn stop_capture() {
        let Some(store) = TAP_HANDLE.get() else {
            return;
        };
        let handle = store.lock().ok().and_then(|mut g| g.take());
        let Some(h) = handle else {
            return;
        };
        unsafe {
            let io_proc_id = h.io_proc_id as AudioDeviceIOProcID;
            let _ = AudioDeviceStop(h.agg_id, io_proc_id);
            let _ = AudioDeviceDestroyIOProcID(h.agg_id, io_proc_id);
            let _ = AudioHardwareDestroyAggregateDevice(h.agg_id);
            let _ = AudioHardwareDestroyProcessTap(h.tap_id);
            drop(Box::from_raw(h.analyzer_ptr as *mut SpectrumAnalyzer));
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    pub(super) fn start_capture() {
        let host = cpal::default_host();
        #[cfg(target_os = "windows")]
        let device = host.default_output_device();
        #[cfg(not(target_os = "windows"))]
        let device = host.input_devices().ok().and_then(|mut devs| {
            devs.find(|d| {
                d.name()
                    .map(|n| {
                        let lo = n.to_ascii_lowercase();
                        lo.contains("monitor") || lo.contains("loopback")
                    })
                    .unwrap_or(false)
            })
        });
        let Some(dev) = device else {
            return;
        };
        let Ok(cfg) = dev.default_input_config().or_else(|_| dev.default_output_config()) else {
            return;
        };
        let sr = cfg.sample_rate().0 as f32;
        let ch = cfg.channels().max(1) as usize;
        let mut analyzer = SpectrumAnalyzer::new(sr);
        let stream = dev.build_input_stream(
            &cfg.into(),
            move |data: &[f32], _| {
                if !RUNNING.load(Ordering::Relaxed) {
                    return;
                }
                let mut mono = [0.0_f32; 512];
                let frames = data.len() / ch;
                let mut off = 0;
                let mut updated = false;
                while off < frames {
                    let n = (frames - off).min(mono.len());
                    for f in 0..n {
                        let base = (off + f) * ch;
                        let mut s = 0.0_f32;
                        for c in 0..ch {
                            s += data[base + c];
                        }
                        mono[f] = s / ch as f32;
                    }
                    if analyzer.push_mono(&mono[..n]) {
                        updated = true;
                    }
                    off += n;
                }
                if updated {
                    publish_spectrum(&analyzer.bands(), analyzer.energy());
                }
            },
            |_| {},
            None,
        );
        let Ok(stream) = stream else {
            return;
        };
        RUNNING.store(true, Ordering::SeqCst);
        if stream.play().is_ok() {
            // Keep the stream alive on this dedicated thread until stop() clears RUNNING.
            while RUNNING.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }

    pub(super) fn stop_capture() {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_analyzer_separates_bass_and_treble_and_decays_on_silence() {
        let sr = 48_000.0_f32;
        let mut analyzer = SpectrumAnalyzer::new(sr);

        // 1) Feed 120 Hz bass sine wave
        let bass: Vec<f32> = (0..2048)
            .map(|i| 0.5 * (2.0 * PI * 120.0 * (i as f32) / sr).sin())
            .collect();
        assert!(analyzer.push_mono(&bass));
        let bass_bands = analyzer.bands();
        let low_avg: f32 = bass_bands[0..6].iter().sum::<f32>() / 6.0;
        let high_avg: f32 = bass_bands[16..22].iter().sum::<f32>() / 6.0;
        assert!(
            low_avg > high_avg * 2.5 && low_avg > 0.15,
            "expected bass bands ({low_avg}) >> treble bands ({high_avg})"
        );

        // 2) Feed 4500 Hz treble sine wave
        let mut treble_analyzer = SpectrumAnalyzer::new(sr);
        let treble: Vec<f32> = (0..2048)
            .map(|i| 0.5 * (2.0 * PI * 4500.0 * (i as f32) / sr).sin())
            .collect();
        assert!(treble_analyzer.push_mono(&treble));
        let treble_bands = treble_analyzer.bands();
        let t_low: f32 = treble_bands[0..6].iter().copied().fold(0.0_f32, f32::max);
        let t_high: f32 = treble_bands[14..22].iter().copied().fold(0.0_f32, f32::max);
        assert!(
            t_high > t_low * 5.0 && t_high > 0.60,
            "expected treble peak ({t_high}) >> bass peak ({t_low})"
        );

        // 3) Silence decays smoothly toward 0
        let silence = vec![0.0_f32; 8192];
        analyzer.push_mono(&silence);
        assert!(
            analyzer.energy() < 0.02,
            "expected silence to decay energy near 0, got {}",
            analyzer.energy()
        );
    }

    #[test]
    fn sample_band_for_slot_maps_bottom_to_bass_and_top_to_treble() {
        let mut bands = [0.0_f32; BAND_COUNT];
        bands[0] = 0.9;
        bands[BAND_COUNT - 1] = 0.4;
        assert!((sample_band_for_slot(&bands, 0, 10) - 0.4).abs() < 0.001);
        assert!((sample_band_for_slot(&bands, 9, 10) - 0.9).abs() < 0.001);
    }
}
