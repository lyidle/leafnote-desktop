mod callouts;
pub(super) mod caret;
mod embeds;
mod input;
mod languages;
mod layout;
mod plan;
mod pointer;
mod render;
mod scroll;

use super::{
    images::{EMBED_HEIGHT, Images, Picture, Request},
    session::{Change, Note, Session},
    style::*,
};
use crate::{
    domain::{
        appearance::{Ink, Profile, View},
        shortcuts::Cmd,
    },
    i18n::tr,
    markdown::{
        buffer::{self, Buffer, Sel},
        media,
        model::Kind,
    },
};
use gpui_kit::*;
use plan::Theme;
use std::{ops::Range, rc::Rc};

type Cx<'a> = Context<'a, Editor>;
#[derive(Clone, Debug)]
pub enum Action {
    Gallery(u64),
    Message(String),
    Failure(String),
    Link(String),
    Command(Cmd),
}
pub struct Editor {
    pub doc: Entity<Note>,
    session: Entity<Session>,
    sticky: bool,
    images: Entity<Images>,
    pub view: View,
    pub focus: FocusHandle,
    pub sel: Sel,
    pending_selection: Option<Sel>,
    hits: Rc<[Range<usize>]>,
    markers: Rc<[f32]>,
    marked: Option<Range<usize>>,
    language_menu: Option<languages::Menu>,
    list: scroll::DocumentList,
    map: layout::Map,
    picture_heights: std::collections::BTreeMap<u64, Pixels>,
    dragging: bool,
    goal_x: Option<Pixels>,
    land_at_end: bool,
    style: Option<(crate::domain::appearance::Typography, View)>,
}
impl EventEmitter<Action> for Editor {}
impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Editor {
    #[cfg(test)]
    pub(in crate::ui) fn scroll_status(&self) -> (usize, bool, bool) {
        (
            self.list.logical_scroll_top().item_ix,
            self.list.is_scrollbar_dragging(),
            self.list.max_offset_for_scrollbar().y > px(0.),
        )
    }
    pub fn new(
        doc: Entity<Note>,
        session: Entity<Session>,
        images: Entity<Images>,
        sticky: bool,
        view: View,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let focus = cx.focus_handle();
        let n = doc
            .read(cx)
            .data
            .as_ref()
            .map_or(0, |b| b.outline.rows.len());
        let mut resume = session
            .read(cx)
            .config
            .places
            .iter()
            .find(|p| p.path == doc.read(cx).path && doc.read(cx).slice.is_none())
            .cloned();
        cx.subscribe_in(&doc, w, move |s, doc, event: &Change, w, cx| {
            if matches!(event, Change::Loaded)
                || matches!(event, Change::Edited(id, ..) if *id != cx.entity_id())
            {
                s.close_languages(false, w, cx);
            }
            if matches!(event, Change::Edited(..))
                || (matches!(event, Change::Loaded) && s.pending_selection.is_none())
            {
                s.clear_matches(cx);
            }
            let data = doc.read(cx).data.as_ref();
            match event {
                Change::Loaded => {
                    let resume = resume.take();
                    s.sel = Sel::default();
                    s.marked = None;
                    s.map.borrow_mut().clear();
                    s.picture_heights.clear();
                    s.list.reset_rows(data.map_or(0, |b| b.outline.rows.len()));
                    s.goal_x = None;
                    if let Some(slice) = &doc.read(cx).slice
                        && let Some(sel) = data.and_then(|b| s.list.loaded(slice, b))
                    {
                        s.sel = sel;
                        s.pending_selection = None;
                    } else if std::mem::take(&mut s.land_at_end) {
                        s.sel = Sel::point(data.map_or(0, |b| b.text.len()));
                        s.list.scroll_to_end();
                    } else if let Some(start) = s.pending_selection.take() {
                        s.select(start, true, w, cx);
                    } else if let (Some(place), Some(slice), Some(buf)) =
                        (resume, &doc.read(cx).slice, data)
                        && place.size == slice.stamp.len
                        && place.modified_ms == slice.stamp.modified_ms()
                    {
                        let top = slice.editor_at(&buf.text, place.top);
                        s.sel = Sel::point(slice.editor_at(&buf.text, place.caret));
                        s.list.scroll_to(ListOffset {
                            item_ix: buf.outline.index(top),
                            offset_in_item: px(0.),
                        });
                    }
                }
                Change::State if doc.read(cx).error.is_some() => {
                    s.list.cancel_seek();
                    s.land_at_end = false;
                }
                Change::Edited(who, range, len) => {
                    s.picture_heights.retain(|at, _| *at < range.start as u64);
                    if *who != cx.entity_id() {
                        s.sel.shift(range.clone(), *len);
                        if let Some(data) = data {
                            s.sel.clamp(&data.text);
                        }
                        s.remeasure(range.start, cx);
                    }
                    w.notify_text_input_changed(&s.focus);
                }
                _ => {}
            }
            cx.notify();
        })
        .detach();
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        cx.observe(&session, |_, _, cx| cx.notify()).detach();
        cx.observe_window_activation(w, |s, w, cx| {
            if s.focus.is_focused(w) {
                cx.notify();
            }
        })
        .detach();
        cx.on_focus(&focus, w, |_, _, cx| cx.notify()).detach();
        cx.on_blur(&focus, w, |s, w, cx| {
            s.dragging = false;
            s.dismiss_suggestions();
            s.finish_ime(w, cx);
            cx.notify();
        })
        .detach();
        Self {
            doc,
            session,
            images,
            sticky,
            view,
            focus,
            sel: Sel::default(),
            pending_selection: None,
            hits: Default::default(),
            markers: Default::default(),
            marked: None,
            language_menu: None,
            list: scroll::DocumentList::new(n),
            map: Default::default(),
            picture_heights: Default::default(),
            dragging: false,
            goal_x: None,
            land_at_end: false,
            style: None,
        }
    }
    pub fn turn_page(&mut self, forward: bool, explicit: bool, cx: &mut Cx) -> bool {
        use super::Direction;
        let n = self.doc.read(cx);
        if n.busy()
            || n.composing.is_some()
            || n.slice.as_ref().is_none_or(|s| {
                if forward {
                    !s.has_next()
                } else {
                    n.trail.is_empty()
                }
            })
        {
            return false;
        }
        if n.dirty && (!explicit || !n.can_auto_save(cx)) {
            if explicit {
                cx.emit(Action::Message(tr("请先保存本段，再切换长文段落").into()));
            }
            return false;
        }
        self.land_at_end = !forward;
        self.doc.update(cx, |n, cx| {
            n.load(
                if forward {
                    Direction::Next
                } else {
                    Direction::Previous
                },
                cx,
            )
        });
        true
    }
    pub(super) fn reading_offsets(&self, cx: &App) -> Option<(u64, u64)> {
        let note = self.doc.read(cx);
        let data = note.data.as_ref()?;
        let slice = note.slice.as_ref()?;
        let top = data
            .outline
            .rows
            .get(self.list.logical_scroll_top().item_ix)
            .map_or(0, |row| row.range.start);
        Some((
            slice.raw_at(&data.text, self.sel.head),
            slice.raw_at(&data.text, top),
        ))
    }
    pub fn select_after_load(&mut self, sel: Sel) {
        self.pending_selection = Some(sel);
    }
    pub fn restore(&mut self, sel: Sel, w: &mut Window, cx: &mut Cx) {
        if self.doc.read(cx).data.is_some() {
            self.select(sel, true, w, cx);
        } else {
            self.pending_selection = Some(sel);
        }
    }
    pub fn set_view(&mut self, view: View, w: &mut Window, cx: &mut Cx) {
        self.close_languages(false, w, cx);
        self.finish_ime(w, cx);
        self.view = view;
        self.focus.focus(w, cx);
        cx.notify();
    }
    fn editable(&self, cx: &Cx) -> bool {
        let doc = self.doc.read(cx);
        self.view != View::Preview
            && !self
                .session
                .read(cx)
                .deleting
                .as_ref()
                .is_some_and(|(paths, _)| paths.iter().any(|p| doc.path.starts_with(p)))
            && !doc.loading
            && doc.data.is_some()
            && doc.composing.is_none_or(|id| id == cx.entity_id())
    }
    fn remeasure(&self, byte: usize, cx: &App) {
        if let Some(data) = &self.doc.read(cx).data {
            let before = self.list.item_count();
            let after = data.outline.rows.len();
            let at = data.outline.index(byte).min(before);
            if before > after {
                let k = at.min(after);
                self.list.splice(k..k + before - after, 0);
            } else if before < after {
                self.list.splice(at..at, after - before);
                self.list.added_rows();
            }
            self.list
                .remeasure_items(at.saturating_sub(1)..(at + 2).min(after));
        }
    }
    fn reveal(&self, cx: &App) {
        if let Some(data) = &self.doc.read(cx).data {
            let index = data.outline.index(self.sel.head);
            let viewport = self.list.viewport_bounds();
            if let Some(hit) = self.map.borrow().get(&index) {
                let (pt, h) = hit.layout.cursor(self.sel.head);
                let y = pt.y + hit.bounds.top();
                if y >= viewport.top() && y + h <= viewport.bottom() {
                    return;
                }
                if hit.bounds.size.height > viewport.size.height {
                    let offset = (pt.y - viewport.size.height / 2.).max(px(0.));
                    self.list.scroll_to(ListOffset {
                        item_ix: index,
                        offset_in_item: offset,
                    });
                    return;
                }
            }
            if self
                .map
                .borrow()
                .keys()
                .next_back()
                .is_none_or(|end| index > *end + 1)
            {
                self.list.scroll_to(ListOffset {
                    item_ix: index.saturating_sub(1),
                    offset_in_item: px(0.),
                });
            } else {
                self.list.scroll_to_reveal_item(index);
            }
        }
    }
    fn select(&mut self, mut sel: Sel, reveal: bool, w: &mut Window, cx: &mut Cx) {
        self.close_languages(false, w, cx);
        let Some(data) = self.doc.read(cx).data.as_ref() else {
            return;
        };
        sel.clamp(&data.text);
        self.sel = sel;
        self.goal_x = None;
        if reveal {
            self.reveal(cx);
        }
        w.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
    // Reuse the final blank paragraph. A single insertion goes through
    // the normal undo, shared-document and IME notification path.
    fn focus_tail(&mut self, w: &mut Window, cx: &mut Cx) {
        let doc = self.doc.read(cx);
        let Some(data) = doc.data.as_ref() else {
            return;
        };
        let end = data.text.len();
        if end == 0 || data.text.ends_with('\n') {
            self.select(Sel::point(end), true, w, cx);
        } else {
            self.edit(end..end, "\n", Sel::point(end + 1), false, w, cx);
        }
    }
    pub(super) fn edit(
        &mut self,
        range: Range<usize>,
        text: &str,
        sel: Sel,
        typing: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.editable(cx) {
            return;
        }
        self.apply_change(range, text, sel, typing, cx);
        self.select(sel, true, w, cx);
        w.notify_text_input_changed(&self.focus);
    }
    fn apply_change(
        &mut self,
        range: Range<usize>,
        text: &str,
        sel: Sel,
        typing: bool,
        cx: &mut Cx,
    ) {
        let id = cx.entity_id();
        let n = range.start;
        self.doc.update(cx, |s, cx| {
            let Some(b) = s.data.as_mut() else { return };
            if b.text.get(range.clone()).is_none() {
                return;
            }
            let rev = b.rev;
            b.edit(range.clone(), text, self.sel, sel, typing);
            if rev != b.rev {
                s.changed(id, self.sticky, range, text.len(), cx);
            }
        });
        self.remeasure(n, cx);
    }
    pub fn insert(&mut self, s: &str, w: &mut Window, cx: &mut Cx) {
        let r = self.sel.range();
        let at = r.start + s.len();
        self.edit(r, s, Sel::point(at), false, w, cx);
    }
    pub fn command(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Cx) {
        let Some(data) = &self.doc.read(cx).data else {
            return;
        };
        let r = self.sel.range();
        match cmd {
            Cmd::Copy | Cmd::Cut => {
                let selected = if r.is_empty() {
                    let row = data.outline.at(r.start);
                    row.range.clone()
                } else {
                    r
                };
                cx.write_to_clipboard(ClipboardItem::new_string(
                    data.text[selected.clone()].into(),
                ));
                if cmd == Cmd::Cut && self.editable(cx) {
                    self.edit(
                        selected.clone(),
                        "",
                        Sel::point(selected.start),
                        false,
                        w,
                        cx,
                    );
                }
            }
            Cmd::SoftBreak if self.editable(cx) => {
                let (range, text, next) = data.newline(self.sel, true);
                self.edit(range, &text, next, false, w, cx);
            }
            Cmd::Indent | Cmd::Outdent if self.editable(cx) => {
                let list = matches!(data.outline.at(r.start).kind, Kind::List | Kind::Task(_));
                let outdent = cmd == Cmd::Outdent;
                if outdent || !r.is_empty() || list {
                    let (span, value, next) =
                        crate::markdown::typing::indent(&data.text, self.sel, outdent, list);
                    if data.text[span.clone()] != value {
                        self.edit(span, &value, next, false, w, cx);
                    }
                } else {
                    self.insert("    ", w, cx);
                }
            }
            Cmd::Paste if self.editable(cx) => self.paste(w, cx),
            Cmd::SelectAll => self.select(data.select_all(self.sel), false, w, cx),
            Cmd::Undo | Cmd::Redo if self.editable(cx) && self.marked.is_none() => {
                let id = cx.entity_id();
                let restored = self.doc.update(cx, |s, cx| {
                    let b = s.data.as_mut()?;
                    let old = b.text.len();
                    let sel = b.undo(cmd == Cmd::Redo)?;
                    let len = b.text.len();
                    s.changed(id, self.sticky, 0..old, len, cx);
                    Some(sel)
                });
                if let Some(sel) = restored {
                    self.remeasure(sel.head, cx);
                    self.select(sel, true, w, cx);
                    w.notify_text_input_changed(&self.focus);
                }
            }
            _ if let Some(prefix) = cmd.block_prefix() => {
                if self.editable(cx) {
                    let (range, text, next) =
                        crate::markdown::typing::block(&data.text, self.sel, prefix);
                    self.edit(range, &text, next, false, w, cx);
                }
            }
            _ if let Some((left, placeholder, right)) = cmd.wrapping() => {
                if !self.editable(cx) {
                    return;
                }
                let text = &data.text[r.clone()];
                if !r.is_empty()
                    && data.text[..r.start].ends_with(left)
                    && data.text[r.end..].starts_with(right)
                {
                    let beginning = r.start - left.len();
                    let selected = Sel {
                        anchor: beginning,
                        head: beginning + text.len(),
                    };
                    let unwrapped = text.to_owned();
                    self.edit(
                        beginning..r.end + right.len(),
                        &unwrapped,
                        selected,
                        false,
                        w,
                        cx,
                    );
                } else {
                    let value = if text.is_empty() { placeholder } else { text };
                    let output = format!("{left}{value}{right}");
                    let start = r.start + left.len();
                    let len = value.len();
                    self.edit(
                        r,
                        &output,
                        Sel {
                            anchor: start,
                            head: start + len,
                        },
                        false,
                        w,
                        cx,
                    );
                }
            }
            _ => {}
        }
    }
    fn paste(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        for entry in item.entries() {
            if let ClipboardEntry::Image(image) = entry {
                let ext = match image.format {
                    ImageFormat::Png => "png",
                    ImageFormat::Jpeg => "jpg",
                    ImageFormat::Gif => "gif",
                    ImageFormat::Webp => "webp",
                    ImageFormat::Bmp => "bmp",
                    ImageFormat::Svg => "svg",
                    _ => continue,
                };
                match media::persist_image(&self.doc.read(cx).path, &image.bytes, ext) {
                    Ok(s) => self.insert(&s, w, cx),
                    Err(e) => cx.emit(Action::Failure(crate::i18n::user_error(&e))),
                }
                return;
            }
        }
        if let Some(s) = item.text() {
            self.paste_text(&s, w, cx);
        }
    }

    pub(in crate::ui) fn paste_text(&mut self, s: &str, w: &mut Window, cx: &mut Cx) {
        let text = s.replace("\r\n", "\n").replace('\r', "\n");
        if self.view == View::Live
            && self.marked.is_none()
            && let Some(b) = &self.doc.read(cx).data
            && let Some((block, cursor)) = b.code_paste(self.sel, &text)
        {
            self.edit(self.sel.range(), &block, cursor, false, w, cx);
        } else {
            self.insert(&text, w, cx);
        }
    }
    pub(super) fn clear_matches(&mut self, cx: &mut Cx) {
        if !self.hits.is_empty() || !self.markers.is_empty() {
            self.hits = Default::default();
            self.markers = Default::default();
            cx.notify();
        }
    }
    pub(super) fn mark_matches(&mut self, hits: Vec<Range<usize>>, markers: Vec<f32>, cx: &mut Cx) {
        self.hits = hits.into();
        self.markers = markers.into();
        cx.notify();
    }
    #[cfg(test)]
    pub(in crate::ui) fn match_count(&self) -> usize {
        self.hits.len()
    }
}
