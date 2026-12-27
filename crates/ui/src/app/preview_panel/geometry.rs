use super::*;

fn append_rounded_rect_subpath(
    builder: &mut gpui::PathBuilder,
    rect: gpui::Bounds<gpui::Pixels>,
    radius: f32,
    clockwise: bool,
) {
    append_rounded_rect_subpath_corners(builder, rect, [radius; 4], clockwise);
}

/// Appends a rounded rectangle subpath with independent `[tl, tr, br, bl]` corner radii.
fn append_rounded_rect_subpath_corners(
    builder: &mut gpui::PathBuilder,
    rect: gpui::Bounds<gpui::Pixels>,
    radii: [f32; 4],
    clockwise: bool,
) {
    let x0 = f32::from(rect.origin.x);
    let y0 = f32::from(rect.origin.y);
    let w = f32::from(rect.size.width);
    let h = f32::from(rect.size.height);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let x1 = x0 + w;
    let y1 = y0 + h;
    let max_r = (w * 0.5).min(h * 0.5);
    let r_tl = radii[0].max(0.0).min(max_r);
    let r_tr = radii[1].max(0.0).min(max_r);
    let r_br = radii[2].max(0.0).min(max_r);
    let r_bl = radii[3].max(0.0).min(max_r);
    let pt = |x: f32, y: f32| gpui::point(px(x), px(y));
    if r_tl <= 0.25 && r_tr <= 0.25 && r_br <= 0.25 && r_bl <= 0.25 {
        builder.move_to(pt(x0, y0));
        if clockwise {
            builder.line_to(pt(x1, y0));
            builder.line_to(pt(x1, y1));
            builder.line_to(pt(x0, y1));
        } else {
            builder.line_to(pt(x0, y1));
            builder.line_to(pt(x1, y1));
            builder.line_to(pt(x1, y0));
        }
        builder.close();
        return;
    }
    // Exact cubic Bézier quarter-circle constant: (4/3) * tan(pi/8).
    const K: f32 = 0.552_284_75_f32;
    if clockwise {
        builder.move_to(pt(x0 + r_tl, y0));
        builder.line_to(pt(x1 - r_tr, y0));
        if r_tr > 0.25 {
            let k = K * r_tr;
            builder.cubic_bezier_to(pt(x1, y0 + r_tr), pt(x1 - r_tr + k, y0), pt(x1, y0 + r_tr - k));
        }
        builder.line_to(pt(x1, y1 - r_br));
        if r_br > 0.25 {
            let k = K * r_br;
            builder.cubic_bezier_to(pt(x1 - r_br, y1), pt(x1, y1 - r_br + k), pt(x1 - r_br + k, y1));
        }
        builder.line_to(pt(x0 + r_bl, y1));
        if r_bl > 0.25 {
            let k = K * r_bl;
            builder.cubic_bezier_to(pt(x0, y1 - r_bl), pt(x0 + r_bl - k, y1), pt(x0, y1 - r_bl + k));
        }
        builder.line_to(pt(x0, y0 + r_tl));
        if r_tl > 0.25 {
            let k = K * r_tl;
            builder.cubic_bezier_to(pt(x0 + r_tl, y0), pt(x0, y0 + r_tl - k), pt(x0 + r_tl - k, y0));
        }
    } else {
        builder.move_to(pt(x0 + r_tl, y0));
        if r_tl > 0.25 {
            let k = K * r_tl;
            builder.cubic_bezier_to(pt(x0, y0 + r_tl), pt(x0 + r_tl - k, y0), pt(x0, y0 + r_tl - k));
        }
        builder.line_to(pt(x0, y1 - r_bl));
        if r_bl > 0.25 {
            let k = K * r_bl;
            builder.cubic_bezier_to(pt(x0 + r_bl, y1), pt(x0, y1 - r_bl + k), pt(x0 + r_bl - k, y1));
        }
        builder.line_to(pt(x1 - r_br, y1));
        if r_br > 0.25 {
            let k = K * r_br;
            builder.cubic_bezier_to(pt(x1, y1 - r_br), pt(x1 - r_br + k, y1), pt(x1, y1 - r_br + k));
        }
        builder.line_to(pt(x1, y0 + r_tr));
        if r_tr > 0.25 {
            let k = K * r_tr;
            builder.cubic_bezier_to(pt(x1 - r_tr, y0), pt(x1, y0 + r_tr - k), pt(x1 - r_tr + k, y0));
        }
        builder.line_to(pt(x0 + r_tl, y0));
    }
    builder.close();
}

pub(super) fn bounds_contains(outer: gpui::Bounds<gpui::Pixels>, inner: gpui::Bounds<gpui::Pixels>) -> bool {
    let ox0 = f32::from(outer.origin.x);
    let oy0 = f32::from(outer.origin.y);
    let ox1 = ox0 + f32::from(outer.size.width);
    let oy1 = oy0 + f32::from(outer.size.height);
    let ix0 = f32::from(inner.origin.x);
    let iy0 = f32::from(inner.origin.y);
    let ix1 = ix0 + f32::from(inner.size.width);
    let iy1 = iy0 + f32::from(inner.size.height);
    ix0 >= ox0 - 1.0 && iy0 >= oy0 - 1.0 && ix1 <= ox1 + 1.0 && iy1 <= oy1 + 1.0
}

