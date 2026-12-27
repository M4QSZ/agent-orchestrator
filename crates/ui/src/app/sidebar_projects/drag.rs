use super::*;

/// Vista flotante minimalista mientras se arrastra un chat en la barra lateral.
pub(in crate::app) struct DraggedThreadPreview {
    pub(in crate::app) title: String,
}

impl gpui::Render for DraggedThreadPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = floating_palette(cx.theme().is_dark());
        h_flex()
            .px_3()
            .py_1()
            .rounded_full()
            .bg(pal.card_bg)
            .border_1()
            .border_color(cx.theme().primary)
            .shadow(floating_card_shadow(cx.theme().is_dark(), false))
            .items_center()
            .gap_1p5()
            .max_w(ui_px(220.))
            .child(
                Icon::new(LucideIconName::MessageSquare)
                    .size(ui_px(12.))
                    .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground)
                    .child(self.title.clone()),
            )
    }
}

/// Vista flotante minimalista mientras se arrastra una carpeta de proyecto entre secciones.
pub(in crate::app) struct DraggedProjectFolderPreview {
    pub(in crate::app) name: String,
}

impl gpui::Render for DraggedProjectFolderPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = floating_palette(cx.theme().is_dark());
        h_flex()
            .px_3()
            .py_1()
            .rounded_full()
            .bg(pal.card_bg)
            .border_1()
            .border_color(cx.theme().primary)
            .shadow(floating_card_shadow(cx.theme().is_dark(), false))
            .items_center()
            .gap_1p5()
            .max_w(ui_px(220.))
            .child(
                gpui::svg()
                    .data(SIDEBAR_FOLDER_CLOSED_SVG)
                    .size(ui_px(13.))
                    .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground)
                    .child(self.name.clone()),
            )
    }
}

/// Vista flotante minimalista mientras se arrastra una sección de proyectos para reordenarla.
pub(in crate::app) struct DraggedProjectSectionPreview {
    pub(in crate::app) name: String,
}

impl gpui::Render for DraggedProjectSectionPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = floating_palette(cx.theme().is_dark());
        h_flex()
            .px_3()
            .py_1()
            .rounded_full()
            .bg(pal.card_bg)
            .border_1()
            .border_color(cx.theme().primary)
            .shadow(floating_card_shadow(cx.theme().is_dark(), false))
            .items_center()
            .gap_1p5()
            .max_w(ui_px(220.))
            .child(
                Icon::new(LucideIconName::List)
                    .size(ui_px(12.))
                    .text_color(cx.theme().primary),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(self.name.clone()),
            )
    }
}
