//! `AppRootShell` e islas GPUI CE 0.3.0 retenidas (`Entity<V>`) sin cascada de `dirty_views`.
//!
//! Clave de retención real en GPUI CE 0.3.0:
//! - `AgentCockpitApp` es una entidad modelo pura (NUNCA es vista ancestro en el `dispatch_tree`);
//!   la vista raíz montada en `Root::new` es [`AppRootShell`].
//! - Cuando una micro-animación (`IsolatedAnimView`, `TimelineAdaptiveBarsView`, `LiquidLogoView`)
//!   llama `cx.notify()`, `Window::mark_view_dirty` sube por `dispatch_tree` marcando solo
//!   `[anim, isla_dueña, AppRootShell, Root]`. `AgentCockpitApp` NO entra en `dirty_views`.
//! - Como las islas hermanas dependen únicamente de `AgentCockpitApp` (y sus propios props),
//!   `ViewState::reusable` devuelve `true` y GPUI reutiliza layout, prepaint y paint en O(1)
//!   con **0 renders de islas hermanas**.
//! - Cuando `AgentCockpitApp` llama `cx.notify()`, todas las islas se invalidan en el mismo frame.

mod defs;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, Render, StyleRefinement, Styled,
    WeakEntity, Window,
};

use super::AgentCockpitApp;
pub(in crate::app) use defs::{
    ChatFeedIsland, ChatFeedIslandProps, ChatTimelineIsland, ChatTimelineIslandProps,
    ComposerDockIsland, ComposerDockIslandProps, HeaderIsland, HeaderIslandProps, MainChatIsland,
    MainChatIslandProps, RightPanelIsland, RightPanelIslandProps, SidebarFooterIsland,
    SidebarFooterIslandProps, SidebarIsland, SidebarIslandProps,
};

/// Vista raíz mínima montada en `gpui_kit::base::Root`.
///
/// Separa la identidad de vista raíz (`AppRootShell`) de la entidad de estado (`AgentCockpitApp`)
/// para impedir que `Window::mark_view_dirty` invalide a `AgentCockpitApp` cuando anima un hijo.
pub struct AppRootShell {
    app: Entity<AgentCockpitApp>,
}

impl AppRootShell {
    pub fn new(app: Entity<AgentCockpitApp>) -> Self {
        Self { app }
    }
}

impl Render for AppRootShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.app
            .update(cx, |this, cx| this.render_root(window, cx).into_any_element())
    }
}

struct IslandSlot<V, P> {
    entity: Entity<V>,
    props: Rc<Cell<P>>,
    rendered: Rc<Cell<Option<P>>>,
}

impl<V: 'static, P: Copy + PartialEq + Default + 'static> IslandSlot<V, P> {
    fn new(
        cx: &mut Context<AgentCockpitApp>,
        build: impl FnOnce(WeakEntity<AgentCockpitApp>, Rc<Cell<P>>, Rc<Cell<Option<P>>>) -> V,
    ) -> Self {
        let app = cx.weak_entity();
        let props = Rc::new(Cell::new(P::default()));
        let rendered = Rc::new(Cell::new(None));
        let entity = {
            let props = Rc::clone(&props);
            let rendered = Rc::clone(&rendered);
            cx.new(move |_| build(app, props, rendered))
        };
        Self {
            entity,
            props,
            rendered,
        }
    }

    fn sync(&self, next: P, cx: &mut Context<AgentCockpitApp>) -> Entity<V> {
        if self.props.get() != next {
            self.props.set(next);
            let entity = self.entity.clone();
            let props = Rc::clone(&self.props);
            let rendered = Rc::clone(&self.rendered);
            cx.defer(move |cx| {
                if rendered.get() != Some(props.get()) {
                    entity.update(cx, |_, cx| cx.notify());
                }
            });
        }
        self.entity.clone()
    }
}

fn full_cached_style() -> StyleRefinement {
    StyleRefinement::default().size_full().min_w_0().min_h_0()
}

