//! Shared 3-style pet editor (Classic, Dark Glass + Neon, Flat Geometric Glyphs).
//! Only the draft changes until Save.
use crate::readability::ui_px;
use super::{
    clip,
    simple::{COLORS, EYES, SHAPES, Simple},
};
use gpui::*;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use orchestrator_core::pet_beta::{BetaEyes, BetaPet, BetaShape, GlassPet, GlassShape};

#[derive(Clone, Copy, PartialEq, Eq)]
enum PetStyle {
    Classic,
    Glass,
    Flat,
}

#[derive(Clone, Copy)]
enum ActiveDesign {
    Classic(Simple),
    Glass(GlassPet),
    Flat(BetaPet),
}

impl ActiveDesign {
    fn from_selected(selected: Option<&str>, accent: u32) -> (PetStyle, Self, bool) {
        if let Some(raw) = selected {
            if let Some(p) = GlassPet::parse(raw) {
                return (PetStyle::Glass, Self::Glass(p), true);
            }
            if let Some(p) = BetaPet::parse(raw) {
                return (PetStyle::Flat, Self::Flat(p), true);
            }
            if let Some(p) = Simple::parse(raw) {
                return (PetStyle::Classic, Self::Classic(p), true);
            }
        }
        (
            PetStyle::Classic,
            Self::Classic(Simple { shape: 0, eyes: 0, color: accent }),
            false,
        )
    }

    fn id(self) -> String {
        match self {
            Self::Classic(p) => p.id(),
            Self::Glass(p) => p.id(),
            Self::Flat(p) => p.id(),
        }
    }

    fn color(self) -> u32 {
        match self {
            Self::Classic(p) => p.color,
            Self::Glass(p) => p.color,
            Self::Flat(p) => p.color,
        }
    }

    fn with_color(self, color: u32) -> Self {
        match self {
            Self::Classic(p) => Self::Classic(Simple { color, ..p }),
            Self::Glass(p) => Self::Glass(GlassPet { color, ..p }),
            Self::Flat(p) => Self::Flat(BetaPet { color, ..p }),
        }
    }

    fn switch_style(style: PetStyle, color: u32) -> Self {
        match style {
            PetStyle::Classic => Self::Classic(Simple { shape: 0, eyes: 0, color }),
            PetStyle::Glass => Self::Glass(GlassPet::new(GlassShape::Pod, BetaEyes::Capsules, color)),
            PetStyle::Flat => Self::Flat(BetaPet::new(BetaShape::Kitsu, BetaEyes::Capsules, color)),
        }
    }
}

