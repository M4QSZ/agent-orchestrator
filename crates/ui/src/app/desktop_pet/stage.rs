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
#[path = "ledges.rs"]
mod ledges;
#[path = "motion.rs"]
mod motion;
#[path = "windows.rs"]
mod windows;
use motion::{Motion, Play, inside};

pub(super) fn options(w: &Window, cx: &App, slot: usize) -> WindowOptions {
    let area = work_area(w, cx);
    let columns = ((area.size.width.as_f32() - 24.) / (SMALL + 8.)).max(1.) as usize;
    let bounds = Bounds::new(
        point(
            area.right() - px(SMALL + 32. + (slot % columns) as f32 * (SMALL + 8.)),
            area.bottom() - px(SMALL + (slot / columns) as f32 * SMALL),
        ),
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

// The registry contains only weak views, never conversation state. Coordinate
// greetings within one main window, on the UI thread, without polling other apps.
#[derive(Default)]
struct Companions(Vec<WeakEntity<DesktopPet>>);
impl Global for Companions {}

// A single long move is not a shake. Accumulate backtracking over a short
// window, including quick successive drags, ignoring small pointer tremors.
#[derive(Default)]
struct Shake {
    since: Option<Instant>,
    travel: f32,
    net: (f32, f32),
}
impl Shake {
    fn sample(&mut self, now: Instant, dx: f32, dy: f32) -> bool {
        if self.since.is_none_or(|start| now.duration_since(start).as_millis() > 1600) {
            *self = Self { since: Some(now), ..Default::default() };
        }
        let distance = dx.hypot(dy);
        if distance >= 3. {
            self.travel += distance;
            self.net.0 += dx;
            self.net.1 += dy;
        }
        self.travel - self.net.0.hypot(self.net.1) >= 245.
    }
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
    play: Play,
    ledges: ledges::Ledges,
    app_only: bool,
    awaiting_permission: bool,
    blocked: bool,
    dragging: bool,
    anchor: Point<Pixels>,
    drag_pos: Point<Pixels>,
    shake: Shake,
    dizzy: bool,
    clock: art::Playback,
    hello: motion::Hello,
    position: Option<(DisplayId, Bounds<Pixels>)>,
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
        self.hello.clear();
        if action != "drag" {
            self.paused = false;
        }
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
        if self.dragging { return if self.dizzy { "dizzy" } else { "drag" }; }
        if let Some((pose, _)) = self.reaction {
            return pose;
        }
        self.hello.pose().or_else(|| self.play.pose()).unwrap_or(if action == "idle" {
            LOOK[self.gaze]
        } else {
            action
        })
    }
    fn free(&self) -> bool {
        !self.open
            && !self.paused
            && !self.perched
            && !self.awaiting_permission
            && !self.blocked
            && self.pressed.is_none()
            && !self.dragging
    }
    fn sociable(&self) -> bool {
        self.free() && self.hello.ready() && self.reaction.is_none()
            && !self.ledges.attached() && matches!(self.play.motion, Motion::Rest | Motion::Walk(_))
    }

    fn greet(&mut self, main: AnyWindowHandle, cx: &mut Context<DesktopPet>) -> bool {
        let Some((display, here)) = self.position else { return false };
        if !self.sociable() { return false; }
        let pets = &cx.global::<Companions>().0;
        if pets.len() < 2 { return false; }
        for pet in pets.clone() {
            if pet.entity_id() == cx.entity_id() { continue; }
            if pet.update(cx, |other, cx| {
                let s = &mut other.stage;
                if other.main == main && s.sociable()
                    && let Some((screen, there)) = s.position
                    && screen == display
                    && self.hello.meet(here, &mut s.hello, there)
                {
                    self.joy = (self.joy + 4).min(100);
                    s.joy = (s.joy + 4).min(100);
                    cx.notify();
                    return true;
                }
                false
            }).unwrap_or(false) { return true; }
        }
        false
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
}

impl DesktopPet {
    pub(super) fn start(w: &Window, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        let id = view.entity_id();
        cx.default_global::<Companions>().0.push(view);
        cx.on_release(move |_, cx| {
            if cx.has_global::<Companions>() {
                cx.global_mut::<Companions>().0.retain(|other| other.entity_id() != id);
            }
        }).detach();
        // Keep climb targets current while the menu is open. Sample off the UI thread.
        cx.spawn_in(w, async move |weak, cx| {
            loop {
                let Ok(state) = weak.update_in(cx, |this, w, cx| {
                    let s = &this.stage;
                    let choosing_action = s.open && !s.paused && !s.perched && !s.awaiting_permission;
                    if !(s.free() || choosing_action) || (cx.reduce_motion() && !s.ledges.attached()) {
                        return None;
                    }
                    Some((windows::Screen::for_window(w, cx), s.app_only, choosing_action))
                }) else {
                    break;
                };
                if let Some((screen, app_only, _)) = state {
                    let mut frames = if let Some(screen) = screen.filter(|_| !app_only) {
                        cx.background_executor()
                            .spawn(async move { screen.sample() })
                            .await
                    } else {
                        Vec::new()
                    };
                    if weak
                        .update_in(cx, |this, w, cx| {
                            if windows::Screen::for_window(w, cx) != screen
                                || this.stage.app_only != app_only
                            {
                                return;
                            }
                            let area = work_area(w, cx);
                            frames.retain(|(_, r)| r.intersects(&area));
                            if frames.is_empty() {
                                let display = w.display(cx).map(|d| d.id());
                                if let Ok(Some(main)) =
                                    cx.update_window(this.main, |_, main, cx| {
                                        (main.is_visible()
                                            && main.display(cx).map(|d| d.id()) == display)
                                            .then(|| {
                                                (
                                                    windows::Screen::for_window(main, cx)
                                                        .map_or(0, |s| s.pet),
                                                    main.bounds(),
                                                )
                                            })
                                    })
                                {
                                    frames.push(main);
                                }
                            }
                            this.stage.ledges.frames = frames;
                        })
                        .is_err()
                    {
                        break;
                    }
                }
                cx.background_executor()
                    .timer(Duration::from_millis(match state {
                        Some((_, _, false)) => 160,
                        Some((_, _, true)) => 550,
                        None => 360,
                    }))
                    .await;
            }
        })
        .detach();
        cx.spawn_in(w, async move |weak, cx| {
            let mut delay = 120;
            let mut previous = None;
            let mut drag_sample = None;
            let mut next_meeting = Instant::now();
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            let mut next_stack_check = Instant::now();
            let mut blocked_steps = 0;
            let mut last = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let dt = last.elapsed().as_secs_f32();
                last = Instant::now();
                let Ok(moving) = weak.update_in(cx, |this, w, cx| {
                    let s = &mut this.stage;
                    #[cfg(any(target_os = "macos", target_os = "windows"))]
                    if last >= next_stack_check {
                        native::maintain(w);
                        next_stack_check = last + Duration::from_millis(700);
                    }
                    let mut changed = s.clock.tick();
                    let reduced = cx.reduce_motion();
                    if s.reaction.is_some_and(|(_, until)| Instant::now() >= until) {
                        s.reaction = None;
                        changed = true;
                    }
                    if s.dragging {
                        // A native drag can consume the mouse-up event. On compositors
                        // without button state, wait for placement to settle.
                        let pos = w.bounds().origin;
                        let delta = pos - s.drag_pos;
                        s.drag_pos = pos;
                        if !reduced && !s.paused && !s.dizzy
                            && s.shake.sample(last, delta.x.as_f32(), delta.y.as_f32()) {
                            s.dizzy = true;
                            changed = true;
                        }
                        let (prev, since) = drag_sample.get_or_insert((pos, Instant::now()));
                        if *prev != pos {
                            *prev = pos;
                            *since = Instant::now();
                        }
                        let down = native::left_down();
                        if down.unwrap_or_else(|| since.elapsed() < Duration::from_millis(220)) {
                            // Native modal move loops can swallow all intermediate events.
                            // Follow the pointer from our own timer where button state is available.
                            if down.is_some() {
                                let (x, y) = native::cursor(w);
                                let mut r = w.bounds();
                                r.origin += point(px(x), px(y)) - s.anchor;
                                if r.origin != pos { native::place(w, r, cx); }
                            }
                            if changed { cx.notify(); }
                            return true;
                        }
                        drag_sample = None;
                        s.dragging = false;
                        s.reaction = None;
                        if std::mem::take(&mut s.dizzy) && !reduced && !s.paused {
                            s.shake = Shake::default();
                            s.reaction = Some(("dizzy", last + Duration::from_millis(2050)));
                            s.energy = s.energy.saturating_sub(3);
                        }
                        if s.open {
                            let rect = s.layout(w.bounds(), work_area(w, cx), false, s.large);
                            native::place(w, rect, cx);
                            w.blur(cx);
                            cx.notify();
                            return true;
                        }
                        changed = true;
                    }
                    // Pin mode follows the owning window alone.
                    if s.perched && !s.open && !s.paused && s.pressed.is_none() {
                        let display = w.display(cx).map(|d| d.id());
                        if let Ok(Some((_, main))) = cx.update_window(this.main, |_, main, cx| {
                            (main.is_visible() && main.display(cx).map(|d| d.id()) == display).then(
                                || {
                                    (
                                        windows::Screen::for_window(main, cx).map_or(0, |s| s.pet),
                                        main.bounds(),
                                    )
                                },
                            )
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
                    let mut moving = false;
                    let current = w.bounds();
                    let area = work_area(w, cx);
                    let above_floor = current.bottom() + px(0.75) < area.bottom();
                    if reduced {
                        s.hello.clear();
                    } else if last >= next_meeting {
                        next_meeting = last + Duration::from_millis(90);
                        s.position = w.display(cx).map(|d| (d.id(), current));
                        changed |= s.greet(this.main, cx);
                    }
                    let greeting = s.hello.hold(&mut s.play);
                    changed |= !greeting && matches!(s.reaction, None) && !s.hello.ready() && s.play.motion != Motion::Rest && previous.is_none();
                    let recovering = matches!(s.reaction, Some(("dizzy", _)));
                    if s.free() && !greeting && (!recovering || above_floor || s.play.motion != Motion::Rest)
                        && (!reduced || s.play.motion != Motion::Rest || above_floor)
                    {
                        // Stop retrying if a compositor forbids programmatic placement.
                        if previous == Some(current.origin) {
                            blocked_steps += 1;
                        } else {
                            blocked_steps = 0;
                        }
                        if blocked_steps >= 24 {
                            s.ledges.detach();
                            s.play.rest();
                            s.blocked = true;
                            changed = true;
                        } else {
                            let before = s.play.pose();
                            let next = s.ledges.step(&mut s.play, current, area, dt);
                            moving = s.play.motion != Motion::Rest;
                            changed |= before != s.play.pose();
                            if next != current {
                                native::place(w, next, cx);
                            }
                            previous = moving.then_some(current.origin);
                        }
                    }
                    if !moving {
                        previous = None;
                        blocked_steps = 0;
                    }
                    if !moving && !s.paused && !reduced && !greeting {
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
                    moving || greeting || s.reaction.is_some() || s.pressed.is_some()
                }) else {
                    break;
                };
                delay = if moving { 16 } else { 60 };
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
        s.hello.clear();
        s.ledges.detach();
        s.play.rest();
        let large = s.large;
        match act {
            "pet" => s.react("pet"),
            "eat" => s.react("eat"),
            "pause" => s.paused = !s.paused,
            "size" => self.layout(true, !large, w, cx),
            "hide" => self.layout(false, large, w, cx),
            "windows" => {
                s.app_only = !s.app_only;
                s.ledges.frames.clear();
            }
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
                s.blocked = false;
                // If the chat was just opened, the last sample can be stale.
                // The app's live frame also works without window-list support.
                if act == "climb" && (s.app_only || s.ledges.frames.is_empty()) {
                    let display = w.display(cx).map(|d| d.id());
                    s.ledges.frames.clear();
                    if let Ok(Some(main)) = cx.update_window(self.main, |_, main, cx| {
                        (main.is_visible() && main.display(cx).map(|d| d.id()) == display).then(
                            || {
                                (
                                    windows::Screen::for_window(main, cx).map_or(0, |s| s.pet),
                                    main.bounds(),
                                )
                            },
                        )
                    }) {
                        s.ledges.frames.push(main);
                    }
                }
                match act {
                    "walk" => s.play.motion = Motion::Walk(if left { 126. } else { -126. }),
                    "climb" => {
                        if let Some(edge) = s.ledges.climb(&mut s.play, r, a) {
                            r = edge;
                        } else {
                            r.origin.x = if left {
                                a.left()
                            } else {
                                a.right() - r.size.width
                            };
                            s.play.climb(left, (r.top() - a.top()).as_f32());
                        }
                    }
                    _ => s.play.motion = Motion::Air { vx: 0., vy: -570. },
                }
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
        self.stage.awaiting_permission = pending || action == "permission";
        if self.stage.awaiting_permission && self.stage.play.motion != Motion::Rest {
            self.stage.ledges.detach();
            self.stage.play.rest();
        }
        let s = &mut self.stage;
        let pose = s.pose(action);
        let side = s.side();
        let sprite = div()
            .id("desk-sprite")
            .aria_label(self.name.clone())
            .size(side)
            .ml(s.offset)
            .flex_shrink_0()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, w, cx| this.play("pause", w, cx)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.stage.hello.clear();
                    this.stage.pressed = Some(ev.position);
                    this.stage.ledges.detach();
                    this.stage.play.rest();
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
                    this.stage.blocked = false;
                    this.stage.dragging = true;
                    this.stage.drag_pos = w.bounds().origin;
                    this.stage.anchor = p;
                    this.stage.react("drag");
                    cx.notify();
                    if native::left_down().is_none() {
                        w.start_window_move();
                    }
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
            .when_some(art::desktop_clip(&self.pet, pose, mono), |el, pic| {
                let frame = s.clock.show(&pic, cx.reduce_motion());
                el.child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                    let _ = w.paint_image(bounds, bounds, Default::default(), 0., pic, frame, false);
                }).size(side))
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
                "windows",
                I::Monitor,
                if s.app_only {
                    t("Allow other windows", "Permitir otras ventanas")
                } else {
                    t(
                        "Use only this app’s window",
                        "Usar solo la ventana de esta app",
                    )
                },
            ),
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
                .size(px(30.))
                .px_0()
                .rounded_full()
                .accessibility_label(label)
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
            _ if s.app_only => t("This app only", "Solo esta app"),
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
                            .text_size(px(14.))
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
                    .items_center()
                    .gap(px(4.))
                    .children(controls.into_iter().map(|(id, icon, label)| {
                        btn(id, icon, label)
                            .when(
                                (id == "pin" && s.perched)
                                    || (id == "pause" && s.paused)
                                    || (id == "windows" && s.app_only),
                                |b| b.bg(accent.opacity(0.23)),
                            )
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
    use super::{SMALL, Stage, inside};
    use gpui::{Bounds, point, px, size};
    #[test]
    fn shake_requires_recent_backtracking_not_a_long_drag() {
        use std::time::{Instant, Duration};
        let mut shake = super::Shake::default();
        let now = Instant::now();
        for _ in 0..30 { assert!(!shake.sample(now, 40., 1.)); }
        let later = now + Duration::from_secs(2);
        assert!(!shake.sample(later, -160., 0.));
        assert!(shake.sample(later + Duration::from_millis(100), 145., 0.));
        assert!(!shake.sample(later + Duration::from_secs(3), 1., -1.));
    }
    #[test]
    fn reactions_preserve_real_permission_requests() {
        let mut stage = Stage::new();
        stage.react("eat");
        assert_eq!(stage.energy, 100);
        assert_eq!(stage.pose("idle"), "eat");
        stage.paused = true;
        stage.react("drag");
        assert!(stage.paused);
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
    fn play_yields_to_user_interaction_and_permissions() {
        assert!(Stage::new().free());
        for field in 0..7 {
            let mut s = Stage::new();
            match field {
                0 => s.open = true,
                1 => s.paused = true,
                2 => s.perched = true,
                3 => s.pressed = Some(point(px(2.), px(2.))),
                4 => s.dragging = true,
                5 => s.awaiting_permission = true,
                _ => s.blocked = true,
            }
            assert!(!s.free());
        }
    }
}
