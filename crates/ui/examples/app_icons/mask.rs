//! Distance fields are derived from the shipping artwork. The outer
//! silhouette and antialiasing always come from its original alpha.
use image::RgbaImage;

pub struct Mask {
    pub width: usize,
    pub coverage: Vec<f32>,
    pub mark: Vec<f32>,
    pub edge: Vec<f32>,
    pub bounds: (f32, f32),
}

impl Mask {
    pub fn new(icon: &RgbaImage, ring: bool) -> Self {
        let w = icon.width();
        let width = w as usize;
        let [r, g, b, _] = icon.get_pixel(w / 2, w / 6).0;
        let base = (r as f32 + g as f32 + b as f32) / 3.;
        let coverage: Vec<_> = icon
            .pixels()
            .map(|p| {
                let [r, g, b, a] = p.0;
                // Separate Orbit's coral ring from its bronze rim.
                let level = if ring {
                    (r as f32 - 155.) / 92.
                } else {
                    let l = (r as f32 + g as f32 + b as f32) / 3.;
                    (l - base) / (255. - base)
                };
                level.clamp(0., 1.) * a as f32 / 255.
            })
            .collect();
        let inset = (0..w / 2)
            .find(|&x| icon.get_pixel(x, w / 2)[3] >= 128)
            .unwrap_or(0) as f32;
        let mark = signed_distance(&coverage, width);
        let alpha: Vec<_> = icon.pixels().map(|p| p[3] as f32 / 255.).collect();
        let edge = signed_distance(&alpha, width);
        Self {
            width,
            coverage,
            mark,
            edge,
            bounds: (inset, w as f32 - 2. * inset),
        }
    }

    pub fn sample(&self, x: i32, y: i32) -> f32 {
        let clamp = |v: i32| v.clamp(0, self.width as i32 - 1) as usize;
        self.mark[clamp(y) * self.width + clamp(x)]
    }
}

fn signed_distance(coverage: &[f32], w: usize) -> Vec<f32> {
    let mut inside = distance_to(coverage, w, false);
    let outside = distance_to(coverage, w, true);
    for (i, distance) in inside.iter_mut().enumerate() {
        *distance -= outside[i];
    }
    inside
}

fn distance_to(coverage: &[f32], w: usize, foreground: bool) -> Vec<f32> {
    let mut d: Vec<_> = coverage
        .iter()
        .map(|&v| {
            let weight = if foreground { v } else { 1. - v };
            if weight < 0.01 { w as f32 } else { 1. - weight }
        })
        .collect();
    for reverse in [false, true] {
        for k in 0..d.len() {
            let i = if reverse { d.len() - k - 1 } else { k };
            let index = |offset: usize| if reverse { i + offset } else { i - offset };
            let mut best = d[i];
            if k % w != 0 {
                best = best.min(d[index(1)] + 1.);
            }
            if k >= w {
                best = best.min(d[index(w)] + 1.);
                if k % w != 0 {
                    best = best.min(d[index(w + 1)] + std::f32::consts::SQRT_2);
                }
                if k % w + 1 < w {
                    best = best.min(d[index(w - 1)] + std::f32::consts::SQRT_2);
                }
            }
            d[i] = best;
        }
    }
    d
}