pub(in crate::app) struct ViewIslands {
    // A reused panel skips prepaint. Keep its most recent card bounds across root frames.
    pub(super) right_card_bounds: super::preview_panel::LiveGlassBounds,
    pub(super) native_panels: Rc<Cell<Option<crate::macos_glass::GlassPanelLayout>>>,
    sidebar: IslandSlot<SidebarIsland, SidebarIslandProps>,
    sidebar_footer: IslandSlot<SidebarFooterIsland, SidebarFooterIslandProps>,
    header: IslandSlot<HeaderIsland, HeaderIslandProps>,
    main_chat: IslandSlot<MainChatIsland, MainChatIslandProps>,
    chat_feed: IslandSlot<ChatFeedIsland, ChatFeedIslandProps>,
    composer_dock: IslandSlot<ComposerDockIsland, ComposerDockIslandProps>,
    chat_timeline: IslandSlot<ChatTimelineIsland, ChatTimelineIslandProps>,
    right_panel: IslandSlot<RightPanelIsland, RightPanelIslandProps>,
}

impl ViewIslands {
    pub(in crate::app) fn new(cx: &mut Context<AgentCockpitApp>) -> Self {
        Self {
            right_card_bounds: Rc::default(),
            native_panels: Rc::default(),
            sidebar: IslandSlot::new(cx, SidebarIsland::new),
            sidebar_footer: IslandSlot::new(cx, SidebarFooterIsland::new),
            header: IslandSlot::new(cx, HeaderIsland::new),
            main_chat: IslandSlot::new(cx, MainChatIsland::new),
            chat_feed: IslandSlot::new(cx, ChatFeedIsland::new),
            composer_dock: IslandSlot::new(cx, ComposerDockIsland::new),
            chat_timeline: IslandSlot::new(cx, ChatTimelineIsland::new),
            right_panel: IslandSlot::new(cx, RightPanelIsland::new),
        }
    }

    pub(in crate::app) fn sidebar(
        &self,
        props: SidebarIslandProps,
        cx: &mut Context<AgentCockpitApp>,
    ) -> AnyElement {
        self.sidebar
            .sync(props, cx)
            .cached(full_cached_style())
            .into_any_element()
    }

    pub(in crate::app) fn sidebar_footer(
        &self,
        props: SidebarFooterIslandProps,
        cx: &mut Context<AgentCockpitApp>,
    ) -> AnyElement {
        self.sidebar_footer.sync(props, cx).into_any_element()
    }

    pub(in crate::app) fn header(
        &self,
        props: HeaderIslandProps,
        cx: &mut Context<AgentCockpitApp>,
    ) -> AnyElement {
        self.header.sync(props, cx).into_any_element()
    }

    pub(in crate::app) fn main_chat(
        &self,
        props: MainChatIslandProps,
        cx: &mut Context<AgentCockpitApp>,
    ) -> AnyElement {
        self.main_chat
            .sync(props, cx)
            .cached(full_cached_style())
            .into_any_element()
    }

    pub(in crate::app) fn chat_feed(
        &self,
        props: ChatFeedIslandProps,
        cx: &mut Context<AgentCockpitApp>,
    ) -> AnyElement {
        self.chat_feed
            .sync(props, cx)
            .cached(full_cached_style())
            .into_any_element()
    }

    pub(in crate::app) fn composer_dock(
        &self,
        props: ComposerDockIslandProps,
        cx: &mut Context<AgentCockpitApp>,
    ) -> AnyElement {
        self.composer_dock.sync(props, cx).into_any_element()
    }

    pub(in crate::app) fn chat_timeline(
        &self,
        props: ChatTimelineIslandProps,
        cx: &mut Context<AgentCockpitApp>,
    ) -> AnyElement {
        self.chat_timeline
            .sync(props, cx)
            .cached(full_cached_style())
            .into_any_element()
    }

    pub(in crate::app) fn notify_chat_timeline(&self, cx: &mut gpui::App) {
        self.chat_timeline.entity.update(cx, |_, cx| cx.notify());
    }

    pub(in crate::app) fn right_panel(
        &self,
        props: RightPanelIslandProps,
        cx: &mut Context<AgentCockpitApp>,
    ) -> AnyElement {
        self.right_panel
            .sync(props, cx)
            .cached(full_cached_style())
            .into_any_element()
    }
}
