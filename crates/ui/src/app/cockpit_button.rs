//! Wrappers transparentes sobre `Button` y `Clipboard` de `gpui_kit` para unificar todos
//! los tooltips con el estilo moderno redondeado (`make_wrapped_tooltip` / hover cards).

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyView, App, ClickEvent, ClipboardItem, ElementId, InteractiveElement,
    Interactivity, IntoElement, ParentElement, RenderOnce, SharedString, StyleRefinement, Styled,
    Window,
};
use gpui_kit::assets::IconName as LucideIconName;
use gpui_kit::base::Disableable;
use gpui_kit::component::{
    Icon, Selectable, Sizable, Size,
    button::{Button as KitButton, ButtonRounded, ButtonVariant, ButtonVariants},
};

use super::tooltips_hover::make_wrapped_tooltip;

/// Custom icon buttons need both a focus handle and a place in the tab order.
/// GPUI sends Enter and Space through the same click listener as the pointer.
pub(super) fn keyboard_button(
    control: gpui::Stateful<gpui::Div>,
    label: impl Into<SharedString>,
) -> gpui::Stateful<gpui::Div> {
    use gpui::{BoxShadow, StatefulInteractiveElement, px, rgb_to_hsla};
    crate::theme::motion::pressed(control)
        .focusable()
        .tab_stop(true)
        .role(gpui::Role::Button)
        .aria_label(label)
        .focus_visible(|style| {
            let ink = rgb_to_hsla(crate::theme::current_palette().fg);
            style.shadow(vec![BoxShadow::new(px(0.), px(0.), ink).spread_radius(px(2.))])
        })
}

#[cfg(test)]
#[test]
fn custom_buttons_support_focus_click_and_state_in_both_languages() {
    use gpui::{Element, StatefulInteractiveElement, accesskit, div};
    for (label, state) in [("Micrófono", true), ("Microphone", false)] {
        let button = keyboard_button(div().id("voice-control"), label)
            .aria_toggled(state.into())
            .on_click(|_, _, _| {});
        let mut node = accesskit::Node::new(button.a11y_role().unwrap());
        button.write_a11y_info(&mut node);
        assert_eq!(node.label(), Some(label));
        assert_eq!(node.role(), gpui::Role::Button);
        assert!(node.supports_action(accesskit::Action::Focus));
        assert!(node.supports_action(accesskit::Action::Click));
        assert_eq!(node.toggled(), Some(state.into()));
    }
}

enum ButtonTooltip {
    Text(SharedString),
    View(Box<dyn Fn(&mut Window, &mut App) -> AnyView>),
}

#[derive(Default)]
struct ButtonExtras {
    tooltip: Option<ButtonTooltip>,
    has_icon: bool,
    has_label_or_content: bool,
}

/// Drop-in replacement for `gpui_kit::component::button::Button` whose `.tooltip(...)`
/// renders Cockpit's sleek rounded hover tooltip (`make_wrapped_tooltip`) instead of the
/// legacy flat `Tooltip::new` box.
#[derive(IntoElement)]
pub(crate) struct Button(KitButton, ButtonExtras);

#[allow(dead_code)]
impl Button {
    pub(crate) fn new(id: impl Into<ElementId>) -> Self {
        Self(KitButton::new(id).rounded(ButtonRounded::Size(gpui::px(999.))), ButtonExtras::default())
    }

    // Resolve after all builders. Announce the localized action only, never
    // the details below it, the clipboard value or the contents of a hover card.
    fn fallback_name(&self) -> Option<String> {
        if !self.1.has_icon || self.1.has_label_or_content {
            return None;
        }
        let ButtonTooltip::Text(tip) = self.1.tooltip.as_ref()? else {
            return None;
        };
        let title = tip.lines().map(str::trim).find(|line| !line.is_empty())?;
        Some(orchestrator_runtime::diagnostics::redact_secrets(title))
    }

    // The popover sets open() after the trigger was built. A hover card on
    // that same trigger would cover the menu the user has just opened.
    fn into_button(mut self) -> KitButton {
        if let Some(name) = self.fallback_name() {
            self.0 = self.0.accessibility_label(name);
        }
        if !self.0.is_open() && let Some(tooltip) = self.1.tooltip {
            match tooltip {
                ButtonTooltip::Text(tip) => {
                    self.0.interactivity().tooltip(move |w, cx| make_wrapped_tooltip(tip.to_string(), w, cx));
                }
                ButtonTooltip::View(build) => {
                    self.0.interactivity().tooltip(build);
                }
            }
        }
        self.0
    }

    pub(crate) fn outline(mut self) -> Self {
        self.0 = self.0.outline();
        self
    }

    pub(crate) fn rounded(mut self, rounded: impl Into<ButtonRounded>) -> Self {
        self.0 = self.0.rounded(rounded);
        self
    }

    pub(crate) fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.1.has_label_or_content = true;
        self.0 = self.0.label(label);
        self
    }

    pub(crate) fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.1.has_icon = true;
        self.0 = self.0.icon(icon.into());
        self
    }

    pub(crate) fn loading(mut self, loading: bool) -> Self {
        self.0 = self.0.loading(loading);
        self
    }

    pub(crate) fn compact(mut self) -> Self {
        self.0 = self.0.compact();
        self
    }

    pub(crate) fn dropdown_caret(mut self, caret: bool) -> Self {
        self.0 = self.0.dropdown_caret(caret);
        self
    }

    pub(crate) fn toggled(mut self, toggled: bool) -> Self {
        self.0 = self.0.toggled(toggled);
        self
    }

    pub(crate) fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.0 = self.0.tab_stop(tab_stop);
        self
    }

    pub(crate) fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.1.has_label_or_content = true;
        self.0 = self.0.accessibility_label(label);
        self
    }

    pub(crate) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.0 = self.0.on_click(handler);
        self
    }

    pub(crate) fn on_hover(
        mut self,
        handler: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.0 = self.0.on_hover(handler);
        self
    }

    /// Unified sleek Cockpit tooltip matching the rounded floating card style.
    pub(crate) fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        let tip = tooltip.into();
        if !tip.trim().is_empty() {
            self.1.tooltip = Some(ButtonTooltip::Text(tip));
        }
        self
    }

    /// Custom rich hover view (e.g. `make_model_hover_card`) attached directly to the button.
    pub(crate) fn tooltip_view(
        mut self,
        build: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
    ) -> Self {
        self.1.tooltip = Some(ButtonTooltip::View(Box::new(build)));
        self
    }
}

