//! Inline find stays synchronous for a single editor page. Larger files use
//! a cancellable page table and reject stale results after a tab, page or
//! revision change. Uncommitted text never gets overwritten by a search.
use super::*;
use crate::{
    i18n::{tf, tr},
    markdown::buffer::Sel,
    storage::find::{Cursor, Matches},
};
use std::sync::Arc;

/// Counts and current selection survive a language change. No new search
/// is launched, including when the result belongs to a different page.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    #[default]
    Idle,
    Searching,
    Result {
        hit: Option<(usize, usize)>,
        local: bool,
    },
    Renamed,
    Failed,
}
impl Status {
    pub(super) fn text(self) -> String {
        match self {
            Self::Idle => String::new(),
            Self::Searching => tr("查找中…").into(),
            Self::Result { hit, local } => {
                let title = match hit {
                    Some((pos, count)) => tf("{0} / {1}", &[&pos, &count]),
                    None => tr("未找到").to_owned(),
                };
                if local {
                    tf("本段{0} · 保存后查全文", &[&title])
                } else {
                    title
                }
            }
            Self::Renamed => tr("文件已改名").into(),
            Self::Failed => tr("查找失败").into(),
        }
    }
}

#[derive(Default)]
pub(super) struct Work {
    table: Option<Arc<Matches>>,
    token: index::Cancel,
}
impl Drop for Work {
    fn drop(&mut self) {
        index::cancel(&self.token)
    }
}
impl Room {
    pub(super) fn init_finder(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.finder.is_some() {
            return;
        }
        let finder = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder(tr("在笔记中查找"))
                .clean_on_escape()
        });
        cx.subscribe_in(&finder, w, |s, _, ev, w, cx| match ev {
            InputEvent::PressEnter { shift, .. } => s.find(*shift, w, cx),
            InputEvent::Change => {
                s.clear_find();
                cx.notify();
            }
            _ => {}
        })
        .detach();
        self.finder = Some(finder);
    }
    pub(super) fn clear_find(&mut self) {
        self.find_status = Status::Idle;
        self.find_work = Work::default();
    }
    pub(super) fn find(&mut self, prev: bool, w: &mut Window, cx: &mut Cx) {
        let Some(finder) = &self.finder else { return };
        let query = finder.read(cx).value().to_string();
        let Some(active) = self.current() else {
            return;
        };
        let editor = active.editor.clone();
        let doc = active.doc.clone();
        let n = doc.read(cx);
        let (Some(slice), Some(data)) = (&n.slice, &n.data) else {
            return;
        };
        index::cancel(&self.find_work.token);
        if query.is_empty() {
            self.clear_find();
            cx.notify();
            return;
        }
        if !slice.partial() || n.dirty || n.busy() || n.composing.is_some() {
            let local = slice.partial();
            let value = editor.update(cx, |e, cx| e.find(&query, prev, w, cx));
            self.find_status = Status::Result { hit: value, local };
            cx.notify();
            return;
        }
        let selection = editor.read(cx).sel.range();
        let at = if prev { selection.start } else { selection.end };
        let cursor = Cursor {
            page: slice.start.byte,
            at,
            raw: slice.raw_at(&data.text, at),
        };
        let path = n.path.clone();
        let stamp = slice.stamp;
        let cached = self
            .find_work
            .table
            .clone()
            .filter(|t| t.stamp == stamp && t.path == path && t.query == query);
        self.find_work.token = Default::default();
        let token = self.find_work.token.clone();
        self.find_status = Status::Searching;
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let abort = token.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let table = match cached {
                        Some(t) => t,
                        None => Arc::new(Matches::collect(&path, stamp, &query, &abort)?),
                    };
                    let hit = table.step(cursor, prev)?;
                    Ok::<_, anyhow::Error>((table, hit))
                })
                .await;
            if index::cancelled(&token) {
                return;
            }
            let _ = this.update_in(cx, |s, w, cx| {
                let n = doc.read(cx);
                if !s.find_open
                    || s.doc() != Some(doc.clone())
                    || n.dirty
                    || n.busy()
                    || n.composing.is_some()
                    || n.slice
                        .as_ref()
                        .is_none_or(|v| v.start.byte != cursor.page || v.stamp != stamp)
                {
                    s.clear_find();
                    cx.notify();
                    return;
                }
                s.find_status = match result {
                    Ok((table, hit)) if table.path == n.path => {
                        s.find_work.table = Some(table);
                        if let Some(hit) = hit {
                            let sel = Sel {
                                anchor: hit.range.start,
                                head: hit.range.end,
                            };
                            if n.slice.as_ref().is_some_and(|v| {
                                v.start.byte == hit.page.slice.start.byte
                                    && v.next.byte == hit.page.slice.next.byte
                            }) {
                                editor.update(cx, |e, cx| e.restore(sel, w, cx));
                            } else {
                                editor.update(cx, |e, _| e.select_after_load(sel));
                                doc.update(cx, |n, cx| n.display_match(hit.page, hit.trail, cx));
                            }
                            Status::Result {
                                hit: Some((hit.ordinal, hit.total)),
                                local: false,
                            }
                        } else {
                            Status::Result {
                                hit: None,
                                local: false,
                            }
                        }
                    }
                    Ok(_) => Status::Renamed,
                    Err(e) => {
                        s.failure(tf("查找失败 · {0}", &[&i18n::Message::from_error(&e)]), cx);
                        Status::Failed
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }
}
