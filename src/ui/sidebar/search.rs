//! A small sidebar search and a wide results panel share one input and one
//! cancellable worker. Keep directory browsing and result scrolling separate.
use super::*;
use crate::ui::popup::MenuHint as _;
use index::{Excerpt, Scope, Search};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

pub(super) struct Panel {
    previous: Search,
    restore_closed: bool,
}

pub(in crate::ui) struct Jump {
    path: PathBuf,
    bytes: Range<u64>,
    query: String,
    requested: bool,
}
type Batch = Vec<(usize, Excerpt)>;

impl Sidebar {
    pub(in crate::ui) fn full_search(&self) -> bool {
        self.open && self.panel.is_some()
    }
    pub(super) fn change_query(&mut self, empty: bool) {
        if !empty && self.return_to.is_none() {
            self.return_to = Some((
                std::mem::take(&mut self.scroll),
                self.dir.cursor.take(),
                self.layout.take(),
            ));
        }
        if empty && let Some((scroll, selection, layout)) = self.return_to.take() {
            self.scroll = scroll;
            self.dir.cursor = selection;
            self.layout.set(layout);
        } else if !empty {
            self.dir.cursor = None;
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }
    pub(super) fn reset_results(&mut self) {
        self.change_query(true);
        index::cancel(&self.cancel);
        self.result = None;
        self.searching = false;
        self.waiting = false;
        self.pending_open = None;
        self.previews = HashMap::new();
    }
    pub(super) fn preview(&self, k: usize) -> Option<&Excerpt> {
        self.previews.get(self.result.as_ref()?.get(k)?)
    }
}

impl Room {
    pub(in crate::ui) fn full_search(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.sidebar.full_search() {
            let closed = !self.sidebar.open;
            if closed {
                self.toggle_sidebar(w, cx)
            }
            self.sidebar.panel = Some(Panel {
                previous: self.sidebar.scope,
                restore_closed: closed,
            });
            self.set_scope(
                Search {
                    scope: Scope::All,
                    folder: false,
                },
                w,
                cx,
            );
        }
        self.focus_search(w, cx);
    }
    pub(in crate::ui) fn end_search(&mut self, w: &mut Window, cx: &mut Cx) {
        let panel = self.sidebar.panel.take();
        self.sidebar.reset_results();
        if let Some(field) = &self.sidebar.search {
            field.update(cx, |v, cx| v.set_value("", w, cx));
        }
        if let Some(panel) = panel {
            self.sidebar.scope = panel.previous;
            if panel.restore_closed && self.sidebar.open {
                self.toggle_sidebar(w, cx)
            } else {
                self.apply_scope(cx)
            }
        }
        self.focus_document(w, cx);
        cx.notify();
    }
    pub(super) fn apply_scope(&self, cx: &mut Cx) {
        let id = cx.entity_id();
        self.book.update(cx, |b, cx| {
            b.use_sidebar(id, self.sidebar.scope.scope != Scope::Paths, cx)
        });
    }
    fn set_scope(&mut self, value: Search, w: &mut Window, cx: &mut Cx) {
        self.sidebar.scope = value;
        if !self.sidebar.full_search() {
            self.config(|c| c.search = value, cx);
        }
        self.apply_scope(cx);
        self.update_search(w, cx);
        if let Some(input) = &self.sidebar.search {
            input.update(cx, |v, cx| v.focus(w, cx));
        }
        cx.notify();
    }
    pub(super) fn search_picker(&self, i: Ink, compact: bool, cx: &Cx) -> Div {
        let scope = self.sidebar.scope;
        let active = scope.scope != Scope::Paths;
        let hint = if scope.scope == Scope::Text {
            tr("正在搜索正文，点击只查文件名")
        } else if active {
            tr("正在搜索文件名和正文，点击只查文件名")
        } else {
            tr("同时搜索正文")
        };
        let short = match scope.scope {
            Scope::Paths => tr("名称"),
            Scope::All => tr("全文"),
            Scope::Text => tr("正文"),
        };
        let weak = cx.weak_entity();
        let full = self.sidebar.full_search();
        let quick = hit("search-body", i)
            .h(px(24.))
            .px(px(if compact { 3. } else { 5. }))
            .when(active, |d| d.bg(rgb(i.tint())))
            .child(if compact {
                icon(
                    if active { "scan-search" } else { "file-text" },
                    15.,
                    i.highlight(),
                )
                .into_any_element()
            } else {
                label(short, 13., if active { i.highlight() } else { i.sub }).into_any_element()
            })
            .menu_hint(move |w, cx| component::tooltip::Tooltip::new(hint).build(w, cx))
            .on_click(cx.listener(move |s, _, w, cx| {
                s.set_scope(
                    Search {
                        scope: if active { Scope::Paths } else { Scope::All },
                        ..scope
                    },
                    w,
                    cx,
                )
            }));
        let chooser = popup::trigger(true, |anchor| {
            hit("search-options", i)
                .h(px(26.))
                .px(px(3.))
                .gap(px(2.))
                .aria_label(tr("搜索范围"))
                .when(scope.folder, |v| {
                    v.child(icon("folder", 13., i.highlight()))
                })
                .child(icon("chevron-down", 13., i.sub))
                .hover(move |v| v.bg(rgb(i.hover())))
                .on_click(move |_, w, cx| {
                    let mut rows = Vec::new();
                    for (id, title, glyph, kind) in [
                        (
                            "search-names",
                            tr("文件名与路径"),
                            "file-text",
                            Scope::Paths,
                        ),
                        ("search-combined", tr("文件名与正文"), "files", Scope::All),
                        (
                            "search-body-only",
                            tr("仅搜索正文"),
                            "scan-search",
                            Scope::Text,
                        ),
                    ] {
                        let target = weak.clone();
                        rows.push(
                            popup::Item::new(id, glyph, title, move |w, cx| {
                                let _ = target.update(cx, |s, cx| {
                                    s.set_scope(
                                        Search {
                                            scope: kind,
                                            ..scope
                                        },
                                        w,
                                        cx,
                                    )
                                });
                            })
                            .checked(scope.scope == kind),
                        );
                    }
                    for local in [false, true] {
                        let target = weak.clone();
                        let item = popup::Item::new(
                            if local {
                                "search-here"
                            } else {
                                "search-everywhere"
                            },
                            if local { "folder" } else { "book-open" },
                            if local {
                                tr("当前文件夹及子文件夹")
                            } else {
                                tr("整个笔记库")
                            },
                            move |w, cx| {
                                let _ = target.update(cx, |s, cx| {
                                    s.set_scope(
                                        Search {
                                            folder: local,
                                            ..scope
                                        },
                                        w,
                                        cx,
                                    )
                                });
                            },
                        )
                        .checked(scope.folder == local);
                        rows.push(if local { item } else { item.separate() });
                    }
                    if !full {
                        let target = weak.clone();
                        rows.push(
                            popup::Item::new(
                                "search-panel",
                                "search",
                                tr("全库搜索"),
                                move |w, cx| {
                                    let _ = target.update(cx, |s, cx| s.full_search(w, cx));
                                },
                            )
                            .separate(),
                        );
                    }
                    popup::open(anchor(), rows, i.menu(), w, cx);
                })
        });
        row().flex_shrink_0().child(quick).child(chooser)
    }

