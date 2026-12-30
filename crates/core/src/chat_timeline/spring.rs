//! Frame-rate-independent 1D spring and exponential smoothing primitives.

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Spring1D {
    pub pos: f32,
    pub vel: f32,
}

impl Spring1D {
    pub fn snap(&mut self, target: f32) {
        self.pos = target;
        self.vel = 0.0;
    }

    pub fn step(&mut self, target: f32, dt: f32, stiffness: f32, damping: f32) -> bool {
        let clamped_dt = dt.clamp(0.0, 0.12);
        let steps = ((clamped_dt / (1.0 / 120.0)).ceil() as usize).clamp(1, 15);
        let h = clamped_dt / steps as f32;
        for _ in 0..steps {
            let acc = (target - self.pos) * stiffness - self.vel * damping;
            self.vel += acc * h;
            self.pos += self.vel * h;
        }
        let settled = (target - self.pos).abs() < 0.0008 && self.vel.abs() < 0.002;
        if settled {
            self.pos = target;
            self.vel = 0.0;
        }
        !settled
    }
}

pub(super) fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

pub(super) fn exp_follow(current: f32, target: f32, rate: f32, dt: f32, instant: bool) -> (f32, bool) {
    if instant {
        return (target, false);
    }
    let alpha = 1.0 - (-rate * dt.clamp(0.0005, 0.12)).exp();
    let next = current + (target - current) * alpha;
    if (target - next).abs() < 0.004 {
        (target, false)
    } else {
        (next, true)
    }
}

pub(super) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
