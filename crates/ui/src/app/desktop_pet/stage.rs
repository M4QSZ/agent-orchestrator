//! A small transparent surface while idle. Only grow it while the user is chatting.
use super::{Button, DesktopPet, art, native, t};
use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::{
    assets::IconName as I,
    component::{
        ActiveTheme as _, Sizable as _, button::ButtonVariants as _, h_flex, input::Input, v_flex,
    },
};
use std::time::{Duration, Instant};

const SMALL: f32 = 96.;
const WIDTH: f32 = 332.;
const HEIGHT: f32 = 196.;
const LOOK: [&str; 9] = [
    "look-0", "look-1", "look-2", "look-3", "idle", "look-5", "look-6", "look-7", "look-8",
];

fn work_area(w: &Window, cx: &App) -> Bounds<Pixels> {
    w.display(cx)
        .or_else(|| cx.primary_display())
        .map(|d| d.visible_bounds())
        .unwrap_or_else(|| w.bounds())
}
fn inside(mut rect: Bounds<Pixels>, screen: Bounds<Pixels>) -> Bounds<Pixels> {
    rect.origin.x = rect.origin.x.clamp(
        screen.left(),
        (screen.right() - rect.size.width).max(screen.left()),
    );
    rect.origin.y = rect.origin.y.clamp(
        screen.top(),
        (screen.bottom() - rect.size.height).max(screen.top()),
    );
    rect
}
pub(super) fn options(w: &Window, cx: &App) -> WindowOptions {
    let area = work_area(w, cx);
    let bounds = Bounds::new(
        point(area.right() - px(SMALL + 32.), area.bottom() - px(SMALL)),
        size(px(SMALL), px(SMALL)),
    );
    WindowOptions {
        display_id: w.display(cx).map(|d| d.id()),
        window_bounds: Some(WindowBounds::Windowed(inside(bounds, area))),
        kind: WindowKind::Floating,
        titlebar: None,
        focus: false,
        is_resizable: false,
        is_minimizable: false,
        app_owns_titlebar_drag: true,
        window_decorations: Some(WindowDecorations::Client),
        #[cfg(target_os = "macos")]
        macos_window_background: MacosWindowBackground::Transparent,
        #[cfg(target_os = "windows")]
        windows_window_background: WindowsWindowBackground::Transparent,
        #[cfg(target_os = "linux")]
        linux_window_background: LinuxWindowBackground::Transparent,
        ..Default::default()
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Motion {
    #[default]
    Rest,
    Walk(f32),
    Climb,
    Fall(f32),
}
#[derive(Default)]
pub(super) struct Stage {
    open: bool,
    paused: bool,
    perched: bool,
    joy: u8,
    energy: u8,
    large: bool,
    below: bool,
    offset: Pixels,
    gaze: usize,
    pressed: Option<Point<Pixels>>,
    reaction: Option<(&'static str, Instant)>,
    motion: Motion,
}
impl Stage {
    pub(super) fn new() -> Self {
        Self {
            joy: 70,
            energy: 85,
            gaze: 4,
            ..Default::default()
        }
    }
    fn side(&self) -> Pixels {
        px(if self.large { 144. } else { SMALL })
    }
    fn react(&mut self, action: &'static str) {
        self.paused = false;
        match action {
            "eat" => self.energy = (self.energy + 15).min(100),
            "pet" => self.joy = (self.joy + 8).min(100),
            _ => {}
        }
        self.reaction = Some((action, Instant::now() + Duration::from_millis(1550)));
    }
    fn pose(&self, action: &'static str) -> &'static str {
        if action == "permission" {
            return action;
        }
        if self.paused {
            return "paused";
        }
        if let Some((pose, _)) = self.reaction {
            return pose;
        }
        match self.motion {
            Motion::Walk(_) => "walk",
            Motion::Climb => "climb",
            Motion::Fall(_) => "drag",
            Motion::Rest if action == "idle" => LOOK[self.gaze],
            Motion::Rest => action,
        }
    }
    // Keep the pet under the pointer even when the bubble opens against a screen edge.
    fn layout(
        &mut self,
        old: Bounds<Pixels>,
        area: Bounds<Pixels>,
        open: bool,
        large: bool,
    ) -> Bounds<Pixels> {
        let center = old.left() + self.offset + self.side() / 2.;
        let bottom = old.bottom() - px(if self.open && self.below { HEIGHT } else { 0. });
        self.large = large;
        self.open = open;
        let side = self.side();
        self.below = open && bottom - side - area.top() < px(HEIGHT);
        let width = if open { px(WIDTH) } else { side };
        let height = if open { side + px(HEIGHT) } else { side };
        let y = if self.below {
            bottom - side
        } else {
            bottom - height
        };
        let rect = inside(
            Bounds::new(point(center - width / 2., y), size(width, height)),
            area,
        );
        self.offset = (center - rect.left() - side / 2.).clamp(px(0.), width - side);
        rect
    }
    fn step(&mut self, mut r: Bounds<Pixels>, a: Bounds<Pixels>, dt: f32) -> Bounds<Pixels> {
        match self.motion {
            Motion::Rest => return r,
            Motion::Walk(v) => {
                r.origin.x += px(v * dt);
                if r.left() <= a.left() || r.right() >= a.right() {
                    self.motion = Motion::Climb;
                }
            }
            Motion::Climb => {
                r.origin.y -= px(155. * dt);
                if r.top() <= a.top() {
                    r.origin.x += px(if r.left() <= a.left() { 16. } else { -16. });
                    self.motion = Motion::Fall(0.);
                }
            }
            Motion::Fall(v) => {
                let v = v + 1450. * dt;
                r.origin.y += px(v * dt);
                self.motion = if r.bottom() >= a.bottom() && v >= 0. {
                    if v > 190. {
                        Motion::Fall(-v * 0.32)
                    } else {
                        Motion::Rest
                    }
                } else {
                    Motion::Fall(v)
                };
            }
        }
        inside(r, a)
    }
}

impl DesktopPet {
    pub(super) fn start(w: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(w, async move |weak, cx| {
            let mut delay = 120;
            let mut previous = None;
            let mut blocked_steps = 0;
            let mut last = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let dt = last.elapsed().as_secs_f32().min(0.06);
                last = Instant::now();
                let Ok(moving) = weak.update_in(cx, |this, w, cx| {
                    let s = &mut this.stage;
                    let mut changed = false;
                    if s.reaction.is_some_and(|(_, until)| Instant::now() >= until) {
                        s.reaction = None;
                        changed = true;
                    }
                    // Follow only this app's own window. Never inspect other applications.
                    if s.perched && !s.open && !s.paused && s.pressed.is_none() {
                        let display = w.display(cx).map(|d| d.id());
                        if let Ok(Some(main)) = cx.update_window(this.main, |_, main, cx| {
                            (main.is_visible() && main.display(cx).map(|d| d.id()) == display)
                                .then(|| main.bounds())
                        }) {
                            let area = work_area(w, cx);
                            let mut r = w.bounds();
                            r.origin.x = main.right() - r.size.width - px(24.);
                            r.origin.y = if main.top() - area.top() >= s.side() {
                                main.top() - s.side() + px(6.)
                            } else {
                                main.bottom() - s.side()
                            };
                            r = inside(r, area);
                            if r != w.bounds() {
                                native::place(w, r, cx)
                            }
                        }
                    }
                    let moving = s.motion != Motion::Rest;
                    if moving {
                        let current = w.bounds();
                        // Some compositors (notably Wayland) do not allow clients to
                        // position surfaces. Stop the timer instead of walking forever.
                        blocked_steps = if previous == Some(current.origin) {
                            blocked_steps + 1
                        } else {
                            0
                        };
                        previous = Some(current.origin);
                        if blocked_steps >= 24 {
                            s.motion = Motion::Rest;
                        } else {
                            let next = s.step(current, work_area(w, cx), dt);
                            native::place(w, next, cx);
                        }
                        changed = true;
                    } else if !s.paused {
                        previous = None;
                        blocked_steps = 0;
                        let (x, y) = native::cursor(w);
                        let axis = |p: f32| {
                            if p < -20. {
                                0
                            } else if p > 20. {
                                2
                            } else {
                                1
                            }
                        };
                        let gaze = axis(x - s.offset.as_f32() - s.side().as_f32() / 2.)
                            + 3 * axis(
                                y - if s.open && !s.below { HEIGHT } else { 0. }
                                    - s.side().as_f32() * 0.42,
                            );
                        changed |= gaze != s.gaze;
                        s.gaze = gaze;
                    }
                    if changed {
                        cx.notify()
                    }
                    moving
                }) else {
                    break;
                };
                delay = if moving { 32 } else { 135 };
            }
        })
        .detach();
    }
    fn layout(&mut self, open: bool, large: bool, w: &mut Window, cx: &mut Context<Self>) {
        let rect = self.stage.layout(w.bounds(), work_area(w, cx), open, large);
        native::place(w, rect, cx);
        if open {
            if !w.is_window_active() {
                w.activate();
            }
            self.input.update(cx, |i, cx| i.focus(w, cx));
        } else {
            w.blur(cx);
        }
        cx.notify();
    }
    fn play(&mut self, act: &str, w: &mut Window, cx: &mut Context<Self>) {
        let s = &mut self.stage;
        s.reaction = None;
        s.motion = Motion::Rest;
        let large = s.large;
        match act {
            "pet" => s.react("pet"),
            "eat" => s.react("eat"),
            "pause" => s.paused = !s.paused,
            "size" => self.layout(true, !large, w, cx),
            "hide" => self.layout(false, large, w, cx),
            "pin" => {
                s.perched = !s.perched;
                s.paused = false;
                self.layout(false, large, w, cx);
            }
            "walk" | "climb" | "jump" => {
                s.energy = s.energy.saturating_sub(6);
                s.joy = (s.joy + 3).min(100);
                s.perched = false;
                let a = work_area(w, cx);
                let mut r = s.layout(w.bounds(), a, false, large);
                let left = r.center().x < a.center().x;
                s.paused = false;
                s.motion = match act {
                    "walk" => Motion::Walk(if left { 126. } else { -126. }),
                    "climb" => {
                        r.origin.x = if left {
                            a.left()
                        } else {
                            a.right() - r.size.width
                        };
                        Motion::Climb
                    }
                    _ => Motion::Fall(-570.),
                };
                native::place(w, r, cx);
                w.blur(cx);
            }
            _ => {}
        }
        cx.notify();
    }
    pub(super) fn render_stage(
        &mut self,
        action: &'static str,
        mono: bool,
        accent: Hsla,
        message: String,
        pending: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if pending {
            self.stage.motion = Motion::Rest;
        }
        let s = &self.stage;
        let pose = s.pose(action);
        let side = s.side();
        let sprite = div()
            .id("desk-sprite")
            .size(side)
            .ml(s.offset)
            .flex_shrink_0()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.stage.pressed = Some(ev.position);
                    this.stage.motion = Motion::Rest;
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, w, cx| {
                let Some(p) = this.stage.pressed else { return };
                if ev.pressed_button == Some(MouseButton::Left)
                    && ((ev.position.x - p.x).abs() + (ev.position.y - p.y).abs()) > px(4.)
                {
                    this.stage.pressed = None;
                    this.stage.perched = false;
                    this.stage.react("drag");
                    cx.notify();
                    w.start_window_move();
                }
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.stage.pressed = None),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    if this.stage.pressed.take().is_some() {
                        if !this.stage.paused {
                            this.stage.react("pet");
                        }
                        this.layout(!this.stage.open, this.stage.large, w, cx);
                    }
                }),
            )
            .when_some(art::clip(&self.pet, pose, mono, true), |el, pic| {
                el.child(img(pic).id(pose).size(side))
            });
        if !s.open {
            return sprite.into_any_element();
        }
        let controls = [
            ("pet", I::Heart, t("Pet", "Acariciar")),
            ("eat", I::Apple, t("Feed", "Alimentar")),
            ("jump", I::ArrowUp, t("Jump", "Saltar")),
            ("walk", I::Footprints, t("Walk", "Caminar")),
            ("climb", I::Mountain, t("Climb", "Trepar")),
            (
                "pin",
                I::Pin,
                if s.perched {
                    t("Unpin", "Desanclar")
                } else {
                    t("Follow app window", "Seguir ventana de la app")
                },
            ),
            (
                "size",
                if s.large { I::ZoomOut } else { I::ZoomIn },
                t("Change size", "Cambiar tamaño"),
            ),
            (
                "pause",
                if s.paused { I::Play } else { I::Pause },
                if s.paused {
                    t("Resume", "Continuar")
                } else {
                    t("Pause", "Pausar")
                },
            ),
        ];
        let btn = |id: &'static str, icon: I, label: &'static str| {
            Button::new(id)
                .xsmall()
                .ghost()
                .size(px(25.))
                .px_0()
                .rounded_full()
                .icon(icon)
                .tooltip(label)
        };
        let meter = |icon: I, value: u8, color: Hsla| {
            h_flex()
                .gap_1()
                .items_center()
                .child(
                    gpui_kit::component::Icon::new(icon)
                        .size(px(12.))
                        .text_color(color),
                )
                .child(
                    div()
                        .w(px(44.))
                        .h(px(4.))
                        .rounded_full()
                        .bg(color.opacity(0.14))
                        .child(
                            div()
                                .w(px(0.44 * value as f32))
                                .h_full()
                                .rounded_full()
                                .bg(color),
                        ),
                )
        };
        let phrase = match pose {
            "paused" => t("Paused", "En pausa"),
            "eat" => t("Yum!", "¡Ñam!"),
            "pet" => "♥",
            _ if s.perched => t("Pinned", "Anclado"),
            _ => "",
        };
        let bubble = v_flex()
            .w_full()
            .h(px(HEIGHT))
            .flex_shrink_0()
            .p_2()
            .gap_1()
            .rounded(px(18.))
            .bg(cx.theme().background)
            .border_1()
            .border_color(accent.opacity(0.55))
            .text_color(cx.theme().foreground)
            .text_xs()
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.name.clone()),
                    )
                    .when(action == "thinking", |el| {
                        el.child(t("Thinking…", "Pensando…"))
                    })
                    .child(
                        btn("chat", I::ExternalLink, t("Open chat", "Abrir chat"))
                            .when(pending, |b| b.w_auto().px_2().label(t("Review", "Revisar")))
                            .on_click(cx.listener(|this, _, _, cx| this.visit(cx))),
                    )
                    .child(
                        btn("hide", I::ChevronDown, t("Hide chat", "Ocultar chat"))
                            .on_click(cx.listener(|this, _, w, cx| this.play("hide", w, cx))),
                    )
                    .child(
                        btn("close", I::Close, t("Close companion", "Cerrar mascota"))
                            .on_click(|_, w, _| w.remove_window()),
                    ),
            )
            .child(
                h_flex()
                    .gap_3()
                    .px_1()
                    .h(px(20.))
                    .items_center()
                    .child(meter(
                        I::Heart,
                        s.joy,
                        if mono {
                            accent
                        } else {
                            rgb_to_hsla(rgb(0xe77a98))
                        },
                    ))
                    .child(meter(I::Zap, s.energy, accent))
                    .child(
                        div()
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(phrase),
                    ),
            )
            .child(
                div()
                    .id("pet-response")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_1()
                    .child(self.notice.clone().unwrap_or(message)),
            )
            .child(
                h_flex()
                    .justify_center()
                    .gap_2()
                    .children(controls.into_iter().map(|(id, icon, label)| {
                        btn(id, icon, label)
                            .when(id == "pin" && s.perched, |b| b.bg(accent.opacity(0.23)))
                            .on_click(cx.listener(move |this, _, w, cx| this.play(id, w, cx)))
                    })),
            )
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.input).small()),
                    )
                    .child(
                        btn("send", I::ArrowUp, t("Send", "Enviar"))
                            .bg(accent.opacity(0.24))
                            .on_click(cx.listener(|this, _, w, cx| this.send(w, cx))),
                    ),
            );
        v_flex()
            .size_full()
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    this.play("hide", w, cx)
                }
            }))
            .children(if s.below {
                [sprite.into_any_element(), bubble.into_any_element()]
            } else {
                [bubble.into_any_element(), sprite.into_any_element()]
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Motion, SMALL, Stage, inside};
    use gpui::{Bounds, point, px, size};
    #[test]
    fn reactions_preserve_real_permission_requests() {
        let mut stage = Stage::new();
        stage.react("eat");
        assert_eq!(stage.energy, 100);
        assert_eq!(stage.pose("idle"), "eat");
        stage.paused = true;
        assert_eq!(stage.pose("permission"), "permission");
        assert_eq!(stage.pose("idle"), "paused");
    }
    #[test]
    fn chat_preserves_anchor_at_screen_edges() {
        let area = Bounds::new(point(px(-1200.), px(30.)), size(px(1200.), px(800.)));
        for x in [-1200., -770., -96.] {
            for y in [30., 350., 734.] {
                let mut s = Stage::default();
                let r = Bounds::new(point(px(x), px(y)), size(px(SMALL), px(SMALL)));
                let open = s.layout(r, area, true, false);
                assert_eq!(open, inside(open, area));
                assert_eq!(s.layout(open, area, false, false), r);
            }
        }
    }
    #[test]
    fn walk_climb_and_bounce_stop_inside_bounds() {
        let area = Bounds::new(point(px(0.), px(30.)), size(px(1200.), px(800.)));
        let mut s = Stage {
            motion: Motion::Walk(126.),
            ..Default::default()
        };
        let mut r = Bounds::new(point(px(900.), px(734.)), size(px(SMALL), px(SMALL)));
        let mut climbed = false;
        for _ in 0..600 {
            r = s.step(r, area, 0.032);
            climbed |= s.motion == Motion::Climb;
            assert_eq!(r, inside(r, area));
        }
        assert!(climbed && s.motion == Motion::Rest);
        assert_eq!(r.bottom(), area.bottom());
    }
}
