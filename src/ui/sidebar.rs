//! The main window and the temporary sticky picker share the same sidebar.
mod directory;
mod drag;
mod items;
mod sorting;
mod view;
use super::*;
use crate::domain::settings::{BrowserOptions, DragModifier, LibraryView};
use crate::i18n::{tf, tr};
use component::{
    Sizable,
    button::{Button, ButtonVariants},
};
use directory::Directory;
use gpui_kit::prelude::FluentBuilder;
use index::Sort;
use items::Layout;
use std::cell::Cell;

const COMPACT_WIDTH: f32 = 238.;

pub(super) struct Sidebar {
    pub search: Option<Entity<InputState>>,
    focus: Option<FocusHandle>,
    dir: Directory,
    pending_open: Option<String>,
    pub waiting: bool,
    pub serial: u64,
    pub open: bool,
    pub width: f32,
    pub resizing: bool,
    motion: Option<(Instant, f32)>,
    body: bool,
    result: Option<Vec<usize>>,
    searching: bool,
    cancel: index::Cancel,
    scroll: UniformListScrollHandle,
    flip: std::rc::Rc<std::cell::RefCell<flip::Flip<PathBuf>>>,
    layout: Cell<Option<Layout>>,
}
impl Drop for Sidebar {
    fn drop(&mut self) {
        index::cancel(&self.cancel);
    }
}
impl Sidebar {
    fn init_input(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.search.is_some() {
            return;
        }
        self.focus = Some(cx.focus_handle());
        let search = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder(tr("搜索整个笔记库"))
                .clean_on_escape()
        });
        cx.subscribe_in(&search, w, |s, _, ev, w, cx| {
            if matches!(ev, InputEvent::Change) {
                s.sidebar.dir.cursor = None;
                s.sidebar.scroll.scroll_to_item(0, ScrollStrategy::Top);
                s.update_search(w, cx);
                cx.notify();
            }
        })
        .detach();
        self.search = Some(search);
    }
    pub fn new(width: f32, open: bool) -> Self {
        Self {
            search: None,
            focus: None,
            dir: Directory::default(),
            pending_open: None,
            waiting: false,
            open,
            width,
            serial: u64::MAX,
            resizing: false,
            motion: None,
            body: false,
            result: None,
            searching: false,
            cancel: Default::default(),
            scroll: UniformListScrollHandle::new(),
            flip: Default::default(),
            layout: Cell::new(None),
        }
    }
    fn fraction(&self) -> f32 {
        let end = if self.open { 1. } else { 0. };
        let Some((t, from)) = self.motion else {
            return end;
        };
        let progress = (t.elapsed().as_secs_f32() / 0.20).min(1.);
        from + (end - from) * (1. - (1. - progress).powi(3))
    }
    pub fn visible(&mut self, w: &mut Window) -> f32 {
        let f = self.fraction();
        if let Some((start, _)) = self.motion {
            if start.elapsed().as_millis() < 200 {
                w.request_animation_frame();
            } else {
                self.motion = None;
            }
        }
        f * self.width.min(f32::from(w.viewport_size().width) * 0.48)
    }
}

