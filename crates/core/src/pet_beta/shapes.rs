//! Curated 10-shape geometric silhouette catalog on a standardized `64x64` viewBox.
//! Every shape maintains consistent optical weight and a clear central eye zone.

use super::{BetaShape, PathCmd};
use PathCmd::*;

/// Returns the closed outer silhouette path for `shape` in `0..64` coordinates.
pub fn outline(shape: BetaShape) -> Vec<PathCmd> {
    match shape {
        BetaShape::Kitsu => kitsu(),
        BetaShape::Bunny => bunny(),
        BetaShape::Manta => manta(),
        BetaShape::Specter => specter(),
        BetaShape::Sentinel => sentinel(),
        BetaShape::Core => core_module(),
        BetaShape::Drone => drone(),
        BetaShape::Sprout => sprout(),
        BetaShape::Star => star(),
        BetaShape::Cloud => cloud(),
    }
}

/// 1. Kitsu (Fox / Lynx): shield-squircle head with softened triangular ears.
fn kitsu() -> Vec<PathCmd> {
    vec![
        MoveTo(13.0, 25.0),
        CubicTo(11.0, 16.0, 12.0, 9.5, 16.5, 9.5),
        CubicTo(20.0, 9.5, 24.5, 14.5, 27.5, 19.0),
        QuadTo(32.0, 18.0, 36.5, 19.0),
        CubicTo(39.5, 14.5, 44.0, 9.5, 47.5, 9.5),
        CubicTo(52.0, 9.5, 53.0, 16.0, 51.0, 25.0),
        CubicTo(55.5, 31.5, 55.0, 42.5, 48.5, 49.0),
        CubicTo(43.5, 54.0, 37.5, 56.0, 32.0, 56.0),
        CubicTo(26.5, 56.0, 20.5, 54.0, 15.5, 49.0),
        CubicTo(9.0, 42.5, 8.5, 31.5, 13.0, 25.0),
        Close,
    ]
}

/// 2. Bunny (Tactical): aerodynamic compact squircle with vertical geometric ears.
fn bunny() -> Vec<PathCmd> {
    vec![
        MoveTo(17.5, 27.0),
        LineTo(17.5, 13.0),
        CubicTo(17.5, 8.2, 26.5, 8.2, 26.5, 13.0),
        LineTo(27.0, 24.5),
        QuadTo(32.0, 23.8, 37.0, 24.5),
        LineTo(37.5, 13.0),
        CubicTo(37.5, 8.2, 46.5, 8.2, 46.5, 13.0),
        LineTo(46.5, 27.0),
        CubicTo(53.5, 30.5, 54.5, 41.5, 51.0, 49.0),
        CubicTo(47.8, 55.0, 40.5, 56.5, 32.0, 56.5),
        CubicTo(23.5, 56.5, 16.2, 55.0, 13.0, 49.0),
        CubicTo(9.5, 41.5, 10.5, 30.5, 17.5, 27.0),
        Close,
    ]
}

/// 3. Manta: symmetrical curved diamond with sleek wings and short stylized tail.
fn manta() -> Vec<PathCmd> {
    vec![
        MoveTo(32.0, 10.5),
        CubicTo(41.5, 10.5, 47.0, 20.0, 55.5, 28.5),
        CubicTo(59.0, 32.0, 58.5, 36.5, 54.0, 39.0),
        CubicTo(46.5, 43.0, 41.0, 46.0, 36.5, 50.5),
        QuadTo(34.0, 53.5, 32.0, 56.5),
        QuadTo(30.0, 53.5, 27.5, 50.5),
        CubicTo(23.0, 46.0, 17.5, 43.0, 10.0, 39.0),
        CubicTo(5.5, 36.5, 5.0, 32.0, 8.5, 28.5),
        CubicTo(17.0, 20.0, 22.5, 10.5, 32.0, 10.5),
        Close,
    ]
}

/// 4. Specter (Ghost): clean geometric dome with precision 3-wave base.
fn specter() -> Vec<PathCmd> {
    vec![
        MoveTo(12.5, 30.0),
        CubicTo(12.5, 16.0, 20.5, 9.5, 32.0, 9.5),
        CubicTo(43.5, 9.5, 51.5, 16.0, 51.5, 30.0),
        LineTo(51.5, 49.0),
        CubicTo(51.5, 54.5, 46.0, 56.5, 42.5, 52.5),
        QuadTo(39.0, 48.5, 35.5, 52.5),
        QuadTo(32.0, 56.5, 28.5, 52.5),
        QuadTo(25.0, 48.5, 21.5, 52.5),
        CubicTo(18.0, 56.5, 12.5, 54.5, 12.5, 49.0),
        Close,
    ]
}

