//! Local display preferences shared by the GPUI surfaces. No chat or account data.
use crate::theme::{self, controls};
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Icon, h_flex, v_flex};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
};

const FONT: &[u8] = &[12, 14, 15, 16, 18, 20, 24];
const GAP: &[u8] = &[0, 4, 6, 8, 12, 16, 20, 24];
const ZOOM: &[u8] = &[20, 40, 60, 80, 100, 120, 140, 160, 180, 200];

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
    // Keep the original track geometry while zooming. A drag belongs to one window.
    static DRAG: Cell<Option<(WindowId, &'static str, f32, f32)>> = const { Cell::new(None) };
}
pub fn init(path: PathBuf) {
    STATE.with_borrow_mut(|s| {
        if s.path.as_ref() != Some(&path) {
            DRAG.set(None);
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
pub fn zoom_factor() -> f32 {
    current().zoom as f32 / 100.
}

/// Design lengths enter GPUI here. Its rem-based styles already follow apply().
/// Native insets, measured bounds, stroke widths and pointer positions stay in
/// window pixels until a calculation needs to compare them with design lengths.
#[inline]
pub fn ui_px(value: f32) -> Pixels {
    px(value * zoom_factor())
}

#[inline]
pub fn logical(value: f32) -> f32 {
    value / zoom_factor()
}

/// Return a window pixel size, including the user's separate reading preference.
pub fn text(base: f32) -> f32 {
    current().font.map(f32::from).unwrap_or(base) * zoom_factor()
}
pub fn apply(w: &mut Window) {
    w.set_rem_size(ui_px(16.));
}
fn change(w: &mut Window, cx: &mut App, edit: impl FnOnce(&mut Options)) {
    let updated = STATE.with_borrow_mut(|s| {
        let mut next = s.values;
        edit(&mut next);
        if next == s.values && !s.failed {
            return false;
        }
        s.failed = s.path.as_ref().is_none_or(|p| next.save(p).is_err());
        // A read-only settings folder must not prevent zooming this session.
        s.values = next;
        true
    });
    if updated {
        apply(w);
        gpui_kit::component::Theme::global_mut(cx).radius = theme::radius::control();
        gpui_kit::component::Theme::global_mut(cx).radius_lg = theme::radius::surface();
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

/// Let sliders consume their own keys first. The enclosing panel handles
/// page navigation even when the focused control is below the fold.
pub fn scroll_panel(panel: Stateful<Div>, scroll: &ScrollHandle, en: bool) -> Stateful<Div> {
    let tr = |es: &'static str, eng: &'static str| if en { eng } else { es };
    let scroll = scroll.clone();
    let focus = theme::current_palette().primary;
    panel
        .role(Role::Group)
        .aria_label(tr("Accesibilidad", "Accessibility"))
        .when(!cfg!(any(target_os = "ios", target_os = "android")), |d| {
            d.aria_description(tr(
                "Usa Re Pág y Av Pág para desplazarte.",
                "Use Page Up and Page Down to scroll.",
            ))
        })
        .focus_visible(move |s| {
            s.shadow(vec![
                BoxShadow::new(px(0.), px(0.), rgb_to_hsla(focus)).spread_radius(px(2.)),
            ])
        })
        .track_scroll(&scroll)
        .overflow_y_scroll()
        .on_key_down(move |event, w, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            let mut offset = scroll.offset();
            let page = scroll.bounds().size.height * 0.9;
            match event.keystroke.key.as_str() {
                "pageup" => offset.y += page,
                "pagedown" => offset.y -= page,
                "home" => offset.y = px(0.),
                "end" => offset.y = -scroll.max_offset().y,
                "up" => offset.y += ui_px(40.),
                "down" => offset.y -= ui_px(40.),
                _ => return,
            }
            scroll.set_offset(offset);
            w.refresh();
            w.prevent_default();
            cx.stop_propagation();
        })
}

// Keep Tab and Shift+Tab in view even after the zoom changes the layout.
// Only reveal a newly focused control, so Page Up/Down can still move freely.
#[derive(IntoElement)]
struct FocusTarget {
    id: &'static str,
    scroll: ScrollHandle,
    control: Stateful<Div>,
}

impl RenderOnce for FocusTarget {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = SharedString::from(format!("{}-focus", self.id));
        let state = window.use_keyed_state(key, cx, |_, cx| {
            (cx.focus_handle().tab_stop(true), Cell::new(None::<u8>))
        });
        let (handle, seen) = state.read(cx);
        let dragging = DRAG.get().is_some_and(|(owner, id, _, _)| {
            owner == window.window_handle().window_id() && id == self.id
        });
        // Assistive technology can move focus without a keyboard event.
        let active = handle.is_focused(window) && !dragging;
        let now = active.then(|| current().zoom);
        let reveal = seen.replace(now) != now && active;
        let scroll = self.scroll;
        self.control.track_focus(handle).when(reveal, move |d| {
            d.on_prepaint(move |info, w, _| {
                let bounds = info.bounds;
                let scroll = scroll.clone();
                w.on_next_frame(move |w, _| {
                    let viewport = scroll.bounds();
                    let margin = ui_px(6.);
                    let delta = if bounds.top() < viewport.top() + margin {
                        viewport.top() + margin - bounds.top()
                    } else if bounds.bottom() > viewport.bottom() - margin {
                        viewport.bottom() - margin - bounds.bottom()
                    } else {
                        return;
                    };
                    let mut offset = scroll.offset();
                    offset.y += delta;
                    scroll.set_offset(offset);
                    w.refresh();
                });
            })
        })
    }
}

fn palette(cx: &App) -> theme::ActivePalette {
    let p = theme::current_palette();
    if p.is_dark == cx.theme().is_dark() {
        p
    } else if cx.theme().is_dark() {
        theme::ActivePalette::from_preset(theme::ThemePreset::CockpitGraphite, false)
    } else {
        theme::ActivePalette::from_preset(theme::ThemePreset::PaperLight, false)
    }
}

fn control(id: &'static str, label: &'static str, role: Role, p: &theme::ActivePalette) -> Stateful<Div> {
    let fg = p.fg;
    let row_hover = p.row_hover;
    theme::motion::pressed(h_flex().id(id))
        .role(role)
        .aria_label(label)
        .focusable()
        .tab_stop(true)
        .cursor_pointer()
        .min_h(ui_px(controls::PILL_H))
        .min_w_0()
        .items_center()
        .gap(ui_px(controls::PILL_GAP))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .border_1()
        .border_color(p.hairline)
        .rounded_full()
        .bg(p.pill_bg)
        .hover(move |s| s.bg(row_hover))
        .focus_visible(move |s| {
            s.shadow(vec![
                BoxShadow::new(px(0.), px(0.), rgb_to_hsla(fg)).spread_radius(px(2.)),
            ])
        })
}

fn choice(
    scroll: &ScrollHandle,
    id: &'static str,
    label: &'static str,
    caption: &'static str,
    selected: bool,
    p: &theme::ActivePalette,
    update: impl Fn(&mut Options) + 'static,
) -> FocusTarget {
    control(id, label, Role::Button, p)
        .aria_toggled(selected.into())
        .justify_center()
        .px_2p5()
        .py_1()
        .when(selected, |d| {
            d.bg(p.pill_active_bg)
                .border_color(p.row_active_border)
                .font_weight(FontWeight::SEMIBOLD)
                .child(
                    Icon::new(IconName::Check)
                        .size(ui_px(13.))
                        .text_color(p.primary),
                )
        })
        .child(div().min_w_0().child(caption))
        .on_click(move |_, w, cx| change(w, cx, &update))
        .map(|control| FocusTarget {
            id,
            scroll: scroll.clone(),
            control,
        })
}

fn link_switch(label: &'static str, enabled: bool, p: &theme::ActivePalette) -> Stateful<Div> {
    control("access-links", label, Role::Switch, p)
        .aria_toggled(enabled.into())
        .w_full()
        .justify_between()
        .rounded(theme::radius::control())
        .bg(rgba(0))
        .border_color(rgba(0))
        .text_sm()
        .child(div().flex_1().min_w_0().child(label))
        .child(
            h_flex()
                .flex_shrink_0()
                .w(ui_px(36.))
                .h(ui_px(21.))
                .p(ui_px(2.))
                .rounded_full()
                .border_1()
                .border_color(if enabled { p.primary } else { p.border })
                .bg(if enabled { p.primary } else { p.pill_bg })
                .when(enabled, |d| d.justify_end())
                .child(div().size(ui_px(15.)).rounded_full().bg(if enabled {
                    p.primary_fg
                } else {
                    p.fg
                })),
        )
        .on_click(|_, w, cx| change(w, cx, |v| v.underline = !v.underline))
}

fn choices(id: &'static str, label: &'static str, buttons: Div) -> Stateful<Div> {
    h_flex()
        .id(id)
        .role(Role::Group)
        .aria_label(label)
        .w_full()
        .min_w_0()
        .flex_wrap()
        .justify_between()
        .gap_2()
        .child(
            div()
                .min_w_0()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
        .child(buttons)
}

fn choice_row() -> Div {
    h_flex().min_w_0().flex_wrap().gap(ui_px(controls::PILL_GAP))
}

fn nearest(steps: &[u8], value: f64) -> Option<u8> {
    if !value.is_finite() {
        return None;
    }
    let value = value.clamp(f64::from(*steps.first()?), f64::from(*steps.last()?));
    steps.iter().copied().min_by(|a, b| {
        (f64::from(*a) - value)
            .abs()
            .total_cmp(&(f64::from(*b) - value).abs())
    })
}

fn requested_number(data: Option<&accesskit::ActionData>) -> Option<f64> {
    let value: f64 = match data? {
        accesskit::ActionData::NumericValue(n) => *n,
        accesskit::ActionData::Value(text) => {
            let raw = text.trim();
            raw.strip_suffix('%')
                .or_else(|| raw.strip_suffix("px"))
                .unwrap_or(raw)
                .trim()
                .parse().ok()?
        }
        _ => return None,
    };
    value.is_finite().then_some(value)
}

fn requested_value(steps: &[u8], data: Option<&accesskit::ActionData>) -> Option<u8> {
    nearest(steps, requested_number(data)?)
}

/// The appearance slider is continuous, unlike the reading presets. Use the
/// same bounds and single steps as its keyboard and pointer handlers.
#[allow(dead_code)]
pub(crate) fn opacity_actions<T: 'static>(
    control: Stateful<Div>,
    cx: &Context<T>,
    read: fn(&T) -> u8,
    write: fn(&mut T, u8, &mut Window, &mut Context<T>),
) -> Stateful<Div> {
    use theme::{MAX_GLASS_OPACITY_PCT as MAX, MIN_GLASS_OPACITY_PCT as MIN};
    let adjust = |key: &'static str| {
        cx.listener(move |this, _: &(), w, cx| {
            let current = read(this);
            if let Some(next) = controls::opacity_key(current, key)
                && next != current
            {
                write(this, next, w, cx);
            }
        })
    };
    let increase = adjust("right");
    let decrease = adjust("left");
    let set = cx.listener(move |this, next: &u8, w, cx| {
        if read(this) != *next {
            write(this, *next, w, cx);
        }
    });
    control
        .on_a11y_action(accesskit::Action::Increment, move |_, w, cx| increase(&(), w, cx))
        .on_a11y_action(accesskit::Action::Decrement, move |_, w, cx| decrease(&(), w, cx))
        .on_a11y_action(accesskit::Action::SetValue, move |data, w, cx| {
            if let Some(value) = requested_number(data) {
                let next = value.round().clamp(f64::from(MIN), f64::from(MAX)) as u8;
                set(&next, w, cx);
            }
        })
}

fn slider(
    scroll: &ScrollHandle,
    id: &'static str,
    label: &'static str,
    steps: &'static [u8],
    read: fn(Options) -> Option<u8>,
    default: u8,
    unit: &'static str,
    cx: &App,
    update: fn(&mut Options, u8),
) -> AnyElement {
    let p = palette(cx);
    let mute = cx.theme().muted_foreground;
    let setting = read(current());
    let now = setting.unwrap_or(default);
    let min = f32::from(steps[0]);
    let max = f32::from(*steps.last().unwrap());
    let offset = move |n: u8| (f32::from(n) - min) / (max - min);
    let bounds = Rc::new(Cell::new(None::<(f32, f32)>));
    let track = bounds.clone();
    let pick = move |x: f32, left: f32, width: f32, w: &mut Window, cx: &mut App| {
        let fraction = ((x - left) / width.max(1.)).clamp(0., 1.);
        if let Some(next) = nearest(steps, f64::from(min + fraction * (max - min))) {
            change(w, cx, |s| update(s, next));
        }
    };
    let adjust = move |key: &str, w: &mut Window, cx: &mut App| {
        // Multiple requests can arrive before GPUI has rendered the next frame.
        if let Some(next) = step(steps, read(current()).unwrap_or(default), key) {
            change(w, cx, |s| update(s, next));
            true
        } else {
            false
        }
    };
    let value = if setting.is_some() {
        format!("{now}{unit}")
    } else {
        format!("Auto · {now}{unit}")
    };
    let frac = offset(now);
    let accent = p.primary;
    let pill_well_bg = if p.is_dark {
        rgba(0x00000038)
    } else {
        rgba(0x0000000a)
    };
    let track_inactive = if p.high_contrast {
        p.fg
    } else if p.is_dark {
        rgba(0xffffff24)
    } else {
        rgba(0x0000001e)
    };
    let tick_inactive = if p.is_dark {
        rgba(0xffffff38)
    } else {
        rgba(0x0000002e)
    };
    let thumb_bg = if p.high_contrast { p.fg } else { rgb(0xffffff) };
    let thumb_border = if p.is_dark {
        rgba(0x00000033)
    } else {
        rgba(0x00000024)
    };
    let at_min = now == steps[0];
    let at_max = now == *steps.last().unwrap();
    let min_val = steps[0];
    let max_val = *steps.last().unwrap();
    v_flex()
        .w_full()
        .min_w_0()
        .gap_2()
        .child(
            h_flex()
                .w_full()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_1p5()
                        .rounded_full()
                        .px_2p5()
                        .py_0p5()
                        .bg(p.accent_tint)
                        .border_1()
                        .border_color(p.accent_border)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(div().size(ui_px(6.)).rounded_full().bg(accent))
                        .child(value.clone()),
                ),
        )
        .child(
            h_flex()
                .id(id)
                .w_full()
                .min_w_0()
                .h(ui_px(42.))
                .px_3()
                .gap_3()
                .items_center()
                .rounded_full()
                .bg(pill_well_bg)
                .border_1()
                .border_color(p.hairline)
                .role(Role::Slider)
                .focusable()
                .tab_stop(true)
                .aria_label(label)
                .aria_value(value)
                .aria_min_numeric_value(min as f64)
                .aria_max_numeric_value(max as f64)
                .aria_numeric_value(now as f64)
                .on_a11y_action(accesskit::Action::Increment, move |_, w, cx| {
                    adjust("right", w, cx);
                })
                .on_a11y_action(accesskit::Action::Decrement, move |_, w, cx| {
                    adjust("left", w, cx);
                })
                .on_a11y_action(accesskit::Action::SetValue, move |data, w, cx| {
                    if let Some(next) = requested_value(steps, data) {
                        change(w, cx, |s| update(s, next));
                    }
                })
                .cursor_pointer()
                .focus_visible(move |s| s.border_color(p.primary))
                .text_xs()
                .text_color(mute)
                .child(
                    h_flex()
                        .id(SharedString::from(format!("{id}-min")))
                        .flex_shrink_0()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .rounded_full()
                        .bg(if at_min { p.pill_active_bg } else { rgba(0x00000000) })
                        .hover(move |s| s.bg(p.row_hover))
                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                            cx.stop_propagation();
                            change(w, cx, |s| update(s, min_val));
                        })
                        .child(
                            div()
                                .text_size(ui_px(11.))
                                .font_weight(if at_min { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                                .text_color(if at_min { rgb_to_hsla(p.fg) } else { mute })
                                .child(format!("{min_val}{unit}")),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h(ui_px(34.))
                        .flex()
                        .items_center()
                        .child(
                            canvas(
                                move |b, _, _| {
                                    let pad = 12.0 * zoom_factor();
                                    track.set(Some((
                                        b.origin.x.as_f32() + pad,
                                        (b.size.width.as_f32() - pad * 2.0).max(1.0),
                                    )));
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        )
                        // Track rail + active fill (padded by 12px = half pill thumb width)
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .h(ui_px(6.))
                                .mx(ui_px(12.))
                                .mb(ui_px(4.))
                                .rounded_full()
                                .bg(track_inactive)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(frac))
                                        .rounded_full()
                                        .bg(accent),
                                ),
                        )
                        // Crisp tick marks below rail for every discrete step
                        .child(
                            h_flex()
                                .absolute()
                                .left(ui_px(12.))
                                .right(ui_px(12.))
                                .bottom(ui_px(2.))
                                .justify_between()
                                .items_center()
                                .children(steps.iter().copied().map(|step_val| {
                                    let is_default = step_val == default;
                                    let is_active = step_val <= now;
                                    div()
                                        .size(if is_default { ui_px(4.) } else { ui_px(2.5) })
                                        .rounded_full()
                                        .bg(if is_active { accent } else { tick_inactive })
                                })),
                        )
                        // Pill white thumb with centered accent dot (matches Frosted Glass model)
                        .child(
                            div()
                                .absolute()
                                .left(ui_px(12.))
                                .right(ui_px(12.))
                                .top_0()
                                .bottom(ui_px(4.))
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .absolute()
                                        .top(ui_px(7.))
                                        .left(relative(frac))
                                        .ml(ui_px(-12.))
                                        .w(ui_px(24.))
                                        .h(ui_px(16.))
                                        .rounded_full()
                                        .bg(thumb_bg)
                                        .border_1()
                                        .border_color(thumb_border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            div()
                                                .size(ui_px(6.))
                                                .rounded_full()
                                                .bg(accent),
                                        ),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .id(SharedString::from(format!("{id}-max")))
                        .flex_shrink_0()
                        .items_center()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .rounded_full()
                        .bg(if at_max { p.pill_active_bg } else { rgba(0x00000000) })
                        .hover(move |s| s.bg(p.row_hover))
                        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                            cx.stop_propagation();
                            change(w, cx, |s| update(s, max_val));
                        })
                        .child(
                            div()
                                .text_size(ui_px(11.))
                                .font_weight(if at_max { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                                .text_color(if at_max { rgb_to_hsla(p.fg) } else { mute })
                                .child(format!("{max_val}{unit}")),
                        ),
                )
                .on_key_down(move |e, w, cx| {
                    if !e.keystroke.modifiers.modified()
                        && adjust(&e.keystroke.key, w, cx)
                    {
                        cx.stop_propagation();
                        w.prevent_default();
                    }
                })
                .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                    if let Some((left, width)) = bounds.get() {
                        DRAG.set(Some((w.window_handle().window_id(), id, left, width)));
                        pick(e.position.x.as_f32(), left, width, w, cx);
                    }
                })
                .on_mouse_move_all(move |e, phase, _, w, cx| {
                    // Zoom can move the track away from the pointer during a drag.
                    let Some((owner, active, left, width)) = DRAG.get() else {
                        return;
                    };
                    if phase != DispatchPhase::Bubble || active != id
                        || owner != w.window_handle().window_id()
                    {
                        return;
                    }
                    if e.pressed_button == Some(MouseButton::Left) {
                        pick(e.position.x.as_f32(), left, width, w, cx);
                    } else {
                        DRAG.set(None);
                    }
                })
                .on_mouse_up(MouseButton::Left, |_, _, _| DRAG.set(None))
                .on_mouse_up_out(MouseButton::Left, |_, _, _| DRAG.set(None))
                .map(|control| FocusTarget {
                    id,
                    scroll: scroll.clone(),
                    control,
                }),
        )
        .into_any_element()
}

fn section(files: bool, p: &theme::ActivePalette) -> Div {
    let card = v_flex().w_full().min_w_0().flex_shrink_0().gap_3();
    if files {
        // Obliterate hosts settings in its welcome page, outside the modal hub.
        card.p_3()
            .rounded(theme::radius::surface())
            .rounded_smoothing_ios()
            .bg(p.glass_hub_card_bg())
            .border_1()
            .border_color(p.glass_border())
    } else if theme::current_palette().is_dark == p.is_dark {
        controls::settings_surface(card)
    } else {
        card.p_3()
            .rounded(theme::radius::surface())
            .rounded_smoothing_ios()
            .bg(if p.is_dark && !p.high_contrast { p.row_hover } else { p.pill_bg })
            .border_1()
            .border_color(p.hairline)
    }
}

fn heading(icon: IconName, label: &'static str, p: &theme::ActivePalette) -> Div {
    h_flex()
        .min_w_0()
        .gap_2()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(
            Icon::new(icon)
                .size(ui_px(15.))
                .text_color(p.primary),
        )
        .child(div().min_w_0().child(label))
}

fn divider(p: &theme::ActivePalette) -> Div {
    div()
        .w_full()
        .h(px(1.))
        .flex_shrink_0()
        .bg(p.hairline)
}

// Each binary uses a subset of these surfaces. Keep their defaults in step
// with the actual chat rows, assistant summaries and file list.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Content {
    Chat,
    TeamChat,
    Assistant,
    Files,
}

