//! Search the live editor text before consulting disk. Plain text can span
//! clean pages. Other matches and replacements operate only on the visible
//! segment with explicit scope in the bar, so undo never writes another page.
use super::*;
use crate::{
    i18n::{tf, tr},
    markdown::buffer::Sel,
    storage::find::{Cursor, Invalid, Matches, Options, Query},
};
use std::{ops::Range, sync::Arc};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    #[default]
    Idle,
    Searching,
    Result {
        hit: Option<(usize, usize)>,
        local: bool,
    },
    Invalid(Invalid),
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
                    None => tr("未找到").into(),
                };
                if local {
                    tf("仅本段 · {0}", &[&title])
                } else {
                    title
                }
            }
            Self::Invalid(reason) => tr(match reason {
                Invalid::Syntax => "正则表达式无效或过于复杂",
                Invalid::Empty => "请使用能匹配非空内容的表达式",
                Invalid::Long => "请输入 8 KiB 以内的单行关键词",
                Invalid::Limit => "匹配或替换内容过多，请缩小范围",
                Invalid::Cancelled => "已取消",
            })
            .into(),
            Self::Renamed => tr("文件已改名").into(),
            Self::Failed => tr("查找失败").into(),
        }
    }
}

#[derive(Default)]
pub(super) struct Controls {
    pub options: Options,
    pub replacement: Option<Entity<InputState>>,
    pub expanded: bool,
}

#[derive(Default)]
pub(super) struct Work {
    table: Option<Arc<Matches>>,
    token: index::Cancel,
    preview: Option<Task<()>>,
}
impl Drop for Work {
    fn drop(&mut self) {
        index::cancel(&self.token)
    }
}

fn marks(
    hits: &[Range<usize>],
    slice: &storage::file::Slice,
    text_len: usize,
    mut other: Vec<f32>,
) -> Vec<f32> {
    // Approximate row positions without rescanning the CRLF map per hit.
    let span = (slice.next.byte - slice.start.byte) as f64;
    let mut end = -1.;
    for r in hits {
        let pct = ((slice.start.byte as f64 + span * r.start as f64 / text_len.max(1) as f64)
            / slice.stamp.len.max(1) as f64) as f32;
        if pct - end >= 1. / 4096. {
            other.push(pct);
            end = pct
        }
    }
    other.sort_unstable_by(f32::total_cmp);
    other
}

