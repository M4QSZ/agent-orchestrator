//! Regenerate offline with cargo run -p orchestrator-ui --example app_icons.
//! An optional second repository path builds the four companion sets.
//! The desktop apps embed the results and never render filters on the UI thread.
mod finishes;
mod mask;

use finishes::Surface;
use image::{Rgba, RgbaImage, imageops};
use mask::Mask;
use std::path::{Path, PathBuf};

type Color = [f32; 3];

fn rgb(hex: u32) -> Color {
    [16, 8, 0].map(|shift| ((hex >> shift) & 255) as f32)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}

fn ramp(stops: &[u32], t: f32) -> Color {
    let pos = t.clamp(0., 1.) * (stops.len() - 1) as f32;
    let i = (pos as usize).min(stops.len() - 2);
    mix(rgb(stops[i]), rgb(stops[i + 1]), pos - i as f32)
}

const STYLES: [&str; 6] = [
    "candy",
    "hologram",
    "neon",
    "fluted",
    "schoolbook",
    "spectrum",
];

fn render(icon: &RgbaImage, mask: &Mask, style: &str) -> RgbaImage {
    let (inset, size) = mask.bounds;
    RgbaImage::from_fn(icon.width(), icon.height(), |x, y| {
        let alpha = icon.get_pixel(x, y)[3];
        if alpha == 0 {
            return Rgba([0; 4]);
        }
        let i = y as usize * mask.width + x as usize;
        let surface = Surface {
            x: (x as f32 + 0.5 - inset) / size,
            y: (y as f32 + 0.5 - inset) / size,
            d: mask.mark[i] / size,
            ink: mask.coverage[i],
            edge: mask.edge[i] / size,
            sample: |dx, dy| {
                let sx = x as i32 + (dx * size).round() as i32;
                let sy = y as i32 + (dy * size).round() as i32;
                mask.sample(sx, sy) / size
            },
        };
        let [r, g, b] = surface.paint(style).map(|v| v.round() as u8);
        Rgba([r, g, b, alpha])
    })
}

fn export(source: &Path, out: &Path, ring: bool) -> image::ImageResult<RgbaImage> {
    let icon = image::open(source)?.into_rgba8();
    assert_eq!(icon.width(), icon.height());
    let mask = Mask::new(&icon, ring);
    std::fs::create_dir_all(out)?;
    let mut row = RgbaImage::new(7 * 160, 160);
    let tile = |im: &RgbaImage| imageops::resize(im, 144, 144, imageops::FilterType::Lanczos3);
    imageops::overlay(&mut row, &tile(&icon), 8, 8);
    for (i, name) in STYLES.iter().enumerate() {
        let output = render(&icon, &mask, name);
        output.save(out.join(format!("{name}.png")))?;
        imageops::overlay(&mut row, &tile(&output), (i as i64 + 1) * 160 + 8, 8);
    }
    Ok(row)
}

fn main() -> image::ImageResult<()> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut rows = vec![export(
        &assets.join("cockpit-icon-512.png"),
        &assets.join("app-icons"),
        false,
    )?];
    if let Some(root) = std::env::args_os().nth(1) {
        let assets = PathBuf::from(root).join("assets");
        for product in ["cluster", "kepler", "tess", "orbit"] {
            let name = if product == "cluster" {
                "cockpit-icon-512"
            } else {
                product
            };
            rows.push(export(
                &assets.join(format!("{name}.png")),
                &assets.join("app-icons").join(product),
                product == "orbit",
            )?);
        }
    }
    if let Some(path) = std::env::var_os("ICON_PROOF") {
        let mut sheet =
            RgbaImage::from_pixel(1120, 160 * rows.len() as u32, Rgba([47, 49, 57, 255]));
        for (i, row) in rows.iter().enumerate() {
            imageops::overlay(&mut sheet, row, 0, i as i64 * 160);
        }
        sheet.save(path)?;
    }
    Ok(())
}
