//! Zero-GPU Roblox Asset Generators (pure Rust RGBA + `ffmpeg` CPU):
//! 1. Procedural VFX Flipbooks (`2x2`, `4x4`, `8x8` transparent PNGs with true alpha — zero halo)
//!    for Roblox `ParticleEmitter.FlipbookLayout` (`spark`, `ring`, `slash`, `smoke`, `aura`).
//! 2. 2D UI Sprite Packer (PNG atlas + JSON `ImageRectOffset`/`ImageRectSize` metadata).
//! 3. SFX Variations Generator via `ffmpeg` (pitch/tempo/EQ jitter so Roblox footsteps/hits never repeat).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlipbookResult {
    pub image_path: String,
    pub kind: String,
    pub grid: u32,
    pub tile_px: u32,
    pub width: u32,
    pub height: u32,
    pub roblox_luau: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpriteFrameMeta {
    pub name: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpritePackResult {
    pub atlas_path: String,
    pub json_path: String,
    pub width: u32,
    pub height: u32,
    pub frames: Vec<SpriteFrameMeta>,
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp01((x - edge0) / (edge1 - edge0).max(1e-5));
    t * t * (3.0 - 2.0 * t)
}

/// Generates a seamless RGBA PNG VFX Flipbook ready for Roblox `ParticleEmitter.FlipbookLayout`.
pub fn generate_vfx_flipbook(
    kind: &str,
    out_path: &Path,
    grid: u32,
    tile_px: u32,
) -> Result<FlipbookResult, String> {
    let g = match grid {
        2 => 2,
        8 => 8,
        _ => 4,
    };
    let tile = tile_px.clamp(64, 256);
    let total_w = g * tile;
    let total_h = g * tile;
    let total_frames = (g * g) as f32;
    let kind_norm = kind.trim().to_ascii_lowercase();

    let mut img = image::RgbaImage::from_pixel(total_w, total_h, image::Rgba([0, 0, 0, 0]));

    for fy in 0..g {
        for fx in 0..g {
            let frame_idx = (fy * g + fx) as f32;
            let progress = frame_idx / (total_frames - 1.0).max(1.0); // 0.0 -> 1.0
            let ox = fx * tile;
            let oy = fy * tile;

            for py in 0..tile {
                let v = (py as f32 + 0.5) / (tile as f32) * 2.0 - 1.0; // -1..1
                for px in 0..tile {
                    let u = (px as f32 + 0.5) / (tile as f32) * 2.0 - 1.0; // -1..1
                    let r = (u * u + v * v).sqrt();
                    let angle = v.atan2(u);

                    let (cr, cg, cb, alpha) = match kind_norm.as_str() {
                        "ring" | "shockwave" => {
                            let ring_r = 0.12 + progress * 0.78;
                            let thick = 0.14 * (1.0 - progress * 0.6);
                            let band = 1.0 - smoothstep(0.0, thick, (r - ring_r).abs());
                            let fade = (1.0 - progress).powf(0.8) * (1.0 - smoothstep(0.88, 1.0, r));
                            let a = clamp01(band * fade);
                            (0.45 + 0.55 * band, 0.85, 1.0, a)
                        }
                        "slash" => {
                            let arc_center = -1.8 + progress * 3.6;
                            let mut da = (angle - arc_center).abs();
                            if da > std::f32::consts::PI {
                                da = std::f32::consts::TAU - da;
                            }
                            let band = 1.0 - smoothstep(0.02, 0.16, (r - 0.62).abs());
                            let arc = 1.0 - smoothstep(0.15, 0.95, da);
                            let fade = (1.0 - (progress - 0.35).abs() * 1.4).clamp(0.0, 1.0);
                            let a = clamp01(band * arc * fade * 1.4);
                            (1.0, 0.92, 0.65, a)
                        }
                        "smoke" => {
                            let rad = 0.25 + progress * 0.65;
                            let wobble = 0.08 * (angle * 5.0 + progress * 4.0).sin()
                                + 0.05 * (angle * 3.0 - progress * 2.5).cos();
                            let d = r + wobble;
                            let puff = 1.0 - smoothstep(rad * 0.35, rad, d);
                            let env = smoothstep(0.0, 0.18, progress) * (1.0 - smoothstep(0.55, 1.0, progress));
                            let a = clamp01(puff * env * 0.95);
                            let shade = 0.68 + 0.24 * (1.0 - r);
                            (shade, shade, shade * 1.02, a)
                        }
                        "aura" => {
                            let wisp = ((angle * 6.0 - progress * std::f32::consts::TAU).sin() * 0.5 + 0.5).powf(2.0);
                            let y_rise = 1.0 - smoothstep(0.0, 0.95, (v + 0.2 - progress * 0.4).abs());
                            let core = 1.0 - smoothstep(0.15, 0.9, r);
                            let a = clamp01((core * 0.5 + wisp * core * 0.8) * y_rise);
                            (0.35 + 0.65 * wisp, 0.55 + 0.4 * core, 1.0, a)
                        }
                        _ => {
                            // Default: "spark" radial burst
                            let rays = ((angle * 10.0).cos() * 0.5 + 0.5).powf(4.0);
                            let head_r = 0.1 + progress * 0.82;
                            let streak = 1.0 - smoothstep(0.0, 0.22, (r - head_r).abs());
                            let core = (1.0 - smoothstep(0.0, 0.28 * (1.0 - progress), r)) * (1.0 - progress);
                            let fade = (1.0 - progress).powf(0.75) * (1.0 - smoothstep(0.9, 1.0, r));
                            let a = clamp01((rays * streak + core) * fade * 1.3);
                            (1.0, 0.72 + 0.28 * core, 0.2 + 0.6 * core, a)
                        }
                    };

                    if alpha > 0.004 {
                        img.put_pixel(
                            ox + px,
                            oy + py,
                            image::Rgba([
                                (clamp01(cr) * 255.0) as u8,
                                (clamp01(cg) * 255.0) as u8,
                                (clamp01(cb) * 255.0) as u8,
                                (clamp01(alpha) * 255.0) as u8,
                            ]),
                        );
                    }
                }
            }
        }
    }

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating output dir: {e}"))?;
    }
    img.save(out_path)
        .map_err(|e| format!("Failed saving flipbook PNG `{}`: {e}", out_path.display()))?;

    let layout_enum = match g {
        2 => "Grid2x2",
        8 => "Grid8x8",
        _ => "Grid4x4",
    };
    let luau = format!(
        "-- Roblox ParticleEmitter Flipbook ({kind_norm}, {g}x{g}, true RGBA alpha)\n\
         local pe = Instance.new('ParticleEmitter')\n\
         pe.Texture = 'rbxassetid://<UPLOAD_ID>'\n\
         pe.FlipbookLayout = Enum.ParticleFlipbookLayout.{layout_enum}\n\
         pe.FlipbookMode = Enum.ParticleFlipbookMode.OneShot\n\
         pe.FlipbookFramerate = NumberRange.new(24, 30)\n\
         pe.LightEmission = 0.8\n\
         pe.Parent = targetAttachment"
    );

    Ok(FlipbookResult {
        image_path: out_path.to_string_lossy().into_owned(),
        kind: kind_norm,
        grid: g,
        tile_px: tile,
        width: total_w,
        height: total_h,
        roblox_luau: luau,
    })
}