impl Room {
    fn init_finder(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.finder.is_some() {
            return;
        }
        let finder = cx.new(|cx| InputState::new(w, cx).placeholder(tr("在笔记中查找")));
        cx.subscribe_in(&finder, w, |s, _, ev, w, cx| match ev {
            InputEvent::PressEnter { shift, .. } => s.find(*shift, w, cx),
            InputEvent::Change => s.preview_find(w, cx),
            _ => {}
        })
        .detach();
        self.finder = Some(finder);
        let field = cx.new(|cx| InputState::new(w, cx).placeholder(tr("替换为")));
        cx.subscribe_in(&field, w, |s, _, ev, w, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                s.replace_matches(false, w, cx)
            }
        })
        .detach();
        self.find_controls.replacement = Some(field);
    }

    pub(super) fn show_find(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Cx) {
        self.find_open = true;
        self.init_finder(w, cx);
        if matches!(cmd, Cmd::FindNext | Cmd::FindPrev) {
            self.find(cmd == Cmd::FindPrev, w, cx);
            return;
        }
        self.find_controls.expanded = cmd == Cmd::Replace;
        let selected = self.current().and_then(|live| {
            let r = live.editor.read(cx).sel.range();
            if r.is_empty() || r.len() > 8192 {
                return None;
            }
            let text = live.doc.read(cx).data.as_ref()?.text.get(r)?;
            (!text.contains(['\r', '\n'])).then(|| text.to_owned())
        });
        self.finder.as_ref().unwrap().update(cx, |v, cx| {
            if let Some(q) = selected
                && q != v.value().as_ref()
            {
                v.set_value(q, w, cx);
            }
            v.focus(w, cx);
            v.select_all(w, cx)
        });
        self.preview_find(w, cx);
    }

    pub(super) fn clear_find(&mut self, cx: &mut Cx) {
        self.find_status = Status::Idle;
        self.find_work = Work::default();
        if let Some(live) = self.current() {
            live.editor.update(cx, |e, cx| e.clear_matches(cx));
        }
    }
    pub(super) fn close_find(&mut self, w: &mut Window, cx: &mut Cx) {
        self.find_open = false;
        self.clear_find(cx);
        self.focus_document(w, cx);
        cx.notify();
    }
    pub(super) fn preview_find(&mut self, w: &mut Window, cx: &mut Cx) {
        self.clear_find(cx);
        if !self.find_open {
            return;
        }
        cx.notify();
        if self
            .finder
            .as_ref()
            .is_none_or(|f| f.read(cx).value().is_empty())
        {
            return;
        }
        self.find_work.preview = Some(cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(115))
                .await;
            let _ = this.update_in(cx, |s, w, cx| s.run_find(false, true, w, cx));
        }));
    }
    pub(super) fn find(&mut self, prev: bool, w: &mut Window, cx: &mut Cx) {
        self.find_work.preview = None;
        self.run_find(prev, false, w, cx);
    }
    fn query(&self, cx: &App) -> Option<String> {
        let f = self.finder.as_ref()?.read(cx);
        (self.find_open && !f.is_composing() && !f.value().is_empty())
            .then(|| f.value().to_string())
    }
    fn run_find(&mut self, prev: bool, preview: bool, w: &mut Window, cx: &mut Cx) {
        let Some(query) = self.query(cx) else {
            self.clear_find(cx);
            cx.notify();
            return;
        };
        let Some(active) = self.current() else { return };
        let editor = active.editor.clone();
        let doc = active.doc.clone();
        let n = doc.read(cx);
        let (Some(slice), Some(data)) = (&n.slice, &n.data) else {
            return;
        };
        if n.loading || n.composing.is_some() {
            return;
        }
        let flags = self.find_controls.options;
        let selection = editor.read(cx).sel.range();
        let at = if prev || preview {
            selection.start
        } else {
            selection.end
        };
        let cursor = Cursor {
            page: slice.start.byte,
            at,
            raw: slice.raw_at(&data.text, at),
        };
        let path = n.path.clone();
        let stamp = slice.stamp;
        let rev = data.rev;
        let global = slice.partial() && !n.dirty && !n.busy() && !flags.word && !flags.regex;
        let cached = self.find_work.table.clone().filter(|t| {
            t.stamp == stamp && t.path == path && t.query.text == query && t.query.options == flags
        });
        let body = data.text.clone();
        index::cancel(&self.find_work.token);
        self.find_work.token = Default::default();
        let token = self.find_work.token.clone();
        self.find_status = Status::Searching;
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let abort = token.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let q = Query::new(&query, flags)?;
                    if global {
                        let table = match cached {
                            Some(t) => t,
                            None => Arc::new(
                                Matches::collect(&path, stamp, q.clone(), &abort)
                                    .map_err(|_| Invalid::Cancelled)?,
                            ),
                        };
                        let hit = table.step(cursor, prev).map_err(|_| Invalid::Cancelled)?;
                        let hits = if let Some(found) = &hit {
                            q.hits(&found.page.text, &abort)?
                        } else {
                            vec![]
                        };
                        Ok::<_, Invalid>((hits, Some((table, hit))))
                    } else {
                        Ok((q.hits(&body, &abort)?, None))
                    }
                })
                .await;
            if index::cancelled(&token) {
                return;
            }
            let _ = this.update_in(cx, |s, w, cx| {
                let n = doc.read(cx);
                if !s.find_open
                    || s.doc() != Some(doc.clone())
                    || n.loading
                    || n.composing.is_some()
                    || n.data.as_ref().is_none_or(|b| b.rev != rev)
                    || n.slice
                        .as_ref()
                        .is_none_or(|v| v.start.byte != cursor.page || v.stamp != stamp)
                    || (global && (n.dirty || n.busy()))
                    || (preview && editor.read(cx).sel.range() != selection)
                {
                    s.clear_find(cx);
                    cx.notify();
                    return;
                }
                let slice = n.slice.as_ref().unwrap();
                s.find_status = match result {
                    Err(Invalid::Cancelled) => Status::Failed,
                    Err(e) => Status::Invalid(e),
                    Ok((hits, Some((table, hit)))) if table.path == n.path => {
                        let mut selected = None;
                        if let Some(hit) = hit {
                            let next = &hit.page.slice;
                            let ticks = marks(
                                &hits,
                                next,
                                hit.page.text.len(),
                                table.page_marks(next.start.byte),
                            );
                            let sel = Sel {
                                anchor: hit.range.start,
                                head: hit.range.end,
                            };
                            let same_page = slice.start.byte == next.start.byte
                                && slice.next.byte == next.next.byte;
                            editor.update(cx, |e, cx| {
                                e.mark_matches(hits, ticks, cx);
                                if same_page {
                                    e.restore(sel, w, cx)
                                } else {
                                    e.select_after_load(sel)
                                }
                            });
                            if !same_page {
                                doc.update(cx, |n, cx| n.display_match(hit.page, hit.trail, cx));
                            }
                            selected = Some((hit.ordinal, hit.total));
                        }
                        s.find_work.table = Some(table);
                        Status::Result {
                            hit: selected,
                            local: false,
                        }
                    }
                    Ok((_, Some(_))) => Status::Renamed,
                    Ok((hits, None)) => {
                        let local = slice.partial();
                        let count = hits.len();
                        let mut selected = None;
                        let ticks =
                            marks(&hits, slice, n.data.as_ref().unwrap().text.len(), vec![]);
                        editor.update(cx, |e, cx| {
                            if count > 0 {
                                let split = hits.partition_point(|r| r.start < at);
                                let k = if prev {
                                    (split + count - 1) % count
                                } else {
                                    split % count
                                };
                                let r = &hits[k];
                                e.restore(
                                    Sel {
                                        anchor: r.start,
                                        head: r.end,
                                    },
                                    w,
                                    cx,
                                );
                                selected = Some((k + 1, count));
                            }
                            e.mark_matches(hits, ticks, cx);
                        });
                        Status::Result {
                            hit: selected,
                            local,
                        }
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn replace_matches(&mut self, all: bool, w: &mut Window, cx: &mut Cx) {
        let Some(query) = self.query(cx) else { return };
        let Some(field) = self.find_controls.replacement.as_ref() else {
            return;
        };
        if field.read(cx).is_composing() || !self.find_controls.expanded {
            return;
        }
        let value = field.read(cx).value().to_string();
        let Some(live) = self.current() else { return };
        if self.view() == View::Preview {
            self.msg(tr("请在编辑或实时预览中替换"), cx);
            return;
        }
        let doc = live.doc.clone();
        let editor = live.editor.clone();
        let note = doc.read(cx);
        if note.busy() || note.composing.is_some() || self.book.read(cx).deleting.is_some() {
            return;
        }
        let (Some(data), Some(slice)) = (&note.data, &note.slice) else {
            return;
        };
        let selection = editor.read(cx).sel.range();
        let (rev, page, stamp) = (data.rev, slice.start.byte, slice.stamp);
        let body = data.text.clone();
        let flags = self.find_controls.options;
        self.clear_find(cx);
        let token = self.find_work.token.clone();
        cx.spawn_in(w, async move |this, cx| {
            let abort = token.clone();
            let requested = (!all).then(|| selection.clone());
            let result = cx
                .background_executor()
                .spawn(async move {
                    Query::new(&query, flags)?.replace(&body, &value, requested, &abort)
                })
                .await;
            if index::cancelled(&token) {
                return;
            }
            let _ = this.update_in(cx, |s, w, cx| {
                let n = doc.read(cx);
                if !s.find_open
                    || s.doc() != Some(doc.clone())
                    || n.busy()
                    || n.composing.is_some()
                    || n.data.as_ref().is_none_or(|b| b.rev != rev)
                    || n.slice
                        .as_ref()
                        .is_none_or(|sl| sl.start.byte != page || sl.stamp != stamp)
                    || editor.read(cx).sel.range() != selection
                    || s.view() == View::Preview
                    || s.book.read(cx).deleting.is_some()
                {
                    return;
                }
                match result {
                    Ok(Some(edit)) => {
                        let count = edit.count;
                        editor.update(cx, |e, cx| {
                            e.edit(edit.range, &edit.text, Sel::point(edit.caret), false, w, cx)
                        });
                        if all {
                            s.success(tf("已替换 {0} 处", &[&count]), cx);
                        }
                        s.preview_find(w, cx);
                    }
                    Ok(None) => s.find(false, w, cx),
                    Err(e) => s.find_status = Status::Invalid(e),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
