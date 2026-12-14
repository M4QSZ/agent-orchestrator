//! Local display preferences shared by the GPUI surfaces. No chat or account data.
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_kit::component::ActiveTheme;
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
};

const FONT: &[u8] = &[12, 14, 15, 16, 18, 20, 24];
const GAP: &[u8] = &[0, 4, 8, 16, 24];
const ZOOM: &[u8] = &[50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200];

#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
enum Density {
    Tight,
    #[default]
    Standard,
    Spacious,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(default)]
struct Options {
    font: Option<u8>,
    underline: bool,
    density: Density,
    compact: bool,
    gap: Option<u8>,
    zoom: u8,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            font: None,
            underline: false,
            density: Density::Standard,
            compact: false,
            gap: None,
            zoom: 100,
        }
    }
}
impl Options {
    fn load(path: &Path) -> Self {
        let mut v: Self = std::fs::read(path)
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        v.font = v.font.filter(|n| FONT.contains(n));
        v.gap = v.gap.filter(|n| GAP.contains(n));
        if !ZOOM.contains(&v.zoom) {
            v.zoom = 100
        }
        v
    }
    fn save(self, path: &Path) -> std::io::Result<()> {
        let parent = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
        std::fs::create_dir_all(parent)?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)?;
        let result = (|| {
            f.write_all(&serde_json::to_vec(&self)?)?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(tmp);
        }
        result
    }
}
#[derive(Default)]
struct State {
    path: Option<PathBuf>,
    values: Options,
    failed: bool,
}
thread_local! {
    static STATE:RefCell<State>=RefCell::new(State::default());
    static DRAG:Cell<Option<&'static str>>=const{Cell::new(None)};
}
pub fn init(path: PathBuf) {
    STATE.with_borrow_mut(|s| {
        if s.path.as_ref() != Some(&path) {
            *s = State {
                values: Options::load(&path),
                path: Some(path),
                failed: false,
            };
        }
    });
}
fn current() -> Options {
    STATE.with_borrow(|s| s.values)
}
pub fn underline() -> bool {
    current().underline
}
pub fn compact() -> bool {
    current().compact
}
pub fn group_gap(base: f32) -> f32 {
    current().gap.map(f32::from).unwrap_or(base)
}
pub fn density(base: f32) -> f32 {
    base * match current().density {
        Density::Tight => 0.8,
        Density::Standard => 1.,
        Density::Spacious => 1.3,
    }
}
fn scale() -> f32 {
    current().zoom as f32 / 100.
}
pub fn text(base: f32) -> f32 {
    current().font.map(f32::from).unwrap_or(base) * scale()
}
pub fn apply(w: &mut Window) {
    w.set_rem_size(px(16. * scale()));
}
fn change(w: &mut Window, cx: &mut App, edit: impl FnOnce(&mut Options)) {
    let updated = STATE.with_borrow_mut(|s| {
        let mut next = s.values;
        edit(&mut next);
        if next == s.values && !s.failed {
            return false;
        }
        s.failed = s.path.as_ref().is_none_or(|p| next.save(p).is_err());
        if !s.failed {
            s.values = next
        }
        true
    });
    if updated {
        apply(w);
        w.refresh();
        cx.refresh_windows();
    }
}
fn step(values: &[u8], now: u8, key: &str) -> Option<u8> {
    let k = values.iter().position(|n| *n == now)?;
    Some(
        values[match key {
            "left" | "down" | "-" => k.saturating_sub(1),
            "right" | "up" | "+" | "=" => (k + 1).min(values.len() - 1),
            "home" => 0,
            "end" => values.len() - 1,
            _ => return None,
        }],
    )
}
pub fn shortcut(e: &KeyDownEvent, w: &mut Window, cx: &mut App) -> bool {
    let k = &e.keystroke;
    let m = k.modifiers;
    if m.alt
        || m.function
        || !(if cfg!(target_os = "macos") {
            m.platform && !m.control
        } else {
            m.control && !m.platform
        })
    {
        return false;
    }
    let next = if k.key == "0" {
        100
    } else if matches!(k.key.as_str(), "=" | "+" | "-") {
        step(ZOOM, current().zoom, &k.key).unwrap_or(100)
    } else {
        return false;
    };
    change(w, cx, |s| s.zoom = next);
    cx.stop_propagation();
    w.prevent_default();
    true
}
fn pick(
    id: &'static str,
    label: &'static str,
    value: bool,
    cx: &App,
    update: fn(&mut Options),
) -> AnyElement {
    let accent = cx.theme().primary;
    div()
        .id(id)
        .role(Role::Button)
        .focusable()
        .tab_stop(true)
        .aria_label(label)
        .aria_toggled(value.into())
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .rounded_full()
        .border_1()
        .border_color(if value { accent } else { cx.theme().border })
        .when(value, |d| d.bg(accent.opacity(0.13)))
        .focus_visible(move |s| {
            s.border_color(accent).shadow(vec![
                BoxShadow::new(px(0.), px(0.), accent).spread_radius(px(2.)),
            ])
        })
        .hover(move |s| s.bg(accent.opacity(0.2)))
        .child(
            div()
                .size(px(10.))
                .flex_shrink_0()
                .rounded_full()
                .border_1()
                .border_color(if value {
                    accent
                } else {
                    cx.theme().muted_foreground
                })
                .when(value, |d| d.bg(accent)),
        )
        .child(div().text_sm().child(label))
        .on_click(move |_, w, cx| change(w, cx, update))
        .into_any_element()
}
fn slider(
    id: &'static str,
    label: &'static str,
    steps: &'static [u8],
    now: u8,
    unit: &'static str,
    cx: &App,
    update: fn(&mut Options, u8),
) -> AnyElement {
    let accent = cx.theme().primary;
    let mute = cx.theme().muted_foreground;
    let min = f32::from(steps[0]);
    let max = f32::from(*steps.last().unwrap());
    let offset = move |n: u8| (f32::from(n) - min) / (max - min);
    let bounds = Rc::new(Cell::new(None::<(f32, f32)>));
    let track = bounds.clone();
    let pick = move |x: f32, w: &mut Window, cx: &mut App| {
        if let Some((left, width)) = bounds.get() {
            let target = ((x - left) / width.max(1.)).clamp(0., 1.);
            let next = *steps
                .iter()
                .min_by(|a, b| {
                    (offset(**a) - target)
                        .abs()
                        .total_cmp(&(offset(**b) - target).abs())
                })
                .unwrap();
            change(w, cx, |s| update(s, next));
        }
    };
    let down = pick.clone();
    let value = format!("{now}{unit}");
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .text_sm()
                .child(label)
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(value.clone()),
                ),
        )
        .child(
            div()
                .id(id)
                .w_full()
                .role(Role::Slider)
                .focusable()
                .tab_stop(true)
                .aria_label(label)
                .aria_value(value)
                .aria_min_numeric_value(min as f64)
                .aria_max_numeric_value(max as f64)
                .aria_numeric_value(now as f64)
                .cursor_pointer()
                .rounded_lg()
                .border_1()
                .border_color(transparent_black())
                .focus_visible(move |s| s.border_color(accent))
                .px_2()
                .py_1()
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(28.))
                        .child(
                            canvas(
                                move |b, _, _| {
                                    track.set(Some((b.origin.x.as_f32(), b.size.width.as_f32())));
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(12.))
                                .w_full()
                                .h(px(4.))
                                .bg(mute.opacity(0.35))
                                .rounded_full(),
                        )
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(12.))
                                .w(relative(offset(now)))
                                .h(px(4.))
                                .bg(accent)
                                .rounded_full(),
                        )
                        .children(steps.iter().map(move |n| {
                            div()
                                .absolute()
                                .left(relative(offset(*n)))
                                .top(px(9.))
                                .h(px(10.))
                                .w(px(1.))
                                .bg(mute)
                        }))
                        .child(
                            div()
                                .absolute()
                                .left(relative(offset(now)))
                                .ml(px(-8.))
                                .top(px(6.))
                                .size(px(16.))
                                .bg(cx.theme().foreground)
                                .border_2()
                                .border_color(accent)
                                .rounded_full(),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .w_full()
                        .justify_between()
                        .text_xs()
                        .text_color(mute)
                        .child(format!("{}{unit}", steps[0]))
                        .child(format!("{}{unit}", steps.last().unwrap())),
                )
                .on_key_down(move |e, w, cx| {
                    if !e.keystroke.modifiers.modified()
                        && let Some(v) = step(steps, now, &e.keystroke.key)
                    {
                        cx.stop_propagation();
                        w.prevent_default();
                        change(w, cx, |s| update(s, v));
                    }
                })
                .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                    DRAG.set(Some(id));
                    down(e.position.x.as_f32(), w, cx);
                    cx.stop_propagation();
                })
                .on_mouse_move(move |e, w, cx| {
                    if DRAG.get() == Some(id) && e.pressed_button == Some(MouseButton::Left) {
                        pick(e.position.x.as_f32(), w, cx)
                    }
                })
                .on_mouse_up(MouseButton::Left, |_, _, _| DRAG.set(None))
                .on_mouse_up_out(MouseButton::Left, |_, _, _| DRAG.set(None)),
        )
        .into_any_element()
}
fn transparent_black() -> Hsla {
    hsla(0., 0., 0., 0.)
}
pub fn panel<T: 'static>(en: bool, cx: &mut Context<T>) -> AnyElement {
    let tr = |es: &'static str, eng: &'static str| if en { eng } else { es };
    let s = current();
    let accent = cx.theme().primary;
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let heading = |label: &'static str| {
        div()
            .font_weight(FontWeight::SEMIBOLD)
            .text_sm()
            .child(label)
    };
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap_3()
        .text_color(fg)
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .child(tr("Accesibilidad", "Accessibility")),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(group_gap(8.)))
                .p_3()
                .rounded_xl()
                .bg(muted.opacity(0.08))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(tr("Vista previa", "Preview")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(density(8.)))
                        .text_size(px(text(16.)))
                        .when(!s.compact, |d| {
                            d.child(
                                div()
                                    .size(px(density(23.)))
                                    .rounded_full()
                                    .bg(accent.opacity(0.7)),
                            )
                        })
                        .child(tr("¿Dónde está el archivo?", "Where is the file?")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(density(6.)))
                        .text_size(px(text(16.)))
                        .child(tr("Lo tienes aquí.", "Here it is."))
                        .child(
                            div()
                                .text_color(accent)
                                .when(s.underline, |d| d.underline())
                                .child(tr("Ver archivo", "View file")),
                        ),
                ),
        )
        .child(slider(
            "access-font",
            tr("Tamaño del texto del chat", "Chat text size"),
            FONT,
            s.font.unwrap_or(16),
            " px",
            cx,
            |v, n| v.font = Some(n),
        ))
        .child(pick(
            "access-links",
            tr("Subrayar siempre los enlaces", "Always underline links"),
            s.underline,
            cx,
            |v| v.underline = !v.underline,
        ))
        .child(heading(tr("Densidad de la interfaz", "Interface density")))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(pick(
                    "access-tight",
                    tr("Compacta", "Compact"),
                    s.density == Density::Tight,
                    cx,
                    |v| v.density = Density::Tight,
                ))
                .child(pick(
                    "access-standard",
                    tr("Normal", "Default"),
                    s.density == Density::Standard,
                    cx,
                    |v| v.density = Density::Standard,
                ))
                .child(pick(
                    "access-spacious",
                    tr("Amplia", "Spacious"),
                    s.density == Density::Spacious,
                    cx,
                    |v| v.density = Density::Spacious,
                )),
        )
        .child(heading(tr("Mensajes del chat", "Chat messages")))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(pick(
                    "access-normal",
                    tr("Mensajes normales", "Default messages"),
                    !s.compact,
                    cx,
                    |v| v.compact = false,
                ))
                .child(pick(
                    "access-compact",
                    tr("Mensajes compactos", "Compact messages"),
                    s.compact,
                    cx,
                    |v| v.compact = true,
                )),
        )
        .child(slider(
            "access-gap",
            tr("Espacio entre grupos de mensajes", "Message group spacing"),
            GAP,
            s.gap.unwrap_or(8),
            " px",
            cx,
            |v, n| v.gap = Some(n),
        ))
        .child(slider(
            "access-zoom",
            tr("Zoom de la interfaz", "Interface zoom"),
            ZOOM,
            s.zoom,
            "%",
            cx,
            |v, n| v.zoom = n,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .id("access-reset")
                        .cursor_pointer()
                        .role(Role::Button)
                        .focusable()
                        .tab_stop(true)
                        .aria_label(tr("Restablecer accesibilidad", "Reset accessibility"))
                        .px_3()
                        .py_2()
                        .rounded_full()
                        .text_sm()
                        .bg(accent.opacity(0.12))
                        .focus_visible(move |d| d.border_1().border_color(accent))
                        .child(tr("Restablecer", "Reset"))
                        .on_click(|_, w, cx| change(w, cx, |s| *s = Options::default())),
                )
                .when(!cfg!(any(target_os = "ios", target_os = "android")), |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(if cfg!(target_os = "macos") {
                                "⌘ + / − / 0"
                            } else {
                                "Ctrl + / − / 0"
                            }),
                    )
                }),
        )
        .when(STATE.with_borrow(|s| s.failed), |d| {
            d.child(div().text_sm().child(tr(
                "No se guardó el cambio. Vuelve a intentarlo.",
                "Could not save the change. Try again.",
            )))
        })
        .into_any_element()
}
#[cfg(test)]
mod tests {
    use super::{Density,Options,FONT,GAP,ZOOM,step};
    #[test]
    fn steps_match_keyboard_limits() {
        for a in [FONT, GAP, ZOOM] {
            assert_eq!(step(a, a[0], "left"), Some(a[0]));
            for pair in a.windows(2) {
                assert_eq!(step(a, pair[0], "right"), Some(pair[1]));
                assert_eq!(step(a, pair[1], "down"), Some(pair[0]));
            }
            assert_eq!(step(a, a[0], "end"), a.last().copied());
            assert_eq!(step(a, a[0], "x"), None);
        }
    }
    #[test]
    fn reopen_reset_and_isolate_preferences() {
        let d = std::env::temp_dir().join(format!(
            "readability-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let file = d.join("first.json");
        let b = d.join("second.json");
        let options = Options {
            font: Some(20),
            gap: Some(0),
            compact: true,
            underline: true,
            density: Density::Spacious,
            zoom: 125,
        };
        options.save(&file).unwrap();
        assert_eq!(Options::load(&file), options);
        assert_eq!(Options::load(&b), Options::default());
        let mut invalid = options;
        invalid.zoom = 0;
        invalid.font = Some(250);
        invalid.gap = Some(33);
        invalid.save(&b).unwrap();
        let clean = Options::load(&b);
        assert_eq!(clean.zoom, 100);
        assert_eq!(clean.font, None);
        assert_eq!(clean.gap, None);
        Options::default().save(&file).unwrap();
        assert_eq!(Options::load(&file), Options::default());
        assert!(Options::load(&b).underline);
        std::fs::remove_dir_all(d).unwrap();
    }
}
