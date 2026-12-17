use super::*;
use crate::readability::ui_px;
use workspace_state::spaces::{Appearance, Spaces};

const ICONS: &[(&str, LucideIconName)] = &[
    ("hash", LucideIconName::Hash),
    ("sparkles", LucideIconName::Sparkles),
    ("flame", LucideIconName::Flame),
    ("zap", LucideIconName::Zap),
    ("folder", LucideIconName::FolderOpen),
    ("calendar", LucideIconName::Calendar),
    ("users", LucideIconName::Users),
    ("bell", LucideIconName::Bell),
    ("file", LucideIconName::FileText),
    ("clock", LucideIconName::Clock),
    ("dollar", LucideIconName::CircleDollarSign),
    ("headphones", LucideIconName::Headphones),
    ("list", LucideIconName::List),
    ("message", LucideIconName::MessageSquare),
    ("palette", LucideIconName::Palette),
    ("image", LucideIconName::Image),
];

pub(super) fn project_glyph(key: &str) -> Option<LucideIconName> {
    ICONS.iter().find(|(name, _)| *name == key).map(|(_, icon)| icon.clone())
}

fn space_mark(value: &str) -> gpui::AnyElement {
    match value.strip_prefix(':').and_then(project_glyph) {
        Some(icon) => Icon::new(icon).size(ui_px(15.)).into_any_element(),
        None => div().max_w(ui_px(32.)).truncate().text_xs().child(value.to_owned()).into_any_element(),
    }
}

impl AgentCockpitApp {
    pub(super) fn in_space(&self, path: &Path) -> bool {
        self.spaces.owner(path) == self.spaces.active
    }

    pub(super) fn visible_chat(&self, th: &ChatThread) -> bool {
        th.is_assistant_bot || self.in_space(&th.working_dir)
    }

    fn loose_dir(&mut self, id: u64) -> PathBuf {
        if id == 0 {
            return general_chat_dir();
        }
        let dir = general_chat_dir().join(format!("space-{id}"));
        let _ = std::fs::create_dir_all(&dir);
        self.spaces.assign(&dir, id);
        dir
    }

    pub(super) fn space_chat_dir(&mut self) -> PathBuf {
        self.loose_dir(self.spaces.active)
    }

    pub(super) fn space_snapshot(&self) -> Spaces {
        let mut spaces = self.spaces.clone();
        let current = spaces.current_mut();
        current.theme = Some(Appearance {
            preset: self.theme_preset.id().into(),
            mono: self.theme_monochrome_accent,
            contrast: self.theme_high_contrast,
            glass: self.theme_glass,
            opacity: self.theme_glass_opacity_pct,
        });
        if self.in_space(&self.working_dir)
            && !self.active_thread_ref().is_some_and(|t| t.is_assistant_bot)
        {
            current.last_chat = self.active_thread.map(|id| id.to_string());
            current.last_dir = Some(self.working_dir.display().to_string());
        }
        spaces
    }

    pub(super) fn load_space_fields(&self, window: &mut Window, cx: &mut Context<Self>) {
        let space = self.spaces.current();
        self.space_name
            .update(cx, |i, cx| i.set_value(space.name.clone(), window, cx));
        self.space_icon
            .update(cx, |i, cx| i.set_value(space.icon.clone(), window, cx));
        self.space_rules
            .update(cx, |i, cx| i.set_value(space.rules.clone(), window, cx));
    }

