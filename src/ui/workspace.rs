use super::*;
use crate::domain::appearance::blend;
use crate::i18n::tr;
use crate::ui::popup::MenuHint as _;

mod bars;

impl Room {
    fn tab_button(&self, k: usize, i: Ink, cx: &Cx) -> Div {
        let tab = &self.tabs[k];
        let active = self.active == Some(k);
        let path = tab.path.clone();
        let title = path.display().to_string();
        let weak = cx.weak_entity();
        let mut d = hit(format!("tab-{k}"), i)
            .hover(move |s| s.bg(rgb(i.hover())))
            .px(px(8.))
            .gap(px(6.))
            .h(px(34.))
            .w(tab.width() - px(3.))
            .menu_hint(move |w, cx| component::tooltip::Tooltip::new(title.clone()).build(w, cx))
            .child(icon(
                "file-text",
                14.,
                if active { i.highlight() } else { i.sub },
            ))
            .child(
                label(tab.title(), 14., if active { i.text } else { i.sub })
                    .min_w_0()
                    .flex_1()
                    .truncate(),
            );
        if active {
            d = d.bg(rgb(i.paper)).shadow_xs();
        }
        if tab.dirty(cx) {
            d = d.child(div().size(px(6.)).rounded_full().bg(rgb(i.accent)));
        }
        let close = tool(format!("close-{k}"), "x", self.hint(Cmd::Close, cx), i)
            .size(px(18.))
            .on_click(cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                s.close_tab(k, w, cx);
            }));
        let item = d
            .child(close)
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |s, _, w, cx| s.close_tab(k, w, cx)),
            )
            .on_click(cx.listener(move |s, _, w, cx| s.activate(k, w, cx)))
            .on_mouse_down(MouseButton::Right, move |e, w, cx| {
                cx.stop_propagation();
                popup::open(
                    e.position,
                    Self::path_menu(weak.clone(), path.clone(), Some(k), false),
                    i.menu(),
                    w,
                    cx,
                );
            });
        row().w(tab.width()).h(px(42.)).child(item)
    }
    fn tabs(&self, i: Ink, cx: &Cx) -> Div {
        let sizes = self.tab_sizes.get_or_init(|| {
            std::rc::Rc::new(
                self.tabs
                    .iter()
                    .map(|tab| size(tab.width(), px(42.)))
                    .collect(),
            )
        });
        let mut strip = row()
            .control_id("tab-strip")
            .on_scroll(cx.listener(|s, event: &ScrollEvent, _, cx| {
                // Trackpads already produce horizontal deltas. Ordinary wheels
                // scroll along the tab strip without scrolling the document.
                let delta = event.delta.pixel_delta(px(38.));
                if delta.y.abs() > delta.x.abs() {
                    let handle = &s.tab_scroll;
                    let next =
                        (handle.offset().x + delta.y).clamp(-handle.max_offset().x.abs(), px(0.));
                    handle.set_offset(point(next, px(0.)));
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .flex_1()
            .min_w_0()
            .h_full();
        if !sizes.is_empty() {
            strip = strip.child(
                component::h_virtual_list(
                    cx.entity(),
                    "tab-list",
                    sizes.clone(),
                    move |s, range, _, cx| range.map(|k| s.tab_button(k, i, cx)).collect(),
                )
                .track_scroll(&self.tab_scroll)
                .w_full()
                .h(px(42.)),
            );
        }
        let toggle = self.command_button(
            "sidebar-toggle",
            if self.sidebar.open {
                "panel-left-close"
            } else {
                "panel-left-open"
            },
            Cmd::Sidebar,
            i,
            cx,
        );
        row()
            .flex_shrink_0()
            .h(px(47.))
            .px(px(9.))
            .bg(rgb(i.bg))
            .gap(px(7.))
            .child(toggle)
            .child(strip)
            .child(self.command_button("tab-open", "folder-open", Cmd::Open, i, cx))
            .child(self.command_button("tab-new", "plus", Cmd::New, i, cx))
    }
    fn document(&self, live: &Live, width: f32, i: Ink, cx: &Cx) -> Div {
        let n = live.doc.read(cx);
        let mut area = col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .relative()
            .bg(rgb(i.paper));
        area = area.child(self.toolbar(width, i, cx));
        if self.find_open {
            area = area.child(self.finder_view(i, cx));
        }
        if let Some(err) = &n.error {
            let mut warning = row()
                .px(px(11.))
                .py(px(5.))
                .gap(px(5.))
                .bg(rgb(blend(i.paper, i.danger(), 9)))
                .child(label(err.to_string(), 14., i.danger()).flex_1())
                .child(self.command_button("reload", "rotate-ccw", Cmd::Reload, i, cx));
            if n.dirty {
                warning = warning.child(self.command_button("recover", "save", Cmd::SaveAs, i, cx));
            }
            area = area.child(warning);
        }
        // Retain the editor and its focus handle while a different page loads.
        let mut body = grow()
            .relative()
            .overflow_hidden()
            .child(live.editor.clone());
        if n.loading && n.data.is_none() {
            body = body.child(
                row()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .justify_center()
                    .bg(rgb(i.paper))
                    .child(label(tr("正在载入…"), 15., i.sub)),
            );
        }
        area.child(body).child(
            self.status_bar(live, width, i, cx)
                .control_id("document-status"),
        )
    }
    fn welcome(&self, width: f32, i: Ink, cx: &Cx) -> Div {
        let book = self.book.read(cx);
        let mut card = col()
            .w_full()
            .max_w(px(490.))
            .gap(px(14.))
            .px(px(24.))
            .child(
                row().gap(px(14.)).mb(px(9.)).child(brand(i, 52.)).child(
                    col()
                        .child(strong(tr(NAME), 30., i.text))
                        .child(label("Markdown", 15., i.sub)),
                ),
            );
        for (id, glyph, cmd) in [
            ("welcome-create", "file-plus", Cmd::New),
            ("welcome-open", "file-text", Cmd::Open),
            ("welcome-folder", "folder-open", Cmd::Folder),
        ] {
            let shortcut = book.config.keys.key(cmd);
            let mut item = hit(id, i)
                .hover(move |s| s.bg(rgb(i.hover())))
                .w_full()
                .justify_start()
                .pl(px(14.))
                .pr(px(12.))
                .h(px(49.))
                .gap(px(13.))
                .bg(rgb(if cmd == Cmd::New { i.tint() } else { i.bg }))
                .child(icon(glyph, 19., i.highlight()))
                .child(strong(cmd.label(), 17., i.text).min_w_0().truncate())
                .child(grow());
            if width > 380. {
                item = item.child(label(shortcut.to_owned(), 14., i.sub).min_w_0().truncate());
            }
            card = card.child(item.on_click(cx.listener(move |s, _, w, cx| s.command(cmd, w, cx))));
        }
        if !book.config.recent.is_empty() {
            card = card.child(strong(tr("最近打开"), 14., i.sub).mt(px(7.)));
            for (k, path) in book.config.recent.iter().take(4).enumerate() {
                let file = path.clone();
                card = card.child(
                    hit(format!("recent-{k}"), i)
                        .hover(move |s| s.bg(rgb(i.hover())))
                        .h(px(29.))
                        .px(px(6.))
                        .gap(px(9.))
                        .justify_start()
                        .child(icon("file-clock", 15., i.sub))
                        .child(
                            label(
                                file.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string(),
                                15.,
                                i.text,
                            )
                            .truncate(),
                        )
                        .on_click(cx.listener(move |s, _, w, cx| s.open(file.clone(), w, cx))),
                );
            }
        } else {
            card = card.child(
                row()
                    .gap(px(8.))
                    .justify_center()
                    .mt(px(8.))
                    .child(icon("files", 15., i.sub))
                    .child(label(tr("也可将文件或文件夹拖到这里"), 14., i.sub)),
            );
        }
        col()
            .size_full()
            .items_center()
            .justify_center()
            .child(card)
    }
    fn work(&mut self, w: &mut Window, i: Ink, cx: &mut Cx) -> Div {
        let mut layout = row().relative().flex_1().min_h_0().items_stretch();
        let mut width = f32::from(w.viewport_size().width);
        if self.sticky && self.sidebar.open {
            // The picker replaces the document surface, keeping its editor
            // mounted in the tab so a return preserves position and history.
            return layout.child(self.sidebar_view(width, i, w, cx));
        }
        let side = self.sidebar.visible(w);
        if !self.sticky && side > 0. {
            layout = layout.child(self.sidebar_view(side, i, w, cx));
            width -= side;
        }
        let mut center = col().flex_1().min_w_0().h_full().bg(rgb(i.paper));
        if !self.sticky {
            center = center.child(self.tabs(i, cx));
        }
        center = if let Some(live) = self.current() {
            center.child(self.document(live, width, i, cx))
        } else {
            center.child(grow().child(self.welcome(width, i, cx)))
        };
        layout.child(center)
    }
    fn release_resize(&mut self, cx: &mut Cx) {
        if self.sidebar.resizing {
            self.sidebar.resizing = false;
            self.config(|s| s.sidebar_width = self.sidebar.width, cx);
            cx.notify();
        }
    }
}
impl Render for Room {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let (i, dark) = self.ink(w, cx);
        if self.sticky
            && let Some(grip) = self.dock_render(i, w, cx)
        {
            return grip;
        }
        let mut layout = col()
            .id("leafnote")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(i.paper))
            .font_family(font::FAMILY)
            .text_size(px(15.))
            .text_color(rgb(i.text))
            .track_focus(&self.focus)
            .on_mouse_exit(cx.listener(|s, _, w, cx| s.dock_exit(w, cx)))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if s.sidebar.resizing && e.pressed_button == Some(MouseButton::Left) {
                    s.sidebar.width = f32::from(e.position.x).clamp(
                        200.,
                        (f32::from(w.viewport_size().width) * 0.48).clamp(200., 620.),
                    );
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| s.release_resize(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| s.release_resize(cx)),
            )
            .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| {
                if s.dialog.is_some() || s.activity.is_some() || s.gallery.is_some() {
                    return;
                }
                let items = paths.paths();
                if !items.is_empty()
                    && items
                        .iter()
                        .all(|p| crate::markdown::media::supported_image(p))
                {
                    if s.preferences.is_none() {
                        s.insert_images(items, w, cx);
                    }
                    return;
                }
                let mut files = vec![];
                for path in items {
                    if path.is_dir() && !s.sticky {
                        s.switch_folder(path.clone(), w, cx);
                    } else if index::supported(path) {
                        files.push(path.clone());
                        if s.sticky {
                            break;
                        }
                    }
                }
                s.open_many(files, w, cx);
            }))
            .child(self.chrome(w, i, dark, cx));
        let page = self.preferences.as_ref().map(|p| p.page);
        let key = (
            page,
            self.sticky && self.sidebar.open,
            self.active,
            self.view(),
        );
        let opacity = self.transition.opacity(key, w, cx);
        if self.gallery.is_some() {
            layout = layout.child(grow());
        } else if page.is_some() {
            layout = layout.child(self.settings_view(i, w, cx).opacity(opacity));
        } else {
            layout = layout.child(self.work(w, i, cx).opacity(opacity));
        }
        if let Some(reveal) = self.reveal_layer(w, cx) {
            layout = layout.child(reveal);
        }
        if let Some(g) = &self.gallery {
            layout = layout.child(self.gallery_view(g, w, cx));
        }
        if let Some(d) = &self.dialog {
            layout = layout.child(self.modal(d, i, cx));
        }
        if let Some(text) = &self.activity {
            layout = layout.child(
                row()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .justify_center()
                    .bg(rgba(0x141b3238))
                    .child(panel(i).child(label(text.clone(), 16., i.text))),
            );
        }
        if let Some((notice, _)) = &self.notice {
            layout = layout.child(
                row()
                    .absolute()
                    .bottom(px(40.))
                    .left(px(18.))
                    .right(px(18.))
                    .justify_center()
                    .child(
                        row()
                            .id("notice")
                            .max_w(px(680.))
                            .rounded(px(10.))
                            .px(px(16.))
                            .py(px(10.))
                            .gap(px(12.))
                            .shadow_lg()
                            .bg(rgb(i.text))
                            .child(label(notice.clone(), 15., i.paper).flex_shrink(1.))
                            .child(icon("x", 14., i.paper))
                            .cursor_pointer()
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.notice = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        if let Some(fade) = self.fade_layer(w, cx) {
            layout = layout.child(fade);
        }
        if let Some(overlay) = self.dock_transition(i, w, cx) {
            layout = layout.child(overlay);
        }
        layout.child(popup::layer(w, cx))
    }
}
