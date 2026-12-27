//! Layered SVG serializer for `BetaPet` (`body`, optional subtle depth, `eyes`, `badge`).
//! Uses the exact `PathCmd` geometry from `shapes` and `eyes`.

use std::fmt::Write;

use super::eyes::{EyePart, build_eyes};
use super::shapes::outline;
use super::{BetaEyes, BetaPet, BetaState, NEGATIVE_SPACE_HEX, PathCmd};

/// Converts `PathCmd` slice into compact SVG path `d` attribute text.
pub fn cmds_to_svg_d(cmds: &[PathCmd]) -> String {
    let mut s = String::with_capacity(cmds.len() * 20);
    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo(x, y) => { let _ = write!(s, "M{x:.1} {y:.1}"); }
            PathCmd::LineTo(x, y) => { let _ = write!(s, "L{x:.1} {y:.1}"); }
            PathCmd::QuadTo(cx, cy, x, y) => { let _ = write!(s, "Q{cx:.1} {cy:.1} {x:.1} {y:.1}"); }
            PathCmd::CubicTo(x1, y1, x2, y2, x, y) => {
                let _ = write!(s, "C{x1:.1} {y1:.1} {x2:.1} {y2:.1} {x:.1} {y:.1}");
            }
            PathCmd::Close => s.push('Z'),
        }
    }
    s
}

/// Renders a standalone, CSS-animatable layered Flat Glyph SVG (`viewBox="0 0 64 64"`).
pub fn render_svg(pet: BetaPet, state: BetaState, depth_bevel: bool) -> String {
    let accent = format!("#{:06x}", pet.color & 0x00ff_ffff);
    let body_d = cmds_to_svg_d(&outline(pet.shape));
    let cy = pet.shape.eye_center_y();
    let eye_parts = build_eyes(pet.eyes, state, cy);
    let uid = format!("bp-{}-{}-{}", pet.shape.slug(), pet.eyes.slug(), state.slug());

    let mut out = String::with_capacity(1400);
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\" \
         class=\"beta-pet state-{}\" data-collection=\"flat\" data-shape=\"{}\" data-eyes=\"{}\" data-state=\"{}\">",
        state.slug(), pet.shape.slug(), pet.eyes.slug(), state.slug()
    );

    if depth_bevel {
        let _ = write!(
            out,
            "<defs><clipPath id=\"{uid}-clip\"><path d=\"{body_d}\"/></clipPath>\
             <linearGradient id=\"{uid}-bev\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\
               <stop offset=\"0%\" stop-color=\"#ffffff\" stop-opacity=\"0.16\"/>\
               <stop offset=\"28%\" stop-color=\"#ffffff\" stop-opacity=\"0\"/>\
               <stop offset=\"76%\" stop-color=\"#000000\" stop-opacity=\"0\"/>\
               <stop offset=\"100%\" stop-color=\"#000000\" stop-opacity=\"0.16\"/>\
             </linearGradient></defs>"
        );
    }

    if state == BetaState::Thinking {
        let _ = write!(
            out,
            "<circle class=\"pet-halo\" cx=\"32\" cy=\"32\" r=\"29\" fill=\"none\" \
             stroke=\"{accent}\" stroke-opacity=\"0.22\" stroke-width=\"1.2\" stroke-dasharray=\"5 5\"/>"
        );
    }

    let _ = write!(out, "<g class=\"pet-rig\"><g data-layer=\"body\" class=\"pet-body\">");
    let _ = write!(out, "<path d=\"{body_d}\" fill=\"{accent}\"/>");
    if depth_bevel {
        let _ = write!(
            out,
            "<path d=\"{body_d}\" fill=\"url(#{uid}-bev)\" clip-path=\"url(#{uid}-clip)\"/>"
        );
    }
    out.push_str("</g>");

    let spark_cls = if pet.eyes == BetaEyes::Spark && state == BetaState::Thinking {
        " pet-eyes-spark-spin"
    } else {
        ""
    };
    let _ = write!(
        out,
        "<g data-layer=\"eyes\" class=\"pet-eyes{spark_cls}\" style=\"transform-origin:32px {cy:.1}px\">"
    );
    for part in eye_parts {
        match part {
            EyePart::Cutout(cmds) => {
                let d = cmds_to_svg_d(&cmds);
                let _ = write!(out, "<path d=\"{d}\" fill=\"{NEGATIVE_SPACE_HEX}\"/>");
            }
            EyePart::AccentGlint { cx, cy, r } => {
                let _ = write!(
                    out,
                    "<circle class=\"pet-glint\" cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.2}\" fill=\"{accent}\"/>"
                );
            }
            EyePart::CutoutStroke { cmds, width } => {
                let d = cmds_to_svg_d(&cmds);
                let _ = write!(
                    out,
                    "<path d=\"{d}\" fill=\"none\" stroke=\"{NEGATIVE_SPACE_HEX}\" \
                     stroke-width=\"{width:.1}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"
                );
            }
        }
    }
    out.push_str("</g></g>");

    render_badge(&mut out, state, &accent);
    out.push_str("</svg>");
    out
}

