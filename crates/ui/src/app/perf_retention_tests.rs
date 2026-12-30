//! Pruebas de regresión GPUI CE 0.3.0 (`TestApp`) para retención real de islas y circuit-breaker.
//!
//! Bloquea en CI cualquier regresión que vuelva a provocar tormentas de re-renderizado entre
//! paneles hermanos cuando una micro-animación (`ThinkingRipple`, `TimelineAdaptiveBarsView`)
//! llama `cx.notify()`.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement, Render, StyleRefinement, Styled,
    TestApp, WeakEntity, Window, div, px,
};

use crate::usage_ring::{
    AnimCadence, UiJankCircuitBreaker, effective_anim_interval_ms, is_anim_circuit_breaker_active,
    set_anim_circuit_breaker,
};

struct MockModel {
    revision: usize,
}

struct AnimLeaf {
    ticks: usize,
    renders: Rc<Cell<usize>>,
}

impl Render for AnimLeaf {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        div().size(px(12.)).child(self.ticks.to_string())
    }
}

struct RetainedPanel {
    model: WeakEntity<MockModel>,
    renders: Rc<Cell<usize>>,
    anim: Option<Entity<AnimLeaf>>,
}

impl Render for RetainedPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let rev = self
            .model
            .upgrade()
            .map(|m| m.read(cx).revision)
            .unwrap_or(0);
        let mut el = div().size_full().child(rev.to_string());
        if let Some(anim) = &self.anim {
            el = el.child(anim.clone());
        }
        el
    }
}

struct MockMainChat {
    model: WeakEntity<MockModel>,
    feed: Entity<RetainedPanel>,
    composer: Entity<RetainedPanel>,
    timeline: Entity<RetainedPanel>,
}

impl Render for MockMainChat {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _rev = self
            .model
            .upgrade()
            .map(|m| m.read(cx).revision)
            .unwrap_or(0);
        div()
            .size_full()
            .flex()
            .flex_row()
            .child(
                div()
                    .w(px(36.))
                    .h_full()
                    .child(self.timeline.clone().cached(StyleRefinement::default().size_full())),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_1()
                            .w_full()
                            .child(self.feed.clone().cached(StyleRefinement::default().size_full())),
                    )
                    .child(self.composer.clone()),
            )
    }
}

struct MockRootShell {
    model: Entity<MockModel>,
    sidebar: Entity<RetainedPanel>,
    header: Entity<RetainedPanel>,
    main_chat: Entity<MockMainChat>,
    right_panel: Entity<RetainedPanel>,
}

impl Render for MockRootShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _rev = self.model.read(cx).revision;
        div()
            .size(px(900.))
            .flex()
            .flex_row()
            .child(
                div()
                    .w(px(240.))
                    .h_full()
                    .child(self.sidebar.clone().cached(StyleRefinement::default().size_full())),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.header.clone())
                    .child(
                        div()
                            .flex_1()
                            .w_full()
                            .child(self.main_chat.clone().cached(StyleRefinement::default().size_full())),
                    ),
            )
            .child(
                div()
                    .w(px(240.))
                    .h_full()
                    .child(self.right_panel.clone().cached(StyleRefinement::default().size_full())),
            )
    }
}

