//! Procesamiento visual nativo `$0` para Canva Studio (Win/Mac/Linux):
//! 1. `remove_background`: recorte de fondo a PNG transparente (motor perceptual Rust + auto-upgrade a `rembg` si existe).
//! 2. `vectorize_to_canva_svg`: raster (logo/icono PNG/JPG) -> `.svg` 100% recoloreable en Canva (`<=5` colores planos, `evenodd`).
//! 3. `render_before_after`: comparativa visual lado a lado `ANTES` vs `DESPUÉS` (HTML HQ + fallback nativo Rust).

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use image::{GenericImageView, ImageBuffer, Rgba, RgbaImage, imageops::FilterType};
use serde::{Deserialize, Serialize};

use super::palette::{format_rgb, parse_rgb};
use super::render_html::find_headless_browser;
use super::svg_pack::{SvgValidation, validate_canva_svg};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct RemoveBgOptions {
    /// `"auto" | "studio" | "color" | "ai"`
    pub mode: String,
    /// Tolerancia perceptual de color (0..120, default 28).
    pub tolerance: f32,
    /// Suavizado de bordes en px (0..4, default 2).
    pub feather_px: u32,
    /// Color hex explícito a eliminar (opcional; si es None muestrea los bordes automáticamente).
    pub target_hex: Option<String>,
    /// Recortar márgenes transparentes sobrantes dejando 8px de aire.
    pub trim_transparent: bool,
}

