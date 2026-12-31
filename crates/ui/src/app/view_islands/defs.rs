//! Props y definiciones `Render` de cada isla retenida de Cockpit.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Context, IntoElement, Render, WeakEntity, Window, div};

use super::super::{AgentCockpitApp, ThreadId};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) struct SidebarIslandProps {
    pub left_traffic_inset: bool,
    pub is_fullscreen: bool,
    pub is_overlay: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) struct SidebarFooterIslandProps {
    pub is_fullscreen: bool,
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
pub(in crate::app) struct ChatFeedIslandProps {
    pub thread_id: Option<ThreadId>,
    pub left_gutter_bits: u32,
    pub right_gutter_bits: u32,
    pub has_top_tasks_bar: bool,
    pub scrim_alpha_bits: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) struct ComposerDockIslandProps {
    pub popup_below: bool,
    pub scrolled_up: bool,
    pub chat_area_w_bits: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) struct ChatTimelineIslandProps {
    pub thread_id: Option<ThreadId>,
    pub rail_width_bits: u32,
    pub viewport_height_bits: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::app) struct RightPanelIslandProps {
    pub top_pad_bits: u32,
    pub is_fullscreen: bool,
    pub is_overlay: bool,
}

macro_rules! define_island_view {
    ($name:ident, $props:ty, |$this:ident, $p:ident, $cx:ident| $body:expr) => {
        pub(in crate::app) struct $name {
            app: WeakEntity<AgentCockpitApp>,
            props: Rc<Cell<$props>>,
            rendered: Rc<Cell<Option<$props>>>,
        }

        impl $name {
            pub(super) fn new(
                app: WeakEntity<AgentCockpitApp>,
                props: Rc<Cell<$props>>,
                rendered: Rc<Cell<Option<$props>>>,
            ) -> Self {
                Self { app, props, rendered }
            }
        }

        impl Render for $name {
            fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let $p = self.props.get();
                self.rendered.set(Some($p));
                let Some(app) = self.app.upgrade() else {
                    return div().into_any_element();
                };
                app.update(cx, |$this, $cx| $body)
            }
        }
    };
}

define_island_view!(SidebarIsland, SidebarIslandProps, |this, p, cx| {
    this.render_sidebar(p.left_traffic_inset, p.is_fullscreen, p.is_overlay, cx)
        .into_any_element()
});

define_island_view!(SidebarFooterIsland, SidebarFooterIslandProps, |this, p, cx| {
    this.render_sidebar_footer(p.is_fullscreen, cx)
        .into_any_element()
});

define_island_view!(HeaderIsland, HeaderIslandProps, |this, p, cx| {
    this.render_header(
        p.is_fullscreen,
        p.left_traffic_inset,
        p.has_right_win_controls,
        p.docked_sidebar_open,
        f32::from_bits(p.workspace_w_bits),
        cx,
    )
    .into_any_element()
});

define_island_view!(MainChatIsland, MainChatIslandProps, |this, p, cx| {
    this.render_main_chat(
        f32::from_bits(p.chat_area_w_bits),
        f32::from_bits(p.vp_h_bits),
        true,
        cx,
    )
    .into_any_element()
});

define_island_view!(ChatFeedIsland, ChatFeedIslandProps, |this, p, cx| {
    let Some(thread_id) = p.thread_id else {
        return div().into_any_element();
    };
    this.render_chat_feed_island(
        thread_id,
        f32::from_bits(p.left_gutter_bits),
        f32::from_bits(p.right_gutter_bits),
        p.has_top_tasks_bar,
        f32::from_bits(p.scrim_alpha_bits),
        cx,
    )
});

define_island_view!(ComposerDockIsland, ComposerDockIslandProps, |this, p, cx| {
    this.render_composer_dock(
        p.popup_below,
        p.scrolled_up,
        f32::from_bits(p.chat_area_w_bits),
        cx,
    )
    .into_any_element()
});

define_island_view!(ChatTimelineIsland, ChatTimelineIslandProps, |this, p, cx| {
    let Some(thread) = p
        .thread_id
        .and_then(|tid| this.threads.iter().find(|t| t.id == tid))
    else {
        return div().into_any_element();
    };
    this.render_chat_timeline(
        thread,
        f32::from_bits(p.rail_width_bits),
        f32::from_bits(p.viewport_height_bits),
        cx,
    )
    .into_any_element()
});

define_island_view!(RightPanelIsland, RightPanelIslandProps, |this, p, cx| {
    this.render_right_panel(
        f32::from_bits(p.top_pad_bits),
        p.is_fullscreen,
        p.is_overlay,
        Some(Rc::clone(&this.view_islands.right_card_bounds)),
        cx,
    )
    .into_any_element()
});
