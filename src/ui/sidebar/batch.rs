//! Selection is local to the visible folder. Only note paths may enter it.
use super::*;
use index::Kind;
use std::collections::BTreeSet;

impl Sidebar {
    pub(in crate::ui) fn end_batch(&mut self) {
        if self.dir.marked.take().is_some() {
            self.dir.cursor = None;
        }
    }

    pub(in crate::ui) fn batch_active(&self) -> bool {
        self.dir.marked.is_some()
    }

    fn notes(&self) -> impl Iterator<Item = &PathBuf> {
        self.dir
            .items
            .iter()
            .filter(|e| e.kind == Kind::Note)
            .map(|e| &e.path)
    }

    pub(super) fn retain_visible(&mut self) {
        if let Some(mut marked) = self.dir.marked.take() {
            let current = self.notes().collect::<std::collections::HashSet<_>>();
            marked.retain(|path| current.contains(path));
            self.dir.marked = Some(marked);
        }
    }
}

impl Room {
    pub(super) fn start_batch(&mut self, w: &mut Window, cx: &mut Cx) {
        self.sidebar.dir.marked = Some(BTreeSet::new());
        self.sidebar.dir.cursor = None;
        self.sidebar.pending_open = None;
        self.focus_list(w, cx);
        cx.notify();
    }

    pub(super) fn mark_note(
        &mut self,
        path: &Path,
        e: &ClickEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let modifiers = e.modifiers();
        let toggle = if cfg!(target_os = "macos") {
            modifiers.platform
        } else {
            modifiers.control
        };
        let shift = modifiers.shift;
        if self.sticky
            || self.sidebar.result.is_some()
            || !(self.sidebar.batch_active() || toggle || shift)
        {
            return false;
        }
        let dir = &mut self.sidebar.dir;
        if e.click_count() > 1 {
            return true;
        }
        let Some(position) = dir
            .items
            .iter()
            .position(|entry| entry.kind == Kind::Note && entry.path == path)
        else {
            return self.sidebar.batch_active();
        };
        let anchor = dir
            .cursor
            .as_ref()
            .and_then(|p| dir.items.iter().position(|it| &it.path == p));
        let marked = dir.marked.get_or_insert_with(|| {
            let mut items = BTreeSet::new();
            if let Some(n) = anchor.filter(|n| dir.items[*n].kind == Kind::Note) {
                items.insert(dir.items[n].path.clone());
            }
            items
        });
        if let Some(from) = anchor.filter(|_| shift) {
            if !toggle {
                marked.clear();
            }
            marked.extend(
                dir.items[from.min(position)..=from.max(position)]
                    .iter()
                    .filter(|entry| entry.kind == Kind::Note)
                    .map(|entry| entry.path.clone()),
            );
        } else {
            if !marked.remove(path) {
                marked.insert(path.to_owned());
            }
            dir.cursor = Some(path.to_owned());
        }
        self.sidebar.pending_open = None;
        self.focus_list(w, cx);
        cx.notify();
        true
    }

    pub(in crate::ui) fn delete_marked(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(paths) = &self.sidebar.dir.marked {
            if paths.is_empty() {
                self.msg(tr("请选择笔记"), cx);
                return;
            }
            self.request_removals(paths.iter().cloned().collect(), w, cx);
        }
    }

    pub(super) fn batch_actions(&self, i: Ink, cx: &Cx) -> Div {
        let n = self.sidebar.dir.marked.as_ref().map_or(0, BTreeSet::len);
        let all = n != 0 && self.sidebar.notes().count() == n;
        row()
            .h(px(46.))
            .px(px(6.))
            .gap(px(1.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(i.border))
            .child(
                tool(
                    "batch-all",
                    if all { "check" } else { "square" },
                    if all {
                        tr("取消全选")
                    } else {
                        tr("全选")
                    },
                    i,
                )
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.sidebar.dir.marked = Some(if all {
                        BTreeSet::new()
                    } else {
                        s.sidebar.notes().cloned().collect()
                    });
                    s.focus_list(w, cx);
                    cx.notify();
                })),
            )
            .child(
                label(tf("已选 {0}", &[&n]), 13., i.sub)
                    .min_w_0()
                    .flex_1()
                    .truncate(),
            )
            .child(
                tool("batch-move", "folder-input", tr("移动到文件夹"), i)
                    .on_click(cx.listener(|s, _, w, cx| s.choose_destination(w, cx))),
            )
            .child(
                tool_with_hover("batch-delete", "trash", tr("永久删除…"), i, i.danger())
                    .on_click(cx.listener(|s, _, w, cx| s.delete_marked(w, cx))),
            )
            .child(
                tool("batch-end", "x", tr("取消"), i).on_click(cx.listener(|s, _, w, cx| {
                    s.sidebar.end_batch();
                    s.focus_list(w, cx);
                    cx.notify();
                })),
            )
    }
}