impl Content {
    fn font(self) -> u8 {
        match self {
            Self::Chat => 16,
            Self::TeamChat => 14,
            Self::Assistant | Self::Files => 12,
        }
    }

    fn gap(self, compact: bool) -> u8 {
        match self {
            Self::Files => 0,
            Self::Chat if compact => 6,
            Self::Chat => 20,
            Self::Assistant if !compact => 12,
            Self::Assistant | Self::TeamChat if compact => 4,
            _ => 8,
        }
    }
}

fn preview(en: bool, content: Content, s: Options, p: &theme::ActivePalette) -> Div {
    let files = content == Content::Files;
    let tr = |es: &'static str, eng: &'static str| if en { eng } else { es };
    let sample = |icon: IconName, label: &'static str, link: bool| {
        h_flex()
            .min_w_0()
            .w_full()
            .gap(ui_px(density(8.)))
            .py(ui_px(density(if s.compact { 2. } else { 5. })))
            .when(files, |row| {
                row.min_h(ui_px(density(if s.compact { 27. } else { 35. })))
                    .child(Icon::new(icon).size(ui_px(13.)).text_color(p.primary))
            })
            .when(!files && !s.compact, |row| {
                row.child(
                    h_flex()
                        .flex_shrink_0()
                        .size(ui_px(density(26.)))
                        .justify_center()
                        .rounded_full()
                        .bg(p.pill_active_bg)
                        .child(Icon::new(icon).size(ui_px(14.)).text_color(p.primary)),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(text(f32::from(content.font()))))
                    .when(link, |d| {
                        d.text_color(p.primary).font_weight(FontWeight::MEDIUM)
                    })
                    .when(link && s.underline, |d| d.underline())
                    .child(label),
            )
    };
    let body = v_flex()
        .w_full()
        .min_w_0()
        .gap(ui_px(group_gap(f32::from(content.gap(s.compact)))));
    if files {
        body.child(sample(
            IconName::FolderOpen,
            tr("Documentos", "Documents"),
            true,
        ))
        .child(sample(
            IconName::FileText,
            tr("Informe.pdf", "Report.pdf"),
            false,
        ))
    } else if content == Content::Assistant {
        body.child(sample(
            IconName::Bot,
            tr("Sin pendientes", "No pending items"),
            false,
        ))
        .child(sample(
            IconName::FileText,
            tr("Ver notas de la versión", "View release notes"),
            true,
        ))
    } else {
        body.child(sample(
            IconName::MessageSquare,
            tr("¿Dónde está el archivo?", "Where is the file?"),
            false,
        ))
        .child(sample(
            IconName::FileText,
            tr("Ver archivo", "View file"),
            true,
        ))
    }
}

