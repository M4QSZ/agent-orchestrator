//! Visual 3-style pet picker: Flat Geometric Glyphs (default), plus Classic
//! and Dark Glass + Neon options, customizable directly.
use crate::readability::ui_px;
use super::{
    clip,
    simple::{COLORS, EYES, SHAPES, Simple},
};
use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::{
    assets::IconName,
    component::{ActiveTheme as _, Icon, h_flex, v_flex},
};
use orchestrator_core::pet_beta::{BetaEyes, BetaPet, BetaShape, GlassPet, GlassShape};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PetStyle {
    Flat,
    Classic,
    Glass,
}

const STYLE_CARDS: [(PetStyle, (&str, &str), (&str, &str)); 3] = [
    (
        PetStyle::Flat,
        ("Flat Glyphs", "Glifos Planos"),
        ("Default · Clean geometric", "Por defecto · Geométrico"),
    ),
    (
        PetStyle::Classic,
        ("Classic", "Clásico"),
        ("Plush & expressive", "Suave y expresivo"),
    ),
    (
        PetStyle::Glass,
        ("Dark Glass", "Cristal + Neón"),
        ("Obsidian & neon", "Cristal y brillo neón"),
    ),
];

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
            PetStyle::Flat,
            Self::Flat(BetaPet::default_pet(accent)),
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
            PetStyle::Flat => Self::Flat(BetaPet::default_pet(color)),
            PetStyle::Classic => Self::Classic(Simple { shape: 4, eyes: 1, color }),
            PetStyle::Glass => Self::Glass(GlassPet::new(GlassShape::Pod, BetaEyes::Capsules, color)),
        }
    }

    fn reference_for(self, target_style: PetStyle) -> Self {
        match (self, target_style) {
            (Self::Classic(cur), PetStyle::Classic) => Self::Classic(cur),
            (Self::Glass(cur), PetStyle::Glass) => Self::Glass(cur),
            (Self::Flat(cur), PetStyle::Flat) => Self::Flat(cur),
            _ => Self::switch_style(target_style, self.color()),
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
    let is_dark = cx.theme().is_dark();
    let accent_hsla = gpui::rgb_to_hsla(rgb(base.color()));
    let card_border = if is_dark { hsla(0., 0., 1., 0.10) } else { hsla(0., 0., 0., 0.10) };
    let card_bg = if is_dark { hsla(0., 0., 1., 0.035) } else { hsla(0., 0., 0., 0.028) };
    let card_hover = if is_dark { hsla(0., 0., 1., 0.07) } else { hsla(0., 0., 0., 0.055) };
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
            .tooltip(move |window, cx| crate::app::make_wrapped_tooltip(name.into(), window, cx))
            .focusable().tab_stop(true)
            .size(ui_px(size))
            .flex_shrink_0()
            .rounded(ui_px(if swatch { size / 2. } else { 12. }))
            .border_2()
            .border_color(if on { accent_hsla } else { transparent_black() })
            .bg(if on { accent_hsla.opacity(if is_dark { 0.16 } else { 0.12 }) } else { muted.opacity(0.09) })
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

    let style_row = section(label(("Pick a reference style", "Elige un estilo de referencia"))).child(
        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap_2()
            .children(STYLE_CARDS.into_iter().enumerate().map(|(i, (tab_style, names, desc))| {
                let on = has_current && style == tab_style;
                let title_txt = label(names);
                let sub_txt = label(desc);
                let ref_design = base.reference_for(tab_style);
                let ref_id = ref_design.id();
                let next = ActiveDesign::switch_style(tab_style, base.color());
                let next_id = next.id();
                let next_color = next.color();
                let preview = clip(&ref_id, "paused", false, false).unwrap();
                let stage_bg = match tab_style {
                    PetStyle::Glass => gpui::rgb_to_hsla(rgb(0x0d1117)),
                    PetStyle::Classic => accent_hsla.opacity(if is_dark { 0.14 } else { 0.12 }),
                    PetStyle::Flat => accent_hsla.opacity(if is_dark { 0.12 } else { 0.10 }),
                };
                let stage_border = match tab_style {
                    PetStyle::Glass => accent_hsla.opacity(0.42),
                    _ => accent_hsla.opacity(if on { 0.45 } else { 0.18 }),
                };
                let check_fg = if accent_hsla.lightness > 0.64 {
                    rgb_to_hsla(rgb(0x18181b))
                } else {
                    hsla(0., 0., 1., 1.)
                };

                v_flex()
                    .id(("pet-style-card", i))
                    .role(Role::Button)
                    .aria_label(title_txt)
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .focusable()
                    .tab_stop(true)
                    .relative()
                    .flex_1()
                    .min_w(ui_px(130.))
                    .p_2p5()
                    .gap_2()
                    .items_center()
                    .rounded(ui_px(14.))
                    .border_2()
                    .border_color(if on { accent_hsla } else { card_border })
                    .bg(if on {
                        accent_hsla.opacity(if is_dark { 0.14 } else { 0.10 })
                    } else {
                        card_bg
                    })
                    .cursor_pointer()
                    .hover(move |s| {
                        s.bg(if on {
                            accent_hsla.opacity(if is_dark { 0.18 } else { 0.13 })
                        } else {
                            card_hover
                        })
                        .border_color(if on { accent_hsla } else { accent_hsla.opacity(0.45) })
                    })
                    .focus_visible(move |s| s.border_color(fg))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        let target_id = if on { ref_id.clone() } else { next_id.clone() };
                        apply(view, Some(target_id), next_color, cx);
                        cx.notify();
                    }))
                    .when(on, |card| {
                        card.child(
                            div()
                                .absolute()
                                .top(ui_px(7.))
                                .right(ui_px(7.))
                                .size(ui_px(18.))
                                .rounded_full()
                                .bg(accent_hsla)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(Icon::new(IconName::Check).size(ui_px(11.)).text_color(check_fg)),
                        )
                    })
                    .child(
                        div()
                            .size(ui_px(60.))
                            .rounded_full()
                            .bg(stage_bg)
                            .border_1()
                            .border_color(stage_border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if on {
                                crate::theme::motion::selection(
                                    img(preview).size(ui_px(48.)),
                                    ("pet-style-ref", i),
                                )
                                .into_any_element()
                            } else {
                                img(preview).size(ui_px(48.)).into_any_element()
                            }),
                    )
                    .child(
                        v_flex()
                            .w_full()
                            .items_center()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .text_center()
                                    .child(title_txt),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .text_center()
                                    .child(sub_txt),
                            ),
                    )
            })),
    );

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

    // Show every eye option directly on the currently chosen shape for instant visual feedback.
    let eye_tiles: Vec<AnyElement> = match base {
        ActiveDesign::Classic(cur) => EYES
            .iter()
            .enumerate()
            .map(|(i, &name)| {
                let t = ActiveDesign::Classic(Simple { eyes: i, ..cur });
                let pid = t.id();
                tile("pet-eyes", i, label(name), t, pid, has_current && cur.eyes == i).into_any_element()
            })
            .collect(),
        ActiveDesign::Glass(cur) => BetaEyes::ALL
            .iter()
            .enumerate()
            .map(|(i, &eyes)| {
                let t = ActiveDesign::Glass(GlassPet { eyes, ..cur });
                let pid = t.id();
                tile("pet-eyes", i, label(eyes.labels()), t, pid, has_current && cur.eyes == eyes).into_any_element()
            })
            .collect(),
        ActiveDesign::Flat(cur) => BetaEyes::ALL
            .iter()
            .enumerate()
            .map(|(i, &eyes)| {
                let t = ActiveDesign::Flat(BetaPet { eyes, ..cur });
                let pid = t.id();
                tile("pet-eyes", i, label(eyes.labels()), t, pid, has_current && cur.eyes == eyes).into_any_element()
            })
            .collect(),
    };

    v_flex()
        .w_full()
        .gap_3()
        .child(style_row)
        .child(
            v_flex()
                .w_full()
                .gap_2p5()
                .p_3()
                .rounded(ui_px(14.))
                .bg(card_bg)
                .border_1()
                .border_color(card_border)
                .child(color_row)
                .child(section(label(("Shape", "Figura"))).child(choices().gap_1p5().children(shape_tiles)))
                .child(section(label(("Eyes", "Ojos"))).child(choices().gap_1p5().children(eye_tiles))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{ActiveDesign, PetStyle, STYLE_CARDS};

    #[test]
    fn flat_glyphs_is_default_and_other_two_styles_remain_options() {
        assert_eq!(
            STYLE_CARDS.map(|(style, _, _)| style),
            [PetStyle::Flat, PetStyle::Classic, PetStyle::Glass]
        );
        let (style, design, has_current) = ActiveDesign::from_selected(None, 0x5984ff);
        assert_eq!(style, PetStyle::Flat);
        assert_eq!(design.id(), orchestrator_core::pet_beta::DEFAULT_PET_ID);
        assert!(!has_current);

        let (flat_style, flat_design, flat_on) =
            ActiveDesign::from_selected(Some("beta:2:1:15bfa7"), 0x5984ff);
        assert_eq!(flat_style, PetStyle::Flat);
        assert_eq!(flat_design.id(), "beta:2:1:15bfa7");
        assert!(flat_on);

        let (classic_style, classic_design, classic_on) =
            ActiveDesign::from_selected(Some("simple:4:1:f56ba8"), 0x5984ff);
        assert_eq!(classic_style, PetStyle::Classic);
        assert_eq!(classic_design.id(), "simple:4:1:f56ba8");
        assert!(classic_on);

        let (glass_style, glass_design, glass_on) =
            ActiveDesign::from_selected(Some("glass:0:0:15bfa7"), 0x5984ff);
        assert_eq!(glass_style, PetStyle::Glass);
        assert_eq!(glass_design.id(), "glass:0:0:15bfa7");
        assert!(glass_on);
    }
}