    pub(in crate::ui) fn open_first(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(input) = &self.sidebar.search else {
            return;
        };
        if !self.sidebar.open
            || !(input.read(cx).focus_handle(cx).is_focused(w) || self.sidebar.list_focused(w))
        {
            self.sidebar.pending_open = None;
            return;
        }
        if self.sidebar.searching && self.sidebar.count() == 0 {
            self.sidebar.pending_open = Some(input.read(cx).value().to_string());
            return;
        }
        self.sidebar.pending_open = None;
        let book = self.book.read(cx);
        let k = self
            .sidebar
            .selected()
            .and_then(|p| {
                (0..self.sidebar.count())
                    .find(|k| self.sidebar.item(*k, book).is_some_and(|e| &e.path == p))
            })
            .unwrap_or(0);
        if let Some(entry) = self.sidebar.item(k, book) {
            self.open_result(entry.path.clone(), w, cx);
        }
    }
    pub(super) fn click_library_item(
        &mut self,
        path: &Path,
        e: &ClickEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.mark_note(path, e, w, cx) {
            return;
        }
        let single = self.book.read(cx).config.single_click_open;
        if e.is_keyboard()
            || single && e.click_count() == 1
            || !single && e.click_count() == 2 && self.sidebar.selected().is_some_and(|p| p == path)
        {
            self.sidebar.dir.cursor = None;
            self.open_result(path.to_owned(), w, cx);
        } else if !single {
            self.sidebar.pending_open = None;
            self.sidebar.dir.cursor = Some(path.to_owned());
            self.focus_list(w, cx);
            cx.notify();
        }
    }
    pub(in crate::ui) fn open_result(&mut self, path: PathBuf, w: &mut Window, cx: &mut Cx) {
        let sidebar = &self.sidebar;
        let book = self.book.read(cx);
        let jump = sidebar.result.as_ref().and_then(|ids| {
            let index = ids
                .iter()
                .find(|&&k| book.entries.get(k).is_some_and(|e| e.path == path))?;
            let x = sidebar.previews.get(index)?;
            Some(Jump {
                path: path.clone(),
                bytes: x.bytes.clone(),
                query: sidebar.search.as_ref()?.read(cx).value().trim().to_owned(),
                requested: false,
            })
        });
        if self.sidebar.full_search() {
            self.end_search(w, cx);
        }
        self.jump = jump;
        self.browse(path, w, cx);
        self.land_search(w, cx);
    }
    pub(in crate::ui) fn land_search(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(mut jump) = self.jump.take() else {
            return;
        };
        let Some(live) = self.current() else { return };
        let n = live.doc.read(cx);
        if n.path != jump.path {
            if self.dialog.is_some() || self.pending_close.is_some() {
                self.jump = Some(jump)
            }
            return;
        }
        if n.loading {
            self.jump = Some(jump);
            return;
        }
        let (Some(buf), Some(slice)) = (&n.data, &n.slice) else {
            return;
        };
        let text = &buf.text;
        if !n.dirty
            && !n.busy()
            && !jump.requested
            && (jump.bytes.start < slice.start.byte || jump.bytes.start >= slice.next.byte)
        {
            jump.requested = true;
            let at = jump.bytes.start;
            let doc = live.doc.clone();
            self.jump = Some(jump);
            doc.update(cx, |n, cx| n.load(Direction::Seek(at), cx));
            return;
        }
        // A match may span the hard split of a line larger than a page.
        // Keep the entire match editable. Never replace a page the user has
        // changed, left, or started composing in while the search was running.
        if !n.dirty
            && !n.busy()
            && n.composing.is_none()
            && slice.has_next()
            && jump.bytes.start >= slice.start.byte
            && jump.bytes.start < slice.next.byte
            && jump.bytes.end > slice.next.byte
        {
            use crate::storage::find::{Cursor, Matches, Query};
            let doc = live.doc.clone();
            let editor = live.editor.clone();
            let stamp = slice.stamp;
            let start = slice.start.byte;
            let rev = buf.rev;
            let sel = editor.read(cx).sel.range();
            let at = jump.bytes.start;
            cx.spawn_in(w, async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let q = Query::new(&jump.query, Default::default()).ok()?;
                        let table =
                            Matches::collect(&jump.path, stamp, q, &Default::default()).ok()?;
                        let hit = table
                            .step(
                                Cursor {
                                    page: u64::MAX,
                                    at: 0,
                                    raw: at,
                                },
                                false,
                            )
                            .ok()??;
                        (hit.page.slice.raw_at(&hit.page.text, hit.range.start) == at)
                            .then_some(hit)
                    })
                    .await;
                let _ = this.update(cx, |room, cx| {
                    let page = doc.read(cx);
                    if room.doc() != Some(doc.clone())
                        || page.dirty
                        || page.busy()
                        || page.composing.is_some()
                        || page.data.as_ref().is_none_or(|v| v.rev != rev)
                        || page
                            .slice
                            .as_ref()
                            .is_none_or(|v| v.stamp != stamp || v.start.byte != start)
                        || editor.read(cx).sel.range() != sel
                    {
                        return;
                    }
                    let Some(hit) = result else {
                        room.msg(tr("笔记内容已变化，请重新搜索"), cx);
                        return;
                    };
                    editor.update(cx, |e, _| {
                        e.select_after_load(crate::markdown::buffer::Sel {
                            anchor: hit.range.start,
                            head: hit.range.end,
                        })
                    });
                    doc.update(cx, |v, cx| v.display_match(hit.page, hit.trail, cx));
                });
            })
            .detach();
            return;
        }
        let start = slice.editor_at(text, jump.bytes.start);
        let end = slice.editor_at(text, jump.bytes.end);
        let Ok(re) = regex::RegexBuilder::new(&regex::escape(&jump.query))
            .case_insensitive(true)
            .build()
        else {
            return;
        };
        // If the document is open and edited, never replace its live page.
        let r = if text.get(start..end).is_some_and(|s| re.is_match(s)) {
            start..end
        } else if let Some(found) = re.find(text) {
            found.range()
        } else {
            self.msg(tr("笔记内容已变化，请重新搜索"), cx);
            return;
        };
        live.editor.update(cx, |e, cx| {
            e.restore(
                crate::markdown::buffer::Sel {
                    anchor: r.start,
                    head: r.end,
                },
                w,
                cx,
            )
        });
    }

    pub(in crate::ui) fn update_search(&mut self, w: &mut Window, cx: &mut Cx) {
        let book = self.book.read(cx);
        self.sidebar.serial = book.serial;
        self.sidebar.waiting = false;
        if !self.sidebar.open {
            self.sidebar.reset_results();
            return;
        }
        index::cancel(&self.sidebar.cancel);
        let Some(field) = &self.sidebar.search else {
            return;
        };
        let q = field.read(cx).value();
        if q.trim().is_empty() {
            self.sidebar.reset_results();
            return;
        }
        self.sidebar.end_batch();
        if self
            .sidebar
            .pending_open
            .as_deref()
            .is_some_and(|v| v != q.as_ref())
        {
            self.sidebar.pending_open = None;
        }
        let scope = self.sidebar.scope;
        let folder = scope.folder.then(|| self.sidebar_folder(cx));
        let list = book.entries.clone();
        let hints = book.hints.clone();
        let body = scope.scope != Scope::Paths;
        let token = index::Cancel::default();
        self.sidebar.cancel = token.clone();
        self.sidebar.previews.clear();
        let small = list.len() < 5000;
        let names = if small {
            index::names(&list, &q, scope.scope, folder.as_deref(), &token)
        } else {
            vec![]
        };
        self.sidebar.result = Some(names);
        if !book.listed || book.scanning {
            self.sidebar.searching = true;
            self.sidebar.waiting = true;
            if !book.listed {
                self.book.update(cx, |b, cx| b.scan(cx));
            }
            return;
        }
        self.sidebar.searching = body || !small;
        if self.sidebar.pending_open.is_some() {
            self.open_first(w, cx);
        }
        if !self.sidebar.searching {
            return;
        }
        cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(105))
                .await;
            if index::cancelled(&token) {
                return;
            }
            let abort = token.clone();
            let (tx, rx) = async_channel::bounded::<(Option<Vec<usize>>, Batch)>(4);
            let job = cx.background_executor().spawn(async move {
                if !small {
                    let names = index::names(&list, &q, scope.scope, folder.as_deref(), &abort);
                    if tx.send((Some(names), Vec::new())).await.is_err() {
                        return;
                    }
                }
                if !body {
                    return;
                }
                let mut batch = Vec::new();
                let mut start = Instant::now();
                index::bodies(&list, &q, folder.as_deref(), &abort, &hints, |id, x| {
                    batch.push((id, x));
                    if batch.len() >= 256 || start.elapsed() > Duration::from_millis(65) {
                        start = Instant::now();
                        if tx
                            .try_send((None, std::mem::take(&mut batch)))
                            .is_err_and(|err| {
                                if err.is_closed() {
                                    true
                                } else {
                                    batch = err.into_inner().1;
                                    false
                                }
                            })
                        {
                            return false;
                        }
                    }
                    true
                });
                if !batch.is_empty() {
                    let _ = tx.send((None, batch)).await;
                }
            });
            let mut taken = HashSet::new();
            while let Ok((names, batch)) = rx.recv().await {
                if index::cancelled(&token) {
                    return;
                }
                if this
                    .update_in(cx, |s, w, cx| {
                        let Some(ids) = &mut s.sidebar.result else {
                            return;
                        };
                        if let Some(names) = names {
                            *ids = names;
                        }
                        if taken.is_empty() {
                            taken.extend(ids.iter().copied());
                        }
                        for (id, x) in batch {
                            if taken.insert(id) {
                                ids.push(id);
                            }
                            s.sidebar.previews.insert(id, x);
                        }
                        if s.sidebar.pending_open.is_some() {
                            s.open_first(w, cx)
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            job.await;
            if !index::cancelled(&token) {
                let _ = this.update_in(cx, |s, w, cx| {
                    s.sidebar.searching = false;
                    if s.sidebar.pending_open.is_some() {
                        s.open_first(w, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

pub(super) fn snippet(x: &Excerpt, i: Ink, n: f32) -> Div {
    div()
        .w_full()
        .min_w_0()
        .truncate()
        .text_size(px(n))
        .text_color(rgb(i.sub))
        .child(StyledText::new(x.text.clone()).with_highlights([(
            x.highlight.clone(),
            HighlightStyle {
                color: Some(rgb(i.highlight()).into()),
                background_color: Some(rgb(i.tint()).into()),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..Default::default()
            },
        )]))
}

impl Sidebar {
    pub(in crate::ui) fn has_results(&self) -> bool {
        self.result.is_some()
    }
}

impl Room {
    pub(in crate::ui) fn search_panel(&self, i: Ink, w: &Window, cx: &Cx) -> Div {
        let wide = w.viewport_size().width >= px(680.);
        let side = if wide { px(40.) } else { px(12.) };
        let scope = self.sidebar.scope;
        let count = self.sidebar.count();
        let field = self.sidebar.search.as_ref().unwrap();
        let title = if scope.folder {
            self.sidebar_folder(cx)
        } else {
            self.book.read(cx).folder.clone()
        };
        let head = row()
            .gap(px(12.))
            .child(
                tool("back-to-notes", "arrow-left", tr("返回笔记"), i)
                    .on_click(cx.listener(|s, _, w, cx| s.end_search(w, cx))),
            )
            .child(strong(tr("全库搜索"), if wide { 22. } else { 16. }, i.text))
            .child(
                label(title.display().to_string(), 13., i.sub)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            );
        let control = row()
            .px(px(9.))
            .gap(px(8.))
            .h(px(40.))
            .flex_shrink_0()
            .border_1()
            .border_color(rgb(i.border))
            .rounded(px(9.))
            .bg(rgb(i.paper))
            .child(icon("search", 17., i.sub))
            .child(grow().child(popup::field(field).appearance(false).cleanable(true)))
            .child(self.search_picker(i, false, cx));
        let mut pane = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(rgb(i.bg))
            .track_focus(self.sidebar.focus.as_ref().unwrap())
            .py(if wide { px(25.) } else { px(10.) })
            .px(side)
            .gap(px(if wide { 14. } else { 7. }))
            .child(head)
            .child(control);
        if self.sidebar.result.is_none() {
            return pane.child(label(
                tr("输入关键词查找笔记，按 Enter 打开匹配位置。"),
                14.,
                i.sub,
            ));
        }
        let info = if self.sidebar.searching {
            tr("正在搜索…").to_string()
        } else {
            tf("找到 {0} 篇笔记", &[&count])
        };
        pane = pane.child(label(info, 14., i.sub));
        if count == 0 {
            return pane;
        }
        let view = cx.entity();
        let results = uniform_list("search-results", count, move |range, _, cx| {
            view.update(cx, |s, cx| {
                range
                    .filter_map(|k| {
                        let book = s.book.read(cx);
                        let entry = s.sidebar.item(k, book)?;
                        let path = entry.path.clone();
                        let selected = s.sidebar.selected().is_some_and(|v| v == &path)
                            || (s.sidebar.selected().is_none() && k == 0);
                        let parent = path.parent().unwrap_or(&book.folder);
                        let desc = if parent == book.folder && parent == book.store.notes {
                            tr("我的笔记").to_owned()
                        } else if parent == book.folder {
                            parent
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned()
                        } else {
                            parent
                                .strip_prefix(&book.folder)
                                .unwrap_or(parent)
                                .display()
                                .to_string()
                        };
                        let mut row_content = col()
                            .flex_1()
                            .gap(px(3.))
                            .min_w_0()
                            .child(
                                strong(
                                    entry.name().into_owned(),
                                    16.,
                                    if selected { i.highlight() } else { i.text },
                                )
                                .truncate(),
                            )
                            .child(label(desc, 13., i.sub).truncate());
                        if let Some(x) = s.sidebar.preview(k) {
                            row_content = row_content.child(snippet(x, i, 14.));
                        }
                        let item = hit(format!("result-{k}"), i)
                            .h(px(90.))
                            .px(px(14.))
                            .gap(px(11.))
                            .w_full()
                            .justify_start()
                            .bg(rgb(if selected { i.tint() } else { i.paper }))
                            .hover(move |v| v.bg(rgb(i.hover())))
                            .child(icon("file-text", 20., i.highlight()))
                            .child(row_content)
                            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                                s.click_library_item(&path, e, w, cx)
                            }));
                        Some(div().pb(px(6.)).child(item))
                    })
                    .collect::<Vec<_>>()
            })
        })
        .track_scroll(&self.sidebar.scroll)
        .size_full();
        pane.child(with_bar(
            div()
                .min_h_0()
                .flex_1()
                .relative()
                .pr(px(RAIL))
                .child(results),
            "results-scroll",
            &self.sidebar.scroll,
            i,
        ))
    }
}