#[allow(dead_code)]
pub fn panel(en: bool, scroll: &ScrollHandle, cx: &App) -> AnyElement {
    settings(en, Content::Chat, scroll, cx)
}

pub fn settings(en: bool, content: Content, scroll: &ScrollHandle, cx: &App) -> AnyElement {
    let files = content == Content::Files;
    let assistant = content == Content::Assistant;
    let tr = |es: &'static str, eng: &'static str| if en { eng } else { es };
    let s = current();
    let p = palette(cx);
    let muted = cx.theme().muted_foreground;
    let font_label = if files {
        tr("Tamaño del texto de la lista", "List text size")
    } else if assistant {
        tr("Tamaño del texto del asistente", "Assistant text size")
    } else {
        tr("Tamaño del texto del chat", "Chat text size")
    };
    let gap_label = if files {
        tr("Espacio adicional entre filas", "Extra row spacing")
    } else if assistant {
        tr("Espacio entre secciones del asistente", "Assistant section spacing")
    } else {
        tr("Espacio entre grupos de mensajes", "Message group spacing")
    };
    let reset = control(
        "access-reset",
        tr("Restablecer accesibilidad", "Reset accessibility"),
        Role::Button,
        &p,
    )
    .px_2p5()
    .py_1()
    .child(
        Icon::new(IconName::RefreshCw)
            .size(ui_px(13.))
            .text_color(muted),
    )
    .child(div().min_w_0().child(tr("Restablecer", "Reset")))
    .on_click(|_, w, cx| change(w, cx, |s| *s = Options::default()));
    let sample = section(files, &p)
        .gap_2()
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .flex_wrap()
                .justify_between()
                .gap_2()
                .child(heading(IconName::Eye, tr("Vista previa", "Preview"), &p))
                .child(FocusTarget {
                    id: "access-reset",
                    scroll: scroll.clone(),
                    control: reset,
                }),
        )
        .child(divider(&p))
        .child(preview(en, content, s, &p));
    let layout = choices(
        "access-format",
        if files {
            tr("Filas de la lista", "List rows")
        } else if assistant {
            tr("Vista del asistente", "Assistant view")
        } else {
            tr("Mensajes del chat", "Chat messages")
        },
        choice_row()
            .child(choice(
                scroll,
                "access-normal",
                if files {
                    tr("Filas normales", "Default rows")
                } else if assistant {
                    tr("Vista normal del asistente", "Default assistant view")
                } else {
                    tr("Mensajes normales", "Default messages")
                },
                if assistant { tr("Normal", "Default") } else { tr("Normales", "Default") },
                !s.compact,
                &p,
                |v| v.compact = false,
            ))
            .child(choice(
                scroll,
                "access-compact",
                if files {
                    tr("Filas compactas", "Compact rows")
                } else if assistant {
                    tr("Vista compacta del asistente", "Compact assistant view")
                } else {
                    tr("Mensajes compactos", "Compact messages")
                },
                if assistant {
                    tr("Compacta", "Compact")
                } else if files {
                    tr("Compactas", "Compact")
                } else {
                    tr("Compactos", "Compact")
                },
                s.compact,
                &p,
                |v| v.compact = true,
            )),
    );
    let reading = section(files, &p)
        .child(heading(
            if files {
                IconName::FolderOpen
            } else if assistant {
                IconName::Bot
            } else {
                IconName::MessageSquare
            },
            tr("Lectura", "Reading"),
            &p,
        ))
        .child(slider(
            scroll,
            "access-font",
            font_label,
            FONT,
            |s| s.font,
            content.font(),
            " px",
            cx,
            |v, n| v.font = Some(n),
        ))
        .child(FocusTarget {
            id: "access-links",
            scroll: scroll.clone(),
            control: link_switch(
                tr("Subrayar siempre los enlaces", "Always underline links"),
                s.underline,
                &p,
            ),
        })
        .child(divider(&p))
        .child(layout)
        .child(slider(
            scroll,
            "access-gap",
            gap_label,
            GAP,
            |s| s.gap,
            content.gap(s.compact),
            " px",
            cx,
            |v, n| v.gap = Some(n),
        ));
    let density_option = |id, label, value| {
        choice(scroll, id, label, label, s.density == value, &p, move |v| {
            v.density = value
        })
    };
    let density = choices(
        "access-density",
        tr("Densidad de la interfaz", "Interface density"),
        choice_row()
            .child(density_option(
                "access-tight",
                tr("Compacta", "Compact"),
                Density::Tight,
            ))
            .child(density_option(
                "access-standard",
                tr("Normal", "Default"),
                Density::Standard,
            ))
            .child(density_option(
                "access-spacious",
                tr("Amplia", "Spacious"),
                Density::Spacious,
            )),
    );
    let interface = section(files, &p)
        .child(heading(
            IconName::SlidersHorizontal,
            tr("Interfaz", "Interface"),
            &p,
        ))
        .child(density)
        .child(divider(&p))
        .child(slider(
            scroll,
            "access-zoom",
            tr("Zoom de la interfaz", "Interface zoom"),
            ZOOM,
            |s| Some(s.zoom),
            100,
            "%",
            cx,
            |v, n| v.zoom = n,
        ))
        .when(!cfg!(any(target_os = "ios", target_os = "android")), |d| {
            d.child(
                div()
                    .text_xs()
                    .font_family(crate::theme::SHORTCUT_FONT)
                    .text_color(muted)
                    .child(if cfg!(target_os = "macos") {
                        "⌘ +   /   ⌘ −   /   ⌘ 0"
                    } else {
                        "Ctrl +   /   Ctrl −   /   Ctrl 0"
                    }),
            )
        });
    v_flex()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap_4()
        .text_color(p.fg)
        .child(sample)
        .when(STATE.with_borrow(|s| s.failed), |d| {
            let message = tr(
                "El cambio se aplicó solo en esta sesión. No se pudo guardar.",
                "The change applies to this session only. It could not be saved.",
            );
            d.child(
                div()
                    .id("access-save-error")
                    .role(Role::Alert)
                    .aria_live(accesskit::Live::Assertive)
                    .aria_label(message)
                    .text_sm()
                    .text_color(p.err)
                    .child(message),
            )
        })
        .child(reading)
        .child(interface)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{Content, Density, Options, FONT, GAP, ZOOM, nearest, requested_value, step};
    use gpui::accesskit::ActionData;

    #[test]
    fn interface_lengths_and_input_coordinates_use_one_scale() {
        let before = super::current();
        for &zoom in ZOOM {
            super::STATE.with_borrow_mut(|state| {
                state.values = Options { zoom, font: Some(16), ..Options::default() };
            });
            for length in [4., 13., 16., 34., 44., 268., 1060.] {
                let rendered = super::ui_px(length).as_f32();
                assert!((super::logical(rendered) - length).abs() < 0.001);
                assert!((rendered - length * f32::from(zoom) / 100.).abs() < 0.001);
            }
            assert_eq!(super::text(12.), super::ui_px(16.).as_f32());
        }
        super::STATE.with_borrow_mut(|state| state.values = before);
    }

    #[test]
    fn every_initial_value_can_be_adjusted_from_the_keyboard() {
        for content in [Content::Chat, Content::TeamChat, Content::Assistant, Content::Files] {
            assert!(FONT.contains(&content.font()));
            for compact in [false, true] {
                assert!(GAP.contains(&content.gap(compact)));
            }
        }
    }

    #[test]
    fn assistive_input_uses_the_same_stops_as_the_pointer() {
        for stops in [FONT, GAP, ZOOM] {
            for &value in stops {
                let data = ActionData::NumericValue(f64::from(value));
                assert_eq!(requested_value(stops, Some(&data)), Some(value));
            }
        }
        let value = |v: &str| ActionData::Value(v.into());
        assert_eq!(requested_value(ZOOM, Some(&value(" 124% "))), Some(120));
        assert_eq!(requested_value(GAP, Some(&value("9 px"))), Some(8));
        assert_eq!(requested_value(FONT, Some(&value("invalid"))), None);
        assert_eq!(requested_value(FONT, None), None);
        assert_eq!(nearest(GAP, -1.), Some(0));
        assert_eq!(nearest(FONT, 13.), Some(12));
        assert_eq!(nearest(ZOOM, 10.), Some(20));
        assert_eq!(nearest(ZOOM, 300.), Some(200));
        assert_eq!(nearest(ZOOM, f64::NAN), None);
        assert_eq!(nearest(ZOOM, f64::INFINITY), None);
    }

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
            zoom: 120,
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