#[test]
fn app_root_shell_retains_all_sibling_islands_during_child_anim_ticks() {
    let mut app = TestApp::new();
    let model = app.update(|cx| cx.new(|_| MockModel { revision: 1 }));

    let sidebar_renders = Rc::new(Cell::new(0));
    let header_renders = Rc::new(Cell::new(0));
    let feed_renders = Rc::new(Cell::new(0));
    let composer_renders = Rc::new(Cell::new(0));
    let timeline_renders = Rc::new(Cell::new(0));
    let right_renders = Rc::new(Cell::new(0));
    let sb_anim_renders = Rc::new(Cell::new(0));
    let tl_anim_renders = Rc::new(Cell::new(0));

    let sb_anim = app.update(|cx| {
        cx.new(|_| AnimLeaf {
            ticks: 0,
            renders: Rc::clone(&sb_anim_renders),
        })
    });
    let tl_anim = app.update(|cx| {
        cx.new(|_| AnimLeaf {
            ticks: 0,
            renders: Rc::clone(&tl_anim_renders),
        })
    });

    let mut window = app.open_window({
        let model = model.clone();
        let sb_anim = sb_anim.clone();
        let tl_anim = tl_anim.clone();
        let sidebar_renders = Rc::clone(&sidebar_renders);
        let header_renders = Rc::clone(&header_renders);
        let feed_renders = Rc::clone(&feed_renders);
        let composer_renders = Rc::clone(&composer_renders);
        let timeline_renders = Rc::clone(&timeline_renders);
        let right_renders = Rc::clone(&right_renders);
        move |_, cx| {
            let weak = model.downgrade();
            let sidebar = cx.new(|_| RetainedPanel {
                model: weak.clone(),
                renders: sidebar_renders,
                anim: Some(sb_anim),
            });
            let header = cx.new(|_| RetainedPanel {
                model: weak.clone(),
                renders: header_renders,
                anim: None,
            });
            let feed = cx.new(|_| RetainedPanel {
                model: weak.clone(),
                renders: feed_renders,
                anim: None,
            });
            let composer = cx.new(|_| RetainedPanel {
                model: weak.clone(),
                renders: composer_renders,
                anim: None,
            });
            let timeline = cx.new(|_| RetainedPanel {
                model: weak.clone(),
                renders: timeline_renders,
                anim: Some(tl_anim),
            });
            let main_chat = cx.new(|_| MockMainChat {
                model: weak.clone(),
                feed,
                composer,
                timeline,
            });
            let right_panel = cx.new(|_| RetainedPanel {
                model: weak,
                renders: right_renders,
                anim: None,
            });
            MockRootShell {
                model,
                sidebar,
                header,
                main_chat,
                right_panel,
            }
        }
    });

    window.draw();
    assert_eq!(sidebar_renders.get(), 1);
    assert_eq!(header_renders.get(), 1);
    assert_eq!(feed_renders.get(), 1);
    assert_eq!(composer_renders.get(), 1);
    assert_eq!(timeline_renders.get(), 1);
    assert_eq!(right_renders.get(), 1);

    // 10 sidebar equalizer animation ticks: ZERO sibling renders in header, chat feed,
    // composer, timeline, or right panel.
    for tick in 1..=10 {
        app.update(|cx| {
            sb_anim.update(cx, |a, cx| {
                a.ticks = tick;
                cx.notify();
            });
        });
        window.draw();
    }
    assert_eq!(sb_anim_renders.get(), 11);
    assert_eq!(header_renders.get(), 1, "header must stay retained on sidebar anim tick");
    assert_eq!(feed_renders.get(), 1, "chat feed must stay retained on sidebar anim tick");
    assert_eq!(composer_renders.get(), 1, "composer must stay retained on sidebar anim tick");
    assert_eq!(timeline_renders.get(), 1, "timeline must stay retained on sidebar anim tick");
    assert_eq!(right_renders.get(), 1, "right panel must stay retained on sidebar anim tick");

    // 10 timeline adaptive-bars ticks: ZERO renders in sidebar, header, chat feed,
    // composer, or right panel.
    let sidebar_before_tl = sidebar_renders.get();
    for tick in 1..=10 {
        app.update(|cx| {
            tl_anim.update(cx, |a, cx| {
                a.ticks = tick;
                cx.notify();
            });
        });
        window.draw();
    }
    assert_eq!(tl_anim_renders.get(), 11);
    assert_eq!(
        sidebar_renders.get(),
        sidebar_before_tl,
        "sidebar must stay retained on timeline tick"
    );
    assert_eq!(header_renders.get(), 1, "header must stay retained on timeline tick");
    assert_eq!(feed_renders.get(), 1, "chat feed must stay retained on timeline tick");
    assert_eq!(composer_renders.get(), 1, "composer must stay retained on timeline tick");
    assert_eq!(right_renders.get(), 1, "right panel must stay retained on timeline tick");

    // Model state change: every island updates in the same frame (zero stale UI).
    let sb_before_model = sidebar_renders.get();
    let tl_before_model = timeline_renders.get();
    app.update(|cx| {
        model.update(cx, |m, cx| {
            m.revision += 1;
            cx.notify();
        });
    });
    window.draw();
    assert_eq!(sidebar_renders.get(), sb_before_model + 1);
    assert_eq!(header_renders.get(), 2);
    assert_eq!(feed_renders.get(), 2);
    assert_eq!(composer_renders.get(), 2);
    assert_eq!(timeline_renders.get(), tl_before_model + 1);
    assert_eq!(right_renders.get(), 2);
}

#[test]
fn adaptive_anim_cadence_and_circuit_breaker_degrade_and_recover() {
    set_anim_circuit_breaker(false);
    assert!(!is_anim_circuit_breaker_active());
    assert_eq!(effective_anim_interval_ms(AnimCadence::Interactive), 16);
    assert_eq!(effective_anim_interval_ms(AnimCadence::Smooth), 33);
    assert_eq!(effective_anim_interval_ms(AnimCadence::Ambient), 50);

    let mut breaker = UiJankCircuitBreaker::default();
    // Healthy 60 FPS interactive animations with 0 slow frames must NEVER trip the breaker.
    assert_eq!(breaker.record_window(600, 0), None);
    assert_eq!(breaker.record_window(600, 0), None);
    assert!(!breaker.is_tripped());

    // 1 hot window does not trip immediately (avoids transient resize spikes).
    assert_eq!(breaker.record_window(420, 2), None);
    assert!(!breaker.is_tripped());
    // 2nd consecutive hot window trips the breaker.
    assert_eq!(breaker.record_window(380, 6), Some(true));
    assert!(breaker.is_tripped());

    set_anim_circuit_breaker(true);
    assert!(is_anim_circuit_breaker_active());
    assert_eq!(effective_anim_interval_ms(AnimCadence::Interactive), 80);
    assert_eq!(effective_anim_interval_ms(AnimCadence::Smooth), 80);
    assert_eq!(effective_anim_interval_ms(AnimCadence::Ambient), 80);

    // 1 healthy window recovers cleanly.
    assert_eq!(breaker.record_window(120, 0), Some(false));
    assert!(!breaker.is_tripped());
    set_anim_circuit_breaker(false);
    assert!(!is_anim_circuit_breaker_active());
}
