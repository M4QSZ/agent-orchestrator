//! Islas GPUI CE 0.3.0 retenidas (`Entity<V>`) para los paneles principales de Cockpit.
//!
//! Cada isla lee `AgentCockpitApp` vía `WeakEntity::update`, registrando automáticamente su
//! dependencia sobre `AgentCockpitApp`:
//! - Cuando `AgentCockpitApp` llama `cx.notify()`, todas las islas se invalidan en el mismo frame
//!   (cero riesgo de UI desincronizada).
//! - Cuando una micro-animación (`IsolatedAnimView`, `IsolatedPetHeadView`, `TimelineAdaptiveBarsView`,
//!   `LiquidLogoView`) llama `cx.notify()` a 60 FPS, `AgentCockpitApp` NO está en `dirty_views` y
//!   todas las islas hermanas no afectadas reutilizan layout, prepaint y paint en O(1).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, AppContext as _, Context, Entity, IntoElement, Render, WeakEntity, Window, div};

use super::AgentCockpitApp;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) struct SidebarIslandProps {
    pub left_traffic_inset: bool,
    pub is_fullscreen: bool,
    pub is_overlay: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) struct HeaderIslandProps {
    pub is_fullscreen: bool,
    pub left_traffic_inset: bool,
    pub has_right_win_controls: bool,
    pub docked_sidebar_open: bool,
    pub workspace_w_bits: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) struct MainChatIslandProps {
    pub chat_area_w_bits: u32,
    pub vp_h_bits: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) struct RightPanelIslandProps {
    pub top_pad_bits: u32,
    pub is_fullscreen: bool,
    pub is_overlay: bool,
}

pub(in crate::app) struct SidebarIsland {
    app: WeakEntity<AgentCockpitApp>,
    props: Rc<Cell<SidebarIslandProps>>,
}

impl Render for SidebarIsland {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.props.get();
        let Some(app) = self.app.upgrade() else {
            return div().into_any_element();
        };
        app.update(cx, |this, cx| {
            this.render_sidebar(p.left_traffic_inset, p.is_fullscreen, p.is_overlay, cx)
                .into_any_element()
        })
    }
}

pub(in crate::app) struct HeaderIsland {
    app: WeakEntity<AgentCockpitApp>,
    props: Rc<Cell<HeaderIslandProps>>,
}

impl Render for HeaderIsland {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.props.get();
        let Some(app) = self.app.upgrade() else {
            return div().into_any_element();
        };
        app.update(cx, |this, cx| {
            this.render_header(
                p.is_fullscreen,
                p.left_traffic_inset,
                p.has_right_win_controls,
                p.docked_sidebar_open,
                f32::from_bits(p.workspace_w_bits),
                cx,
            )
            .into_any_element()
        })
    }
}

pub(in crate::app) struct MainChatIsland {
    app: WeakEntity<AgentCockpitApp>,
    props: Rc<Cell<MainChatIslandProps>>,
}

impl Render for MainChatIsland {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.props.get();
        let Some(app) = self.app.upgrade() else {
            return div().into_any_element();
        };
        app.update(cx, |this, cx| {
            this.render_main_chat(
                f32::from_bits(p.chat_area_w_bits),
                f32::from_bits(p.vp_h_bits),
                cx,
            )
            .into_any_element()
        })
    }
}

pub(in crate::app) struct RightPanelIsland {
    app: WeakEntity<AgentCockpitApp>,
    props: Rc<Cell<RightPanelIslandProps>>,
}

impl Render for RightPanelIsland {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.props.get();
        let Some(app) = self.app.upgrade() else {
            return div().into_any_element();
        };
        app.update(cx, |this, cx| {
            this.render_right_panel(
                f32::from_bits(p.top_pad_bits),
                p.is_fullscreen,
                p.is_overlay,
                None,
                cx,
            )
            .into_any_element()
        })
    }
}

pub(in crate::app) struct ViewIslands {
    sidebar: Entity<SidebarIsland>,
    sidebar_props: Rc<Cell<SidebarIslandProps>>,
    header: Entity<HeaderIsland>,
    header_props: Rc<Cell<HeaderIslandProps>>,
    main_chat: Entity<MainChatIsland>,
    main_chat_props: Rc<Cell<MainChatIslandProps>>,
    right_panel: Entity<RightPanelIsland>,
    right_panel_props: Rc<Cell<RightPanelIslandProps>>,
}

impl ViewIslands {
    pub(in crate::app) fn new(cx: &mut Context<AgentCockpitApp>) -> Self {
        let app = cx.weak_entity();
        let sidebar_props = Rc::new(Cell::new(SidebarIslandProps::default()));
        let header_props = Rc::new(Cell::new(HeaderIslandProps::default()));
        let main_chat_props = Rc::new(Cell::new(MainChatIslandProps::default()));
        let right_panel_props = Rc::new(Cell::new(RightPanelIslandProps::default()));
        let sidebar = {
            let app = app.clone();
            let props = Rc::clone(&sidebar_props);
            cx.new(move |_| SidebarIsland { app, props })
        };
        let header = {
            let app = app.clone();
            let props = Rc::clone(&header_props);
            cx.new(move |_| HeaderIsland { app, props })
        };
        let main_chat = {
            let app = app.clone();
            let props = Rc::clone(&main_chat_props);
            cx.new(move |_| MainChatIsland { app, props })
        };
        let right_panel = {
            let props = Rc::clone(&right_panel_props);
            cx.new(move |_| RightPanelIsland { app, props })
        };
        Self {
            sidebar,
            sidebar_props,
            header,
            header_props,
            main_chat,
            main_chat_props,
            right_panel,
            right_panel_props,
        }
    }

    pub(in crate::app) fn sidebar(&self, props: SidebarIslandProps) -> AnyElement {
        self.sidebar_props.set(props);
        self.sidebar.clone().into_any_element()
    }

    pub(in crate::app) fn header(&self, props: HeaderIslandProps) -> AnyElement {
        self.header_props.set(props);
        self.header.clone().into_any_element()
    }

    pub(in crate::app) fn main_chat(&self, props: MainChatIslandProps) -> AnyElement {
        self.main_chat_props.set(props);
        self.main_chat.clone().into_any_element()
    }

    pub(in crate::app) fn right_panel(&self, props: RightPanelIslandProps) -> AnyElement {
        self.right_panel_props.set(props);
        self.right_panel.clone().into_any_element()
    }
}
