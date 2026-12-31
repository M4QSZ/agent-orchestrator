//! Smooth curved-arc flight physics and click-ripple kinematics for Cockpit's secondary AI cursor.
//!
//! Uses a subtle quadratic Bézier arc for long flights (`>100px`), snappy Skydive-style ease-out
//! durations, banking tilt, and a springy click press-and-bounce curve.

/// Smooth flight state interpolating the cursor smoothly from start to target (Dive In Mode).
#[derive(Debug, Clone, Copy)]
pub struct CursorFlight {
    pub cur_x: f32,
    pub cur_y: f32,
    pub start_x: f32,
    pub start_y: f32,
    pub ctrl_x: f32,
    pub ctrl_y: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub progress: f32,
    pub duration_secs: f32,
    pub tilt_rad: f32,
    pub last_click_seq: u64,
    pub ripple_elapsed: Option<f32>,
}

impl Default for CursorFlight {
    fn default() -> Self {
        Self {
            cur_x: 0.0,
            cur_y: 0.0,
            start_x: 0.0,
            start_y: 0.0,
            ctrl_x: 0.0,
            ctrl_y: 0.0,
            target_x: 0.0,
            target_y: 0.0,
            progress: 1.0,
            duration_secs: 0.12,
            tilt_rad: 0.0,
            last_click_seq: 0,
            ripple_elapsed: None,
        }
    }
}

impl CursorFlight {
    /// Sets a new destination target using the default speed preset (`1`).
    pub fn set_target(&mut self, tx: f32, ty: f32, click_seq: u64, initialized: bool) {
        self.set_target_with_speed(tx, ty, click_seq, initialized, 1);
    }

    /// Sets a new destination target scaled by `speed_preset` (`0 = Precise`, `1 = Default`, `2 = Fastest`).
    pub fn set_target_with_speed(
        &mut self,
        tx: f32,
        ty: f32,
        click_seq: u64,
        initialized: bool,
        speed_preset: u8,
    ) {
        if !initialized {
            self.cur_x = tx;
            self.cur_y = ty;
            self.start_x = tx;
            self.start_y = ty;
            self.ctrl_x = tx;
            self.ctrl_y = ty;
            self.target_x = tx;
            self.target_y = ty;
            self.progress = 1.0;
            self.last_click_seq = click_seq;
            return;
        }
        let dist = (tx - self.target_x).hypot(ty - self.target_y);
        if dist >= 1.5 {
            self.start_x = self.cur_x;
            self.start_y = self.cur_y;
            self.target_x = tx;
            self.target_y = ty;
            let dx = tx - self.cur_x;
            let dy = ty - self.cur_y;
            let travel = dx.hypot(dy);
            let mid_x = (self.cur_x + tx) * 0.5;
            let mid_y = (self.cur_y + ty) * 0.5;
            // Subtle organic arc lift on longer flights (>100px) for natural Skydive-style glide.
            if travel > 100.0 {
                let arc_h = ((travel - 100.0) * 0.045).clamp(0.0, 24.0);
                let nx = -dy / travel;
                let ny = dx / travel;
                // Bias arc slightly upward (-Y) when moving mostly horizontally.
                let sign = if ny > 0.25 { -1.0 } else { 1.0 };
                self.ctrl_x = mid_x + nx * arc_h * sign;
                self.ctrl_y = mid_y + ny * arc_h * sign;
            } else {
                self.ctrl_x = mid_x;
                self.ctrl_y = mid_y;
            }
            let base = (0.062 + (travel / 2800.0) * 0.105).clamp(0.062, 0.175);
            self.duration_secs = match speed_preset {
                0 => (base * 1.55).clamp(0.10, 0.28),
                2 => (base * 0.52).clamp(0.035, 0.09),
                _ => base,
            };
            self.progress = 0.0;
        }
        if click_seq > self.last_click_seq {
            self.last_click_seq = click_seq;
            self.ripple_elapsed = Some(0.0);
        }
    }

    /// Advances curved-arc flight interpolation and click ripple by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.001, 0.12);
        if self.progress < 1.0 {
            self.progress = (self.progress + dt / self.duration_secs.max(0.035)).min(1.0);
            // Smooth quartic ease-out: instant launch, silky damped arrival.
            let inv = 1.0 - self.progress;
            let t = 1.0 - inv * inv * inv * inv;
            let omt = 1.0 - t;
            let prev_x = self.cur_x;
            self.cur_x = omt * omt * self.start_x + 2.0 * omt * t * self.ctrl_x + t * t * self.target_x;
            self.cur_y = omt * omt * self.start_y + 2.0 * omt * t * self.ctrl_y + t * t * self.target_y;
            let vx = (self.cur_x - prev_x) / dt;
            let desired_tilt = (vx * 0.00016).clamp(-0.15, 0.15);
            self.tilt_rad += (desired_tilt - self.tilt_rad) * (dt * 18.0).min(1.0);
        } else {
            self.cur_x = self.target_x;
            self.cur_y = self.target_y;
            self.tilt_rad *= (1.0 - dt * 16.0).max(0.0);
        }
        if let Some(el) = self.ripple_elapsed {
            let next = el + dt;
            if next >= 0.36 {
                self.ripple_elapsed = None;
            } else {
                self.ripple_elapsed = Some(next);
            }
        }
    }

    pub fn ripple_progress(&self) -> Option<f32> {
        self.ripple_elapsed.map(|el| (el / 0.36).clamp(0.0, 1.0))
    }

    pub fn click_scale(&self) -> f32 {
        match self.ripple_progress() {
            Some(t) if t < 0.22 => 1.0 - 0.13 * (t / 0.22),
            Some(t) if t < 0.55 => 0.87 + 0.16 * ((t - 0.22) / 0.33),
            Some(t) if t < 0.80 => 1.03 - 0.03 * ((t - 0.55) / 0.25),
            _ => 1.0,
        }
    }
}
