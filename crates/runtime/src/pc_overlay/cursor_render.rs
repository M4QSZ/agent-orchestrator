//! Pure-Rust SDF rasterizer and flight physics for Cockpit's custom glowing AI cursor.
//!
//! Geometry matches the sleek rounded-corner arrowhead pointer (`@shot-2.png`) with:
//! - Diagonal theme-accent gradient + crisp specular rim highlight
//! - Multi-layer radiant theme-colored glow directly underneath the cursor
//! - Smooth critically-damped ease-out flight interpolation (Dive In Mode)
//! - Expanding click ripple ring and optional target bounding-box glow.
//!
//! Outputs premultiplied RGBA (`rgba_premul = true`, macOS `NSBitmapImageRep`) or
//! premultiplied BGRA (`rgba_premul = false`, Windows `UpdateLayeredWindow` & Linux X11).

/// Default Cockpit blue accent (`#2563EB`) when no theme color has been pushed yet.
pub const DEFAULT_CURSOR_ACCENT_HEX: u32 = 0x2563EB;
/// Default luminous glow hue (`#38BDF8`) paired with the default accent.
pub const DEFAULT_CURSOR_GLOW_HEX: u32 = 0x38BDF8;

/// Logical pixel canvas size for the floating cursor overlay window.
pub const CURSOR_CANVAS_LOGICAL: u32 = 96;
/// Hotspot offset from the top-left of the cursor canvas in logical pixels.
/// The pointer tip sits right at `(CURSOR_HOTSPOT_LOGICAL, CURSOR_HOTSPOT_LOGICAL)`.
pub const CURSOR_HOTSPOT_LOGICAL: f32 = 36.0;

/// Pixel byte layout requested by the platform overlay surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// Premultiplied `[R, G, B, A]` (macOS `NSBitmapImageRep` / AppKit).
    RgbaPremul,
    /// Premultiplied `[B, G, R, A]` (Windows `DIBSection` / `UpdateLayeredWindow`).
    BgraPremul,
}

/// Visual configuration and animation frame state for the Cockpit cursor.
#[derive(Debug, Clone, Copy)]
pub struct CursorRenderParams {
    /// Theme primary accent `0xRRGGBB`.
    pub accent_hex: u32,
    /// Theme luminous under-glow `0xRRGGBB`.
    pub glow_hex: u32,
    /// Continuous animation phase in radians (`0..TAU`) for gentle breathing glow.
    pub phase: f32,
    /// Scale multiplier (`1.0` normal, `0.88..1.05` during click press/bounce).
    pub scale: f32,
    /// Slight banking tilt in radians during fast flight.
    pub tilt_rad: f32,
    /// Whether the radiant glow underneath the cursor is enabled.
    pub glow_enabled: bool,
    /// Click ripple progress `Some(0.0..=1.0)` when a click just occurred.
    pub ripple_t: Option<f32>,
    /// Voice-listening pulse `0.0..=1.0` when voice computer control is actively listening.
    pub voice_pulse: f32,
}

impl Default for CursorRenderParams {
    fn default() -> Self {
        Self {
            accent_hex: DEFAULT_CURSOR_ACCENT_HEX,
            glow_hex: DEFAULT_CURSOR_GLOW_HEX,
            phase: 0.0,
            scale: 1.0,
            tilt_rad: 0.0,
            glow_enabled: true,
            ripple_t: None,
            voice_pulse: 0.0,
        }
    }
}

/// Smooth flight state interpolating the cursor smoothly from start to target (Dive In Mode).
#[derive(Debug, Clone, Copy)]
pub struct CursorFlight {
    pub cur_x: f32,
    pub cur_y: f32,
    pub start_x: f32,
    pub start_y: f32,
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
            target_x: 0.0,
            target_y: 0.0,
            progress: 1.0,
            duration_secs: 0.16,
            tilt_rad: 0.0,
            last_click_seq: 0,
            ripple_elapsed: None,
        }
    }
}

