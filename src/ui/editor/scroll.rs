//! A single draggable track spans the file. GPUI measures visible rows and
//! supplies their pixel offsets. Unloaded pages use a byte-based estimate.
use super::*;
use crate::{storage::file::Slice, ui::Direction};
use gpui_kit::component::scroll::ScrollbarHandle;
use std::{cell::Cell, ops::Deref};

#[derive(Default, Copy, Clone)]
struct Span {
    start: u64,
    end: u64,
    total: u64,
}
impl Span {
    fn partial(self) -> bool {
        self.start != 0 || self.end < self.total
    }
    fn width(self) -> f64 {
        self.end.saturating_sub(self.start).max(1) as f64
    }
    fn byte(self, ratio: f64) -> u64 {
        if ratio >= 1. {
            return u64::MAX;
        }
        (ratio * self.total as f64) as u64
    }
    fn contains(self, ratio: f64) -> bool {
        let at = self.byte(ratio).min(self.total.saturating_sub(1));
        self.start <= at && (at < self.end || self.end == self.total)
    }
    fn local(self, ratio: f64) -> f64 {
        ((ratio * self.total as f64 - self.start as f64) / self.width()).clamp(0., 1.)
    }
}
impl From<&Slice> for Span {
    fn from(s: &Slice) -> Self {
        Self {
            start: s.start.byte,
            end: s.next.byte,
            total: s.stamp.len,
        }
    }
}

#[derive(Default)]
struct State {
    span: Cell<Span>,
    hinted_width: Cell<Pixels>,
    height_hint: Cell<Pixels>,
    needs_hints: Cell<bool>,
    drag_range: Cell<Option<f32>>,
    drag_position: Cell<Option<f64>>,
    // At most one background read and one replaceable destination. New
    // pointer events never form a queue of intermediate file reads.
    pending: Cell<Option<f64>>,
    loading: Cell<Option<f64>>,
}

#[derive(Clone)]
pub(super) struct DocumentList {
    pub(super) rows: ListState,
    state: Rc<State>,
}
impl Deref for DocumentList {
    type Target = ListState;
    fn deref(&self) -> &ListState {
        &self.rows
    }
}