/// Builds a filled vector path covering `outer` (rounded by `outer_radius`) with smoothly
/// anti-aliased per-corner rounded cutouts at every non-empty `holes` entry via opposite winding.
pub(super) fn build_multi_rounded_cutout_path_corners(
    outer: gpui::Bounds<gpui::Pixels>,
    outer_radius: f32,
    holes: &[(gpui::Bounds<gpui::Pixels>, [f32; 4])],
) -> Option<gpui::Path<gpui::Pixels>> {
    if outer.is_empty() || holes.iter().all(|(h, _)| h.is_empty()) {
        return None;
    }
    let mut builder = gpui::PathBuilder::fill();
    append_rounded_rect_subpath(&mut builder, outer, outer_radius, true);
    for &(hole, hole_radii) in holes {
        if !hole.is_empty() {
            append_rounded_rect_subpath_corners(&mut builder, hole, hole_radii, false);
        }
    }
    builder.build().ok()
}

/// Builds a filled vector path covering `outer` (rounded by `outer_radius`) with smoothly
/// anti-aliased rounded cutouts at every non-empty `holes` entry via opposite winding.
fn build_multi_rounded_cutout_path(
    outer: gpui::Bounds<gpui::Pixels>,
    outer_radius: f32,
    holes: &[(gpui::Bounds<gpui::Pixels>, f32)],
) -> Option<gpui::Path<gpui::Pixels>> {
    let converted: Vec<(gpui::Bounds<gpui::Pixels>, [f32; 4])> = holes
        .iter()
        .map(|&(h, r)| (h, [r; 4]))
        .collect();
    build_multi_rounded_cutout_path_corners(outer, outer_radius, &converted)
}

/// Builds a filled vector path covering `outer` (rounded by `outer_radius`) with a smoothly
/// anti-aliased rounded cutout at `hole` (rounded by `hole_radius`) via opposite winding.
#[cfg(test)]
fn build_rounded_cutout_path(
    outer: gpui::Bounds<gpui::Pixels>,
    outer_radius: f32,
    hole: gpui::Bounds<gpui::Pixels>,
    hole_radius: f32,
) -> Option<gpui::Path<gpui::Pixels>> {
    build_multi_rounded_cutout_path(outer, outer_radius, &[(hole, hole_radius)])
}

#[cfg(test)]
mod preview_backdrop_tests {
    use super::*;

    #[test]
    fn rounded_cutout_path_builds_for_window_and_panel_geometries() {
        let panel = gpui::Bounds::new(gpui::point(px(800.), px(8.)), gpui::size(px(460.), px(804.)));
        let hole = gpui::Bounds::new(gpui::point(px(811.), px(90.)), gpui::size(px(438.), px(710.)));
        let p = build_rounded_cutout_path(
            panel,
            crate::theme::radius::PANEL,
            hole,
            crate::theme::radius::SURFACE_INNER,
        );
        assert!(p.is_some(), "expected rounded cutout path for right panel");

        let full = gpui::Bounds::new(gpui::point(px(0.), px(0.)), gpui::size(px(1280.), px(820.)));
        let sidebar = gpui::Bounds::new(gpui::point(px(8.), px(8.)), gpui::size(px(268.), px(804.)));
        let p_multi = build_multi_rounded_cutout_path(
            full,
            8.0,
            &[(sidebar, 16.0), (panel, 16.0)],
        );
        assert!(p_multi.is_some(), "expected multi-hole cutout path for Frosted Glass sidebars");
        assert!(bounds_contains(panel, hole), "browser viewport should be contained inside right panel");
        assert!(!bounds_contains(sidebar, hole), "browser viewport must not be contained inside sidebar");

        let empty = gpui::Bounds::new(gpui::point(px(0.), px(0.)), gpui::size(px(0.), px(0.)));
        assert!(build_rounded_cutout_path(panel, 18.0, empty, 13.0).is_none());

        // Per-corner top scrim cutout: top corners rounded (18px), clipped bottom corners square (0px).
        let top_band = gpui::Bounds::new(gpui::point(px(0.), px(0.)), gpui::size(px(280.), px(36.)));
        let top_hole = gpui::Bounds::new(gpui::point(px(8.), px(8.)), gpui::size(px(268.), px(28.)));
        let p_scrim = build_multi_rounded_cutout_path_corners(
            top_band,
            0.0,
            &[(top_hole, [18.0, 18.0, 0.0, 0.0])],
        );
        assert!(p_scrim.is_some(), "expected per-corner cutout path for gutter top scrim");
    }
}
