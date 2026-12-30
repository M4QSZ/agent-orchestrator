//! Geometría y curva de animación pura (60 FPS) para el rastro vivo de 1..3 acciones.

pub(super) const ROW_H: f32 = 21.0;
pub(super) const ANIM_SECS: f32 = 0.24;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TrailRowLayout {
    pub y: f32,
    pub alpha: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TrailFrame {
    pub container_h: f32,
    pub exiting: Option<TrailRowLayout>,
    pub rows: Vec<TrailRowLayout>,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

fn target_row_alpha(ix: usize, len: usize) -> f32 {
    if ix + 1 == len {
        1.0
    } else if len == 3 && ix == 0 {
        0.44
    } else {
        0.68
    }
}

pub(super) fn compute_trail_frame(
    len: usize,
    prev_len: usize,
    shifted: bool,
    has_exiting: bool,
    t: f32,
) -> TrailFrame {
    let n = len.clamp(1, 3);
    let clamped_t = t.clamp(0.0, 1.0);
    let ease = ease_out_cubic(clamped_t);

    if clamped_t >= 1.0 {
        let rows = (0..n)
            .map(|ix| TrailRowLayout {
                y: (ix as f32) * ROW_H,
                alpha: target_row_alpha(ix, n),
            })
            .collect();
        return TrailFrame {
            container_h: (n as f32) * ROW_H,
            exiting: None,
            rows,
        };
    }

    if shifted {
        let exiting = has_exiting.then(|| {
            let (end_y, start_a) = match n {
                1 => (-10.0, 0.75),
                2 => (-ROW_H, 0.68),
                _ => (-ROW_H, 0.44),
            };
            TrailRowLayout {
                y: lerp(0.0, end_y, ease),
                alpha: lerp(start_a, 0.0, ease),
            }
        });
        let rows = (0..n)
            .map(|ix| {
                let target_y = (ix as f32) * ROW_H;
                let target_a = target_row_alpha(ix, n);
                if ix + 1 == n {
                    let enter_offset = if n == 1 { 10.0 } else { 12.0 };
                    TrailRowLayout {
                        y: lerp(target_y + enter_offset, target_y, ease),
                        alpha: lerp(0.0, 1.0, ease),
                    }
                } else {
                    let from_y = ((ix + 1) as f32) * ROW_H;
                    let from_a = if ix + 2 == n { 0.92 } else { 0.68 };
                    TrailRowLayout {
                        y: lerp(from_y, target_y, ease),
                        alpha: lerp(from_a, target_a, ease),
                    }
                }
            })
            .collect();
        return TrailFrame {
            container_h: (n as f32) * ROW_H,
            exiting,
            rows,
        };
    }

    let from_n = prev_len.clamp(1, 3);
    let container_h = lerp((from_n as f32) * ROW_H, (n as f32) * ROW_H, ease);
    let rows = (0..n)
        .map(|ix| {
            let target_y = (ix as f32) * ROW_H;
            let target_a = target_row_alpha(ix, n);
            if ix + 1 == n {
                TrailRowLayout {
                    y: lerp(target_y + 10.0, target_y, ease),
                    alpha: lerp(0.0, 1.0, ease),
                }
            } else {
                let from_a = target_row_alpha(ix, from_n.max(ix + 1));
                TrailRowLayout {
                    y: target_y,
                    alpha: lerp(from_a, target_a, ease),
                }
            }
        })
        .collect();
    TrailFrame {
        container_h,
        exiting: None,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::{ROW_H, compute_trail_frame};

    #[test]
    fn shifted_three_row_trail_scrolls_back_and_fades_cleanly() {
        let start = compute_trail_frame(3, 3, true, true, 0.0);
        assert_eq!(start.container_h, 3.0 * ROW_H);
        let ex0 = start.exiting.unwrap();
        assert!((ex0.y - 0.0).abs() < 1e-4 && (ex0.alpha - 0.44).abs() < 1e-4);
        assert!((start.rows[0].y - ROW_H).abs() < 1e-4);
        assert!((start.rows[1].y - 2.0 * ROW_H).abs() < 1e-4);
        assert!(start.rows[2].y > 2.0 * ROW_H && start.rows[2].alpha < 0.01);

        let mid = compute_trail_frame(3, 3, true, true, 0.5);
        let ex_mid = mid.exiting.unwrap();
        assert!(ex_mid.y < 0.0 && ex_mid.alpha < 0.44 && ex_mid.alpha > 0.0);
        assert!(mid.rows[0].y > 0.0 && mid.rows[0].y < ROW_H);
        assert!(mid.rows[1].y > ROW_H && mid.rows[1].y < 2.0 * ROW_H);
        assert!(mid.rows[2].alpha > 0.5);

        let end = compute_trail_frame(3, 3, true, true, 1.0);
        assert!(end.exiting.is_none());
        assert!((end.rows[0].y - 0.0).abs() < 1e-4 && (end.rows[0].alpha - 0.44).abs() < 1e-4);
        assert!((end.rows[1].y - ROW_H).abs() < 1e-4 && (end.rows[1].alpha - 0.68).abs() < 1e-4);
        assert!((end.rows[2].y - 2.0 * ROW_H).abs() < 1e-4 && (end.rows[2].alpha - 1.0).abs() < 1e-4);
    }

    #[test]
    fn growing_trail_expands_height_and_dims_prior_rows() {
        let start = compute_trail_frame(2, 1, false, false, 0.0);
        assert!((start.container_h - ROW_H).abs() < 1e-4);
        assert!((start.rows[0].alpha - 1.0).abs() < 1e-4);
        assert!(start.rows[1].alpha < 0.01);

        let mid = compute_trail_frame(2, 1, false, false, 0.5);
        assert!(mid.container_h > ROW_H && mid.container_h < 2.0 * ROW_H);
        assert!(mid.rows[0].alpha < 1.0 && mid.rows[0].alpha > 0.68);
        assert!(mid.rows[1].alpha > 0.5);

        let end = compute_trail_frame(2, 1, false, false, 1.0);
        assert!((end.container_h - 2.0 * ROW_H).abs() < 1e-4);
        assert!((end.rows[0].alpha - 0.68).abs() < 1e-4);
        assert!((end.rows[1].alpha - 1.0).abs() < 1e-4);
    }
}