pub(super) fn render_badge(out: &mut String, state: BetaState, accent: &str) {
    match state {
        BetaState::Done | BetaState::Basic => {
            let _ = write!(
                out,
                "<g data-layer=\"badge\" class=\"pet-badge\">\
                 <circle cx=\"52\" cy=\"52\" r=\"7.5\" fill=\"{NEGATIVE_SPACE_HEX}\" stroke=\"{accent}\" stroke-width=\"1.8\"/>\
                 <path d=\"M48.6 52.1L51.0 54.4L55.6 49.6\" fill=\"none\" stroke=\"{accent}\" \
                  stroke-width=\"1.9\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\
                 </g>"
            );
        }
        BetaState::Permission => {
            let _ = write!(
                out,
                "<g data-layer=\"badge\" class=\"pet-badge pet-badge-pulse\">\
                 <circle cx=\"52\" cy=\"12\" r=\"6.5\" fill=\"{NEGATIVE_SPACE_HEX}\" stroke=\"#ffcb43\" stroke-width=\"1.8\"/>\
                 <circle cx=\"52\" cy=\"12\" r=\"2.2\" fill=\"#ffcb43\"/>\
                 </g>"
            );
        }
        BetaState::Coding => {
            let _ = write!(
                out,
                "<g data-layer=\"badge\" class=\"pet-badge\">\
                 <rect x=\"43.5\" y=\"44.5\" width=\"16\" height=\"15\" rx=\"4\" fill=\"{NEGATIVE_SPACE_HEX}\" stroke=\"{accent}\" stroke-width=\"1.6\"/>\
                 <path d=\"M49.5 49.2L46.8 52L49.5 54.8M53.5 49.2L56.2 52L53.5 54.8\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\
                 </g>"
            );
        }
        BetaState::Creative => {
            let _ = write!(
                out,
                "<g data-layer=\"badge\" class=\"pet-badge pet-badge-pulse\">\
                 <path d=\"M52 5.5L53.6 10.4L58.5 12L53.6 13.6L52 18.5L50.4 13.6L45.5 12L50.4 10.4Z\" fill=\"{accent}\"/>\
                 </g>"
            );
        }
        BetaState::Sleep => {
            let _ = write!(
                out,
                "<g data-layer=\"badge\" class=\"pet-badge pet-zzz\">\
                 <path d=\"M46.5 10.5H52.5L46.5 16.5H52.5\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\
                 </g>"
            );
        }
        BetaState::Curious => {
            let _ = write!(
                out,
                "<g data-layer=\"badge\" class=\"pet-badge pet-badge-pulse\">\
                 <circle cx=\"52\" cy=\"12\" r=\"6.5\" fill=\"{NEGATIVE_SPACE_HEX}\" stroke=\"{accent}\" stroke-width=\"1.6\"/>\
                 <path d=\"M50.2 10.3C50.2 9.1 51.1 8.5 52.1 8.5C53.2 8.5 53.9 9.1 53.9 10.1C53.9 11.1 52.1 11.4 52.1 12.6\" fill=\"none\" stroke=\"{accent}\" stroke-width=\"1.6\" stroke-linecap=\"round\"/>\
                 <circle cx=\"52.1\" cy=\"15.1\" r=\"0.9\" fill=\"{accent}\"/>\
                 </g>"
            );
        }
        BetaState::Pet => {
            let _ = write!(
                out,
                "<g data-layer=\"badge\" class=\"pet-badge pet-badge-pulse\">\
                 <path d=\"M52 16.2L47.8 12.1C46.5 10.8 46.8 8.7 48.5 8.2C49.9 7.8 51.2 8.6 52 9.8C52.8 8.6 54.1 7.8 55.5 8.2C57.2 8.7 57.5 10.8 56.2 12.1Z\" fill=\"{accent}\"/>\
                 </g>"
            );
        }
        BetaState::Dizzy => {
            let _ = write!(
                out,
                "<g data-layer=\"badge\" class=\"pet-badge\">\
                 <ellipse cx=\"32\" cy=\"6.5\" rx=\"11\" ry=\"2.6\" fill=\"none\" stroke=\"{accent}\" stroke-opacity=\"0.75\" stroke-width=\"1.5\" stroke-dasharray=\"4 3\"/>\
                 </g>"
            );
        }
        _ => {}
    }
}