impl Room {
    pub(super) fn show_sidebar(&mut self, w: &mut Window, cx: &mut Cx) {
        self.sidebar.init_input(w, cx);
        let id = cx.entity_id();
        self.book
            .update(cx, |b, cx| b.use_sidebar(id, self.sidebar.body, cx));
        self.read_folder(cx);
    }
    pub(super) fn focus_search(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.sidebar.open {
            self.toggle_sidebar(w, cx);
        }
        if let Some(input) = &self.sidebar.search {
            input.update(cx, |v, cx| {
                v.focus(w, cx);
                v.select_all(w, cx);
            });
        }
    }
    fn release_sidebar(&mut self, cx: &mut Cx) {
        let cwd = self.sidebar.dir.cwd.take();
        self.sidebar.dir.reset(cwd);
        self.sidebar.result = None;
        self.sidebar.searching = false;
        self.sidebar.pending_open = None;
        if self.sticky {
            self.sidebar.search = None;
            self.sidebar.focus = None;
            self.sidebar.body = false;
        }
        let id = cx.entity_id();
        self.book.update(cx, |s, cx| s.leave_sidebar(id, cx));
    }
    pub(super) fn toggle_sidebar(&mut self, w: &mut Window, cx: &mut Cx) {
        let start = self.sidebar.fraction();
        self.sidebar.open = !self.sidebar.open;
        self.sidebar.motion =
            (!self.sticky && !cx.reduce_motion()).then(|| (Instant::now(), start));
        if !self.sticky {
            self.config(|s| s.sidebar_open = self.sidebar.open, cx);
        }
        if self.sidebar.open {
            self.show_sidebar(w, cx);
            self.update_search(w, cx);
            if self.sticky {
                self.focus_list(w, cx);
            }
        } else {
            index::cancel(&self.sidebar.cancel);
            self.sidebar.waiting = false;
            if self.sticky
                || self.sidebar.focus.as_ref().is_some_and(|f| f.is_focused(w))
                || self
                    .sidebar
                    .search
                    .as_ref()
                    .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(w))
            {
                self.focus_document(w, cx);
            }
            // Keep the existing rows for the slide-out animation. Drop them
            // once it's finished, unless the user has already reopened it.
            if self.sidebar.motion.is_none() {
                self.release_sidebar(cx);
            } else {
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(210))
                        .await;
                    let _ = this.update(cx, |s, cx| {
                        if !s.sidebar.open {
                            s.release_sidebar(cx);
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }
    pub(super) fn open_first(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(input) = &self.sidebar.search else {
            return;
        };
        if !self.sidebar.open || !input.read(cx).focus_handle(cx).is_focused(w) {
            self.sidebar.pending_open = None;
            return;
        }
        self.sidebar.pending_open = self
            .sidebar
            .searching
            .then(|| input.read(cx).value().to_string());
        if !self.sidebar.searching
            && let Some(entry) = self.sidebar.item(0, self.book.read(cx))
        {
            self.browse(entry.path.clone(), w, cx);
        }
    }

    pub(super) fn update_search(&mut self, w: &mut Window, cx: &mut Cx) {
        let book = self.book.read(cx);
        self.sidebar.serial = book.serial;
        self.sidebar.waiting = false;
        if !self.sidebar.open {
            self.sidebar.result = None;
            return;
        }
        index::cancel(&self.sidebar.cancel);
        let Some(search) = &self.sidebar.search else {
            return;
        };
        let q = search.read(cx).value();
        // InputState may emit another Change for the same query after Enter.
        // Honor that selection once when the first recursive scan completes.
        if self
            .sidebar
            .pending_open
            .as_deref()
            .is_some_and(|old| old != q.as_ref())
        {
            self.sidebar.pending_open = None;
        }
        let body = self.sidebar.body;
        let list = book.entries.clone();
        let hints = book.hints.clone();
        self.sidebar.searching = false;
        if q.trim().is_empty() {
            self.sidebar.result = None;
            return;
        }
        if !book.listed || book.scanning || (body && book.indexing) {
            let start = !book.listed;
            // Publish name matches immediately while the body index is busy.
            self.sidebar.result =
                Some(index::search(&list, &q, false, &Default::default(), &hints));
            self.sidebar.searching = true;
            self.sidebar.waiting = true;
            if start {
                self.book.update(cx, |b, cx| b.scan(cx));
            }
            return;
        }
        let token = index::Cancel::default();
        self.sidebar.cancel = token.clone();
        if !body && list.len() < 5000 {
            self.sidebar.result = Some(index::search(&list, &q, false, &token, &hints));
            if self.sidebar.pending_open.is_some() {
                self.open_first(w, cx);
            }
            return;
        }
        self.sidebar.result = Some(vec![]);
        self.sidebar.searching = true;
        cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(135))
                .await;
            if index::cancelled(&token) {
                return;
            }
            let abort = token.clone();
            let out = cx
                .background_executor()
                .spawn(async move { index::search(&list, &q, body, &abort, &hints) })
                .await;
            if index::cancelled(&token) {
                return;
            }
            let _ = this.update_in(cx, |s, w, cx| {
                s.sidebar.result = Some(out);
                s.sidebar.searching = false;
                if s.sidebar.pending_open.is_some() {
                    s.open_first(w, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn switch_folder(&mut self, p: PathBuf, w: &mut Window, cx: &mut Cx) {
        match storage::normal_path(&p) {
            Ok(path) if path.is_dir() => {
                if let Some(input) = &self.sidebar.search {
                    input.update(cx, |v, cx| v.set_value("", w, cx));
                }
                self.sidebar.dir = Default::default();
                self.book.update(cx, |s, cx| s.switch_folder(path, cx));
                self.update_search(w, cx);
                cx.notify();
            }
            _ => self.failure(tr("文件夹无法访问").into(), cx),
        }
    }
    pub(in crate::ui) fn sort_by(&mut self, sort: Sort, descending: bool, cx: &mut Cx) {
        let dir = &self.sidebar.dir;
        self.book.update(cx, |s, cx| {
            if sort == Sort::Manual
                && let Some(cwd) = &dir.cwd
                && !s.config.manual.iter().any(|p| p.parent() == Some(cwd))
            {
                s.config
                    .manual
                    .extend(dir.items.iter().map(|e| e.path.clone()));
            }
            s.config.sort = sort;
            s.config.descending = descending;
            s.resort(cx);
            s.changed(cx);
            cx.emit(session::Listing::Sort);
        });
        self.sidebar.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }
}
