//! Folder navigation is local to one window. Search spans the shared library.
//! Never enumerate the descendants of a folder while merely browsing it.
use super::*;
use index::Entry;
use session::Listing;

#[derive(Default)]
pub(super) struct Directory {
    pub cwd: Option<PathBuf>,
    pub items: Vec<Entry>,
    pub cursor: Option<PathBuf>,
    pub marked: Option<std::collections::BTreeSet<PathBuf>>,
    pub pending: bool,
    pub job: Option<Task<()>>,
    cancel: index::Cancel,
}

impl Drop for Directory {
    fn drop(&mut self) {
        index::cancel(&self.cancel);
    }
}

impl Directory {
    pub(super) fn reset(&mut self, cwd: Option<PathBuf>) {
        *self = Self::default();
        self.cwd = cwd;
    }
}

impl Sidebar {
    pub(super) fn item<'a>(&'a self, k: usize, book: &'a Session) -> Option<&'a Entry> {
        if let Some(hits) = &self.result {
            book.entries.get(*hits.get(k)?)
        } else {
            self.dir.items.get(k)
        }
    }
    pub(super) fn count(&self) -> usize {
        self.result.as_ref().map_or(self.dir.items.len(), Vec::len)
    }
    pub(super) fn sort_local(&mut self, cfg: &Settings) {
        index::sort(
            &mut self.dir.items,
            cfg.sort,
            cfg.descending,
            &cfg.manual,
            &cfg.pinned_notes,
        );
    }

    pub(in crate::ui) fn list_focused(&self, w: &Window) -> bool {
        self.open && self.focus.as_ref().is_some_and(|f| f.is_focused(w))
    }

    pub(in crate::ui) fn selected(&self) -> Option<&PathBuf> {
        self.dir.cursor.as_ref()
    }

    pub(in crate::ui) fn relocate(&mut self, old: &Path, new: &Path) {
        if let Some(p) = &mut self.dir.cwd {
            manage::relocate(p, old, new);
        }
        if let Some(p) = &mut self.dir.cursor {
            manage::relocate(p, old, new);
        }
    }
}

impl Room {
    pub(in crate::ui) fn sidebar_folder(&self, cx: &App) -> PathBuf {
        let folder = &self.book.read(cx).folder;
        self.sidebar
            .dir
            .cwd
            .as_ref()
            .filter(|p| p.starts_with(folder))
            .unwrap_or(folder)
            .clone()
    }
    pub(in crate::ui) fn focus_list(&self, w: &mut Window, cx: &mut Cx) {
        if let Some(f) = &self.sidebar.focus {
            f.focus(w, cx);
        }
    }

    pub(in crate::ui) fn enter_folder(&mut self, path: PathBuf, w: &mut Window, cx: &mut Cx) {
        if !path.starts_with(&self.book.read(cx).folder) {
            return;
        }
        if let Some(input) = &self.sidebar.search {
            input.update(cx, |v, cx| v.set_value("", w, cx));
        }
        self.sidebar.reset_results();
        self.sidebar.dir.reset(Some(path));
        self.sidebar.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.focus_list(w, cx);
        self.update_search(w, cx);
        self.read_folder(cx);
    }

    pub(in crate::ui) fn parent_folder(&mut self, w: &mut Window, cx: &mut Cx) {
        let dir = self.sidebar_folder(cx);
        if dir != self.book.read(cx).folder
            && let Some(parent) = dir.parent()
        {
            self.enter_folder(parent.to_owned(), w, cx);
            self.sidebar.dir.cursor = Some(dir);
        }
    }

