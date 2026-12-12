//! Local support geometry, recorded as GPUI paints visible blocks. No screen
//! capture, accessibility permissions, text or per-pixel polling.
use gpui::{App, Bounds, Global, IntoElement, Pixels, Styled, Window, WindowId, canvas, px};
use std::hash::{DefaultHasher, Hash, Hasher};

pub(crate) type Surface = (u64, Bounds<Pixels>);
const LOCAL: u64 = 1 << 63;

#[derive(Default)]
struct Map {
    window: Option<WindowId>,
    edges: Vec<Surface>,
}
impl Global for Map {}

pub(crate) fn begin(w: &Window, cx: &mut App, enabled: bool) {
    if !enabled && cx.try_global::<Map>().is_none_or(|map| map.window.is_none()) {
        return;
    }
    let map = cx.default_global::<Map>();
    // Clear stale geometry when a modal opens or the last pet stops playing.
    map.window = enabled.then(|| w.window_handle().window_id());
    map.edges.clear();
}

pub(crate) fn local(id: u64) -> bool {
    id & LOCAL != 0
}

fn visible(rect: Bounds<Pixels>, clip: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
    // A clipped card must not grow a phantom top along its scroll mask.
    let mut edge = rect.intersect(&clip);
    if edge.top() != rect.top() || edge.size.height <= px(0.) || edge.size.width < px(48.) {
        return None;
    }
    edge.size.height = px(1.);
    Some(edge)
}

pub(crate) fn edge(key: impl Hash + 'static) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, cx| {
            if cx.try_global::<Map>().and_then(|map| map.window) == Some(w.window_handle().window_id())
                && let Some(top) = visible(bounds, w.content_mask().bounds)
            {
                let mut hasher = DefaultHasher::new();
                key.hash(&mut hasher);
                cx.global_mut::<Map>().edges.push((hasher.finish() | LOCAL, top));
            }
        },
    )
    .absolute()
    .inset_0()
}

pub(crate) fn edges<'a>(w: &Window, cx: &'a App) -> &'a [Surface] {
    cx.try_global::<Map>()
        .filter(|m| m.window == Some(w.window_handle().window_id()))
        .map(|m| m.edges.as_slice())
        .unwrap_or_default()
}

// Insert above the owning window, below any foreground windows. Other local
// edges are footholds, never occluders. Keep local coordinates until sampling.
pub(crate) fn merge(frames: &mut Vec<Surface>, main: Surface, mut edges: Vec<Surface>) {
    if frames.is_empty() {
        frames.push(main);
    }
    let Some(index) = frames.iter().position(|f| f.0 == main.0) else {
        return;
    };
    for (_, edge) in &mut edges {
        edge.origin += main.1.origin;
    }
    frames.splice(index..index, edges);
}

#[cfg(test)]
mod tests {
    use super::{LOCAL, merge, visible};
    use gpui::{Bounds, point, px, size};
    #[test]
    fn crops_horizontal_edges_and_discards_hidden_tops() {
        let clip = Bounds::new(point(px(90.), px(120.)), size(px(190.), px(400.)));
        let mut block = Bounds::new(point(px(20.), px(155.)), size(px(220.), px(60.)));
        let top = visible(block, clip).unwrap();
        assert_eq!(
            (top.left(), top.right(), top.size.height),
            (px(90.), px(240.), px(1.))
        );
        block.origin.y = px(114.);
        assert!(visible(block, clip).is_none());
        block.origin.y = px(550.);
        assert!(visible(block, clip).is_none());
    }
    #[test]
    fn positions_are_local_and_respect_window_stacking() {
        let host = Bounds::new(point(px(-1150.), px(50.)), size(px(960.), px(720.)));
        let edge = Bounds::new(point(px(50.), px(340.)), size(px(200.), px(1.)));
        let mut scene = vec![(11, host), (22, host)];
        merge(&mut scene, (22, host), vec![(LOCAL, edge)]);
        assert_eq!(
            scene.iter().map(|s| s.0).collect::<Vec<_>>(),
            [11, LOCAL, 22]
        );
        assert_eq!(scene[1].1.origin, point(px(-1100.), px(390.)));
        merge(&mut scene, (33, host), vec![(LOCAL + 1, edge)]);
        assert_eq!(scene.len(), 3);
    }
}
