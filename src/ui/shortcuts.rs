use super::*;
use crate::domain::{
    appearance::{Mode, Profile},
    shortcuts::{self as keys},
};
use crate::i18n::tr;
use component::input;

pub(super) fn global(book: &Entity<Session>, cmd: Cmd, cx: &mut App) {
    if decision::raise(cx) {
        return;
    }
    if let Some((weak, w)) = book.read(cx).main.clone()
        && cx.active_window() == Some(w)
        && weak
            .update(cx, |s, cx| {
                if let Some(record) = s.preferences.as_ref().and_then(|p| p.record) {
                    let key = s.book.read(cx).config.keys.key(cmd).to_owned();
                    s.capture_key(record, key, cx);
                    return true;
                }
                false
            })
            .unwrap_or(false)
    {
        return;
    }
    match cmd {
        Cmd::NewSticky => launch(book.clone(), true, vec![], None, cx),
        Cmd::ToggleMain => {
            if let Some((weak, win)) = book.read(cx).main.clone()
                && weak.upgrade().is_some()
                && win
                    .update(cx, |_, w, cx| tray::set_shown(w, !tray::shown(w), cx))
                    .is_ok()
            {
                return;
            }
            launch(book.clone(), false, vec![], None, cx);
        }
        Cmd::ToggleStickies => {
            let windows: Vec<_> = book
                .read(cx)
                .stickies
                .iter()
                .filter(|(v, _)| v.upgrade().is_some())
                .map(|(_, w)| *w)
                .collect();
            let shown = windows
                .iter()
                .any(|win| win.update(cx, |_, w, _| tray::shown(w)).unwrap_or(false));
            for win in windows {
                let _ = win.update(cx, |_, w, cx| tray::set_shown(w, !shown, cx));
            }
        }
        _ => {}
    }
}