impl CursorFlight {
    /// Sets a new destination target using the default speed preset.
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
            let travel = (tx - self.cur_x).hypot(ty - self.cur_y);
            let base = (0.085 + (travel / 2600.0) * 0.14).clamp(0.085, 0.24);
            self.duration_secs = match speed_preset {
                0 => (base * 1.55).clamp(0.13, 0.36),
                2 => (base * 0.45).clamp(0.04, 0.11),
                _ => base,
            };
            self.progress = 0.0;
        }
        if click_seq > self.last_click_seq {
            self.last_click_seq = click_seq;
            self.ripple_elapsed = Some(0.0);
        }
    }

    /// Advances flight interpolation and click ripple by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.001, 0.12);
        if self.progress < 1.0 {
            self.progress = (self.progress + dt / self.duration_secs.max(0.04)).min(1.0);
            // Smooth quintic ease-out curve (snappy launch, silky arrival).
            let inv = 1.0 - self.progress;
            let eased = 1.0 - inv * inv * inv;
            let prev_x = self.cur_x;
            self.cur_x = self.start_x + (self.target_x - self.start_x) * eased;
            self.cur_y = self.start_y + (self.target_y - self.start_y) * eased;
            let vx = (self.cur_x - prev_x) / dt;
            let desired_tilt = (vx * 0.00018).clamp(-0.14, 0.14);
            self.tilt_rad += (desired_tilt - self.tilt_rad) * (dt * 16.0).min(1.0);
        } else {
            self.cur_x = self.target_x;
            self.cur_y = self.target_y;
            self.tilt_rad *= (1.0 - dt * 14.0).max(0.0);
        }
        if let Some(el) = self.ripple_elapsed {
            let next = el + dt;
            if next >= 0.38 {
                self.ripple_elapsed = None;
            } else {
                self.ripple_elapsed = Some(next);
            }
        }
    }

    pub fn ripple_progress(&self) -> Option<f32> {
        self.ripple_elapsed.map(|el| (el / 0.38).clamp(0.0, 1.0))
    }

    pub fn click_scale(&self) -> f32 {
        match self.ripple_progress() {
            Some(t) if t < 0.25 => 1.0 - 0.10 * (t / 0.25),
            Some(t) if t < 0.65 => 0.90 + 0.10 * ((t - 0.25) / 0.40),
            _ => 1.0,
        }
    }
}

/// Unpacks `0xRRGGBB` into normalized `(r, g, b)` floats in `0.0..=1.0`.
#[inline]
pub fn hex_to_rgb_f32(hex: u32) -> (f32, f32, f32) {
    (
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
    )
}

/// Derives a vibrant luminous glow hex (`0xRRGGBB`) from any Cockpit theme primary accent.
pub fn derive_glow_hex(accent_hex: u32) -> u32 {
    let (r, g, b) = hex_to_rgb_f32(accent_hex);
    // Lift brightness while preserving hue so dark or muted accents still emit a crisp halo.
    let lift = |c: f32| -> u32 {
        let boosted = (c * 0.72 + 0.28).clamp(0.0, 1.0);
        (boosted * 255.0).round() as u32
    };
    (lift(r) << 16) | (lift(g) << 8) | lift(b)
}

#[inline]
fn dot2(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    ax * bx + ay * by
}