impl DocumentList {
    pub(super) fn new(n: usize) -> Self {
        Self {
            rows: ListState::new(n, ListAlignment::Top, px(80.)),
            state: Default::default(),
        }
    }
    pub(super) fn reset_rows(&self, n: usize) {
        self.rows
            .reset_with_uniform_height(n, self.state.height_hint.get().max(px(1.)));
        if self.state.drag_range.get().is_some() {
            self.rows.scrollbar_drag_started();
        }
    }
    pub(super) fn added_rows(&self) {
        self.state.needs_hints.set(true);
    }
    pub(super) fn prepare(&self, slice: Option<&Slice>, estimate: f32) {
        self.state
            .span
            .set(slice.map(Span::from).unwrap_or_default());
        let old = self.state.height_hint.replace(px(estimate));
        if old != px(estimate) && self.rows.item_count() > 0 {
            let at = self.rows.logical_scroll_top();
            self.reset_rows(self.rows.item_count());
            self.rows.scroll_to(at);
        }
    }
    // GPUI invalidates all its size hints when a list changes width. Restore
    // estimates after layout, preserving measured heights for visible items.
    pub(super) fn supply_hints(&self, w: &Window) {
        let width = self.rows.viewport_bounds().size.width;
        let added = self.state.needs_hints.take();
        if (self.state.hinted_width.replace(width) != width || added)
            && self.rows.item_count() > 0
            && (self.rows.bounds_for_item(0).is_none()
                || self
                    .rows
                    .bounds_for_item(self.rows.item_count() - 1)
                    .is_none())
        {
            let _ = self
                .rows
                .clone()
                .with_uniform_item_height(self.state.height_hint.get());
            w.request_animation_frame();
        }
    }
    fn page_range(&self) -> f32 {
        self.rows.max_offset_for_scrollbar().y.into()
    }
    fn range(&self) -> f32 {
        if let Some(frozen) = self.state.drag_range.get() {
            return frozen;
        }
        let span = self.state.span.get();
        let page = self.page_range();
        if !span.partial() {
            return page;
        }
        let view = f32::from(self.viewport_bounds().size.height);
        let height = f64::from(page + view) * span.total as f64 / span.width();
        (height as f32 - view).clamp(view.max(1.), 32_000_000.)
    }
    fn ratio(&self) -> f64 {
        let state = &self.state;
        if let Some(r) = state
            .drag_position
            .get()
            .or(state.pending.get())
            .or(state.loading.get())
        {
            return r;
        }
        let span = state.span.get();
        let page = self.page_range();
        let y = f32::from(-self.rows.scroll_px_offset_for_scrollbar().y);
        let local = if page > 0. {
            f64::from((y / page).clamp(0., 1.))
        } else if span.start > 0 && span.end >= span.total {
            1.
        } else {
            0.
        };
        ((span.start as f64 + local * span.width()) / span.total.max(1) as f64).clamp(0., 1.)
    }
    pub(super) fn dragging_percent(&self) -> Option<usize> {
        if !self.state.span.get().partial() {
            return None;
        }
        self.state
            .drag_position
            .get()
            .map(|r| (r * 100.).round() as usize)
    }
    fn scroll_page(&self, local: f64) {
        if local >= 1. {
            self.rows.scroll_to_end();
        } else {
            self.rows
                .set_offset_from_scrollbar(point(px(0.), px(-self.page_range() * local as f32)));
        }
    }
    pub(super) fn cancel_seek(&self) {
        self.state.loading.set(None);
        self.state.pending.set(None);
    }
    pub(super) fn loaded(&self, slice: &Slice, data: &Buffer) -> Option<Sel> {
        let state = &self.state;
        let span = Span::from(slice);
        state.span.set(span);
        let requested = state.loading.take()?;
        let ratio = match state.pending.get() {
            Some(r) if span.contains(r) => {
                state.pending.set(None);
                r
            }
            _ => requested,
        };
        let byte = span.byte(ratio);
        let offset = slice.editor_at(&data.text, byte);
        if ratio >= 1. {
            self.rows.scroll_to_end();
        } else {
            self.rows.scroll_to(ListOffset {
                item_ix: data.outline.index(offset),
                offset_in_item: px(0.),
            });
        }
        Some(Sel::point(offset))
    }
}
impl ScrollbarHandle for DocumentList {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.rows.viewport_bounds()
    }
    fn content_size(&self) -> Size<Pixels> {
        let mut size = self.viewport_bounds().size;
        size.height += px(self.range());
        size
    }
    fn offset(&self) -> Point<Pixels> {
        if !self.state.span.get().partial() && self.state.drag_position.get().is_none() {
            return self.rows.scroll_px_offset_for_scrollbar();
        }
        point(px(0.), px(-self.range() * self.ratio() as f32))
    }
    fn set_offset(&self, value: Point<Pixels>) {
        let state = &self.state;
        let span = state.span.get();
        let range = self.range();
        if range <= 0. {
            return;
        }
        let y = f32::from(-value.y);
        let r = if y >= range - 0.5 {
            1.
        } else {
            f64::from((y / range).clamp(0., 1.))
        };
        if state.drag_range.get().is_some() {
            state.drag_position.set(Some(r));
        }
        if !span.partial() {
            self.scroll_page(r);
        } else if span.contains(r) && state.loading.get().is_none() {
            state.pending.set(None);
            self.scroll_page(span.local(r));
        } else {
            state.pending.set(Some(r));
        }
    }
    fn start_drag(&self) {
        self.state.drag_range.set(Some(self.range()));
        self.rows.scrollbar_drag_started();
    }
    fn end_drag(&self) {
        self.state.drag_range.set(None);
        self.state.drag_position.set(None);
        self.rows.scrollbar_drag_ended();
    }
}

impl Editor {
    pub(in crate::ui) fn reading_percent(&self) -> usize {
        (self.list.ratio() * 100.).round() as usize
    }

    pub(super) fn follow_bar(&self, w: &Window, cx: &mut Cx) {
        let state = &self.list.state;
        let Some(r) = state.pending.get() else {
            return;
        };
        let note = self.doc.read(cx);
        if state.loading.get().is_some() {
            if let Some(slice) = &note.slice {
                note.retarget_seek(Span::from(slice).byte(r));
            }
            return;
        }
        if note.busy() {
            return;
        }
        // Dispatch after drawing. A drag can submit a newer destination on
        // every frame, even while the pointer is held down outside the track.
        cx.defer_in(w, |s, _, cx| {
            let state = &s.list.state;
            let n = s.doc.read(cx);
            if n.busy() || state.loading.get().is_some() {
                return;
            }
            let Some(r) = state.pending.take() else {
                return;
            };
            let Some(slice) = &n.slice else {
                return;
            };
            let span = Span::from(slice);
            if span.contains(r) {
                s.list.scroll_page(span.local(r));
                cx.notify();
                return;
            }
            if n.composing.is_some()
                || (n.dirty && (!s.session.read(cx).config.auto_save || n.error.is_some()))
            {
                cx.emit(Action::Message(
                    if n.composing.is_some() {
                        tr("请先完成输入法组词，再跨段定位")
                    } else {
                        tr("请先保存本段，再跨段定位")
                    }
                    .into(),
                ));
                cx.notify();
                return;
            }
            state.loading.set(Some(r));
            s.land_at_end = false;
            s.doc
                .update(cx, |n, cx| n.load(Direction::Seek(span.byte(r)), cx));
        });
    }
}