fn native(cmd: Cmd) -> Option<Box<dyn gpui_kit::Action>> {
    Some(match cmd {
        Cmd::Undo => Box::new(input::Undo),
        Cmd::Redo => Box::new(input::Redo),
        Cmd::Cut => Box::new(input::Cut),
        Cmd::Copy => Box::new(input::Copy),
        Cmd::Paste => Box::new(input::Paste),
        Cmd::SelectAll => Box::new(input::SelectAll),
        _ => return None,
    })
}
impl Room {
    pub(super) fn key_event(&mut self, event: &KeystrokeEvent, w: &mut Window, cx: &mut Cx) {
        if decision::inline(w, cx) {
            return;
        }
        if decision::raise(cx) {
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        use gpui_kit::component::WindowExt;
        if w.has_active_dialog(cx) || popup::active(w, cx) {
            return;
        }
        self.dock_key(w, cx);
        if w.context_stack().iter().any(|c| c.contains("NumberDraft")) {
            return;
        }
        let k = &event.keystroke;
        let consume = |w: &mut Window, cx: &mut Cx| {
            cx.stop_propagation();
            w.prevent_default();
        };
        if self
            .preferences
            .as_ref()
            .is_some_and(|p| p.record.is_some())
        {
            consume(w, cx);
            self.record(k, cx);
            return;
        }
        if matches!(event.input_preference, InputPreference::CharacterInput) {
            return;
        }
        if self.preferences.is_none()
            && self.dialog.is_none()
            && self.gallery.is_none()
            && let Some(tab) = self.current()
            && tab.editor.read(cx).choosing_language()
            && tab
                .editor
                .update(cx, |editor, cx| editor.language_key(k, w, cx))
        {
            consume(w, cx);
            return;
        }
        if let Some(token) = &self.import_job {
            if keys::chord(k).is_some_and(|key| {
                self.book.read(cx).config.keys.lookup(&key, false) == Some(Cmd::Dismiss)
            }) {
                index::cancel(token)
            }
            consume(w, cx);
            return;
        }
        let m = k.modifiers;
        let list = self.sidebar.list_focused(w);
        let search = self.sidebar.open
            && self
                .sidebar
                .search
                .as_ref()
                .is_some_and(|field| field.read(cx).focus_handle(cx).is_focused(w));
        if self.gallery.is_none()
            && !list
            && !(search && matches!(k.key.as_str(), "up" | "down" | "enter"))
            && !m.control
            && !m.alt
            && !m.platform
            && k.key != "escape"
            && k.key != "tab"
            && !(k.key == "enter" && m.shift)
            && !(k.key.starts_with('f') && k.key.len() > 1)
        {
            return;
        }
        let Some(key) = keys::chord(k) else { return };
        let action = self
            .book
            .read(cx)
            .config
            .keys
            .lookup(&key, self.gallery.is_some());
        if let Some(cmd) = action.filter(|c| c.global()) {
            consume(w, cx);
            if !native_keys::registered(cmd, cx) {
                let book = self.book.clone();
                cx.defer(move |cx| global(&book, cmd, cx));
            }
            return;
        }
        // Escape is still the dialog cancel key when the user has removed all app shortcuts.
        if action == Some(Cmd::Dismiss)
            || (self.dialog.is_some() && k.key == "escape" && !m.modified())
        {
            if self.gallery.is_some() {
                self.end_gallery(w, cx);
            } else if self.dialog.is_some() {
                self.dismiss(w, cx);
            } else if self
                .preferences
                .as_mut()
                .is_some_and(Preferences::dismiss_color)
                || self.cancel_code(w, cx)
                || self.cancel_scheme(w, cx)
            {
                // Close only the innermost color surface.
            } else if self.preferences.is_some() {
                self.preferences = None;
                self.focus_document(w, cx);
            } else if self.sidebar.batch_active() {
                self.sidebar.end_batch();
                self.focus_list(w, cx);
                cx.notify();
            } else if self.sidebar.full_search() || (self.sidebar.has_results() && (search || list))
            {
                self.end_search(w, cx);
            } else if self.sticky && self.sidebar.open {
                self.toggle_sidebar(w, cx);
            } else if self.find_open {
                self.close_find(w, cx);
            } else if let Some(input) = &self.sidebar.search
                && input.read(cx).focus_handle(cx).is_focused(w)
            {
                input.update(cx, |s, cx| s.set_value("", w, cx));
                self.focus_document(w, cx);
            } else if list {
                self.focus_document(w, cx);
            } else {
                return;
            }
            consume(w, cx);
            cx.notify();
            return;
        }
        if self.gallery.is_some() {
            consume(w, cx);
            if let Some(c) = action {
                if c == Cmd::Gallery {
                    self.end_gallery(w, cx);
                } else if c.image_only() {
                    self.gallery_command(c, cx);
                }
            }
            return;
        }
        let Some(c) = action else {
            // Suppress old library bindings after the user clears or moves
            // clipboard/undo keys. Leave navigation and input methods alone.
            if [
                Cmd::Undo,
                Cmd::Redo,
                Cmd::Copy,
                Cmd::Paste,
                Cmd::Cut,
                Cmd::SelectAll,
            ]
            .into_iter()
            .any(|c| c.default_key() == key)
                || cfg!(windows) && key == "Ctrl + Y"
            {
                consume(w, cx);
            }
            return;
        };
        if c.list_only()
            && !(list || search && matches!(c, Cmd::ListUp | Cmd::ListDown | Cmd::OpenItem))
        {
            return;
        }
        if c.image_only() {
            return;
        }
        let focus = self
            .current()
            .is_some_and(|v| v.editor.read(cx).focus.is_focused(w));
        if let Some(action) = native(c)
            && !focus
        {
            consume(w, cx);
            w.dispatch_action(action, cx);
            return;
        }
        if self.dialog.is_some() || self.activity.is_some() {
            return;
        }
        if self.preferences.is_some() && !matches!(c, Cmd::Settings | Cmd::Theme) {
            return;
        }
        if (c.wrapping().is_some()
            || c.block_prefix().is_some()
            || matches!(c, Cmd::Indent | Cmd::Outdent | Cmd::SoftBreak))
            && !focus
        {
            return;
        }
        if self
            .current()
            .is_some_and(|v| v.doc.read(cx).composing.is_some())
        {
            return;
        }
        consume(w, cx);
        if search && c == Cmd::OpenItem {
            self.open_first(w, cx);
        } else {
            self.command(c, w, cx);
        }
    }
    pub(super) fn insert_images(&mut self, paths: &[PathBuf], w: &mut Window, cx: &mut Cx) {
        let Some(live) = self.current() else {
            self.msg(tr("请先打开一篇笔记"), cx);
            return;
        };
        if self.view() == View::Preview || live.doc.read(cx).loading {
            self.msg(tr("请在编辑或实时预览中插入图片"), cx);
            return;
        }
        let note = &live.doc.read(cx).path;
        let markdown: Result<Vec<String>> = paths
            .iter()
            .map(|path| crate::markdown::media::reference(note, path))
            .collect();
        match markdown {
            Ok(items) if !items.is_empty() => {
                live.editor.update(cx, |e, cx| {
                    e.focus.focus(w, cx);
                    e.insert(&items.join("\n"), w, cx);
                });
            }
            Err(e) => self.failure(crate::i18n::user_error(&e), cx),
            _ => {}
        }
    }

    pub(super) fn command(&mut self, c: Cmd, w: &mut Window, cx: &mut Cx) {
        use Cmd::*;
        if self.dialog.is_some() || self.activity.is_some() {
            return;
        }
        match c {
            New => self.create(None, w, cx),
            ToggleMain | ToggleStickies => {
                let book = self.book.clone();
                cx.defer(move |cx| global(&book, c, cx));
            }
            NewSticky => launch(self.book.clone(), true, vec![], None, cx),
            Main => {
                if self.sticky {
                    launch(self.book.clone(), false, vec![], None, cx)
                }
            }
            Pin => {
                if self.sticky {
                    self.set_pin(!self.pinned, w, cx);
                }
            }
            Float => {
                if let Some(path) = self.current_path() {
                    launch(self.book.clone(), true, vec![path], None, cx);
                }
            }
            Open if self.sticky => self.toggle_sidebar(w, cx),
            Open => self.pick_external(w, cx),
            NewFolder => {
                if !self.sidebar.open {
                    self.toggle_sidebar(w, cx);
                }
                self.new_folder(self.sidebar_folder(cx), w, cx);
            }
            Parent if self.sidebar.open => self.parent_folder(w, cx),
            Layout => self.toggle_library_view(w, cx),
            ListUp | ListDown => {
                let by = self.sidebar.columns() as isize;
                self.select_item(if c == ListUp { -by } else { by }, w, cx);
            }
            ListLeft | ListRight => {
                if self.book.read(cx).config.browser.view
                    == crate::domain::settings::LibraryView::Tiles
                {
                    self.select_item(if c == ListLeft { -1 } else { 1 }, w, cx);
                }
            }
            DeleteItem if self.sidebar.batch_active() => self.delete_marked(w, cx),
            OpenItem if self.sidebar.batch_active() => {}
            OpenItem | DeleteItem => {
                if let Some(path) = self.sidebar.selected().cloned() {
                    if c == OpenItem {
                        self.open_result(path, w, cx);
                    } else {
                        self.request_removal(path, w, cx);
                    }
                }
            }
            ImportNotes | ImportFolder if !self.sticky => {
                self.pick_import(c == ImportFolder, w, cx)
            }
            Folder if !self.sticky => {
                picker::Picker::folder(tr("选择笔记文件夹"))
                    .at(&self.book.read(cx).folder)
                    .pick(w, cx, |s, path, w, cx| s.switch_folder(path, w, cx));
            }
            Refresh => self.book.update(cx, |s, cx| s.refresh_if_listed(cx)),
            Save => {
                if let Some(doc) = self.doc() {
                    if doc.read(cx).dirty {
                        doc.update(cx, |n, cx| n.save(cx));
                    } else {
                        self.success(tr("已保存"), cx);
                    }
                }
            }
            SaveAs => self.save_copy(w, cx),
            InsertImage => {
                if let Some(note) = self.current_path() {
                    let picker = picker::Picker::open(
                        tr("插入图片链接，原文件保留在原处"),
                        crate::markdown::media::IMAGE_TYPES,
                    );
                    let picker = if let Some(dir) = note.parent() {
                        picker.at(dir)
                    } else {
                        picker
                    };
                    picker.many(w, cx, move |s, paths, w, cx| {
                        if s.current_path().as_ref() == Some(&note) {
                            s.insert_images(&paths, w, cx);
                        }
                    });
                }
            }
            Rename | Reveal => {
                let path = if self.sidebar.list_focused(w) {
                    self.sidebar.selected().cloned()
                } else {
                    self.current_path()
                };
                if let Some(path) = path {
                    if c == Rename {
                        self.rename(path, w, cx);
                    } else {
                        self.result(platform::reveal(&path, false), "", cx);
                    }
                }
            }
            Reload => {
                if let Some(doc) = self.doc() {
                    if doc.read(cx).dirty {
                        self.dialog = Some(Dialog::Reload(doc));
                        self.focus.focus(w, cx);
                    } else {
                        doc.update(cx, |s, cx| s.load(Direction::Reload, cx));
                    }
                }
            }
            Close => {
                if let Some(k) = self.active {
                    self.close_tab(k, w, cx);
                }
            }
            Gallery => self.open_gallery(None, w, cx),
            EarlierImage | LaterImage | ZoomIn | ZoomOut | Actual | Rotate => {
                self.gallery_command(c, cx)
            }
            Edit | Live | Preview => self.set_view(
                match c {
                    Edit => View::Edit,
                    Live => View::Live,
                    _ => View::Preview,
                },
                w,
                cx,
            ),
            NextPage | PrevPage => {
                if let Some(tab) = self.current() {
                    tab.editor.update(cx, |e, cx| {
                        e.focus.focus(w, cx);
                        e.turn_page(c == NextPage, true, cx);
                    });
                }
            }
            Next | Previous if self.tabs.len() > 1 => {
                let n = self.tabs.len();
                let curr = self.active.unwrap_or(0);
                self.activate(
                    if c == Next {
                        (curr + 1) % n
                    } else {
                        (curr + n - 1) % n
                    },
                    w,
                    cx,
                );
            }
            Settings => {
                if self.sticky {
                    launch(self.book.clone(), false, vec![], Some(1), cx);
                } else if self.preferences.is_some() {
                    self.preferences = None;
                    self.focus_document(w, cx);
                } else {
                    self.settings_for(0, w, cx);
                }
            }
            FullSearch => self.full_search(w, cx),
            Search => {
                if self.sidebar.full_search() {
                    self.end_search(w, cx);
                }
                self.focus_search(w, cx)
            }
            Find | Replace | FindNext | FindPrev if self.current().is_some() => {
                self.show_find(c, w, cx)
            }
            Sidebar => self.toggle_sidebar(w, cx),
            Theme => {
                let target = self.sticky as usize;
                let mode = if self.ink(w, cx).1 {
                    Mode::Light
                } else {
                    Mode::Dark
                };
                self.select_color_mode(target, mode, w, cx);
            }
            Larger | Smaller | ResetZoom => {
                let target = self.sticky as usize;
                self.config(
                    |cfg| {
                        cfg.change_profile(target, |p| {
                            let size = p.typography.size;
                            p.typography.size = match c {
                                Larger => (size + 1).min(42),
                                Smaller => (size - 1).max(12),
                                _ => Profile::default().typography.size,
                            };
                        })
                    },
                    cx,
                );
            }
            _ => {
                if let Some(live) = self.current() {
                    live.editor.update(cx, |e, cx| {
                        e.focus.focus(w, cx);
                        e.command(c, w, cx);
                    });
                }
            }
        }
        cx.notify();
    }
}
