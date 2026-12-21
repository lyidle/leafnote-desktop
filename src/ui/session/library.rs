//! A folder view belongs to its own window. A recursive filename list and the
//! optional content index are shared only while a window needs them.
use super::*;
use crate::storage::manage::Rename;

pub(in crate::ui) enum Listing {
    Written(Entry),
    Reload,
    Sort,
}
impl EventEmitter<Listing> for Session {}

impl Session {
    pub(in crate::ui) fn use_sidebar(
        &mut self,
        view: EntityId,
        body: bool,
        cx: &mut Context<Self>,
    ) {
        let was = self.sidebars.insert(view, body);
        if (body || self.config.index_mode == IndexMode::Auto)
            && !self.indexed
            && self.config.index_mode != IndexMode::Off
        {
            self.rebuild(false, cx);
        } else if was == Some(true)
            && self.config.index_mode != IndexMode::Auto
            && !self.sidebars.values().any(|&v| v)
        {
            self.release_index();
            cx.notify();
        }
    }

    pub(in crate::ui) fn leave_sidebar(&mut self, view: EntityId, cx: &mut Context<Self>) {
        let Some(body) = self.sidebars.remove(&view) else {
            return;
        };
        if self.sidebars.is_empty() {
            self.release_listing(cx);
        } else if body
            && self.config.index_mode != IndexMode::Auto
            && !self.sidebars.values().any(|&v| v)
        {
            self.release_index();
            cx.notify();
        }
    }

    pub(in crate::ui) fn set_order(
        &mut self,
        parent: &Path,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        // Reordering one folder must not discard a different folder's order.
        self.config.manual.retain(|p| p.parent() != Some(parent));
        self.config.manual.extend(paths);
        self.config.sort = index::Sort::Manual;
        self.resort(cx);
        self.changed(cx);
        cx.emit(Listing::Sort);
    }

    pub(in crate::ui) fn rename(
        &mut self,
        plan: &Rename,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let new = plan.destination(name)?;
        self.relocate_open(
            plan.source(),
            new,
            maintenance::Event::Renamed,
            cx,
            |root, path| plan.apply(root, path),
        )
    }
}