/// 5. Sentinel (Owl / Pilot): rounded-hexagonal silhouette with crisp angular tufts.
fn sentinel() -> Vec<PathCmd> {
    vec![
        MoveTo(13.5, 22.0),
        LineTo(12.0, 13.5),
        QuadTo(12.0, 10.0, 15.5, 11.0),
        LineTo(24.5, 14.5),
        QuadTo(32.0, 13.0, 39.5, 14.5),
        LineTo(48.5, 11.0),
        QuadTo(52.0, 10.0, 52.0, 13.5),
        LineTo(50.5, 22.0),
        CubicTo(55.0, 27.5, 55.5, 37.5, 51.0, 45.5),
        CubicTo(47.2, 52.5, 40.5, 55.5, 32.0, 55.5),
        CubicTo(23.5, 55.5, 16.8, 52.5, 13.0, 45.5),
        CubicTo(8.5, 37.5, 9.0, 27.5, 13.5, 22.0),
        Close,
    ]
}

/// 6. Core (Hardware Module): pure superellipse with subtle side notches.
fn core_module() -> Vec<PathCmd> {
    vec![
        MoveTo(32.0, 10.5),
        CubicTo(48.5, 10.5, 53.5, 15.5, 53.5, 27.5),
        LineTo(51.8, 29.2),
        LineTo(51.8, 34.8),
        LineTo(53.5, 36.5),
        CubicTo(53.5, 48.5, 48.5, 53.5, 32.0, 53.5),
        CubicTo(15.5, 53.5, 10.5, 48.5, 10.5, 36.5),
        LineTo(12.2, 34.8),
        LineTo(12.2, 29.2),
        LineTo(10.5, 27.5),
        CubicTo(10.5, 15.5, 15.5, 10.5, 32.0, 10.5),
        Close,
    ]
}

/// 7. Drone / Bot: beveled chassis with integrated low-profile antenna fin.
fn drone() -> Vec<PathCmd> {
    vec![
        MoveTo(28.5, 18.5),
        LineTo(29.8, 10.5),
        QuadTo(32.0, 9.0, 34.2, 10.5),
        LineTo(35.5, 18.5),
        LineTo(46.0, 18.5),
        QuadTo(54.5, 18.5, 55.0, 27.0),
        LineTo(55.0, 45.0),
        QuadTo(54.5, 54.0, 45.5, 54.0),
        LineTo(18.5, 54.0),
        QuadTo(9.5, 54.0, 9.0, 45.0),
        LineTo(9.0, 27.0),
        QuadTo(9.5, 18.5, 18.0, 18.5),
        Close,
    ]
}

/// 8. Sprout (Minimal): compact rounded body with two symmetric geometric leaves.
fn sprout() -> Vec<PathCmd> {
    vec![
        MoveTo(29.5, 23.5),
        CubicTo(21.5, 22.5, 15.5, 17.5, 16.5, 11.5),
        CubicTo(22.5, 10.5, 28.5, 14.0, 31.2, 20.5),
        LineTo(32.8, 20.5),
        CubicTo(35.5, 14.0, 41.5, 10.5, 47.5, 11.5),
        CubicTo(48.5, 17.5, 42.5, 22.5, 34.5, 23.5),
        CubicTo(47.0, 24.5, 53.0, 32.0, 52.5, 42.0),
        CubicTo(52.0, 52.0, 44.5, 56.0, 32.0, 56.0),
        CubicTo(19.5, 56.0, 12.0, 52.0, 11.5, 42.0),
        CubicTo(11.0, 32.0, 17.0, 24.5, 29.5, 23.5),
        Close,
    ]
}

/// 9. Star / Spark: modern geometric 4-point blobby star with generous core.
fn star() -> Vec<PathCmd> {
    vec![
        MoveTo(32.0, 7.5),
        CubicTo(38.5, 7.5, 40.5, 15.5, 44.5, 19.5),
        CubicTo(48.5, 23.5, 56.5, 25.5, 56.5, 32.0),
        CubicTo(56.5, 38.5, 48.5, 40.5, 44.5, 44.5),
        CubicTo(40.5, 48.5, 38.5, 56.5, 32.0, 56.5),
        CubicTo(25.5, 56.5, 23.5, 48.5, 19.5, 44.5),
        CubicTo(15.5, 40.5, 7.5, 38.5, 7.5, 32.0),
        CubicTo(7.5, 25.5, 15.5, 23.5, 19.5, 19.5),
        CubicTo(23.5, 15.5, 25.5, 7.5, 32.0, 7.5),
        Close,
    ]
}

/// 10. Cloud / Flux: minimalist organic silhouette built from 4 geometric arcs.
fn cloud() -> Vec<PathCmd> {
    vec![
        MoveTo(18.0, 52.5),
        CubicTo(10.5, 52.5, 7.5, 46.5, 8.5, 39.5),
        CubicTo(9.2, 34.0, 13.0, 30.0, 17.5, 29.0),
        CubicTo(19.0, 18.5, 25.5, 13.0, 33.5, 13.0),
        CubicTo(41.5, 13.0, 47.0, 18.5, 48.0, 26.5),
        CubicTo(53.5, 28.0, 56.5, 33.5, 56.0, 40.0),
        CubicTo(55.5, 47.5, 50.5, 52.5, 43.0, 52.5),
        Close,
    ]
}