/// Exact signed distance to a 2D triangle `(p0, p1, p2)` (negative inside, positive outside).
fn sd_triangle(px: f32, py: f32, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)) -> f32 {
    let (e0x, e0y) = (p1.0 - p0.0, p1.1 - p0.1);
    let (e1x, e1y) = (p2.0 - p1.0, p2.1 - p1.1);
    let (e2x, e2y) = (p0.0 - p2.0, p0.1 - p2.1);

    let (v0x, v0y) = (px - p0.0, py - p0.1);
    let (v1x, v1y) = (px - p1.0, py - p1.1);
    let (v2x, v2y) = (px - p2.0, py - p2.1);

    let t0 = (dot2(v0x, v0y, e0x, e0y) / dot2(e0x, e0y, e0x, e0y).max(1e-6)).clamp(0.0, 1.0);
    let t1 = (dot2(v1x, v1y, e1x, e1y) / dot2(e1x, e1y, e1x, e1y).max(1e-6)).clamp(0.0, 1.0);
    let t2 = (dot2(v2x, v2y, e2x, e2y) / dot2(e2x, e2y, e2x, e2y).max(1e-6)).clamp(0.0, 1.0);

    let (pq0x, pq0y) = (v0x - e0x * t0, v0y - e0y * t0);
    let (pq1x, pq1y) = (v1x - e1x * t1, v1y - e1y * t1);
    let (pq2x, pq2y) = (v2x - e2x * t2, v2y - e2y * t2);

    let s = (e0x * e2y - e0y * e2x).signum();
    let d0 = (dot2(pq0x, pq0y, pq0x, pq0y), s * (v0x * e0y - v0y * e0x));
    let d1 = (dot2(pq1x, pq1y, pq1x, pq1y), s * (v1x * e1y - v1y * e1x));
    let d2 = (dot2(pq2x, pq2y, pq2x, pq2y), s * (v2x * e2y - v2y * e2x));

    let min_dist2 = d0.0.min(d1.0).min(d2.0);
    let min_side = d0.1.min(d1.1).min(d2.1);
    -min_dist2.sqrt() * min_side.signum()
}

/// Signed distance to the Cockpit rounded-corner triangular pointer (`@shot-2.png`),
/// in normalized cursor coordinates where `(0.0, 0.0)` is the top-left tip hotspot
/// and the cursor spans roughly `(0.0..=1.0, 0.0..=1.0)`.
pub fn sd_cockpit_cursor(nx: f32, ny: f32) -> f32 {
    // Inner core vertices inset by `corner_r` so rounding puts the visual tip at (0.0, 0.0).
    let corner_r = 0.092f32;
    let tip = (0.115, 0.115);
    let right_wing = (0.875, 0.340);
    let bottom_wing = (0.340, 0.875);
    let notch = (0.565, 0.565);

    let d1 = sd_triangle(nx, ny, tip, right_wing, notch);
    let d2 = sd_triangle(nx, ny, tip, notch, bottom_wing);
    d1.min(d2) - corner_r
}

/// Smoothly blends `(sr, sg, sb, sa)` (straight alpha) over premultiplied `(dr, dg, db, da)`.
#[inline]
fn blend_over_premul(
    dr: &mut f32,
    dg: &mut f32,
    db: &mut f32,
    da: &mut f32,
    sr: f32,
    sg: f32,
    sb: f32,
    sa: f32,
) {
    let sa = sa.clamp(0.0, 1.0);
    if sa <= 0.0005 {
        return;
    }
    let inv = 1.0 - sa;
    *dr = sr * sa + *dr * inv;
    *dg = sg * sa + *dg * inv;
    *db = sb * sa + *db * inv;
    *da = sa + *da * inv;
}

