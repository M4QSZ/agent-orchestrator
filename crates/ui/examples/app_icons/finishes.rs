use super::{Color, mix, ramp, rgb};

pub struct Surface<F: Fn(f32, f32) -> f32> {
    pub x: f32,
    pub y: f32,
    pub d: f32,
    pub ink: f32,
    pub edge: f32,
    pub sample: F,
}

fn glow(d: f32, width: f32) -> f32 {
    (-d.abs() / width).exp()
}

impl<F: Fn(f32, f32) -> f32> Surface<F> {
    pub fn paint(&self, style: &str) -> Color {
        let (x, y) = (self.x, self.y);
        let color = match style {
            "candy" => self.candy(),
            "hologram" => self.hologram(),
            "neon" => self.neon(),
            "fluted" => self.fluted(),
            "schoolbook" => self.schoolbook(),
            "spectrum" => self.spectrum(),
            _ => unreachable!(),
        };
        let rim = glow(self.edge - 0.006, 0.004);
        let specular = (1.3 - 0.55 * x - y).clamp(0., 1.);
        mix(color, rgb(0xffffff), rim * specular * 0.48)
    }

    fn sticker(&self, paper: Color, ink: Color, shadow: u32) -> Color {
        let offset = (self.sample)(-0.004, -0.026);
        let shade = glow((offset + 0.012).min(0.), 0.018);
        let base = mix(paper, rgb(shadow), shade * 0.40);
        let line = (self.d + 0.021) * 510.;
        mix(mix(base, rgb(0xfffdfa), line), ink, self.ink)
    }

    fn candy(&self) -> Color {
        let t = self.x * 0.32 + self.y * 0.68;
        let bg = ramp(&[0xffe0ec, 0xffc4d3, 0xc4adfc], t);
        let jelly = ramp(
            &[0x5845ff, 0xb354ed, 0xff5789, 0xff995e],
            self.x * 1.22 - self.y * 0.2,
        );
        let highlight = (self.sample)(-0.014, -0.027);
        let shine = glow(highlight, 0.012) * glow(self.d, 0.05);
        let ink = mix(jelly, rgb(0xffffff), shine * 0.62 + 0.07);
        self.sticker(bg, ink, 0x6332ad)
    }

    fn hologram(&self) -> Color {
        let t = (0.44 * self.x + self.y * 0.86 + (self.x * 5.).sin() * 0.10) * 0.82;
        let foil = ramp(
            &[
                0x88f0d1, 0xc0e8fc, 0xe6ccff, 0xffefd7, 0x90e9db, 0xabadff, 0xffbee0,
            ],
            t,
        );
        let glint = glow(self.x + 0.75 * self.y - 0.74, 0.12);
        let bg = mix(foil, rgb(0xffffff), glint * 0.78);
        let graphite = mix(rgb(0x0c1527), rgb(0x686374), glint * 0.85);
        let bevel = glow(self.d - 0.005, 0.003);
        let ink = mix(graphite, rgb(0xf7ffff), bevel * 0.63);
        mix(mix(bg, rgb(0xffffff), glow(self.d, 0.009)), ink, self.ink)
    }

    fn neon(&self) -> Color {
        let floor = glow(1. - self.y, 0.28) * (1. - self.x * 0.72);
        let base = mix(rgb(0x08062e), rgb(0x72104c), floor);
        let gas = ramp(
            &[0x44daff, 0x9761ff, 0xff37bc, 0xff568e],
            self.y * 1.55 - 0.25,
        );
        let tube = self.d - 0.009;
        let halo = glow(tube, 0.044) * 0.68 + glow(tube, 0.012) * 0.72;
        let filled = mix(base, gas, halo + self.ink * 0.12);
        mix(filled, rgb(0xfffaff), (0.009 - tube.abs()) * 390.)
    }

    fn fluted(&self) -> Color {
        let t = (self.x * 27.).fract();
        let wave = (t * std::f32::consts::TAU).sin();
        let d = (self.sample)(0.011 * wave, 0.);
        let base = ramp(&[0xffefdf, 0xe0eeff, 0xc7d1eb], self.y);
        let prismatic = ramp(&[0x5a42af, 0x16233e, 0x145685], self.x);
        let ink = mix(
            base,
            prismatic,
            0.78 * (d * 220. + 0.5).clamp(0., 1.) + 0.22 * self.ink,
        );
        let shade = mix(ink, rgb(0x132649), glow(t - 0.83, 0.13) * 0.27);
        mix(shade, rgb(0xffffff), glow(t - 0.15, 0.14) * 0.72)
    }

    fn schoolbook(&self) -> Color {
        let mut bg = mix(rgb(0xffefbc), rgb(0xffda89), self.y);
        let rule = glow((self.y * 12.).fract() - 0.5, 0.018);
        bg = mix(bg, rgb(0x739ecd), rule * 0.36);
        let t = self.x - self.y * 0.38;
        let paint = match t {
            ..0.19 => 0xff5950,
            ..0.34 => 0xffaa17,
            ..0.50 => 0x2db985,
            _ => 0x3257e3,
        };
        self.sticker(bg, rgb(paint), 0x945430)
    }

    fn spectrum(&self) -> Color {
        let t = self.x * 0.83 + (1. - self.y) * 0.4 - 0.11;
        let bg = mix(rgb(0x100738), rgb(0x24105e), self.y);
        let color = ramp(&[0xffd770, 0xff564c, 0xf42796, 0x9f36ff, 0x476bff], t);
        let side = mix(
            bg,
            rgb(0x5123ae),
            ((self.sample)(0., -0.028) + 0.004) * 400.,
        );
        mix(side, color, self.ink)
    }
}