    pub(in crate::ui) fn read_folder(&mut self, cx: &mut Cx) {
        if !self.sidebar.open {
            return;
        }
        let root = self.book.read(cx).folder.clone();
        let cwd = self.sidebar_folder(cx);
        let dir = &mut self.sidebar.dir;
        if dir.cwd.as_ref() != Some(&cwd) {
            dir.items.clear();
            dir.marked = None;
            dir.cursor = None;
            dir.cwd = Some(cwd.clone());
            self.sidebar.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        dir.pending = true;
        index::cancel(&dir.cancel);
        dir.cancel = Default::default();
        let token = dir.cancel.clone();
        dir.job = Some(cx.spawn(async move |this, cx| {
            let check = token.clone();
            let response = cx
                .background_executor()
                .spawn(async move {
                    let mut actual = cwd;
                    // Another window may have deleted the folder being viewed.
                    while actual != root && !actual.is_dir() {
                        if !actual.pop() || !actual.starts_with(&root) {
                            actual = root.clone();
                            break;
                        }
                    }
                    let items = manage::children(&root, &actual, &check);
                    (actual, items)
                })
                .await;
            if index::cancelled(&token) {
                return;
            }
            let _ = this.update(cx, move |s, cx| {
                let (actual, items) = response;
                let dir = &mut s.sidebar.dir;
                dir.pending = false;
                dir.cwd = Some(actual);
                match items {
                    Ok(items) => {
                        dir.items = items;
                        if s.sidebar.result.is_none()
                            && dir
                                .cursor
                                .as_ref()
                                .is_some_and(|p| !dir.items.iter().any(|e| e.path == *p))
                        {
                            dir.cursor = None;
                        }
                        s.sidebar.retain_visible();
                        s.sidebar.sort_local(&s.book.read(cx).config);
                    }
                    Err(e) => {
                        dir.items.clear();
                        dir.marked = None;
                        dir.cursor = None;
                        s.failure(
                            tf("无法读取目录 · {0}", &[&crate::i18n::user_error(&e)]),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(in crate::ui) fn update_listing(&mut self, event: &Listing, cx: &mut Cx) {
        if !self.sidebar.open {
            return;
        }
        match event {
            Listing::Reload => return self.read_folder(cx),
            Listing::Sort => (),
            Listing::Written(entry) => {
                let dir = &mut self.sidebar.dir;
                if entry.path.parent() != dir.cwd.as_deref() {
                    return;
                }
                if dir.pending {
                    return self.read_folder(cx);
                }
                dir.items.retain(|item| item.path != entry.path);
                dir.items.push(entry.clone());
            }
        }
        self.sidebar.sort_local(&self.book.read(cx).config);
        cx.notify();
    }

    pub(in crate::ui) fn move_item(&self, path: &Path, up: bool, cx: &mut Cx) {
        let items = &self.sidebar.dir.items;
        let Some(index) = items.iter().position(|e| e.path == path) else {
            return;
        };
        let target = if up {
            index.saturating_sub(1)
        } else {
            index + 1
        };
        self.drop_item(path, target, cx);
    }

    pub(super) fn drop_item(&self, path: &Path, target: usize, cx: &mut Cx) {
        if self.sidebar.result.is_some() {
            return;
        }
        let dir = &self.sidebar.dir;
        let Some(parent) = &dir.cwd else {
            return;
        };
        let Some(from) = dir.items.iter().position(|e| e.path == path) else {
            return;
        };
        if from == target || target >= dir.items.len() {
            return;
        }
        // A reorder cannot silently unpin a note or move a regular one above a pin.
        let pins = &self.book.read(cx).config.pinned_notes;
        if pins.contains(&dir.items[from].path) != pins.contains(&dir.items[target].path) {
            return;
        }
        let mut order = dir.items.iter().map(|e| e.path.clone()).collect::<Vec<_>>();
        let path = order.remove(from);
        order.insert(target, path);
        self.book
            .update(cx, |book, cx| book.set_order(parent, order, cx));
    }

    pub(in crate::ui) fn select_item(&mut self, step: isize, w: &mut Window, cx: &mut Cx) {
        let sidebar = &mut self.sidebar;
        let len = sidebar.count();
        if len == 0 {
            return;
        }
        let book = self.book.read(cx);
        let previous = sidebar.dir.cursor.as_ref().and_then(|path| {
            (0..len).find(|&k| sidebar.item(k, book).is_some_and(|e| e.path == *path))
        });
        let previous = previous.or_else(|| sidebar.full_search().then_some(0));
        let k = previous.map_or(if step < 0 { len - 1 } else { 0 }, |k| {
            k.saturating_add_signed(step).min(len - 1)
        });
        sidebar.dir.cursor = sidebar.item(k, book).map(|e| e.path.clone());
        sidebar
            .scroll
            .scroll_to_item(k / sidebar.columns(), ScrollStrategy::Nearest);
        if self.sidebar.result.is_none() {
            self.focus_list(w, cx);
        }
        cx.notify();
    }
}