impl Default for RemoveBgOptions {
    fn default() -> Self {
        Self {
            mode: "auto".into(),
            tolerance: 28.0,
            feather_px: 2,
            target_hex: None,
            trim_transparent: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveBgReport {
    pub input_path: String,
    pub output_path: String,
    pub engine: String,
    pub width: u32,
    pub height: u32,
    pub transparent_pct: f32,
    pub rembg_available: bool,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct VectorizeOptions {
    /// Máximo de colores planos (Canva exige `<=5` para activar los selectores de color nativos).
    pub max_colors: usize,
    /// Dimensión máxima de trazado (64..280, default 180).
    pub max_dim: u32,
    /// Quitar fondo sólido exterior automáticamente antes de vectorizar.
    pub strip_bg: bool,
    /// Tolerancia para quitar fondo (default 26).
    pub bg_tolerance: f32,
    /// Simplificación Ramer-Douglas-Peucker en px del grid (default 1.1).
    pub simplify_eps: f32,
}

impl Default for VectorizeOptions {
    fn default() -> Self {
        Self {
            max_colors: 4,
            max_dim: 180,
            strip_bg: true,
            bg_tolerance: 26.0,
            simplify_eps: 1.1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorizeSvgReport {
    pub input_path: String,
    pub output_path: String,
    pub width: u32,
    pub height: u32,
    pub color_count: usize,
    pub colors: Vec<String>,
    pub path_count: usize,
    pub svg_bytes: usize,
    pub validation: SvgValidation,
}

#[derive(Debug, Clone)]
pub struct BeforeAfterOptions {
    pub title: String,
    pub before_label: String,
    pub after_label: String,
    pub summary_note: String,
}

impl Default for BeforeAfterOptions {
    fn default() -> Self {
        Self {
            title: "Mejora de diseño · Canva Studio".into(),
            before_label: "ANTES".into(),
            after_label: "DESPUÉS".into(),
            summary_note: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeforeAfterReport {
    pub output_path: String,
    pub renderer: String,
    pub width: u32,
    pub height: u32,
}

/// Busca el binario CLI `rembg` en PATH (Windows, macOS, Linux) sin exigir su instalación.
pub fn find_rembg_executable() -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    let names: &[&str] = if cfg!(windows) {
        &["rembg.exe", "rembg.cmd", "rembg.bat"]
    } else {
        &["rembg"]
    };
    for dir in std::env::split_paths(&paths) {
        for n in names {
            let cand = dir.join(n);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

#[inline]
fn perceptual_dist(a: [u8; 3], b: [u8; 3]) -> f32 {
    let dr = a[0] as f32 - b[0] as f32;
    let dg = a[1] as f32 - b[1] as f32;
    let db = a[2] as f32 - b[2] as f32;
    let rmean = (a[0] as f32 + b[0] as f32) * 0.5;
    let wr = 2.0 + rmean / 256.0;
    let wg = 4.0;
    let wb = 2.0 + (255.0 - rmean) / 256.0;
    ((wr * dr * dr + wg * dg * dg + wb * db * db) / 9.0).sqrt()
}

/// Muestrea bordes de la imagen y devuelve hasta 3 colores dominantes del fondo + su varianza.
fn sample_border_seeds(img: &RgbaImage) -> (Vec<[u8; 3]>, f32) {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return (vec![[255, 255, 255]], 0.0);
    }
    let mut bins: HashMap<(u8, u8, u8), (u64, u64, u64, u64)> = HashMap::new();
    let step_x = (w / 120).max(1);
    let step_y = (h / 120).max(1);
    let mut samples: Vec<[u8; 3]> = Vec::new();

    let mut push_px = |px: Rgba<u8>| {
        if px[3] < 200 {
            return;
        }
        let rgb = [px[0], px[1], px[2]];
        samples.push(rgb);
        let key = (px[0] >> 4, px[1] >> 4, px[2] >> 4);
        let entry = bins.entry(key).or_insert((0, 0, 0, 0));
        entry.0 += px[0] as u64;
        entry.1 += px[1] as u64;
        entry.2 += px[2] as u64;
        entry.3 += 1;
    };

    for x in (0..w).step_by(step_x as usize) {
        push_px(*img.get_pixel(x, 0));
        push_px(*img.get_pixel(x, h - 1));
    }
    for y in (0..h).step_by(step_y as usize) {
        push_px(*img.get_pixel(0, y));
        push_px(*img.get_pixel(w - 1, y));
    }

    if bins.is_empty() {
        return (vec![[255, 255, 255]], 0.0);
    }

    let mut sorted: Vec<(u64, [u8; 3])> = bins
        .into_values()
        .map(|(r, g, b, c)| (c, [(r / c) as u8, (g / c) as u8, (b / c) as u8]))
        .collect();
    sorted.sort_by(|a, b| b.0.cmp(&a.0));

    let total: u64 = sorted.iter().map(|(c, _)| *c).sum();
    let mut seeds: Vec<[u8; 3]> = Vec::new();
    for (count, col) in sorted {
        if seeds.is_empty() || (count * 100 >= total * 12 && seeds.len() < 3) {
            if seeds.iter().all(|s| perceptual_dist(*s, col) > 14.0) {
                seeds.push(col);
            }
        }
    }
    if seeds.is_empty() {
        seeds.push([255, 255, 255]);
    }

    // Varianza media respecto al seed más cercano (mide si el fondo es liso o foto compleja)
    let avg_dev = if samples.is_empty() {
        0.0
    } else {
        let sum: f32 = samples
            .iter()
            .map(|&s| {
                seeds
                    .iter()
                    .map(|&seed| perceptual_dist(s, seed))
                    .fold(f32::MAX, f32::min)
            })
            .sum();
        sum / samples.len() as f32
    };

    (seeds, avg_dev)
}

fn try_rembg_cli(rembg_bin: &Path, input: &Path, output: &Path) -> Result<(), String> {
    if cfg!(test) {
        return Err("rembg skipped in unit tests".into());
    }
    let mut cmd = Command::new(rembg_bin);
    cmd.args([
        "i",
        &input.to_string_lossy(),
        &output.to_string_lossy(),
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let st = cmd.status().map_err(|e| format!("Error ejecutando rembg: {e}"))?;
    if !st.success() || !output.is_file() {
        return Err(format!("rembg salió con estado {st:?}"));
    }
    Ok(())
}

fn strip_bg_rgba(img: &RgbaImage, opts: &RemoveBgOptions) -> RgbaImage {
    let (w, h) = img.dimensions();
    let total = (w as usize) * (h as usize);
    if total == 0 {
        return img.clone();
    }

    let seeds: Vec<[u8; 3]> = if let Some(ref hex) = opts.target_hex {
        let (r, g, b) = parse_rgb(hex);
        vec![[r, g, b]]
    } else {
        sample_border_seeds(img).0
    };
    let tol = opts.tolerance.clamp(4.0, 120.0);
    let soft_tol = tol * 1.55;
    let grad_tol = (tol * 0.55).max(8.0);

    let min_seed_dist = |rgb: [u8; 3]| -> (f32, [u8; 3]) {
        let mut best_d = f32::MAX;
        let mut best_s = seeds[0];
        for &s in &seeds {
            let d = perceptual_dist(rgb, s);
            if d < best_d {
                best_d = d;
                best_s = s;
            }
        }
        (best_d, best_s)
    };

    let mut is_bg = vec![false; total];
    let mut visited = vec![false; total];
    let mut queue: VecDeque<(u32, u32)> = VecDeque::new();

    let try_seed = |x: u32, y: u32, visited: &mut [bool], is_bg: &mut [bool], q: &mut VecDeque<(u32, u32)>| {
        let idx = (y as usize) * (w as usize) + (x as usize);
        if visited[idx] {
            return;
        }
        let px = img.get_pixel(x, y);
        let (d, _) = min_seed_dist([px[0], px[1], px[2]]);
        if px[3] < 24 || d <= tol * 1.15 {
            visited[idx] = true;
            is_bg[idx] = true;
            q.push_back((x, y));
        }
    };

    if opts.mode.eq_ignore_ascii_case("color") {
        // Modo chroma/color global: borra cualquier píxel que coincida con el color objetivo (incl. huecos internos)
        for y in 0..h {
            for x in 0..w {
                let px = img.get_pixel(x, y);
                let (d, _) = min_seed_dist([px[0], px[1], px[2]]);
                if px[3] < 24 || d <= tol {
                    is_bg[(y as usize) * (w as usize) + (x as usize)] = true;
                }
            }
        }
    } else {
        // BFS desde los 4 bordes para proteger colores blancos/claros dentro del sujeto
        for x in 0..w {
            try_seed(x, 0, &mut visited, &mut is_bg, &mut queue);
            try_seed(x, h - 1, &mut visited, &mut is_bg, &mut queue);
        }
        for y in 0..h {
            try_seed(0, y, &mut visited, &mut is_bg, &mut queue);
            try_seed(w - 1, y, &mut visited, &mut is_bg, &mut queue);
        }
        let dirs: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
        while let Some((cx, cy)) = queue.pop_front() {
            let cur_px = img.get_pixel(cx, cy);
            let cur_rgb = [cur_px[0], cur_px[1], cur_px[2]];
            for (dx, dy) in dirs {
                let nx = cx as i32 + dx;
                let ny = cy as i32 + dy;
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                    continue;
                }
                let ux = nx as u32;
                let uy = ny as u32;
                let nidx = (uy as usize) * (w as usize) + (ux as usize);
                if visited[nidx] {
                    continue;
                }
                let npx = img.get_pixel(ux, uy);
                let nrgb = [npx[0], npx[1], npx[2]];
                let (d_seed, _) = min_seed_dist(nrgb);
                let d_local = perceptual_dist(cur_rgb, nrgb);
                if npx[3] < 24 || d_seed <= tol || (d_seed <= soft_tol && d_local <= grad_tol) {
                    visited[nidx] = true;
                    is_bg[nidx] = true;
                    queue.push_back((ux, uy));
                }
            }
        }
    }

    let mut out = img.clone();
    // Aplicar transparencia + descontaminación de borde en píxeles fronterizos
    for y in 0..h {
        for x in 0..w {
            let idx = (y as usize) * (w as usize) + (x as usize);
            if is_bg[idx] {
                out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                continue;
            }
            // Comprobar si toca un píxel de fondo para transición suave (anti-halo)
            let touches_bg = (x > 0 && is_bg[idx - 1])
                || (x + 1 < w && is_bg[idx + 1])
                || (y > 0 && is_bg[idx - w as usize])
                || (y + 1 < h && is_bg[idx + w as usize]);
            if touches_bg {
                let px = *out.get_pixel(x, y);
                let (d, seed) = min_seed_dist([px[0], px[1], px[2]]);
                if d < soft_tol {
                    let frac = ((d - tol * 0.65) / (soft_tol - tol * 0.65).max(1.0)).clamp(0.12, 1.0);
                    let new_a = (px[3] as f32 * frac).round().clamp(0.0, 255.0) as u8;
                    // Descontaminación suave del halo de fondo
                    let decontam = |c: u8, bg: u8| -> u8 {
                        if frac > 0.25 {
                            (((c as f32 - (1.0 - frac) * bg as f32) / frac).round()).clamp(0.0, 255.0) as u8
                        } else {
                            c
                        }
                    };
                    out.put_pixel(
                        x,
                        y,
                        Rgba([
                            decontam(px[0], seed[0]),
                            decontam(px[1], seed[1]),
                            decontam(px[2], seed[2]),
                            new_a,
                        ]),
                    );
                }
            }
        }
    }

    // Feathering ligero solo en el canal alfa de bordes
    if opts.feather_px > 0 {
        let passes = opts.feather_px.min(3);
        for _ in 0..passes {
            let alpha_snap: Vec<u8> = out.pixels().map(|p| p[3]).collect();
            for y in 1..h.saturating_sub(1) {
                for x in 1..w.saturating_sub(1) {
                    let idx = (y as usize) * (w as usize) + (x as usize);
                    let a = alpha_snap[idx];
                    if a == 0 {
                        continue;
                    }
                    let nb = [
                        alpha_snap[idx - 1],
                        alpha_snap[idx + 1],
                        alpha_snap[idx - w as usize],
                        alpha_snap[idx + w as usize],
                    ];
                    if nb.iter().any(|&v| v < 220) {
                        let avg = (a as u32 * 4 + nb.iter().map(|&v| v as u32).sum::<u32>()) / 8;
                        let px = out.get_pixel_mut(x, y);
                        px[3] = avg.min(a as u32) as u8;
                    }
                }
            }
        }
    }

    if opts.trim_transparent {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0u32, 0u32);
        for y in 0..h {
            for x in 0..w {
                if out.get_pixel(x, y)[3] > 12 {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
        if max_x >= min_x && max_y >= min_y {
            let pad = 8u32;
            let cx0 = min_x.saturating_sub(pad);
            let cy0 = min_y.saturating_sub(pad);
            let cw = ((max_x + pad + 1).min(w)).saturating_sub(cx0).max(1);
            let ch = ((max_y + pad + 1).min(h)).saturating_sub(cy0).max(1);
            return image::imageops::crop_imm(&out, cx0, cy0, cw, ch).to_image();
        }
    }

    out
}

/// Elimina el fondo de una imagen generando PNG transparente (motor nativo Rust + auto-upgrade `rembg`).
pub fn remove_background(
    input_path: &Path,
    output_path: &Path,
    opts: &RemoveBgOptions,
) -> Result<RemoveBgReport, String> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear carpeta `{}`: {e}", parent.display()))?;
    }

    let dyn_img = image::open(input_path)
        .map_err(|e| format!("No se pudo abrir imagen `{}`: {e}", input_path.display()))?;
    let rgba = dyn_img.to_rgba8();
    let (_, border_var) = sample_border_seeds(&rgba);
    let rembg_bin = find_rembg_executable();

    let want_ai = opts.mode.eq_ignore_ascii_case("ai")
        || (opts.mode.eq_ignore_ascii_case("auto") && border_var > 22.0 && rembg_bin.is_some());

    if want_ai
        && let Some(ref bin) = rembg_bin
        && try_rembg_cli(bin, input_path, output_path).is_ok()
    {
        let res_img = image::open(output_path)
            .map_err(|e| format!("Error leyendo salida de rembg: {e}"))?
            .to_rgba8();
        let (rw, rh) = res_img.dimensions();
        let transp = res_img.pixels().filter(|p| p[3] < 24).count();
        let pct = if rw * rh > 0 {
            (transp as f32 * 100.0) / ((rw * rh) as f32)
        } else {
            0.0
        };
        return Ok(RemoveBgReport {
            input_path: input_path.display().to_string(),
            output_path: output_path.display().to_string(),
            engine: "rembg_ai".into(),
            width: rw,
            height: rh,
            transparent_pct: (pct * 10.0).round() / 10.0,
            rembg_available: true,
            note: "Fondo eliminado con modelo IA local (`rembg`) en PNG transparente.".into(),
        });
    }

    let cutout = strip_bg_rgba(&rgba, opts);
    let (cw, ch) = cutout.dimensions();
    let transp = cutout.pixels().filter(|p| p[3] < 24).count();
    let pct = if cw * ch > 0 {
        (transp as f32 * 100.0) / ((cw * ch) as f32)
    } else {
        0.0
    };
    cutout
        .save(output_path)
        .map_err(|e| format!("No se pudo guardar PNG transparente `{}`: {e}", output_path.display()))?;

    let note = if border_var > 24.0 && rembg_bin.is_none() {
        "Recorte aplicado con motor nativo Rust ($0). Para fotos con fondo muy complejo puedes usar `remove-background` de Canva MCP (Pro) o instalar `rembg`.".into()
    } else {
        "Fondo eliminado limpiamente con motor nativo Rust ($0, bordes suavizados sin halo).".into()
    };

    Ok(RemoveBgReport {
        input_path: input_path.display().to_string(),
        output_path: output_path.display().to_string(),
        engine: "rust_perceptual_cutout".into(),
        width: cw,
        height: ch,
        transparent_pct: (pct * 10.0).round() / 10.0,
        rembg_available: rembg_bin.is_some(),
        note,
    })
}

/// Ramer-Douglas-Peucker simplification for closed polygon ring.
fn point_line_dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-6 {
        return ((p.0 - a.0).powi(2) + (p.1 - a.1).powi(2)).sqrt();
    }
    ((dy * p.0 - dx * p.1 + b.0 * a.1 - b.1 * a.0).abs()) / len_sq.sqrt()
}

fn rdp_open(pts: &[(f32, f32)], eps: f32) -> Vec<(f32, f32)> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let first = pts[0];
    let last = pts[pts.len() - 1];
    let mut max_d = 0.0f32;
    let mut max_i = 0usize;
    for (i, &p) in pts.iter().enumerate().skip(1).take(pts.len() - 2) {
        let d = point_line_dist(p, first, last);
        if d > max_d {
            max_d = d;
            max_i = i;
        }
    }
    if max_d > eps {
        let mut left = rdp_open(&pts[..=max_i], eps);
        let right = rdp_open(&pts[max_i..], eps);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![first, last]
    }
}

fn simplify_closed_ring(ring: &[(i32, i32)], eps: f32) -> Vec<(f32, f32)> {
    if ring.len() < 3 {
        return Vec::new();
    }
    // 1. Quitar vértices colineales exactos del grid de píxeles
    let mut corners: Vec<(f32, f32)> = Vec::with_capacity(ring.len());
    let n = ring.len();
    for i in 0..n {
        let prev = ring[(i + n - 1) % n];
        let cur = ring[i];
        let next = ring[(i + 1) % n];
        let dx1 = cur.0 - prev.0;
        let dy1 = cur.1 - prev.1;
        let dx2 = next.0 - cur.0;
        let dy2 = next.1 - cur.1;
        if dx1 * dy2 != dy1 * dx2 {
            corners.push((cur.0 as f32, cur.1 as f32));
        }
    }
    if corners.len() < 3 {
        return Vec::new();
    }
    // 2. Partir por el vértice más lejano al primero y aplicar RDP en ambas mitades
    let p0 = corners[0];
    let mut far_i = 1usize;
    let mut far_d = -1.0f32;
    for (i, &p) in corners.iter().enumerate().skip(1) {
        let d = (p.0 - p0.0).powi(2) + (p.1 - p0.1).powi(2);
        if d > far_d {
            far_d = d;
            far_i = i;
        }
    }
    let half1 = rdp_open(&corners[..=far_i], eps);
    let mut second_slice = corners[far_i..].to_vec();
    second_slice.push(p0);
    let half2 = rdp_open(&second_slice, eps);

    let mut merged = half1;
    merged.pop();
    merged.extend(half2);
    if merged.len() > 1 {
        merged.pop();
    }
    merged
}

fn ring_area_abs(pts: &[(f32, f32)]) -> f32 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0f32;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        sum += a.0 * b.1 - b.0 * a.1;
    }
    (sum * 0.5).abs()
}

fn ring_to_svg_subpath(pts: &[(f32, f32)], scale_x: f32, scale_y: f32) -> String {
    let n = pts.len();
    if n < 3 {
        return String::new();
    }
    let scaled: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (x * scale_x, y * scale_y)).collect();
    let mid = |a: (f32, f32), b: (f32, f32)| -> (f32, f32) { ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5) };
    let is_sharp_corner = |prev: (f32, f32), cur: (f32, f32), next: (f32, f32)| -> bool {
        let v1 = (prev.0 - cur.0, prev.1 - cur.1);
        let v2 = (next.0 - cur.0, next.1 - cur.1);
        let l1 = (v1.0 * v1.0 + v1.1 * v1.1).sqrt();
        let l2 = (v2.0 * v2.0 + v2.1 * v2.1).sqrt();
        if l1 < 1e-3 || l2 < 1e-3 {
            return true;
        }
        let cos_a = ((v1.0 * v2.0 + v1.1 * v2.1) / (l1 * l2)).clamp(-1.0, 1.0);
        // Ángulo <= 110° -> esquina nítida (rectángulos, estrellas, letras)
        cos_a > -0.34
    };

    let start = mid(scaled[n - 1], scaled[0]);
    let mut d = format!("M{:.1} {:.1}", start.0, start.1);
    for i in 0..n {
        let prev = scaled[(i + n - 1) % n];
        let cur = scaled[i];
        let next = scaled[(i + 1) % n];
        let m_next = mid(cur, next);
        if is_sharp_corner(prev, cur, next) {
            d.push_str(&format!(" L{:.1} {:.1} L{:.1} {:.1}", cur.0, cur.1, m_next.0, m_next.1));
        } else {
            d.push_str(&format!(" Q{:.1} {:.1} {:.1} {:.1}", cur.0, cur.1, m_next.0, m_next.1));
        }
    }
    d.push('Z');
    d
}

/// Traza todos los contornos cerrados (exteriores y huecos) de una máscara booleana `w x h`.
fn trace_mask_contours(mask: &[bool], w: usize, h: usize) -> Vec<Vec<(i32, i32)>> {
    let at = |x: i32, y: i32| -> bool {
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            false
        } else {
            mask[(y as usize) * w + (x as usize)]
        }
    };

    // Half-edges orientados en sentido horario alrededor de los píxeles activos
    let mut adj: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            if !at(x, y) {
                continue;
            }
            if !at(x, y - 1) {
                adj.entry((x, y)).or_default().push((x + 1, y));
            }
            if !at(x + 1, y) {
                adj.entry((x + 1, y)).or_default().push((x + 1, y + 1));
            }
            if !at(x, y + 1) {
                adj.entry((x + 1, y + 1)).or_default().push((x, y + 1));
            }
            if !at(x - 1, y) {
                adj.entry((x, y + 1)).or_default().push((x, y));
            }
        }
    }

    let mut loops = Vec::new();
    let mut keys: Vec<(i32, i32)> = adj.keys().copied().collect();
    keys.sort_unstable();

    for start in keys {
        loop {
            let next_opt = adj.get_mut(&start).and_then(|v| v.pop());
            let Some(mut cur) = next_opt else {
                break;
            };
            let mut ring = vec![start];
            let mut guard = 0usize;
            while cur != start && guard < w * h * 4 {
                ring.push(cur);
                let Some(nxt) = adj.get_mut(&cur).and_then(|v| v.pop()) else {
                    break;
                };
                cur = nxt;
                guard += 1;
            }
            if cur == start && ring.len() >= 4 {
                loops.push(ring);
            }
        }
    }
    loops
}

/// Cuantización k-means determinista (`1..=5` colores) para SVG recoloreable en Canva.
fn quantize_colors_canva(pixels: &[[u8; 3]], k_max: usize) -> Vec<[u8; 3]> {
    if pixels.is_empty() {
        return vec![[35, 31, 30]];
    }
    let k = k_max.clamp(1, 5);
    // Histograma inicial en buckets 16x16x16 para velocidad O(N)
    let mut bins: HashMap<(u8, u8, u8), (u64, u64, u64, u64)> = HashMap::new();
    for &[r, g, b] in pixels {
        let e = bins.entry((r >> 4, g >> 4, b >> 4)).or_insert((0, 0, 0, 0));
        e.0 += r as u64;
        e.1 += g as u64;
        e.2 += b as u64;
        e.3 += 1;
    }
    let mut weighted: Vec<(u64, [u8; 3])> = bins
        .into_values()
        .map(|(r, g, b, c)| (c, [(r / c) as u8, (g / c) as u8, (b / c) as u8]))
        .collect();
    weighted.sort_by(|a, b| b.0.cmp(&a.0));

    // K-means++ determinista (elige primero el más frecuente, luego los más distantes ponderados)
    let mut centers: Vec<[f32; 3]> = vec![[
        weighted[0].1[0] as f32,
        weighted[0].1[1] as f32,
        weighted[0].1[2] as f32,
    ]];
    while centers.len() < k && centers.len() < weighted.len() {
        let mut best_score = -1.0f64;
        let mut best_col = weighted[0].1;
        for &(cnt, col) in &weighted {
            let min_d = centers
                .iter()
                .map(|c| perceptual_dist(col, [c[0] as u8, c[1] as u8, c[2] as u8]))
                .fold(f32::MAX, f32::min);
            if min_d < 24.0 {
                continue;
            }
            let score = (min_d as f64) * (min_d as f64) * (cnt as f64).sqrt();
            if score > best_score {
                best_score = score;
                best_col = col;
            }
        }
        if best_score <= 0.0 {
            break;
        }
        centers.push([best_col[0] as f32, best_col[1] as f32, best_col[2] as f32]);
    }

    // 10 iteraciones Lloyd ponderadas
    for _ in 0..10 {
        let mut sums = vec![[0.0f64; 3]; centers.len()];
        let mut counts = vec![0.0f64; centers.len()];
        for &(cnt, col) in &weighted {
            let mut bi = 0usize;
            let mut bd = f32::MAX;
            for (ci, c) in centers.iter().enumerate() {
                let d = perceptual_dist(col, [c[0] as u8, c[1] as u8, c[2] as u8]);
                if d < bd {
                    bd = d;
                    bi = ci;
                }
            }
            let w = cnt as f64;
            sums[bi][0] += col[0] as f64 * w;
            sums[bi][1] += col[1] as f64 * w;
            sums[bi][2] += col[2] as f64 * w;
            counts[bi] += w;
        }
        for (ci, c) in centers.iter_mut().enumerate() {
            if counts[ci] > 0.0 {
                c[0] = (sums[ci][0] / counts[ci]) as f32;
                c[1] = (sums[ci][1] / counts[ci]) as f32;
                c[2] = (sums[ci][2] / counts[ci]) as f32;
            }
        }
    }

    // Fusionar colores demasiado cercanos (<20) para SVGs ultra limpios
    let mut final_cols: Vec<[u8; 3]> = Vec::new();
    for c in centers {
        let rgb = [
            c[0].round().clamp(0.0, 255.0) as u8,
            c[1].round().clamp(0.0, 255.0) as u8,
            c[2].round().clamp(0.0, 255.0) as u8,
        ];
        if final_cols.iter().all(|&existing| perceptual_dist(existing, rgb) >= 20.0) {
            final_cols.push(rgb);
        }
    }
    if final_cols.is_empty() {
        final_cols.push(weighted[0].1);
    }
    final_cols.truncate(5);
    final_cols
}

/// Convierte un logo/icono/ilustración PNG/JPG en `.svg` 100% recoloreable en Canva (`<=5` colores planos).
pub fn vectorize_to_canva_svg(
    input_path: &Path,
    output_path: &Path,
    opts: &VectorizeOptions,
) -> Result<VectorizeSvgReport, String> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear carpeta `{}`: {e}", parent.display()))?;
    }

    let dyn_img = image::open(input_path)
        .map_err(|e| format!("No se pudo abrir imagen `{}`: {e}", input_path.display()))?;
    let (orig_w, orig_h) = dyn_img.dimensions();
    if orig_w == 0 || orig_h == 0 {
        return Err("La imagen de entrada está vacía.".into());
    }

    // Redimensionar a grid de trazado limpio
    let max_dim = opts.max_dim.clamp(48, 280);
    let (gw, gh) = if orig_w.max(orig_h) > max_dim {
        let s = max_dim as f32 / orig_w.max(orig_h) as f32;
        (
            (orig_w as f32 * s).round().max(16.0) as u32,
            (orig_h as f32 * s).round().max(16.0) as u32,
        )
    } else {
        (orig_w, orig_h)
    };
    let mut work = dyn_img.resize_exact(gw, gh, FilterType::Triangle).to_rgba8();

    // Si la imagen es opaca y `strip_bg=true`, eliminar fondo exterior automáticamente
    let has_alpha = work.pixels().any(|p| p[3] < 200);
    if opts.strip_bg && !has_alpha {
        work = strip_bg_rgba(
            &work,
            &RemoveBgOptions {
                mode: "studio".into(),
                tolerance: opts.bg_tolerance,
                feather_px: 0,
                target_hex: None,
                trim_transparent: false,
            },
        );
    }

    let visible_rgb: Vec<[u8; 3]> = work
        .pixels()
        .filter(|p| p[3] >= 128)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    if visible_rgb.is_empty() {
        return Err("No quedaron píxeles visibles para vectorizar (prueba `strip_bg:false` o menor tolerancia).".into());
    }

    let palette = quantize_colors_canva(&visible_rgb, opts.max_colors.clamp(1, 5));
    let w_us = gw as usize;
    let h_us = gh as usize;

    // Asignar cada píxel visible a su índice de color más cercano
    let mut labels: Vec<Option<usize>> = vec![None; w_us * h_us];
    let mut color_counts = vec![0usize; palette.len()];
    for y in 0..h_us {
        for x in 0..w_us {
            let px = work.get_pixel(x as u32, y as u32);
            if px[3] < 128 {
                continue;
            }
            let rgb = [px[0], px[1], px[2]];
            let mut best_i = 0usize;
            let mut best_d = f32::MAX;
            for (ci, &col) in palette.iter().enumerate() {
                let d = perceptual_dist(rgb, col);
                if d < best_d {
                    best_d = d;
                    best_i = ci;
                }
            }
            labels[y * w_us + x] = Some(best_i);
            color_counts[best_i] += 1;
        }
    }

    // Ordenar capas por área descendente (las más grandes atrás)
    let mut order: Vec<usize> = (0..palette.len()).filter(|&i| color_counts[i] > 0).collect();
    order.sort_by(|&a, &b| color_counts[b].cmp(&color_counts[a]));

    let vb_w = orig_w.min(1200) as f32;
    let vb_h = (vb_w * orig_h as f32 / orig_w.max(1) as f32).round().max(16.0);
    let sx = vb_w / gw as f32;
    let sy = vb_h / gh as f32;

    let mut path_elements = Vec::new();
    let mut used_colors = Vec::new();
    let min_area = 2.0f32;

    for ci in order {
        let mask: Vec<bool> = labels.iter().map(|&l| l == Some(ci)).collect();
        let raw_loops = trace_mask_contours(&mask, w_us, h_us);
        let mut combined_d = String::new();
        for ring in raw_loops {
            let simp = simplify_closed_ring(&ring, opts.simplify_eps.clamp(0.4, 3.0));
            if ring_area_abs(&simp) < min_area {
                continue;
            }
            let sub = ring_to_svg_subpath(&simp, sx, sy);
            if !sub.is_empty() {
                if !combined_d.is_empty() {
                    combined_d.push(' ');
                }
                combined_d.push_str(&sub);
            }
        }
        if !combined_d.is_empty() {
            let hex = format_rgb(palette[ci][0], palette[ci][1], palette[ci][2]);
            used_colors.push(hex.clone());
            path_elements.push(format!(
                r#"  <path fill="{hex}" fill-rule="evenodd" d="{combined_d}"/>"#
            ));
        }
    }

    if path_elements.is_empty() {
        return Err("No se pudieron trazar contornos vectoriales válidos para esta imagen.".into());
    }

    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {:.0} {:.0}\" fill=\"none\">\n{}\n</svg>\n",
        vb_w,
        vb_h,
        path_elements.join("\n")
    );
    fs::write(output_path, &svg)
        .map_err(|e| format!("No se pudo guardar SVG `{}`: {e}", output_path.display()))?;

