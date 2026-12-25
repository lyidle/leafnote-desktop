//! A pin changes presentation only. Keep manual order, file contents and floating windows intact.
use super::*;

impl Room {
    pub(in crate::ui) fn set_note_pin(&mut self, path: &Path, on: bool, cx: &mut Cx) {
        let book = self.book.read(cx);
        if !path.starts_with(&book.folder)
            || !index::markdown(path)
            || book.config.pinned_notes.iter().any(|p| p == path) == on
        {
            return;
        }

        self.book.update(cx, |book, cx| {
            let pins = &mut book.config.pinned_notes;
            if on {
                pins.push(path.to_owned());
            } else {
                pins.retain(|p| p != path);
            }
            book.resort(cx);
            book.changed(cx);
            cx.emit(session::Listing::Sort);
        });
        let sidebar = &mut self.sidebar;
        if sidebar.open && sidebar.result.is_none() && sidebar.dir.cwd.as_deref() == path.parent() {
            sidebar.sort_local(&self.book.read(cx).config);
            if let Some(k) = sidebar.dir.items.iter().position(|item| item.path == path) {
                sidebar.dir.cursor = Some(path.to_owned());
                sidebar
                    .scroll
                    .scroll_to_item(k / sidebar.columns(), ScrollStrategy::Nearest);
            }
        }
        cx.notify();
    }
}