    fn save_space_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.spaces.current_mut();
        let name = self
            .space_name
            .read(cx)
            .value()
            .trim()
            .chars()
            .take(48)
            .collect::<String>();
        if !name.is_empty() {
            s.name = name;
        }
        let icon = self
            .space_icon
            .read(cx)
            .value()
            .trim()
            .chars()
            .take(12)
            .collect::<String>();
        s.icon = if icon.is_empty() { "◈".into() } else { icon };
        s.rules = self.space_rules.read(cx).value().trim().to_owned();
        self.load_space_fields(window, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    fn change_space(
        &mut self,
        id: u64,
        take_current: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if id == self.spaces.active || self.spaces.get(id).is_none() {
            return;
        }
        self.spaces = self.space_snapshot();
        let dest = self.spaces.get(id).unwrap().clone();
        if take_current {
            if self
                .active_thread_ref()
                .is_some_and(|th| th.is_assistant_bot)
            {
                return;
            }
            if is_general_chat_dir(&self.working_dir) {
                let Some(tid) = self.active_thread else {
                    return;
                };
                if self.active_thread_ref().is_some_and(|t| t.is_running()) {
                    return;
                }
                let dir = self.loose_dir(id);
                self.move_thread_to_dir(tid, dir, cx);
            } else {
                self.spaces.assign(&self.working_dir, id);
                for th in self.threads.iter_mut().filter(|t| !t.is_assistant_bot && t.working_dir == self.working_dir) {
                    th.cli_sessions = [None, None, None, None];
                    th.compact_pending = !th.turns.is_empty();
                }
            }
        }
        self.spaces.active = id;
        self.project_hub_dir = None;
        self.active_modal = None;
        if !take_current {
            let last = dest
                .last_chat
                .as_deref()
                .and_then(AgentId::from_uuid_str)
                .filter(|tid| {
                    self.threads.iter().any(|t| {
                        t.id == *tid
                            && !t.is_trashed()
                            && !t.archived
                            && self.in_space(&t.working_dir)
                    })
                });
            if let Some(tid) = last {
                self.switch_to_thread(tid, window, cx);
            } else {
                let dir = dest
                    .last_dir
                    .map(PathBuf::from)
                    .filter(|p| self.in_space(p) && usable_working_dir(p))
                    .or_else(|| {
                        self.open_projects
                            .iter()
                            .find(|p| self.in_space(p) && usable_working_dir(p))
                            .cloned()
                    })
                    .unwrap_or_else(|| self.space_chat_dir());
                self.new_chat_in_folder(dir, window, cx);
            }
        }
        if let Some(theme) = dest.theme {
            self.set_theme_full(
                crate::theme::ThemePreset::from_id(&theme.preset),
                theme.mono,
                theme.contrast,
                theme.glass,
                theme.opacity,
                window,
                cx,
            );
        }
        self.load_space_fields(window, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(super) fn render_space_switcher(
        &self,
        tight: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().clone();
        let lang = self.ui_language;
        let label = crate::i18n::tr(lang, "Spaces", "Espacios");
        let current = self.spaces.current();
        let title = if self.spaces.items.len() == 1 && current.name == "General" {
            label.to_string()
        } else {
            current.name.clone()
        };
        let tip = format!("{} · {}", label, current.name);
        style_menu_popover(Popover::new("spaces").anchor(Anchor::TopRight), cx.theme().is_dark())
            .trigger(Button::new("spaces-toggle").xsmall().ghost().rounded_full()
                .accessibility_label(tip.clone()).tooltip(tip)
                .child(h_flex().gap_1().items_center()
                    .child(space_mark(&current.icon))
                    .when(!tight, |r| r.child(div().max_w(ui_px(100.)).truncate().text_xs().child(title)))
                    .child(Icon::new(LucideIconName::ChevronDown).xsmall())))
            .content(move |_, window, pop_cx| {
                let muted = pop_cx.theme().muted_foreground;
                let primary = pop_cx.theme().primary;
                let hover = floating_palette(pop_cx.theme().is_dark()).row_hover;
                let app = view.read(pop_cx);
                let active = app.spaces.active;
                let items = app.spaces.items.clone();
                let persistent = app.spaces.current().persistent;
                let general = is_general_chat_dir(&app.working_dir);
                let movable = !app.active_thread_ref().is_some_and(|t| t.is_assistant_bot)
                    && (!general || app.active_thread_ref().is_some_and(|t| !t.is_running()));
                let (name,icon,rules) = (app.space_name.clone(), app.space_icon.clone(), app.space_rules.clone());
                let project = app.working_dir.to_string_lossy().into_owned();
                let picker = |for_project: bool| {
                    let selected = if for_project {
                        app.spaces.project_icons.get(&project).cloned().unwrap_or_default()
                    } else {
                        icon.read(pop_cx).value().trim_start_matches(':').to_owned()
                    };
                    h_flex().flex_wrap().gap_1p5().children(ICONS.iter().enumerate().map(|(i, (key, glyph))| {
                        let key = *key;
                        let update = view.clone();
                        let path = project.clone();
                        let field = icon.clone();
                        let picked = selected == key;
                        div().id(("icon-choice", i + if for_project { 16 } else { 0 }))
                            .size(ui_px(30.)).rounded_full().flex().items_center().justify_center()
                            .bg(hover).border_1().border_color(if picked { primary } else { muted.opacity(0.18) })
                            .text_color(if picked { primary } else { muted }).cursor_pointer()
                            .hover(move |s| s.border_color(primary).text_color(primary))
                            .child(Icon::new(glyph.clone()).size(ui_px(15.)))
                            .on_click(move |_, w, cx| {
                                update.update(cx, |a, cx| {
                                    if for_project {
                                        if a.spaces.project_icons.get(&path).is_some_and(|value| value == key) { a.spaces.project_icons.remove(&path); }
                                        else { a.spaces.project_icons.insert(path.clone(), key.into()); }
                                    } else {
                                        let value = format!(":{key}");
                                        field.update(cx, |i,cx| i.set_value(value.clone(),w,cx));
                                        a.spaces.current_mut().icon = value;
                                    }
                                    a.save_workspace_snapshot();
                                    cx.notify();
                                });
                            })
                    }))
                };
                let space_picker = picker(false);
                let project_picker = picker(true);
                let create = view.clone();
                let save = view.clone();
                let toggle = view.clone();
                v_flex().id("spaces-scroll").w(clamped_popover_w(340.,window))
                    .max_h(clamped_popover_max_h(540.,window)).overflow_y_scroll().p_2().gap_2()
                    .child(h_flex().justify_between().items_center().child(menu_section_header(label,muted))
                        .child(Button::new("add-space").small().ghost().icon(LucideIconName::Plus)
                            .label(crate::i18n::tr(lang,"New space","Nuevo espacio"))
                            .on_click(pop_cx.listener(move |pop,_,w,cx| {
                                create.update(cx,|a,cx| {
                                    let name = format!("{} {}",crate::i18n::tr(lang,"Space","Espacio"),a.spaces.items.len()+1);
                                    let id = a.spaces.create(name);
                                    a.change_space(id,false,w,cx);
                                });
                                pop.dismiss(w,cx);
                            }))))
                    .children(items.into_iter().enumerate().map(|(ix,item)| {
                        let id = item.id;
                        let select = view.clone();
                        let transfer = view.clone();
                        h_flex().items_center().gap_1().w_full()
                            .child(h_flex().id(("switch-space",ix)).flex_1().min_w_0().px_2().py_1p5()
                                .gap_2().items_center().rounded(crate::theme::radius::control()).cursor_pointer()
                                .hover(move |s|s.bg(hover)).text_xs()
                                .child(space_mark(&item.icon))
                                .child(div().flex_1().truncate().child(item.name))
                                .when(active==id,|r|r.child(Icon::new(LucideIconName::Check).xsmall().text_color(primary)))
                                .on_click(pop_cx.listener(move |pop,_,w,cx| {
                                    select.update(cx,|a,cx| a.change_space(id,false,w,cx));
                                    pop.dismiss(w,cx);
                                })))
                            .when(movable && active!=id,|r|r.child(Button::new(("move-space",ix)).xsmall().ghost()
                                .label(if general {crate::i18n::tr(lang,"Move chat","Mover chat")}
                                    else {crate::i18n::tr(lang,"Move project","Mover proyecto")})
                                .on_click(pop_cx.listener(move |pop,_,w,cx| {
                                    transfer.update(cx,|a,cx|a.change_space(id,true,w,cx));
                                    pop.dismiss(w,cx);
                                }))))
                    }))
                    .child(menu_section_header(crate::i18n::tr(lang,"Current space","Espacio actual"),muted))
                    .child(space_picker)
                    .child(h_flex().gap_2().child(div().w(ui_px(90.)).child(Input::new(&icon).small()))
                        .child(div().flex_1().child(Input::new(&name).small())))
                    .when(!general && movable, |v| v
                        .child(menu_section_header(crate::i18n::tr(lang,"Project icon · click again to reset","Icono del proyecto · repite para quitar"),muted))
                        .child(project_picker))
                    .child(div().w_full().h(ui_px(82.)).child(Textarea::new(&rules).w_full().h_full()))
                    .child(div().text_xs().text_color(muted).whitespace_normal().child(crate::i18n::tr(lang,
                        "Use an emoji or initials. Theme changes apply here. Assistants are shared.",
                        "Usa un emoji o iniciales. El tema se guarda aquí. Los asistentes son globales.")))
                    .child(h_flex().justify_between().items_center()
                        .child(Button::new("persistent-space").small().ghost()
                            .label(match persistent {
                                true => crate::i18n::tr(lang,"Persistent mode · On","Modo persistente · Sí"),
                                false => crate::i18n::tr(lang,"Persistent mode · Off","Modo persistente · No"),
                            })
                            .on_click(pop_cx.listener(move |pop,_,w,cx| {
                                toggle.update(cx,|a,cx| {
                                    a.spaces.current_mut().persistent = !persistent;
                                    a.save_space_fields(w,cx);
                                });
                                pop.dismiss(w,cx);
                            })))
                        .child(Button::new("save-space").small().primary()
                            .label(crate::i18n::tr(lang,"Save","Guardar"))
                            .on_click(pop_cx.listener(move |pop,_,w,cx| {
                                save.update(cx,|a,cx|a.save_space_fields(w,cx));
                                pop.dismiss(w,cx);
                            }))))
            })
    }
}
