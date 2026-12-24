use super::*;
use unicode_segmentation::UnicodeSegmentation;

impl Editor {
    pub(super) fn byte_at(&self, pt: Point<Pixels>) -> Option<usize> {
        let map = self.map.borrow();
        let (_, item) = map.iter().min_by(|(_, a), (_, b)| {
            let distance = |r: &layout::Painted| {
                (r.bounds.top() - pt.y)
                    .max(pt.y - r.bounds.bottom())
                    .max(px(0.))
            };
            f32::from(distance(a)).total_cmp(&f32::from(distance(b)))
        })?;
        if pt.y > item.bounds.bottom() {
            return Some(item.layout.source.end);
        }
        if pt.y < item.bounds.top() {
            return Some(item.layout.source.start);
        }
        Some(item.layout.hit(pt - item.bounds.origin))
    }
    pub(super) fn scroll_edge(&mut self, event: &ScrollEvent, w: &mut Window, cx: &mut Cx) {
        self.close_languages(true, w, cx);
        let delta = event.delta.pixel_delta(px(20.)).y;
        if delta.abs() < px(1.) || self.dragging || self.list.is_scrollbar_dragging() {
            return;
        }
        let Some(slice) = &self.doc.read(cx).slice else {
            return;
        };
        if !slice.partial() {
            return;
        }
        let forward = delta < px(0.);
        let viewport = self.list.viewport_bounds();
        // Check the last painted frame as well as the new list offset. This
        // ensures the reader sees the final row before the next wheel event
        // crosses a page, including when that row has an image below it.
        let at_edge = if forward {
            let Some(last) = self.list.item_count().checked_sub(1) else {
                return;
            };
            self.map
                .borrow()
                .get(&last)
                .is_some_and(|row| row.bounds.bottom() <= viewport.bottom() + px(1.))
                && self
                    .list
                    .bounds_for_item(last)
                    .is_some_and(|b| b.bottom() <= viewport.bottom() + px(1.))
        } else {
            let top = self.list.logical_scroll_top();
            top.item_ix == 0
                && top.offset_in_item <= px(0.)
                && self
                    .map
                    .borrow()
                    .get(&0)
                    .is_some_and(|row| row.bounds.top() >= viewport.top() - px(1.))
        };
        if at_edge && self.turn_page(forward, false, cx) {
            cx.stop_propagation();
        }
    }
    pub(super) fn mouse_down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Cx) {
        if self.view == View::Live && self.editable(cx) && self.doc.read(cx).composing.is_none() {
            let task = self.map.borrow().values().find_map(|item| {
                let (rect, pos) = item.layout.task?;
                rect.contains(&(e.position - item.bounds.origin))
                    .then_some(pos)
            });
            if let Some(pos) = task
                && let Some(b) = self.doc.read(cx).data.as_ref()
                && b.outline.at(pos).task_at(&b.text) == Some(pos)
                && let Some(state @ (b'x' | b'X' | b' ')) = b.text.as_bytes().get(pos)
            {
                let value = if *state == b' ' { "x" } else { " " };
                // A checkbox edits one byte. Keep both the selection and the
                // reader's current scroll offset, even if the caret is offscreen.
                self.dragging = false;
                self.focus.focus(w, cx);
                self.apply_change(pos..pos + 1, value, self.sel, false, cx);
                w.notify_text_input_changed(&self.focus);
                w.prevent_default();
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }
        self.focus.focus(w, cx);
        w.request_virtual_keyboard();
        let Some(b) = &self.doc.read(cx).data else {
            return;
        };
        let last = b.outline.rows.len() - 1;
        if e.click_count == 1
            && !e.modifiers.modified()
            && !e.modifiers.shift
            && self.editable(cx)
            && self.doc.read(cx).composing.is_none()
            && !self
                .doc
                .read(cx)
                .slice
                .as_ref()
                .is_some_and(|s| s.has_next())
            && self.list.viewport_bounds().contains(&e.position)
            && self.map.borrow().contains_key(&last)
            && self
                .list
                .bounds_for_item(last)
                .is_some_and(|bounds| e.position.y > bounds.bottom())
        {
            self.dragging = false;
            self.focus_tail(w, cx);
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        let Some(idx) = self.byte_at(e.position) else {
            return;
        };
        let at = b.text.floor_char_boundary(idx);
        let row = b.outline.at(at);
        let mut link = None;
        if let Some(item) = self.map.borrow().get(&b.outline.index(at)) {
            let local = e.position - item.bounds.origin;
            link = item.layout.link(local);
        }
        if let Some(link) = link
            && (self.view == View::Preview || e.modifiers.platform || e.modifiers.control)
        {
            cx.emit(Action::Link(link));
            return;
        }
        self.dragging = true;
        let sel = if e.click_count >= 3 {
            Sel {
                anchor: row.range.start,
                head: row.range.end,
            }
        } else if e.click_count == 2
            && self.view != View::Preview
            && let Some(key) = row.callout_key(&b.text)
            && (key.start.saturating_sub(2)..=key.end).contains(&at)
        {
            Sel {
                anchor: key.start,
                head: key.end,
            }
        } else if e.click_count == 2 {
            b.text
                .split_word_bound_indices()
                .find(|(start, word)| *start <= at && *start + word.len() > at)
                .map_or(Sel::point(at), |(start, word)| Sel {
                    anchor: start,
                    head: start + word.len(),
                })
        } else if e.modifiers.shift {
            Sel {
                head: at,
                ..self.sel
            }
        } else {
            Sel::point(at)
        };
        self.select(sel, false, w, cx);
    }
    pub(super) fn mouse_move(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Cx) {
        if !self.dragging || e.pressed_button != Some(MouseButton::Left) {
            return;
        }
        if let Some(i) = self.byte_at(e.position) {
            let viewport = self.list.viewport_bounds();
            if e.position.y < viewport.top() {
                self.list.scroll_by(px(-18.));
            }
            if e.position.y > viewport.bottom() {
                self.list.scroll_by(px(18.));
            }
            self.select(
                Sel {
                    head: i,
                    ..self.sel
                },
                false,
                w,
                cx,
            );
        }
    }
}
