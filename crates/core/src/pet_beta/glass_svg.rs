//! 5-layer Glassmorphism Pro ("Cristal Oscuro + Neón") SVG renderer.
//! Layers: 1) Smooth obsidian body, 2) Central radial glow, 3) Curved top glass specular,
//! 4) Luminous Neon LED eyes, 5) Thin tinted glass rim. Zero dot patterns or grids.

use std::fmt::Write;

use super::eyes::{EyePart, build_eyes};
use super::glass_shapes::{GlassShape, outline, top_highlight};
use super::svg::{cmds_to_svg_d, render_badge};
use super::{BetaEyes, BetaState};

/// Renders a 5-layer Dark Glass + Neon pet (`viewBox="0 0 64 64"`).
/// Set `micro = true` for `16px–20px` sidebar/picker icons (crisper rim & simplified specular).
pub fn render_glass_svg(
    shape: GlassShape,
    eyes: BetaEyes,
    color: u32,
    state: BetaState,
    micro: bool,
) -> String {
    let accent = format!("#{:06x}", color & 0x00ff_ffff);
    let core_tint = brighten_hex(color, 0.42);
    let body_d = cmds_to_svg_d(&outline(shape));
    let spec_d = cmds_to_svg_d(&top_highlight(shape));
    let cy = shape.eye_center_y();
    let eye_parts = build_eyes(eyes, state, cy);
    let uid = format!(
        "gp-{}-{}-{}-{}",
        shape.slug(),
        eyes.slug(),
        state.slug(),
        if micro { "m" } else { "f" }
    );

    let rim_w = if micro { "1.8" } else { "1.35" };
    let rim_op = if micro { "0.68" } else { "0.52" };
    let blur_std = if micro { "1.3" } else { "2.2" };
    let glow_center_op = if micro { "0.46" } else { "0.40" };

    let mut out = String::with_capacity(2000);
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\" \
         class=\"beta-pet glass-pet state-{}\" data-collection=\"glass\" data-shape=\"{}\" data-eyes=\"{}\" data-state=\"{}\">",
        state.slug(), shape.slug(), eyes.slug(), state.slug()
    );

    let _ = write!(
        out,
        "<defs>\
         <clipPath id=\"{uid}-clip\"><path d=\"{body_d}\"/></clipPath>\
         <linearGradient id=\"{uid}-obs\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\
           <stop offset=\"0%\" stop-color=\"#13181b\"/>\
           <stop offset=\"55%\" stop-color=\"#0b0e10\"/>\
           <stop offset=\"100%\" stop-color=\"#060809\"/>\
         </linearGradient>\
         <radialGradient id=\"{uid}-glow\" cx=\"50%\" cy=\"{:.0}%\" r=\"46%\">\
           <stop offset=\"0%\" stop-color=\"{accent}\" stop-opacity=\"{glow_center_op}\"/>\
           <stop offset=\"52%\" stop-color=\"{accent}\" stop-opacity=\"0.14\"/>\
           <stop offset=\"100%\" stop-color=\"{accent}\" stop-opacity=\"0\"/>\
         </radialGradient>\
         <linearGradient id=\"{uid}-spec\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\
           <stop offset=\"0%\" stop-color=\"#ffffff\" stop-opacity=\"{}\"/>\
           <stop offset=\"100%\" stop-color=\"#ffffff\" stop-opacity=\"0\"/>\
         </linearGradient>\
         <filter id=\"{uid}-led\" x=\"-40%\" y=\"-40%\" width=\"180%\" height=\"180%\">\
           <feGaussianBlur stdDeviation=\"{blur_std}\" result=\"b\"/>\
           <feMerge><feMergeNode in=\"b\"/><feMergeNode in=\"SourceGraphic\"/></feMerge>\
         </filter>\
         </defs>",
        (cy / 64.0) * 100.0,
        if micro { "0.14" } else { "0.26" }
    );

    if state == BetaState::Thinking {
        let _ = write!(
            out,
            "<circle class=\"pet-halo\" cx=\"32\" cy=\"32\" r=\"29.5\" fill=\"none\" \
             stroke=\"{accent}\" stroke-opacity=\"0.24\" stroke-width=\"1.1\" stroke-dasharray=\"5 5\"/>"
        );
    }

    // Rig containing all 5 glass layers so every 1:1 animation moves the entire module smoothly.
    let _ = write!(out, "<g class=\"pet-rig\"><g data-layer=\"body\" class=\"pet-body\">");
    // Layer 1: Smooth obsidian glass body
    let _ = write!(out, "<path d=\"{body_d}\" fill=\"url(#{uid}-obs)\"/>");
    // Layer 2: Soft central radial accent glow behind eyes
    let _ = write!(
        out,
        "<path d=\"{body_d}\" fill=\"url(#{uid}-glow)\" clip-path=\"url(#{uid}-clip)\"/>"
    );
    // Layer 3: Curved upper glass specular highlight
    let _ = write!(
        out,
        "<path d=\"{spec_d}\" fill=\"url(#{uid}-spec)\" clip-path=\"url(#{uid}-clip)\"/>"
    );
    out.push_str("</g>");

    // Layer 4: Luminous Neon LED eyes
    let spark_cls = if eyes == BetaEyes::Spark && state == BetaState::Thinking {
        " pet-eyes-spark-spin"
    } else {
        ""
    };
    let _ = write!(
        out,
        "<g data-layer=\"eyes\" class=\"pet-eyes{spark_cls}\" filter=\"url(#{uid}-led)\" style=\"transform-origin:32px {cy:.1}px\">"
    );
    for part in eye_parts {
        match part {
            EyePart::Cutout(cmds) => {
                let d = cmds_to_svg_d(&cmds);
                if eyes == BetaEyes::Visor {
                    // Recessed dark visor slot with subtle accent rim
                    let _ = write!(
                        out,
                        "<path d=\"{d}\" fill=\"#050708\" fill-opacity=\"0.85\" stroke=\"{accent}\" stroke-opacity=\"0.35\" stroke-width=\"0.9\"/>"
                    );
                } else {
                    let _ = write!(out, "<path d=\"{d}\" fill=\"{accent}\"/>");
                    let _ = write!(out, "<path d=\"{d}\" fill=\"{core_tint}\" fill-opacity=\"0.34\"/>");
                }
            }
            EyePart::AccentGlint { cx, cy, r } => {
                let _ = write!(
                    out,
                    "<circle class=\"pet-glint\" cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{:.2}\" fill=\"{core_tint}\"/>",
                    r * 1.15
                );
            }
            EyePart::CutoutStroke { cmds, width } => {
                let d = cmds_to_svg_d(&cmds);
                let _ = write!(
                    out,
                    "<path d=\"{d}\" fill=\"none\" stroke=\"{core_tint}\" \
                     stroke-width=\"{width:.1}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"
                );
            }
        }
    }
    out.push_str("</g>");

    // Layer 5: Clean thin tinted glass rim
    let _ = write!(
        out,
        "<path data-layer=\"rim\" d=\"{body_d}\" fill=\"none\" stroke=\"{accent}\" \
         stroke-opacity=\"{rim_op}\" stroke-width=\"{rim_w}\" stroke-linejoin=\"round\"/>"
    );
    out.push_str("</g>");

    render_badge(&mut out, state, &accent);
    out.push_str("</svg>");
    out
}

fn brighten_hex(rgb: u32, amount: f32) -> String {
    let r = ((rgb >> 16) & 0xff) as f32;
    let g = ((rgb >> 8) & 0xff) as f32;
    let b = (rgb & 0xff) as f32;
    let mix = |c: f32| (c + (255.0 - c) * amount).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", mix(r), mix(g), mix(b))
}
