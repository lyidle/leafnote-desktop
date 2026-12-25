//! Both layouts virtualize rows. A grid row builds only the visible cards,
//! including a final partial row with the same column widths.
use super::*;
use crate::domain::appearance::blend;
use crate::ui::popup::MenuHint as _;
use index::{Entry, Kind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Layout {
    pub columns: usize,
    pub tiles: bool,
    pub(super) height: usize,
}

impl Layout {
    pub(super) fn card_height(self) -> Pixels {
        px((self.height - if self.tiles { 7 } else { 3 }) as f32)
    }
    fn new(view: LibraryView, width: f32, sticky: bool) -> Self {
        let tiles = view == LibraryView::Tiles;
        let columns = if tiles {
            let minimum = if sticky { 137. } else { 111. };
            // Reserve the resize grip, scroll rail, outside insets and gutters.
            (((width - RAIL - 19.) / minimum).floor() as usize).max(1)
        } else {
            1
        };
        let height = if tiles && sticky {
            72
        } else if tiles {
            102
        } else if sticky {
            41
        } else {
            57
        };
        Self {
            columns,
            tiles,
            height,
        }
    }
}

impl Sidebar {
    pub(super) fn arrange(&self, view: LibraryView, width: f32, sticky: bool) -> Layout {
        let layout = if self.result.is_some() {
            Layout {
                columns: 1,
                tiles: false,
                height: if sticky { 58 } else { 72 },
            }
        } else {
            Layout::new(view, width, sticky)
        };
        if let Some(old) = self.layout.replace(Some(layout))
            && old != layout
            && self.count() > 0
        {
            // When crossing a column threshold keep the previous first item in view.
            let previous = self.scroll.0.borrow();
            let first = previous.deferred_scroll_to_item.as_ref().map_or_else(
                || {
                    (-f32::from(previous.base_handle.offset().y) / old.height as f32).floor()
                        as usize
                },
                |request| request.item_index,
            );
            drop(previous);
            self.scroll.scroll_to_item(
                (first * old.columns).min(self.count() - 1) / layout.columns,
                ScrollStrategy::Top,
            );
        }
        layout
    }
    pub(in crate::ui) fn columns(&self) -> usize {
        if self.has_results() {
            1
        } else {
            self.layout.get().map_or(1, |l| l.columns)
        }
    }
}

fn details(entry: &Entry, search: Option<&Path>, tile: bool) -> String {
    if let Some(root) = search {
        let rel = entry.path.parent().and_then(|p| p.strip_prefix(root).ok());
        return rel
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(|| tr("笔记库").into(), |p| p.display().to_string());
    }
    if entry.kind == Kind::Folder {
        return tr("文件夹").into();
    }
    let size = index::size_label(entry.size);
    if tile {
        return size;
    }
    let date = chrono::DateTime::<chrono::Local>::from(entry.modified);
    tf("{0}   ·   {1}", &[&date.format("%m-%d %H:%M"), &size])
}

impl Room {
    pub(super) fn sidebar_row(
        &self,
        line: usize,
        layout: Layout,
        i: Ink,
        w: &mut Window,
        cx: &Cx,
    ) -> Div {
        if !cx.has_active_drag() || drag::copies(self.book.read(cx).config.browser, w.modifiers()) {
            self.sidebar.flip.borrow_mut().clear();
        }
        let mut strip = row()
            .w_full()
            .h(px(layout.height as f32))
            .items_start()
            .gap(px(7.))
            .pl(px(if layout.tiles { 12. } else { 8. }))
            .pr(px(if layout.tiles { 7. } else { 8. }));
        for column in 0..layout.columns {
            let k = line * layout.columns + column;
            let mut cell = grow();
            let book = self.book.read(cx);
            let idx = self.sidebar.flip.borrow().projected(k);
            if let Some(original) = self.sidebar.item(k, book)
                && let Some(entry) = self.sidebar.item(idx, book)
            {
                let width = self
                    .sidebar
                    .scroll
                    .0
                    .borrow()
                    .base_handle
                    .bounds()
                    .size
                    .width;
                let stride = point(
                    (width - px(if layout.tiles { 12. } else { 9. })) / layout.columns as f32,
                    px(layout.height as f32),
                );
                let shift = self.sidebar.flip.borrow_mut().offset(
                    entry.path.clone(),
                    k,
                    layout.columns,
                    stride,
                    w,
                    cx,
                );
                let placeholder = self
                    .sidebar
                    .flip
                    .borrow()
                    .slots()
                    .is_some_and(|(_, to)| k == to);
                let card = if placeholder {
                    div()
                        .control_id("file-placeholder")
                        .w_full()
                        .h(layout.card_height())
                        .rounded(px(9.))
                        .border_1()
                        .border_dashed()
                        .border_color(rgb(i.highlight()))
                        .bg(rgba((i.accent << 8) | 0x17))
                        .into_any_element()
                } else {
                    div()
                        .relative()
                        .w_full()
                        .top(shift.y)
                        .left(shift.x)
                        .child(self.library_item(Some(idx), entry, layout, i, cx))
                        .into_any_element()
                };
                let slot = div()
                    .w_full()
                    .h(px(layout.height as f32))
                    .id(("file-slot", k))
                    .child(card);
                cell = if self.sidebar.batch_active() {
                    cell.child(slot)
                } else {
                    cell.child(self.draggable(slot, original, k, layout, i, cx))
                };
            }
            strip = strip.child(cell);
        }
        strip
    }

    fn item_actions(&self, k: usize, path: &Path, i: Ink, cx: &Cx) -> Div {
        let mut actions = row()
            .absolute()
            .right(px(3.))
            .h(px(28.))
            .px(px(1.))
            .rounded(px(6.))
            .invisible()
            .group_hover("library-item", |v| v.visible());
        for (id, glyph, name) in [
            ("rename", "pencil", Cmd::Rename.label()),
            ("remove", "trash", tr("永久删除…")),
        ] {
            let item = path.to_owned();
            actions = actions.child(
                tool(format!("{id}-{k}"), glyph, name, i)
                    .size(px(25.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        if id == "rename" {
                            s.rename(item.clone(), w, cx);
                        } else {
                            s.request_removal(item.clone(), w, cx);
                        }
                    })),
            );
        }
        actions
    }

    pub(super) fn library_item(
        &self,
        k: Option<usize>,
        entry: &Entry,
        layout: Layout,
        i: Ink,
        cx: &Cx,
    ) -> AnyElement {
        let book = self.book.read(cx);
        let path = &entry.path;
        let folder = entry.kind == Kind::Folder;
        let selected = if let Some(marked) = &self.sidebar.dir.marked {
            marked.contains(path)
        } else {
            self.sidebar.selected().map_or_else(
                || self.active.is_some_and(|n| self.tabs[n].path == *path),
                |cursor| cursor == path,
            )
        };
        let pinned = !folder && book.config.pinned_notes.contains(path);
        let brush = if selected || folder || pinned {
            i.highlight()
        } else {
            i.sub
        };
        let filtered = self.sidebar.result.is_some();
        let glyph = match entry.kind {
            Kind::Note if self.sidebar.batch_active() => {
                if selected {
                    "check"
                } else {
                    "square"
                }
            }
            Kind::Folder => "folder",
            Kind::Note if pinned => "pin",
            Kind::Note => "file-text",
        };
        let label_text: SharedString = entry.name().into_owned().into();
        let name = strong(
            label_text.clone(),
            if layout.tiles { 14. } else { 15. },
            if selected { i.highlight() } else { i.text },
        )
        .truncate()
        .min_w_0();
        let mut detail = details(
            entry,
            filtered.then_some(book.folder.as_path()),
            layout.tiles,
        );
        if self.sticky && pinned {
            detail = format!("{} · {detail}", tr("已置顶"));
        }
        let id = k.map_or_else(|| "drag-file-content".to_owned(), |k| format!("file-{k}"));
        let mut target = hit(id, i)
            .hover(move |s| {
                let c = if selected {
                    blend(i.tint(), i.accent, 7)
                } else {
                    blend(i.bg, i.accent, 8)
                };
                s.bg(rgb(c))
            })
            .group(if k.is_none() {
                "drag-file"
            } else {
                "library-item"
            })
            .relative()
            .w_full()
            .min_w_0()
            .aria_label(label_text.clone())
            .justify_start()
            .px(px(9.));
        let actions_top;
        if layout.tiles {
            let tip = path
                .strip_prefix(&book.folder)
                .unwrap_or(path)
                .display()
                .to_string();
            target = target
                .flex_col()
                .items_start()
                .justify_center()
                .h(layout.card_height())
                .gap(px(3.))
                .border_1()
                .rounded(px(9.))
                .border_color(rgb(if selected { i.accent } else { i.border }))
                .bg(rgb(if self.sticky { i.bg } else { i.paper }))
                .menu_hint(move |w, cx| component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
                .when(!self.sticky, |v| {
                    v.child(icon(glyph, 24., brush).mb(px(4.)))
                })
                .child(name.w_full().line_height(px(20.)))
                .child(
                    label(detail, 12., i.sub)
                        .w_full()
                        .truncate()
                        .line_height(px(17.)),
                );
            actions_top = 5.;
        } else {
            let h = f32::from(layout.card_height());
            target = target.gap(px(8.)).h(px(h));
            if !self.sticky {
                target = target.child(icon(glyph, 17., brush));
            }
            if filtered {
                let mut lines = col()
                    .min_w_0()
                    .flex_1()
                    .child(name)
                    .child(label(detail, 12., i.sub).truncate());
                if let Some(x) = k.and_then(|ix| self.sidebar.preview(ix)) {
                    lines = lines.child(search::snippet(x, i, 13.));
                }
                target = target.child(lines);
            } else if self.sticky {
                target = target
                    .child(name.flex_1())
                    .child(label(detail, 13., i.sub).max_w(relative(0.48)).truncate());
            } else {
                target = target.child(
                    col()
                        .min_w_0()
                        .flex_1()
                        .when(k.is_some() && !self.sidebar.batch_active(), |v| {
                            v.group_hover("library-item", |v| v.pr(px(50.)))
                        })
                        .child(name)
                        .child(label(detail, 12., i.sub).truncate()),
                );
            }
            actions_top = (h - 28.) / 2.;
        }
        if selected {
            target = target.bg(rgb(i.tint()));
        }
        let Some(k) = k else {
            return target.into_any_element();
        };
        if folder && self.sidebar.batch_active() {
            return target.opacity(0.48).into_any_element();
        }
        let go = path.clone();
        let menu_path = path.clone();
        let weak = cx.weak_entity();
        let item = target
            .when(
                !self.sticky && !filtered && !self.sidebar.batch_active(),
                |v| v.child(self.item_actions(k, path, i, cx).top(px(actions_top))),
            )
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                s.click_library_item(&go, e, w, cx);
            }));
        if self.sidebar.batch_active() {
            return item.into_any_element();
        }
        item.on_mouse_down(MouseButton::Right, move |e, w, cx| {
            cx.stop_propagation();
            popup::open(
                e.position,
                Self::path_menu(
                    weak.clone(),
                    menu_path.clone(),
                    None,
                    !filtered,
                    Some(pinned),
                ),
                i.menu(),
                w,
                cx,
            );
        })
        .into_any_element()
    }
}