#[test]
fn icon_button_name_respects_explicit_labels_in_either_order() {
    let icon = || Button::new("copy").icon(LucideIconName::Copy);
    let tip = "\n   Copiar  \nDetalle privado";
    assert_eq!(icon().tooltip(tip).fallback_name().as_deref(), Some("Copiar"));
    assert_eq!(Button::new("copy").tooltip("Copy").icon(LucideIconName::Copy)
        .fallback_name().as_deref(), Some("Copy"));
    for button in [
        icon().label("Guardar").tooltip(tip),
        icon().tooltip(tip).label("Guardar"),
        icon().accessibility_label("Save").tooltip(tip),
        icon().tooltip(tip).accessibility_label("Save"),
        icon().tooltip("  "),
        icon().tooltip(tip).tooltip_view(|_, _| unreachable!()),
        Button::new("other").tooltip(tip),
    ] {
        assert!(button.fallback_name().is_none());
    }
}

impl Disableable for Button {
    fn disabled(mut self, disabled: bool) -> Self {
        self.0 = self.0.disabled(disabled);
        self
    }
}

impl Selectable for Button {
    fn selected(mut self, selected: bool) -> Self {
        self.0 = self.0.selected(selected);
        self
    }

    fn is_selected(&self) -> bool {
        self.0.is_selected()
    }

    fn open(mut self, open: bool) -> Self {
        self.0 = self.0.open(open);
        self
    }

    fn is_open(&self) -> bool {
        self.0.is_open()
    }
}

impl Sizable for Button {
    fn with_size(mut self, size: impl Into<Size>) -> Self {
        self.0 = self.0.with_size(size);
        self
    }

    fn prepare_for_toolbar(mut self) -> Self {
        self.0 = self.0.prepare_for_toolbar();
        self
    }
}

impl ButtonVariants for Button {
    fn with_variant(mut self, variant: ButtonVariant) -> Self {
        self.0 = self.0.with_variant(variant);
        self
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        self.0.style()
    }
}

impl ParentElement for Button {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        // Some sidebar controls pass their custom SVG as .child(Icon::empty()...).
        let extras = &mut self.1;
        self.0.extend(elements.into_iter().map(|mut child| {
            if child.downcast_mut::<<Icon as IntoElement>::Element>().is_some() {
                extras.has_icon = true;
            } else {
                extras.has_label_or_content = true;
            }
            child
        }));
    }
}

impl InteractiveElement for Button {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.0.interactivity()
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        self.into_button()
    }
}

#[derive(Default)]
struct ClipboardState {
    copied: bool,
}

/// Drop-in replacement for `gpui_kit::component::clipboard::Clipboard` that uses Cockpit's
/// unified `Button` so copy buttons also display the sleek rounded tooltip.
#[derive(IntoElement)]
pub(crate) struct Clipboard {
    id: ElementId,
    value: SharedString,
    tooltip_text: Option<SharedString>,
    size: Size,
    on_copied: Option<Rc<dyn Fn(SharedString, &mut Window, &mut App)>>,
}

#[allow(dead_code)]
impl Clipboard {
    pub(crate) fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: SharedString::default(),
            tooltip_text: None,
            size: Size::XSmall,
            on_copied: None,
        }
    }

    pub(crate) fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = value.into();
        self
    }

    pub(crate) fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip_text = Some(tooltip.into());
        self
    }

    pub(crate) fn on_copied<F>(mut self, handler: F) -> Self
    where
        F: Fn(SharedString, &mut Window, &mut App) + 'static,
    {
        self.on_copied = Some(Rc::new(handler));
        self
    }
}

impl Sizable for Clipboard {
    fn with_size(mut self, size: impl Into<Size>) -> Self {
        self.size = size.into();
        self
    }
}

impl RenderOnce for Clipboard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        use gpui::prelude::FluentBuilder as _;

        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| ClipboardState::default());
        let copied = state.read(cx).copied;
        let value = self.value.clone();
        let on_copied = self.on_copied.clone();

        Button::new(self.id)
            .icon(if copied {
                LucideIconName::Check
            } else {
                LucideIconName::Copy
            })
            .ghost()
            .with_size(self.size)
            .when_some(self.tooltip_text, |btn, text| btn.tooltip(text))
            .when(!copied, |btn| {
                btn.on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    cx.write_to_clipboard(ClipboardItem::new_string(value.to_string()));
                    orchestrator_runtime::ui_sounds::play(
                        orchestrator_runtime::ui_sounds::SoundCue::CopyTick,
                    );
                    state.update(cx, |s, cx| {
                        s.copied = true;
                        cx.notify();
                    });
                    if let Some(cb) = &on_copied {
                        cb(value.clone(), window, cx);
                    }
                    let state_reset = state.clone();
                    cx.spawn(async move |cx| {
                        cx.background_executor().timer(Duration::from_secs(2)).await;
                        _ = state_reset.update(cx, |s, cx| {
                            s.copied = false;
                            cx.notify();
                        });
                    })
                    .detach();
                })
            })
    }
}

