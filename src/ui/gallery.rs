//! Document-scoped lightbox. The toolkit CarouselState owns selection; a
//! window-sized strip requests only the thumbnails around the active item.
use super::*;
use crate::ui::popup::MenuHint as _;
use crate::{
    i18n::{Message, tf, tr},
    markdown::media::{self, Media, Source},
};
use gpui_kit::component::carousel::CarouselState;
use images::{Picture, Request, error_tooltip};

pub(super) struct Gallery {
    items: Vec<Media>,
    source: PathBuf,
    state: Entity<CarouselState>,
    cancel: index::Cancel,
    zoom: f32,
    turns: u8,
    offset: Point<Pixels>,
    dragging: Option<Point<Pixels>>,
}
impl Drop for Gallery {
    fn drop(&mut self) {
        index::cancel(&self.cancel);
    }
}
impl Gallery {
    pub(super) fn relocate(&mut self, old: &Path, new: &Path) {
        manage::relocate(&mut self.source, old, new);
    }
    fn reset(&mut self) {
        self.zoom = 1.;
        self.turns = 0;
        self.offset = Point::default();
        self.dragging = None;
    }
    fn select(&mut self, k: usize, cx: &mut App) {
        self.state.update(cx, |s, cx| s.set_selected_index(k, cx));
        self.reset();
    }
    pub(super) fn index(&self, cx: &App) -> usize {
        self.state.read(cx).selected_index().unwrap_or(0)
    }
    fn source(&self, k: usize) -> Source {
        media::resolve(
            self.source.parent().unwrap_or(Path::new(".")),
            &self.items[k].src,
        )
    }
    fn scale(&mut self, m: f32) {
        self.zoom = (self.zoom * m).clamp(0.2, 8.);
        if self.zoom <= 1. {
            self.offset = Point::default();
        }
    }
}
impl Room {
    pub(super) fn open_gallery(&mut self, selected: Option<u64>, w: &mut Window, cx: &mut Cx) {
        let Some(doc) = self.doc() else { return };
        let n = doc.read(cx);
        let (Some(slice), Some(data)) = (n.slice.clone(), n.data.as_ref()) else {
            return;
        };
        let text = data.text.clone();
        let path = n.path.clone();
        let cancel = index::Cancel::default();
        let state = cx.new(|_| CarouselState::new(0).with_looping(true));
        self.gallery = Some(Gallery {
            items: vec![],
            state,
            source: path.clone(),
            cancel: cancel.clone(),
            zoom: 1.,
            turns: 0,
            offset: Point::default(),
            dragging: None,
        });
        self.focus.focus(w, cx);
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let worker = cancel.clone();
            let result = cx
                .background_executor()
                .spawn(async move { media::all(&path, &slice, &text, &worker) })
                .await;
            if index::cancelled(&cancel) {
                return;
            }
            let _ = this.update_in(cx, |s, w, cx| {
                let Some(g) = s.gallery.as_mut() else { return };
                match result {
                    Ok(items) if !items.is_empty() => {
                        let k = selected
                            .and_then(|at| {
                                items
                                    .iter()
                                    .enumerate()
                                    .min_by_key(|(_, m)| m.at.abs_diff(at))
                                    .map(|(i, _)| i)
                            })
                            .unwrap_or(0);
                        g.state
                            .update(cx, |carousel, cx| carousel.set_item_count(items.len(), cx));
                        g.items = items;
                        g.select(k, cx);
                        cx.notify();
                    }
                    Ok(_) => {
                        s.end_gallery(w, cx);
                        s.msg(tr("当前笔记没有图片"), cx);
                    }
                    Err(e) => {
                        s.end_gallery(w, cx);
                        s.failure(Message::from_error(&e).to_string(), cx);
                    }
                }
            });
        })
        .detach();
    }
    pub(super) fn end_gallery(&mut self, w: &mut Window, cx: &mut Cx) {
        self.gallery = None;
        self.images.update(cx, |s, cx| s.trim_gallery(cx));
        self.focus_document(w, cx);
        cx.notify();
    }
    pub(super) fn gallery_command(&mut self, c: Cmd, cx: &mut Cx) {
        if let Some(g) = &mut self.gallery {
            match c {
                Cmd::EarlierImage | Cmd::LaterImage => {
                    g.state.update(cx, |s, cx| {
                        if c == Cmd::EarlierImage {
                            s.select_previous(cx);
                        } else {
                            s.select_next(cx);
                        }
                    });
                    g.reset();
                }
                Cmd::ZoomIn => g.scale(1.25),
                Cmd::ZoomOut => g.scale(0.8),
                Cmd::Actual => g.reset(),
                Cmd::Rotate => {
                    g.turns = (g.turns + 1) % 4;
                    g.offset = Point::default();
                }
                _ => {}
            }
            cx.notify();
        }
    }
    fn gallery_action(&self, glyph: &str, c: Cmd, i: Ink, cx: &Cx) -> Stateful<Div> {
        tool(format!("gallery-{c:?}"), glyph, self.hint(c, cx), i)
            .size(px(35.))
            .on_click(cx.listener(move |s, _, _, cx| s.gallery_command(c, cx)))
    }
    pub(super) fn gallery_view(&self, g: &Gallery, w: &Window, cx: &mut Cx) -> Div {
        let i = self.book.read(cx).config.profiles[self.sticky as usize]
            .colors
            .ink(true);
        let mut overlay = col()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgb(i.bg))
            .text_color(rgb(i.text))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let n = g.items.len();
        let at = g.index(cx);
        let title = g
            .items
            .get(at)
            .map(|m| {
                if m.label.is_empty() {
                    m.src.split('/').next_back().unwrap_or("").into()
                } else {
                    m.label.clone()
                }
            })
            .unwrap_or_else(|| tr("正在查找文中图片…").into());
        let header = row()
            .h(px(50.))
            .px(px(14.))
            .gap(px(10.))
            .child(icon("images", 18., i.accent))
            .child(strong(title, 16., i.text).min_w_0().truncate().flex_1())
            .child(label(
                if n == 0 {
                    String::new()
                } else {
                    tf("{0} / {1}", &[&(at + 1), &n])
                },
                15.,
                i.sub,
            ))
            .child(
                tool("gallery-close", "x", self.hint(Cmd::Dismiss, cx), i)
                    .on_click(cx.listener(|s, _, w, cx| s.end_gallery(w, cx))),
            );
        overlay = overlay.child(header);
        if n == 0 {
            return overlay;
        }
        let source = g.source(at);
        let allow = self.book.read(cx).config.allow_remote;
        let mut body = row()
            .id("gallery-stage")
            .flex_1()
            .min_h_0()
            .relative()
            .justify_center()
            .overflow_hidden()
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                if let Some(g) = s.gallery.as_mut() {
                    let dy = f32::from(e.delta.pixel_delta(px(32.)).y);
                    g.scale((dy * 0.004).exp().clamp(0.75, 1.33));
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    if let Some(g) = &mut s.gallery {
                        if e.click_count >= 2 {
                            if g.zoom <= 1. { g.scale(2.) } else { g.reset() }
                        } else {
                            g.dragging = Some(e.position - g.offset);
                        }
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if let Some(g) = &mut s.gallery
                    && let Some(base) = g.dragging
                    && e.pressed_button == Some(MouseButton::Left)
                {
                    let d = e.position - base;
                    let size = w.viewport_size();
                    let factor = g.zoom * 0.48;
                    g.offset = point(
                        d.x.clamp(-size.width * factor, size.width * factor),
                        d.y.clamp(-size.height * factor, size.height * factor),
                    );
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| {
                    if let Some(g) = &mut s.gallery {
                        g.dragging = None
                    }
                }),
            );
        let view = w.viewport_size();
        let area = size(
            (view.width - px(110.)).max(px(60.)),
            (view.height - px(196.)).max(px(60.)),
        );
        let pic = self.images.update(cx, |s, cx| {
            s.get(
                Request::viewer(
                    source.clone(),
                    f32::from(area.width.max(area.height)) * w.scale_factor() * g.zoom,
                    g.turns,
                ),
                allow,
                cx,
            )
        });
        body = match pic {
            Picture::Ready(data) => {
                let frame = data.size(0);
                let (width, height) = (frame.width.0 as f32, frame.height.0 as f32);
                let scale =
                    (f32::from(area.width) / width).min(f32::from(area.height) / height) * g.zoom;
                let (wd, ht) = (px(width * scale), px(height * scale));
                body.cursor(CursorStyle::OpenHand).child(
                    img(data)
                        .absolute()
                        .left((view.width - wd) / 2. + g.offset.x)
                        .top((view.height - px(188.) - ht) / 2. + g.offset.y)
                        .w(wd)
                        .h(ht)
                        .object_fit(ObjectFit::Contain),
                )
            }
            Picture::Error(e) => body.child(
                col()
                    .w(area.width)
                    .items_center()
                    .gap(px(8.))
                    .children((area.height >= px(140.)).then(|| icon("image", 36., i.sub)))
                    .child(
                        label(e.to_string(), 15., i.sub)
                            .w_full()
                            .text_center()
                            .line_height(px(20.))
                            .line_clamp(2)
                            .id("gallery-image-error")
                            .menu_hint(error_tooltip(e)),
                    )
                    .child(
                        button("retry", tr("重新载入"), "refresh-cw", i, false).on_click(
                            cx.listener({
                                let source = source.clone();
                                move |s, _, _, cx| {
                                    s.images.update(cx, |cache, _| cache.retry(&source));
                                    cx.notify();
                                }
                            }),
                        ),
                    ),
            ),
            Picture::Loading => body.child(label(tr("正在加载…"), 15., i.sub)),
        };
        if n > 1 {
            body = body
                .child(
                    self.gallery_action("chevron-left", Cmd::EarlierImage, i, cx)
                        .absolute()
                        .left(px(12.))
                        .bg(rgb(i.paper)),
                )
                .child(
                    self.gallery_action("chevron-right", Cmd::LaterImage, i, cx)
                        .absolute()
                        .right(px(12.))
                        .bg(rgb(i.paper)),
                );
        }
        let mut controls = row()
            .h(px(52.))
            .justify_center()
            .gap(px(7.))
            .child(self.gallery_action("zoom-out", Cmd::ZoomOut, i, cx))
            .child(
                label(tf("{0}%", &[&format!("{:.0}", g.zoom * 100.)]), 15., i.text)
                    .w(px(55.))
                    .text_center(),
            )
            .child(self.gallery_action("zoom-in", Cmd::ZoomIn, i, cx))
            .child(self.gallery_action("rotate-cw", Cmd::Rotate, i, cx))
            .child(self.gallery_action("maximize-2", Cmd::Actual, i, cx));
        if let Source::Local(path) = source {
            controls = controls.child(
                tool("gallery-reveal", "folder-open", tr("打开图片所在位置"), i).on_click(
                    cx.listener(move |s, _, _, cx| {
                        if let Err(e) = platform::reveal(&path, false) {
                            s.failure(Message::from_error(&e).to_string(), cx);
                        }
                    }),
                ),
            );
        }
        let slots = (((f32::from(view.width) - 24.) / 76.) as usize)
            .clamp(1, 25)
            .min(n);
        let start = at.saturating_sub(slots / 2).min(n - slots);
        let mut strip = row()
            .id("gallery-strip")
            .h(px(86.))
            .gap(px(8.))
            .bg(rgb(i.paper))
            .justify_center()
            .on_scroll(cx.listener(|s, e: &ScrollEvent, _, cx| {
                let d = e.delta.pixel_delta(px(30.));
                let next = d.x + d.y < px(0.);
                s.gallery_command(
                    if next {
                        Cmd::LaterImage
                    } else {
                        Cmd::EarlierImage
                    },
                    cx,
                );
            }));
        for k in start..start + slots {
            let picture = self.images.update(cx, |s, cx| {
                s.get(Request::thumbnail(g.source(k)), allow, cx)
            });
            let mut thumb = hit(format!("thumb-{k}"), i)
                .w(px(68.))
                .h(px(54.))
                .rounded(px(7.))
                .border_2()
                .border_color(rgb(if at == k { i.accent } else { i.border }))
                .overflow_hidden()
                .on_click(cx.listener(move |s, _, _, cx| {
                    if let Some(g) = &mut s.gallery {
                        g.select(k, cx);
                        cx.notify();
                    }
                }));
            thumb = match picture {
                Picture::Ready(p) => thumb.child(img(p).size_full().object_fit(ObjectFit::Cover)),
                Picture::Error(e) => thumb
                    .aria_label(e.to_string())
                    .menu_hint(error_tooltip(e))
                    .child(icon("image", 16., i.sub)),
                Picture::Loading => thumb.child(icon("image", 16., i.sub)),
            };
            strip = strip.child(thumb);
        }
        overlay.child(body).child(controls).child(strip)
    }
}