/// Renders the Cockpit glowing rounded-arrow cursor into `out` (`width * height * 4` bytes).
///
/// `scale_factor` is the display backing scale (`1.0` standard, `2.0` Retina).
/// The cursor tip hotspot is anchored at `(CURSOR_HOTSPOT_LOGICAL * scale_factor, CURSOR_HOTSPOT_LOGICAL * scale_factor)`.
pub fn render_cursor_bitmap(
    out: &mut [u8],
    width: u32,
    height: u32,
    scale_factor: f32,
    params: CursorRenderParams,
    format: PixelFormat,
) {
    let needed = (width as usize) * (height as usize) * 4;
    if out.len() < needed || width == 0 || height == 0 {
        return;
    }
    let sf = scale_factor.clamp(0.5, 4.0);
    let hot_x = CURSOR_HOTSPOT_LOGICAL * sf;
    let hot_y = CURSOR_HOTSPOT_LOGICAL * sf;
    let cursor_px = 20.5 * sf * params.scale.clamp(0.65, 1.45);
    let inv_cursor = 1.0 / cursor_px.max(1.0);
    let aa = (1.15 / cursor_px).max(0.006);

    let (ar, ag, ab) = hex_to_rgb_f32(params.accent_hex);
    let (gr, gg, gb) = hex_to_rgb_f32(params.glow_hex);

    // Bright luminous top-left tint & deeper saturated bottom-right tone (mirrors @shot-2.png).
    let light_r = (ar * 0.62 + gr * 0.38 + 0.14).min(1.0);
    let light_g = (ag * 0.62 + gg * 0.38 + 0.14).min(1.0);
    let light_b = (ab * 0.62 + gb * 0.38 + 0.14).min(1.0);
    let deep_r = (ar * 0.84).clamp(0.0, 1.0);
    let deep_g = (ag * 0.84).clamp(0.0, 1.0);
    let deep_b = (ab * 0.84).clamp(0.0, 1.0);

    let breath = 0.84 + 0.16 * params.phase.sin();
    let voice_boost = params.voice_pulse.clamp(0.0, 1.0);
    let (sin_t, cos_t) = params.tilt_rad.sin_cos();

    // Under-glow center sits right underneath the floating body of the cursor.
    let glow_cx = hot_x + cursor_px * 0.44;
    let glow_cy = hot_y + cursor_px * 0.64;
    let tip_cx = hot_x + cursor_px * 0.055;
    let tip_cy = hot_y + cursor_px * 0.055;
    let wide_sigma2 = 2.0 * (14.5 * sf).powi(2);
    let core_sigma2 = 2.0 * (7.2 * sf).powi(2);
    let shadow_cx = hot_x + cursor_px * 0.43;
    let shadow_cy = hot_y + cursor_px * 0.54;

    for y in 0..height {
        let fy = y as f32 + 0.5;
        for x in 0..width {
            let fx = x as f32 + 0.5;
            let mut dr = 0.0f32;
            let mut dg = 0.0f32;
            let mut db = 0.0f32;
            let mut da = 0.0f32;

            // 1. Radiant theme-colored glow underneath the cursor.
            if params.glow_enabled {
                let gdx = fx - glow_cx;
                let gdy = fy - glow_cy;
                let r2 = gdx * gdx + gdy * gdy;
                if r2 < wide_sigma2 * 4.5 {
                    let wide = (-r2 / wide_sigma2).exp();
                    let core = (-r2 / core_sigma2).exp();
                    let glow_alpha =
                        ((wide * 0.42 + core * 0.46) * (breath + voice_boost * 0.28)).clamp(0.0, 0.88);
                    // Mix bright glow core with accent edge.
                    let m = core;
                    let cr = ar * (1.0 - m) + gr * m;
                    let cg = ag * (1.0 - m) + gg * m;
                    let cb = ab * (1.0 - m) + gb * m;
                    blend_over_premul(&mut dr, &mut dg, &mut db, &mut da, cr, cg, cb, glow_alpha);
                }
            }

            // 2. Click ripple ring radiating directly from the visual tip apex.
            if let Some(rt) = params.ripple_t {
                let r_rad = (3.0 + rt * 17.0) * sf;
                let ring_w = (1.9 * (1.0 - rt * 0.55)) * sf;
                let d_tip = (fx - tip_cx).hypot(fy - tip_cy);
                let ring_d = (d_tip - r_rad).abs();
                if ring_d < ring_w + sf {
                    let cov = (1.0 - (ring_d / ring_w.max(0.5))).clamp(0.0, 1.0);
                    let ring_a = cov * (1.0 - rt).powi(2) * 0.85;
                    blend_over_premul(&mut dr, &mut dg, &mut db, &mut da, gr, gg, gb, ring_a);
                }
            }

            // 3. Soft contact shadow directly under the pointer for crisp contrast on light screens.
            let sdx = (fx - shadow_cx) / (cursor_px * 0.52);
            let sdy = (fy - shadow_cy) / (cursor_px * 0.52);
            let sr2 = sdx * sdx + sdy * sdy;
            if sr2 < 2.2 {
                let sh_a = (-sr2 * 1.9).exp() * 0.24;
                blend_over_premul(&mut dr, &mut dg, &mut db, &mut da, 0.02, 0.04, 0.09, sh_a);
            }

            // 4. Rounded triangular pointer SDF body (rotated around tip by flight tilt).
            let rx = fx - hot_x;
            let ry = fy - hot_y;
            let lx = (rx * cos_t + ry * sin_t) * inv_cursor;
            let ly = (-rx * sin_t + ry * cos_t) * inv_cursor;
            if lx > -0.25 && lx < 1.25 && ly > -0.25 && ly < 1.25 {
                let d = sd_cockpit_cursor(lx, ly);
                if d < aa * 2.5 {
                    let body_cov = ((aa - d) / (2.0 * aa)).clamp(0.0, 1.0);
                    if body_cov > 0.001 {
                        // Diagonal gradient matching @shot-2.png (luminous top-left -> rich bottom-right).
                        let grad_t = ((lx * 0.58 + ly * 0.58) - 0.04).clamp(0.0, 1.0);
                        let mut cr = light_r * (1.0 - grad_t) + deep_r * grad_t;
                        let mut cg = light_g * (1.0 - grad_t) + deep_g * grad_t;
                        let mut cb = light_b * (1.0 - grad_t) + deep_b * grad_t;

                        // Subtle glossy specular sheen near the upper-left tip & bevel rim.
                        let sheen = (1.0 - ((lx - 0.22).hypot(ly - 0.18) * 1.9)).clamp(0.0, 1.0);
                        let sheen_k = sheen * sheen * 0.24;
                        cr = (cr + (1.0 - cr) * sheen_k).min(1.0);
                        cg = (cg + (1.0 - cg) * sheen_k).min(1.0);
                        cb = (cb + (1.0 - cb) * sheen_k).min(1.0);

                        // Crisp inner rim highlight so cursor reads effortlessly on dark & light UIs.
                        let rim_band = (1.0 - ((d + 0.028).abs() / 0.032)).clamp(0.0, 1.0);
                        let rim_k = rim_band * 0.36;
                        cr = (cr + (1.0 - cr) * rim_k).min(1.0);
                        cg = (cg + (1.0 - cg) * rim_k).min(1.0);
                        cb = (cb + (1.0 - cb) * rim_k).min(1.0);

                        blend_over_premul(&mut dr, &mut dg, &mut db, &mut da, cr, cg, cb, body_cov);
                    }
                }
            }

            let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
            let a_u8 = (da.clamp(0.0, 1.0) * 255.0).round() as u8;
            // Clamp premultiplied channels to `<= alpha` to guarantee valid premultiplied output.
            let r_u8 = ((dr.clamp(0.0, 1.0) * 255.0).round() as u8).min(a_u8);
            let g_u8 = ((dg.clamp(0.0, 1.0) * 255.0).round() as u8).min(a_u8);
            let b_u8 = ((db.clamp(0.0, 1.0) * 255.0).round() as u8).min(a_u8);

            match format {
                PixelFormat::RgbaPremul => {
                    out[idx] = r_u8;
                    out[idx + 1] = g_u8;
                    out[idx + 2] = b_u8;
                    out[idx + 3] = a_u8;
                }
                PixelFormat::BgraPremul => {
                    out[idx] = b_u8;
                    out[idx + 1] = g_u8;
                    out[idx + 2] = r_u8;
                    out[idx + 3] = a_u8;
                }
            }
        }
    }
}