    let fname = output_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("vector.svg");
    let validation = validate_canva_svg(fname, &svg);

    Ok(VectorizeSvgReport {
        input_path: input_path.display().to_string(),
        output_path: output_path.display().to_string(),
        width: vb_w.round() as u32,
        height: vb_h.round() as u32,
        color_count: used_colors.len(),
        colors: used_colors,
        path_count: path_elements.len(),
        svg_bytes: svg.len(),
        validation,
    })
}

fn percent_encode_file_path(clean: &str) -> String {
    let mut out = String::with_capacity(clean.len() + 16);
    let bytes = clean.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        let is_drive_colon = idx == 1 && b == b':' && bytes[0].is_ascii_alphabetic();
        if b.is_ascii_alphanumeric()
            || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~')
            || is_drive_colon
        {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn path_to_file_url(p: &Path) -> String {
    let abs = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let raw = abs.to_string_lossy().replace('\\', "/");
    let clean = raw.strip_prefix("//?/").unwrap_or(&raw);
    let encoded = percent_encode_file_path(clean);
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

fn html_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn render_before_after_html(
    before_path: &Path,
    after_path: &Path,
    out_path: &Path,
    opts: &BeforeAfterOptions,
) -> Result<(u32, u32), String> {
    if cfg!(test) {
        return Err("headless browser skipped in unit tests".into());
    }
    let Some(browser) = find_headless_browser() else {
        return Err("no headless browser".into());
    };
    let w = 1600u32;
    let h = 980u32;
    let before_url = html_esc(&path_to_file_url(before_path));
    let after_url = html_esc(&path_to_file_url(after_path));
    let note_html = if opts.summary_note.trim().is_empty() {
        String::new()
    } else {
        format!(r#"<div class="note">{}</div>"#, html_esc(&opts.summary_note))
    };

    let html = format!(
        r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8"/>
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{
    width: {w}px; height: {h}px; overflow: hidden;
    background: linear-gradient(135deg, #121418 0%, #1C2027 100%);
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    color: #F4F5F7; display: flex; flex-direction: column; padding: 34px 44px;
  }}
  .hdr {{ display: flex; justify-content: space-between; align-items: baseline; margin-bottom: 22px; }}
  .title {{ font-size: 26px; font-weight: 700; letter-spacing: -0.02em; }}
  .note {{ font-size: 14px; color: #A6B0BF; }}
  .grid {{ flex: 1; display: grid; grid-template-columns: 1fr 44px 1fr; gap: 14px; align-items: center; min-height: 0; }}
  .card {{
    height: 100%; background: #1B1E24; border: 1px solid rgba(255,255,255,0.09);
    border-radius: 18px; padding: 18px; display: flex; flex-direction: column; gap: 12px;
    box-shadow: 0 20px 44px rgba(0,0,0,0.35); min-height: 0;
  }}
  .card.after {{ border-color: rgba(46, 204, 113, 0.35); }}
  .pill {{
    align-self: flex-start; font-size: 12px; font-weight: 700; letter-spacing: 0.06em;
    padding: 5px 12px; border-radius: 999px;
  }}
  .pill.before {{ background: rgba(255,255,255,0.10); color: #D1D6DF; }}
  .pill.after {{ background: rgba(34, 197, 94, 0.22); color: #86EFAC; }}
  .frame {{
    flex: 1; min-height: 0; display: flex; align-items: center; justify-content: center;
    background: #101216; border-radius: 12px; overflow: hidden; padding: 10px;
  }}
  .frame img {{ max-width: 100%; max-height: 100%; object-fit: contain; border-radius: 8px; }}
  .arrow {{
    display: flex; align-items: center; justify-content: center;
    width: 44px; height: 44px; border-radius: 999px;
    background: rgba(255,255,255,0.08); color: #86EFAC; font-size: 22px; font-weight: 700;
  }}
</style>
</head>
<body>
  <div class="hdr">
    <div class="title">{title}</div>
    {note_html}
  </div>
  <div class="grid">
    <div class="card">
      <div class="pill before">{before_label}</div>
      <div class="frame"><img src="{before_url}"/></div>
    </div>
    <div class="arrow">&#8594;</div>
    <div class="card after">
      <div class="pill after">{after_label}</div>
      <div class="frame"><img src="{after_url}"/></div>
    </div>
  </div>
</body>
</html>"#,
        title = html_esc(&opts.title),
        before_label = html_esc(&opts.before_label),
        after_label = html_esc(&opts.after_label),
    );

    let tmp_dir = std::env::temp_dir().join(format!("cockpit_canva_ba_{}", std::process::id()));
    let _ = fs::create_dir_all(&tmp_dir);
    let html_path = tmp_dir.join("before_after.html");
    fs::write(&html_path, html).map_err(|e| e.to_string())?;
    let url = path_to_file_url(&html_path);

    let mut cmd = Command::new(&browser);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--no-sandbox",
        "--hide-scrollbars",
        &format!("--window-size={w},{h}"),
        &format!("--screenshot={}", out_path.display()),
        &url,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let st = cmd.status().map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&tmp_dir);
    if !st.success() || !out_path.is_file() {
        return Err(format!("browser screenshot failed: {st:?}"));
    }
    Ok((w, h))
}

fn fit_contain(img: &RgbaImage, max_w: u32, max_h: u32) -> RgbaImage {
    let (iw, ih) = img.dimensions();
    if iw == 0 || ih == 0 {
        return RgbaImage::new(1, 1);
    }
    let s = (max_w as f32 / iw as f32).min(max_h as f32 / ih as f32).min(1.0);
    let nw = (iw as f32 * s).round().max(1.0) as u32;
    let nh = (ih as f32 * s).round().max(1.0) as u32;
    image::imageops::resize(img, nw, nh, FilterType::Triangle)
}

fn fill_rect(canvas: &mut RgbaImage, x0: u32, y0: u32, rw: u32, rh: u32, col: Rgba<u8>) {
    let (cw, ch) = canvas.dimensions();
    for y in y0..y0.saturating_add(rh).min(ch) {
        for x in x0..x0.saturating_add(rw).min(cw) {
            canvas.put_pixel(x, y, col);
        }
    }
}

/// Genera imagen comparativa lado a lado `ANTES` vs `DESPUÉS` (HTML HQ si hay Chrome/Edge, fallback Rust puro).
pub fn render_before_after(
    before_path: &Path,
    after_path: &Path,
    out_path: &Path,
    opts: &BeforeAfterOptions,
) -> Result<BeforeAfterReport, String> {
    if !before_path.is_file() {
        return Err(format!("No existe imagen `before`: `{}`", before_path.display()));
    }
    if !after_path.is_file() {
        return Err(format!("No existe imagen `after`: `{}`", after_path.display()));
    }
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear carpeta `{}`: {e}", parent.display()))?;
    }

    if let Ok((w, h)) = render_before_after_html(before_path, after_path, out_path, opts) {
        return Ok(BeforeAfterReport {
            output_path: out_path.display().to_string(),
            renderer: "headless_html".into(),
            width: w,
            height: h,
        });
    }

    // Fallback 100% Rust puro
    let before_img = image::open(before_path)
        .map_err(|e| format!("Error abriendo `before`: {e}"))?
        .to_rgba8();
    let after_img = image::open(after_path)
        .map_err(|e| format!("Error abriendo `after`: {e}"))?
        .to_rgba8();

    let w = 1520u32;
    let h = 920u32;
    let mut canvas: RgbaImage = ImageBuffer::from_pixel(w, h, Rgba([22, 24, 29, 255]));
    // Tarjetas izquierda y derecha
    fill_rect(&mut canvas, 36, 56, 700, 828, Rgba([32, 35, 42, 255]));
    fill_rect(&mut canvas, 784, 56, 700, 828, Rgba([32, 35, 42, 255]));
    // Franja superior de estado (gris = ANTES, verde = DESPUÉS)
    fill_rect(&mut canvas, 36, 56, 700, 8, Rgba([120, 126, 138, 255]));
    fill_rect(&mut canvas, 784, 56, 700, 8, Rgba([46, 204, 113, 255]));

    let b_fit = fit_contain(&before_img, 660, 770);
    let a_fit = fit_contain(&after_img, 660, 770);

    let bx = 36 + (700 - b_fit.width()) / 2;
    let by = 84 + (780 - b_fit.height()) / 2;
    let ax = 784 + (700 - a_fit.width()) / 2;
    let ay = 84 + (780 - a_fit.height()) / 2;
    image::imageops::overlay(&mut canvas, &b_fit, bx as i64, by as i64);
    image::imageops::overlay(&mut canvas, &a_fit, ax as i64, ay as i64);

    canvas
        .save(out_path)
        .map_err(|e| format!("No se pudo guardar comparativa `{}`: {e}", out_path.display()))?;

    Ok(BeforeAfterReport {
        output_path: out_path.display().to_string(),
        renderer: "rust_native".into(),
        width: w,
        height: h,
    })
}