pub(crate) fn picker<V: 'static>(
    selected: Option<&str>,
    accent: u32,
    english: bool,
    apply: fn(&mut V, Option<String>, u32, &mut Context<V>),
    cx: &Context<V>,
) -> AnyElement {
    let (style, base, has_current) = ActiveDesign::from_selected(selected, accent);
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let label = |pair: (&'static str, &'static str)| if english { pair.0 } else { pair.1 };

    let tile = |group: &'static str, i: usize, name: &'static str, target: ActiveDesign, preview_id: String, on: bool| {
        let swatch = group == "pet-color";
        let size = if swatch && !cfg!(any(target_os = "ios", target_os = "android")) { 32. } else { 44. };
        let sample = if swatch {
            div()
                .size(ui_px(22.))
                .rounded_full()
                .bg(rgb(target.color()))
                .into_any_element()
        } else {
            let pic_sz = if group == "pet-eyes" { 40. } else { 38. };
            let pic = clip(&preview_id, "paused", false, false).unwrap();
            img(pic).size(ui_px(pic_sz)).into_any_element()
        };
        let target_id = target.id();
        let target_color = target.color();
        div()
            .id((group, i))
            .role(Role::Button)
            .aria_label(name)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .focusable().tab_stop(true)
            .size(ui_px(size))
            .flex_shrink_0()
            .rounded(ui_px(if swatch { size / 2. } else { 12. }))
            .border_2()
            .border_color(if on { fg } else { transparent_black() })
            .bg(muted.opacity(0.09))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| s.bg(muted.opacity(0.19)))
            .focus_visible(move |s| s.border_color(fg).bg(muted.opacity(0.22)))
            .on_click(cx.listener(move |view, _, _, cx| {
                let update = (!swatch || has_current).then(|| target_id.clone());
                apply(view, update, target_color, cx);
                cx.notify();
            }))
            // Animate only the drawing. Wrapping the button in an animation
            // when selected replaces its GPUI focus handle during keyboard use.
            .child(if on {
                crate::theme::motion::selection(div().child(sample), ("pet-preview", i)).into_any_element()
            } else {
                sample
            })
    };

    let section = |title: &'static str| {
        v_flex().w_full().min_w_0().gap_1p5().child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(muted)
                .child(title),
        )
    };
    let choices = || h_flex().w_full().min_w_0().flex_wrap().justify_start();

    let style_tabs = [
        (PetStyle::Classic, ("Classic", "Clásico")),
        (PetStyle::Glass, ("Dark Glass + Neon", "Cristal + Neón")),
        (PetStyle::Flat, ("Flat Glyphs", "Glifos Planos")),
    ];
    let style_row = section(label(("Style", "Estilo"))).child(choices().gap_1p5().children(
        style_tabs.into_iter().enumerate().map(|(i, (tab_style, names))| {
            let on = style == tab_style;
            let text = label(names);
            let next = ActiveDesign::switch_style(tab_style, base.color());
            let next_id = next.id();
            let next_color = next.color();
            div()
                .id(("pet-style", i))
                .role(Role::Button)
                .aria_label(text)
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .focusable().tab_stop(true)
                .px_2p5()
                .py_1()
                .rounded(ui_px(9.))
                .border_1()
                .border_color(if on { fg } else { muted.opacity(0.22) })
                .bg(if on { muted.opacity(0.20) } else { muted.opacity(0.07) })
                .text_xs()
                .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if on { fg } else { muted })
                .cursor_pointer()
                .hover(move |s| s.bg(muted.opacity(0.18)).text_color(fg))
                .focus_visible(move |s| s.border_color(fg).bg(muted.opacity(0.22)))
                .on_click(cx.listener(move |view, _, _, cx| {
                    apply(view, Some(next_id.clone()), next_color, cx);
                    cx.notify();
                }))
                .child(text)
        }),
    ));

    let colors = [
        ("Pearl", "Perla"), ("Pink", "Rosa"), ("Orchid", "Orquídea"), ("Violet", "Violeta"),
        ("Blue", "Azul"), ("Sky", "Cielo"), ("Mint", "Menta"), ("Lime", "Lima"),
        ("Yellow", "Amarillo"), ("Coral", "Coral"),
    ];
    let color_row = section("Color").child(choices().gap_1p5().children(
        COLORS.iter().enumerate().map(|(i, &color)| {
            let target = base.with_color(color);
            let pid = target.id();
            tile("pet-color", i, label(colors[i]), target, pid, base.color() == color)
        }),
    ));

    let shape_tiles: Vec<AnyElement> = match base {
        ActiveDesign::Classic(cur) => SHAPES
            .iter()
            .enumerate()
            .map(|(i, &name)| {
                let t = ActiveDesign::Classic(Simple { shape: i, ..cur });
                let pid = t.id();
                tile("pet-shape", i, label(name), t, pid, has_current && cur.shape == i).into_any_element()
            })
            .collect(),
        ActiveDesign::Glass(cur) => GlassShape::ALL
            .iter()
            .enumerate()
            .map(|(i, &shape)| {
                let t = ActiveDesign::Glass(GlassPet { shape, ..cur });
                let pid = t.id();
                tile("pet-shape", i, label(shape.labels()), t, pid, has_current && cur.shape == shape).into_any_element()
            })
            .collect(),
        ActiveDesign::Flat(cur) => BetaShape::ALL
            .iter()
            .enumerate()
            .map(|(i, &shape)| {
                let t = ActiveDesign::Flat(BetaPet { shape, ..cur });
                let pid = t.id();
                tile("pet-shape", i, label(shape.labels()), t, pid, has_current && cur.shape == shape).into_any_element()
            })
            .collect(),
    };

    let eye_tiles: Vec<AnyElement> = match base {
        ActiveDesign::Classic(cur) => EYES
            .iter()
            .enumerate()
            .map(|(i, &name)| {
                let t = ActiveDesign::Classic(Simple { eyes: i, ..cur });
                let preview = Simple { shape: 3, eyes: i, ..cur }.id();
                tile("pet-eyes", i, label(name), t, preview, has_current && cur.eyes == i).into_any_element()
            })
            .collect(),
        ActiveDesign::Glass(cur) => BetaEyes::ALL
            .iter()
            .enumerate()
            .map(|(i, &eyes)| {
                let t = ActiveDesign::Glass(GlassPet { eyes, ..cur });
                let preview = GlassPet::new(GlassShape::Pod, eyes, cur.color).id();
                tile("pet-eyes", i, label(eyes.labels()), t, preview, has_current && cur.eyes == eyes).into_any_element()
            })
            .collect(),
        ActiveDesign::Flat(cur) => BetaEyes::ALL
            .iter()
            .enumerate()
            .map(|(i, &eyes)| {
                let t = ActiveDesign::Flat(BetaPet { eyes, ..cur });
                let preview = BetaPet::new(BetaShape::Core, eyes, cur.color).id();
                tile("pet-eyes", i, label(eyes.labels()), t, preview, has_current && cur.eyes == eyes).into_any_element()
            })
            .collect(),
    };

    v_flex()
        .w_full()
        .gap_3()
        .child(style_row)
        .child(color_row)
        .child(section(label(("Shapes", "Figuras"))).child(choices().gap_1p5().children(shape_tiles)))
        .child(section(label(("Eyes", "Ojos"))).child(choices().gap_1p5().children(eye_tiles)))
        .into_any_element()
}