/// Renders a glowing rounded target bounding-box highlight around an AX control being clicked.
pub fn render_target_highlight_bitmap(
    out: &mut [u8],
    width: u32,
    height: u32,
    scale_factor: f32,
    accent_hex: u32,
    glow_hex: u32,
    phase: f32,
    format: PixelFormat,
) {
    let needed = (width as usize) * (height as usize) * 4;
    if out.len() < needed || width < 8 || height < 8 {
        return;
    }
    let sf = scale_factor.clamp(0.5, 4.0);
    let pad = 8.0 * sf;
    let x0 = pad;
    let y0 = pad;
    let x1 = (width as f32 - pad).max(x0 + 2.0);
    let y1 = (height as f32 - pad).max(y0 + 2.0);
    let radius = (8.0 * sf).min((x1 - x0) * 0.45).min((y1 - y0) * 0.45);
    let stroke_half = 1.6 * sf;
    let glow_spread = 6.5 * sf;
    let pulse = 0.78 + 0.22 * phase.sin();

    let (ar, ag, ab) = hex_to_rgb_f32(accent_hex);
    let (gr, gg, gb) = hex_to_rgb_f32(glow_hex);

    for y in 0..height {
        let fy = y as f32 + 0.5;
        for x in 0..width {
            let fx = x as f32 + 0.5;
            let d = super::state::sd_round_rect(fx, fy, x0, y0, x1, y1, radius);
            let mut dr = 0.0f32;
            let mut dg = 0.0f32;
            let mut db = 0.0f32;
            let mut da = 0.0f32;

            // Subtle interior tint.
            if d < 0.0 {
                blend_over_premul(&mut dr, &mut dg, &mut db, &mut da, ar, ag, ab, 0.08 * pulse);
            }
            // Outer glow.
            let ad = d.abs();
            if ad < glow_spread {
                let g_cov = (1.0 - ad / glow_spread).powi(2) * 0.48 * pulse;
                blend_over_premul(&mut dr, &mut dg, &mut db, &mut da, gr, gg, gb, g_cov);
            }
            // Crisp theme stroke.
            if ad < stroke_half + sf {
                let s_cov = ((stroke_half + sf * 0.5 - ad) / sf).clamp(0.0, 1.0) * 0.92;
                blend_over_premul(&mut dr, &mut dg, &mut db, &mut da, gr, gg, gb, s_cov);
            }

            let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
            let a_u8 = (da.clamp(0.0, 1.0) * 255.0).round() as u8;
            let r_u8 = ((dr.clamp(0.0, 1.0) * 255.0).round() as u8).min(a_u8);
            let g_u8 = ((dg.clamp(0.0, 1.0) * 255.0).round() as u8).min(a_u8);
            let b_u8 = ((db.clamp(0.0, 1.0) * 255.0).round() as u8).min(a_u8);
            match format {
                PixelFormat::RgbaPremul => {
                    out[idx] = r_u8;
                    out[idx + 1] = g_u8;
                    out[idx + 2] = b_u8;
                    out[idx + 3] = a_u8;
                }
                PixelFormat::BgraPremul => {
                    out[idx] = b_u8;
                    out[idx + 1] = g_u8;
                    out[idx + 2] = r_u8;
                    out[idx + 3] = a_u8;
                }
            }
        }
    }
}

/// Converts a top-left CoreGraphics rectangle `(cg_x, cg_y, w, h)` to macOS AppKit bottom-left
/// coordinates given the primary display height `main_screen_h`.
pub fn cg_to_appkit_rect(
    cg_x: f64,
    cg_y: f64,
    w: f64,
    h: f64,
    main_screen_h: f64,
) -> (f64, f64, f64, f64) {
    (cg_x, main_screen_h - cg_y - h, w, h)
}
