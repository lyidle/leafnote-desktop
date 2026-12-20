//! Both layouts virtualize rows. A grid row builds only the visible cards,
//! including a final partial row with the same column widths.
use super::*;
use index::{Entry, Kind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Layout {
    pub columns: usize,
    pub tiles: bool,
    height: usize,
}

impl Layout {
    fn new(view: LibraryView, width: f32, sticky: bool) -> Self {
        let tiles = view == LibraryView::Tiles;
        let columns = if tiles {
            let minimum = if sticky { 137. } else { 111. };
            // Reserve the resize grip, scroll rail, outside insets and gutters.
            (((width - RAIL - 19.) / minimum).floor() as usize).max(1)
        } else {
            1
        };
        let height = if tiles {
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
        let layout = Layout::new(view, width, sticky);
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
        self.layout.get().map_or(1, |l| l.columns)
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
    pub(super) fn sidebar_row(&self, line: usize, layout: Layout, i: Ink, cx: &Cx) -> Div {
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
            if let Some(entry) = self.sidebar.item(k, self.book.read(cx)) {
                cell = cell.child(self.library_item(k, entry, layout, i, cx));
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
            .bg(rgb(i.hover()))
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

    fn library_item(&self, k: usize, entry: &Entry, layout: Layout, i: Ink, cx: &Cx) -> AnyElement {
        let book = self.book.read(cx);
        let path = &entry.path;
        let folder = entry.kind == Kind::Folder;
        let selected = self.sidebar.selected() == Some(path)
            || self.active.is_some_and(|n| self.tabs[n].path == *path);
        let brush = if selected || folder {
            i.highlight()
        } else {
            i.sub
        };
        let filtered = self.sidebar.result.is_some();
        let manual = book.config.sort == Sort::Manual && !filtered;
        let glyph = match entry.kind {
            Kind::Folder => "folder",
            Kind::Note => "file-text",
            Kind::Attachment if crate::markdown::media::supported_image(path) => "image",
            Kind::Attachment => "file",
        };
        let label_text: SharedString = entry.name().into_owned().into();
        let name = strong(
            label_text.clone(),
            if layout.tiles { 14. } else { 15. },
            if selected { i.highlight() } else { i.text },
        )
        .truncate()
        .min_w_0();
        let detail = details(
            entry,
            filtered.then_some(book.folder.as_path()),
            layout.tiles,
        );
        let mut target = hit(format!("file-{k}"), i)
            .group("library-item")
            .relative()
            .w_full()
            .min_w_0()
            .aria_label(label_text.clone())
            .justify_start()
            .px(px(9.));
        let mut actions = self.item_actions(k, path, i, cx);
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
                .h(px((layout.height - 7) as f32))
                .gap(px(3.))
                .border_1()
                .rounded(px(9.))
                .border_color(rgb(if selected { i.accent } else { i.border }))
                .bg(rgb(if self.sticky { i.bg } else { i.paper }))
                .tooltip(move |w, cx| component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
                .child(icon(glyph, 24., brush).mb(px(4.)))
                .child(name.w_full().line_height(px(20.)))
                .child(
                    label(detail, 12., i.sub)
                        .w_full()
                        .truncate()
                        .line_height(px(17.)),
                );
            if manual && book.config.browser.manual_drag {
                target = target.child(
                    div()
                        .absolute()
                        .right(px(7.))
                        .top(px(9.))
                        .group_hover("library-item", |v| v.invisible())
                        .child(icon("grip-vertical", 14., i.sub)),
                );
            }
            actions = actions.top(px(5.));
        } else {
            let h = (layout.height - 3) as f32;
            target = target.gap(px(8.)).h(px(h));
            if manual && book.config.browser.manual_drag {
                target = target.child(icon("grip-vertical", 13., i.sub));
            }
            target = target.child(icon(glyph, 17., brush));
            if self.sticky {
                target = target.child(name.flex_1()).child(
                    label(detail, 13., i.sub)
                        .max_w(px(172.))
                        .truncate()
                        .group_hover("library-item", |v| v.invisible()),
                );
            } else {
                target = target.child(
                    col()
                        .min_w_0()
                        .flex_1()
                        .child(name)
                        .child(label(detail, 12., i.sub).truncate()),
                );
            }
            actions = actions.top(px((h - 28.) / 2.));
        }
        if selected {
            target = target.bg(rgb(i.tint()));
        }
        let go = path.clone();
        let menu_path = path.clone();
        let weak = cx.weak_entity();
        let item = target
            .child(actions)
            .on_click(cx.listener(move |s, _, w, cx| {
                s.sidebar.dir.cursor = None;
                s.browse(go.clone(), w, cx);
            }));
        self.draggable(item, entry, layout, i, cx)
            .context_menu(move |m, _, _| {
                Self::path_menu(m, weak.clone(), menu_path.clone(), None, !filtered)
            })
            .into_any_element()
    }
}