/// Packs multiple PNG icons/sprites into a single RGBA atlas + JSON metadata for Roblox `ImageRectOffset`/`ImageRectSize`.
pub fn pack_sprite_sheet(
    input_paths: &[PathBuf],
    out_png: &Path,
    out_json: &Path,
) -> Result<SpritePackResult, String> {
    if input_paths.is_empty() {
        return Err("Provide at least 1 input image for sprite packing.".into());
    }
    let mut loaded = Vec::with_capacity(input_paths.len());
    let mut max_w = 1u32;
    let mut max_h = 1u32;
    for p in input_paths {
        let im = image::open(p)
            .map_err(|e| format!("Cannot open sprite `{}`: {e}", p.display()))?
            .to_rgba8();
        max_w = max_w.max(im.width());
        max_h = max_h.max(im.height());
        let name = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("sprite")
            .to_string();
        loaded.push((name, im));
    }
    let cols = (loaded.len() as f64).sqrt().ceil() as u32;
    let rows = (loaded.len() as u32).div_ceil(cols.max(1));
    let atlas_w = cols * max_w;
    let atlas_h = rows * max_h;
    let mut atlas = image::RgbaImage::from_pixel(atlas_w, atlas_h, image::Rgba([0, 0, 0, 0]));
    let mut frames = Vec::with_capacity(loaded.len());

    for (idx, (name, sprite)) in loaded.into_iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let x = col * max_w;
        let y = row * max_h;
        image::imageops::overlay(&mut atlas, &sprite, i64::from(x), i64::from(y));
        frames.push(SpriteFrameMeta {
            name,
            x,
            y,
            width: sprite.width(),
            height: sprite.height(),
        });
    }

    if let Some(p) = out_png.parent()
        && !p.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(p);
    }
    atlas
        .save(out_png)
        .map_err(|e| format!("Failed saving sprite atlas: {e}"))?;
    let res = SpritePackResult {
        atlas_path: out_png.to_string_lossy().into_owned(),
        json_path: out_json.to_string_lossy().into_owned(),
        width: atlas_w,
        height: atlas_h,
        frames,
    };
    let json_bytes = serde_json::to_vec_pretty(&res)
        .map_err(|e| format!("Failed serializing sprite JSON: {e}"))?;
    crate::workspace_state::atomic_write_bytes(out_json, &json_bytes)?;
    Ok(res)
}

