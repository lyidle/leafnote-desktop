use super::*;
use crate::i18n::{tf, tr};
use crate::markdown::buffer::Sel;
const HOT_TABS: usize = 4;

pub(super) struct Live {
    pub doc: Entity<Note>,
    pub editor: Entity<Editor>,
    _watch: [Subscription; 2],
}
pub(super) struct Tab {
    pub path: PathBuf,
    pub live: Option<Live>,
    pub mode: View,
    accessed: u64,
    cursor: Sel,
    bookmark: Option<session::Bookmark>,
}
impl Tab {
    pub fn title(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    }
    pub fn width(&self) -> Pixels {
        let title = self.title();
        let content = title
            .chars()
            .take(24)
            .map(|ch| if ch.is_ascii() { 8 } else { 14 })
            .sum::<usize>();
        px((content + 76).clamp(104, 208) as f32)
    }
    pub fn dirty(&self, cx: &App) -> bool {
        self.live.as_ref().is_some_and(|v| v.doc.read(cx).dirty)
    }
}
#[derive(Clone, Debug)]
pub(super) enum Closing {
    Window,
    Tab(usize),
    Replace(PathBuf),
}
impl Room {
    pub(super) fn current(&self) -> Option<&Live> {
        self.active.and_then(|k| self.tabs.get(k)?.live.as_ref())
    }
    pub(super) fn doc(&self) -> Option<Entity<Note>> {
        self.current().map(|l| l.doc.clone())
    }
    pub(super) fn current_path(&self) -> Option<PathBuf> {
        self.active.map(|k| self.tabs[k].path.clone())
    }
    pub(super) fn view(&self) -> View {
        self.active.map_or(View::Live, |k| self.tabs[k].mode)
    }
    pub(super) fn create(&mut self, where_: Option<PathBuf>, w: &mut Window, cx: &mut Cx) {
        self.create_with_text(where_, "", w, cx);
    }
    pub(super) fn create_with_text(
        &mut self,
        where_: Option<PathBuf>,
        initial: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let folder = where_.unwrap_or_else(|| {
            if self.sidebar.open {
                self.sidebar_folder(cx)
            } else {
                self.book.read(cx).folder.clone()
            }
        });
        if !folder.starts_with(&self.book.read(cx).folder)
            || !storage::normal_path(&folder).is_ok_and(|p| p == folder)
        {
            self.msg(tr("文件夹已更改，请刷新后重试"), cx);
            return;
        }
        match storage::create_note(&folder, self.sticky, initial) {
            Ok(path) => {
                self.book.update(cx, |s, cx| s.refresh_entry(&path, cx));
                self.browse(path, w, cx);
                if self.view() == View::Preview {
                    self.set_view(View::Live, w, cx);
                }
            }
            Err(e) => self.failure(crate::i18n::user_error(&e), cx),
        }
    }
    /// Register tab metadata in one pass. Selecting only the last item avoids a
    /// background read and the creation of a GPUI editor for every dropped file.
    pub(super) fn open_many(&mut self, paths: Vec<PathBuf>, w: &mut Window, cx: &mut Cx) {
        if self.sticky || paths.len() <= 1 {
            if let Some(path) = paths.into_iter().next() {
                self.open(path, w, cx);
            }
            return;
        }
        let mut known = self
            .tabs
            .iter()
            .enumerate()
            .map(|(k, t)| (t.path.clone(), k))
            .collect::<std::collections::HashMap<_, _>>();
        let mut last = None;
        for p in paths {
            if !index::supported(&p) || !p.is_file() {
                continue;
            }
            let Ok(path) = storage::normal_path(&p) else {
                continue;
            };
            let slot = known.entry(path.clone()).or_insert_with(|| {
                self.push_cold(path, cx);
                self.tabs.len() - 1
            });
            last = Some(*slot);
        }
        if let Some(slot) = last {
            self.activate(slot, w, cx);
        }
    }
    pub(super) fn open(&mut self, path: PathBuf, w: &mut Window, cx: &mut Cx) {
        if !index::supported(&path) || !path.is_file() {
            self.msg(tr("请选择现有的 Markdown 或文本文件"), cx);
            return;
        }
        let Ok(path) = storage::normal_path(&path) else {
            self.failure(tr("无法打开文件").into(), cx);
            return;
        };
        if let Some(k) = self.tabs.iter().position(|tab| tab.path == path) {
            self.activate(k, w, cx);
            return;
        }
        if self.sticky && !self.tabs.is_empty() {
            self.request_close(Closing::Replace(path), w, cx);
            return;
        }
        self.attach(path, w, cx);
    }
    fn push_cold(&mut self, path: PathBuf, cx: &App) {
        let mode = self.book.read(cx).config.profiles[self.sticky as usize].view;
        self.tab_sizes.take();
        self.tabs.push(Tab {
            path,
            mode,
            live: None,
            accessed: 0,
            cursor: Sel::default(),
            bookmark: None,
        });
    }
    fn attach(&mut self, path: PathBuf, w: &mut Window, cx: &mut Cx) {
        self.push_cold(path, cx);
        self.activate(self.tabs.len() - 1, w, cx);
    }
    fn remember_place(&self, k: usize, w: &Window, cx: &mut Cx) {
        let Some(live) = self.tabs.get(k).and_then(|t| t.live.as_ref()) else {
            return;
        };
        let note = live.doc.read(cx);
        if note.busy() || note.dirty || note.error.is_some() {
            return;
        }
        let Some(slice) = &note.slice else { return };
        let Some((caret, top)) = live.editor.read(cx).reading_offsets(cx) else {
            return;
        };
        let mut place = crate::domain::settings::Place {
            path: note.path.clone(),
            size: slice.stamp.len,
            modified_ms: slice.stamp.modified_ms(),
            caret,
            top,
            sticky: None,
        };
        if self.sticky && !w.is_maximized() && !w.is_fullscreen() {
            let b = w.bounds();
            place.sticky = Some(
                [b.left(), b.top(), b.size.width, b.size.height]
                    .map(|v| f32::from(v).round() as i32),
            );
        }
        let old = self
            .book
            .read(cx)
            .config
            .places
            .iter()
            .find(|p| p.path == place.path);
        place.sticky = place.sticky.or_else(|| old.and_then(|p| p.sticky));
        if old == Some(&place) {
            return;
        }
        self.config(
            |cfg| {
                cfg.places.retain(|p| p.path != place.path);
                cfg.places.insert(0, place);
                cfg.places.truncate(256);
            },
            cx,
        );
    }
    pub(super) fn activate(&mut self, k: usize, w: &mut Window, cx: &mut Cx) {
        if k >= self.tabs.len() {
            return;
        }
        self.preferences = None;
        if self.active != Some(k) {
            if let Some(old) = self.active {
                self.remember_place(old, w, cx);
            }
            self.images.update(cx, |images, cx| images.clear(cx));
        }
        self.find_open = false;
        self.clear_find(cx);
        self.active = Some(k);
        self.clock += 1;
        let tab = &mut self.tabs[k];
        tab.accessed = self.clock;
        let path = tab.path.clone();
        if tab.live.is_none() {
            let doc = self
                .book
                .update(cx, |s, cx| s.get(path.clone(), tab.bookmark.take(), cx));
            let editor = cx.new(|cx| {
                Editor::new(
                    doc.clone(),
                    self.book.clone(),
                    self.images.clone(),
                    self.sticky,
                    tab.mode,
                    w,
                    cx,
                )
            });
            if tab.cursor != Sel::default() {
                let saved = std::mem::take(&mut tab.cursor);
                editor.update(cx, |e, cx| e.restore(saved, w, cx));
            }
            let watch_doc = cx.subscribe_in(&doc, w, |s, doc, ev: &Change, w, cx| {
                s.on_document(doc, ev, w, cx);
            });
            let watch_editor = cx.subscribe_in(
                &editor,
                w,
                |s, _, event: &editor::Action, w, cx| match event {
                    editor::Action::Gallery(at) => s.open_gallery(Some(*at), w, cx),
                    editor::Action::Message(text) => s.msg(text.clone(), cx),
                    editor::Action::Failure(text) => s.failure(text.clone(), cx),
                    editor::Action::Link(link) => s.link(link, w, cx),
                    editor::Action::Command(cmd) => s.command(*cmd, w, cx),
                },
            );
            tab.live = Some(Live {
                doc,
                editor,
                _watch: [watch_doc, watch_editor],
            });
        }
        w.set_window_title(&tf("{0} · 墨页", &[&self.tabs[k].title()]));
        if self.book.read(cx).config.recent.first() != Some(&path) {
            self.config(|cfg| cfg.remember(path), cx);
        }
        self.trim_tabs(cx);
        self.focus_document(w, cx);
        self.tab_scroll.scroll_to_item(k, ScrollStrategy::Top);
        cx.notify();
    }
    fn on_document(&mut self, doc: &Entity<Note>, event: &Change, w: &mut Window, cx: &mut Cx) {
        if self.find_open && self.doc().as_ref() == Some(doc) && matches!(event, Change::Edited(..))
        {
            self.preview_find(w, cx);
        }
        if matches!(event, Change::Loaded) && self.doc().as_ref() == Some(doc) {
            self.land_search(w, cx);
            self.images.update(cx, |images, cx| images.clear(cx));
        }
        if matches!(event, Change::Saved | Change::Loaded) {
            self.trim_tabs(cx);
        }
        if self.pending_close.is_some() {
            if doc.read(cx).error.is_some() {
                self.pending_close = None;
            } else {
                self.finish_close(w, cx);
            }
        }
        cx.notify();
    }
    fn trim_tabs(&mut self, cx: &App) {
        let mut hot = self
            .tabs
            .iter_mut()
            .enumerate()
            .filter(|(n, t)| Some(*n) != self.active && t.live.is_some())
            .map(|(_, t)| t)
            .collect::<Vec<_>>();
        hot.sort_by_key(|tab| std::cmp::Reverse(tab.accessed));
        for tab in hot.into_iter().skip(HOT_TABS - 1) {
            let live = tab.live.as_ref().unwrap();
            let n = live.doc.read(cx);
            if n.dirty || n.busy() || n.composing.is_some() {
                continue;
            }
            tab.bookmark = n.slice.clone().map(|slice| session::Bookmark {
                slice,
                trail: n.trail.clone(),
            });
            tab.cursor = live.editor.read(cx).sel;
            tab.live = None;
        }
    }
    pub(super) fn close_window(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.activity.is_some() {
            self.msg(tr("正在处理文件，请稍后再关闭"), cx);
            return;
        }
        if !self.sticky {
            let book = self.book.clone();
            let window = w.window_handle();
            cx.defer(move |cx| lifecycle::exit::request(book, Some(window), cx));
            return;
        }
        self.request_close(Closing::Window, w, cx);
    }
    pub(super) fn close_tab(&mut self, k: usize, w: &mut Window, cx: &mut Cx) {
        if k >= self.tabs.len() {
            return;
        }
        self.request_close(
            if self.sticky {
                Closing::Window
            } else {
                Closing::Tab(k)
            },
            w,
            cx,
        );
    }
    pub(super) fn need_save(&self, closing: &Closing, cx: &App) -> Vec<Entity<Note>> {
        self.tabs
            .iter()
            .enumerate()
            .filter(|(k, _)| !matches!(closing,Closing::Tab(idx) if idx!=k))
            .filter_map(|(_, tab)| tab.live.as_ref())
            .filter(|l| l.doc.read(cx).dirty || l.doc.read(cx).saving)
            .map(|l| l.doc.clone())
            .collect()
    }
    fn request_close(&mut self, closing: Closing, w: &mut Window, cx: &mut Cx) {
        if self.pending_close.is_some() {
            return;
        }
        let unsaved = self.need_save(&closing, cx);
        if unsaved.is_empty() {
            self.closed(closing, w, cx);
        } else if unsaved
            .iter()
            .any(|n| lifecycle::exit::manual(n.read(cx), cx))
        {
            let owner = cx.weak_entity();
            let window = w.window_handle();
            self.focus.focus(w, cx);
            lifecycle::exit::ask_notes(Some(window), unsaved, cx, move |answer, notes, cx| {
                let _ = window.update(cx, |_, w, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if s.need_save(&closing, cx) != notes || s.dialog.is_some() {
                            s.focus_document(w, cx);
                            return;
                        }
                        match answer {
                            decision::Answer::Cancel => s.dismiss(w, cx),
                            decision::Answer::Alternative => s.closed(closing, w, cx),
                            decision::Answer::Accept => s.save_and_close(closing, w, cx),
                        }
                    });
                });
            });
        } else {
            self.save_and_close(closing, w, cx);
        }
    }
    fn save_and_close(&mut self, closing: Closing, w: &mut Window, cx: &mut Cx) {
        let unsaved = self.need_save(&closing, cx);
        if unsaved.iter().any(|n| n.read(cx).composing.is_some()) {
            self.msg(tr("请先结束输入法组字"), cx);
            return;
        }
        self.pending_close = Some(closing);
        for doc in unsaved {
            doc.update(cx, |n, cx| n.save(cx));
        }
        self.finish_close(w, cx);
    }
    fn finish_close(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(closing) = self.pending_close.clone()
            && self.need_save(&closing, cx).is_empty()
        {
            self.pending_close = None;
            self.closed(closing, w, cx);
        }
    }
    pub(super) fn closed(&mut self, closing: Closing, w: &mut Window, cx: &mut Cx) {
        if let Closing::Tab(k) = &closing {
            self.remember_place(*k, w, cx);
        } else {
            for n in 0..self.tabs.len() {
                self.remember_place(n, w, cx);
            }
        }
        match closing {
            Closing::Window => {
                self.gallery = None;
                let id = cx.entity_id();
                self.book.update(cx, |s, cx| {
                    s.persist(cx);
                    s.leave_sidebar(id, cx);
                    if !self.sticky {
                        s.main = None;
                        cx.notify();
                    }
                });
                w.remove_window();
            }
            Closing::Tab(k) => {
                if k >= self.tabs.len() {
                    return;
                }
                if self.active == Some(k) {
                    self.images.update(cx, |images, cx| images.clear(cx));
                }
                self.tabs.remove(k);
                self.tab_sizes.take();
                if self.tabs.is_empty() {
                    self.active = None;
                    self.focus.focus(w, cx);
                    w.set_window_title(tr(NAME));
                    self.images.update(cx, |s, cx| s.clear(cx));
                } else {
                    let next = self.active.take().unwrap_or(0);
                    self.activate(
                        if k < next {
                            next - 1
                        } else {
                            next.min(self.tabs.len() - 1)
                        },
                        w,
                        cx,
                    );
                }
            }
            Closing::Replace(path) => {
                self.tabs.clear();
                self.active = None;
                self.attach(path, w, cx);
            }
        }
        cx.notify();
    }
    pub(super) fn purge(&mut self, paths: &[PathBuf], w: &mut Window, cx: &mut Cx) {
        let old = self.current_path();
        let gone = paths.iter().collect::<std::collections::HashSet<_>>();
        let previous_count = self.tabs.len();
        self.tabs.retain(|tab| !gone.contains(&tab.path));
        // An attachment could have disappeared in another window. Invalidate
        // decoded assets, but keep unrelated tabs, find fields and focus intact.
        self.images.update(cx, |cache, cx| cache.clear(cx));
        self.gallery = None;
        if self.tabs.len() == previous_count {
            cx.notify();
            return;
        }
        self.tab_sizes.take();
        if let Some(active) = self.tabs.iter().position(|t| Some(&t.path) == old.as_ref()) {
            self.active = Some(active);
        } else if self.tabs.is_empty() {
            self.active = None;
            self.find_open = false;
            self.clear_find(cx);
            if self.sticky {
                self.closed(Closing::Window, w, cx);
                return;
            }
            w.set_window_title(tr(NAME));
        } else {
            let next = self
                .active
                .take()
                .unwrap_or_default()
                .min(self.tabs.len() - 1);
            self.activate(next, w, cx);
        }
        cx.notify();
    }
    pub(super) fn set_view(&mut self, v: View, w: &mut Window, cx: &mut Cx) {
        if let Some(k) = self.active {
            self.tabs[k].mode = v;
            if v == View::Edit {
                self.images.update(cx, |images, cx| images.clear(cx));
            }
            if let Some(live) = self.current() {
                live.editor.update(cx, |e, cx| e.set_view(v, w, cx));
            }
            cx.notify();
        }
    }
    pub(super) fn save_copy(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(doc) = self.doc() else { return };
        let note = doc.read(cx);
        let (Some(slice), Some(data)) = (note.slice.clone(), note.data.as_ref()) else {
            return;
        };
        if note.busy() {
            self.msg(tr("请稍候，文件正在读写"), cx);
            return;
        }
        let source = note.path.clone();
        let Some(parent) = source.parent() else {
            return;
        };
        let name = source.file_stem().unwrap_or_default().to_string_lossy();
        let value = data.text.clone();
        picker::Picker::save(tr("另存副本"), tf("{0} - 副本.md", &[&name]))
            .at(parent)
            .pick(w, cx, move |s, dest, w, cx| {
                if dest.exists() {
                    s.msg(tr("为保护原文件，请使用尚未占用的文件名"), cx);
                    return;
                }
                s.activity = Some(tr("正在保存副本…").into());
                cx.notify();
                cx.spawn_in(w, async move |this, cx| {
                    let target = dest.clone();
                    let result = cx
                        .background_executor()
                        .spawn(
                            async move { storage::file::write(&source, &target, &slice, &value) },
                        )
                        .await;
                    let _ = this.update_in(cx, |s, _, cx| {
                        s.activity = None;
                        match result {
                            Ok(_) => {
                                s.book.update(cx, |b, cx| b.refresh_entry(&dest, cx));
                                s.success(tr("已保存副本"), cx);
                            }
                            Err(e) => s.failure(crate::i18n::user_error(&e), cx),
                        }
                    });
                })
                .detach();
            });
    }
    fn link(&mut self, link: &str, w: &mut Window, cx: &mut Cx) {
        let Some(note) = self.current_path() else {
            return;
        };
        let Some(dir) = note.parent() else { return };
        match crate::markdown::media::resolve(dir, link) {
            crate::markdown::media::Source::Remote(url) => cx.open_url(&url),
            crate::markdown::media::Source::Local(path) if index::supported(&path) => {
                self.open(path, w, cx)
            }
            crate::markdown::media::Source::Local(path) => {
                self.result(platform::reveal(&path, false), "", cx)
            }
            _ => self.msg(tr("暂不支持此链接"), cx),
        }
    }
}