/// Generates `count` subtle pitch/EQ SFX variations from 1 base audio file using `ffmpeg` (0 GPU).
pub fn generate_sfx_variants(
    input_audio: &Path,
    out_dir: &Path,
    count: usize,
) -> Result<Vec<String>, String> {
    if !input_audio.is_file() {
        return Err(format!("Base SFX file not found: `{}`", input_audio.display()));
    }
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Cannot create SFX output dir: {e}"))?;
    let stem = input_audio
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("sfx");
    let n = count.clamp(1, 8);
    // Subtle pitch factors around 1.0 (±8%) so Roblox footsteps/sword swings sound organic.
    let factors = [0.93_f32, 0.97, 1.03, 1.07, 0.91, 1.05, 0.95, 1.09];
    let mut outputs = Vec::with_capacity(n);

    for i in 0..n {
        let f = factors[i % factors.len()];
        let out_file = out_dir.join(format!("{stem}_var{:02}.wav", i + 1));
        let filter = format!("asetrate=44100*{f:.3},aresample=44100,loudnorm=I=-16:TP=-1.5:LRA=11");
        let ffmpeg_bin = crate::bridges::find_ffmpeg_exe()
            .unwrap_or_else(|| std::path::PathBuf::from("ffmpeg"));
        let mut cmd = Command::new(ffmpeg_bin);
        cmd.args(["-hide_banner", "-y", "-i"])
            .arg(input_audio)
            .args(["-af", &filter])
            .arg(&out_file);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output().map_err(|e| {
            format!(
                "ffmpeg no disponible ({e}). Instala FFmpeg con `{}`.",
                crate::bridges::ffmpeg_install_hint()
            )
        })?;
        if !out.status.success() {
            return Err(format!(
                "ffmpeg SFX variant {} failed: {}",
                i + 1,
                String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>()
            ));
        }
        outputs.push(out_file.to_string_lossy().into_owned());
    }
    Ok(outputs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_transparent_vfx_flipbook_and_packs_sprites() {
        let dir = tempfile::tempdir().expect("tempdir");
        let slash_png = dir.path().join("slash_4x4.png");
        let fb = generate_vfx_flipbook("slash", &slash_png, 4, 64).expect("flipbook");
        assert_eq!((fb.width, fb.height), (256, 256));
        assert!(fb.roblox_luau.contains("Grid4x4"));
        let im = image::open(&slash_png).unwrap().to_rgba8();
        // Corner pixel should remain transparent (true RGBA alpha).
        assert_eq!(im.get_pixel(0, 0)[3], 0);

        // Sprite packer combines 2 PNGs into atlas + JSON.
        let s1 = dir.path().join("icon_a.png");
        let s2 = dir.path().join("icon_b.png");
        image::RgbaImage::from_pixel(32, 32, image::Rgba([255, 0, 0, 255]))
            .save(&s1)
            .unwrap();
        image::RgbaImage::from_pixel(32, 32, image::Rgba([0, 255, 0, 255]))
            .save(&s2)
            .unwrap();
        let atlas_png = dir.path().join("ui_atlas.png");
        let atlas_json = dir.path().join("ui_atlas.json");
        let packed = pack_sprite_sheet(&[s1, s2], &atlas_png, &atlas_json).expect("pack");
        assert_eq!(packed.frames.len(), 2);
        assert!(atlas_png.is_file() && atlas_json.is_file());
    }
}
