use super::*;

impl Editor {
    pub(super) fn finish_ime(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.marked.take().is_none() {
            return;
        }
        let id = cx.entity_id();
        self.doc.update(cx, |s, cx| {
            if s.composing == Some(id) {
                s.composing = None;
                s.schedule(cx);
            }
        });
        w.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn composition(
        &mut self,
        r16: Option<Range<usize>>,
        value: &str,
        new_selection: Option<Range<usize>>,
        mark: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.editable(cx) {
            return;
        }
        let b = self.doc.read(cx).data.as_ref().unwrap();
        let old_rev = b.rev;
        let r = r16
            .map(|r| buffer::utf16_range(&b.text, r))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.sel.range());
        if !mark
            && self.marked.is_none()
            && r == self.sel.range()
            && self.session.read(cx).config.smart_pairs
            && let Some((range, text, next)) =
                crate::markdown::typing::paired(&b.text, self.sel, value)
        {
            if text.is_empty() {
                self.select(next, true, w, cx);
            } else {
                self.edit(range, &text, next, false, w, cx);
            }
            return;
        }
        let merge = self.marked.as_ref() == Some(&r);
        let at = r.start;
        let id = cx.entity_id();
        let new_sel = if let Some(sel) = new_selection {
            let bytes = buffer::utf16_range(value, sel);
            Sel {
                anchor: at + bytes.start,
                head: at + bytes.end,
            }
        } else {
            Sel::point(at + value.len())
        };
        let composing = mark && !value.is_empty();
        self.marked = composing.then_some(at..at + value.len());
        self.doc
            .update(cx, |s, _| s.composing = composing.then_some(id));
        self.edit(r, value, new_sel, !mark && !merge, w, cx);
        if !mark && !value.contains('\n') {
            self.suggest_language(w, cx);
        }
        if merge {
            self.doc.update(cx, |s, cx| {
                if let Some(b) = s.data.as_mut()
                    && b.rev != old_rev
                {
                    b.merge_preedit();
                }
                if !composing {
                    s.schedule(cx);
                }
            });
        }
    }
    pub(super) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Cx) {
        let k = &e.keystroke;
        let m = k.modifiers;
        if self.marked.is_some() || k.is_modifier_key() {
            return;
        }
        let Some(b) = self.doc.read(cx).data.as_ref() else {
            return;
        };
        let edit = self.editable(cx);
        let sel = self.sel;
        let r = sel.range();
        let word = if cfg!(target_os = "macos") {
            m.alt
        } else {
            m.control
        };
        let jump = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let go = |i| {
            if m.shift {
                Sel { head: i, ..sel }
            } else {
                Sel::point(i)
            }
        };
        if !m.modified() && r.is_empty() {
            let next =
                sel.head == b.text.len() && matches!(k.key.as_str(), "down" | "right" | "pagedown");
            let prev = sel.head == 0 && matches!(k.key.as_str(), "up" | "left" | "pageup");
            if (next || prev) && self.turn_page(next, true, cx) {
                w.prevent_default();
                cx.stop_propagation();
                return;
            }
        }
        let Some(b) = self.doc.read(cx).data.as_ref() else {
            return;
        };
        let row = b.outline.at(sel.head);
        match k.key.as_str() {
            "enter" if edit => {
                let (range, s, sel) = b.newline(sel, false);
                self.edit(range, &s, sel, false, w, cx);
            }
            "backspace" | "delete" if edit => {
                let del = k.key == "delete";
                let target = if !r.is_empty() {
                    r
                } else if !del
                    && !word
                    && self.session.read(cx).config.smart_pairs
                    && let Some(range) = crate::markdown::typing::adjacent_pair(&b.text, sel.head)
                {
                    range
                } else if !del
                    && self.view == View::Live
                    && sel.head == row.content
                    && row.content > row.range.start
                {
                    row.range.start..row.content
                } else {
                    let i = b.boundary(sel.head, del, word);
                    i.min(sel.head)..i.max(sel.head)
                };
                if !target.is_empty() {
                    let c = Sel::point(target.start);
                    self.edit(target, "", c, false, w, cx);
                    self.suggest_language(w, cx);
                }
            }
            "left" | "right" => {
                let right = k.key == "right";
                let pos = if !m.shift && !r.is_empty() {
                    if right { r.end } else { r.start }
                } else if cfg!(target_os = "macos") && m.platform {
                    if right {
                        row.range.end
                    } else {
                        row.range.start
                    }
                } else {
                    b.boundary(sel.head, right, word)
                };
                self.select(go(pos), true, w, cx);
            }
            "home" | "end" => {
                let end = k.key == "end";
                let pos = if jump {
                    if end { b.text.len() } else { 0 }
                } else if end {
                    row.range.end
                } else if self.view != View::Edit && sel.head != row.content {
                    row.content
                } else {
                    row.range.start
                };
                self.select(go(pos), true, w, cx);
            }
            "up" | "down" | "pageup" | "pagedown" => {
                let down = k.key.ends_with("down");
                let step = if k.key.starts_with("page") {
                    self.list.viewport_bounds().size.height * 0.9
                } else {
                    px(0.)
                };
                let (pos, goal) = if cfg!(target_os = "macos") && m.platform {
                    (if down { b.text.len() } else { 0 }, None)
                } else {
                    self.vertical(down, step, b)
                };
                // A folded closing delimiter is not a paragraph. In live
                // view step over it only after the last wrapped visual line.
                let index = b.outline.index(pos);
                if k.key == "down"
                    && !m.modified()
                    && !m.shift
                    && r.is_empty()
                    && self.view == View::Live
                    && edit
                    && row.code()
                    && b.outline.rows[index].kind == Kind::CloseFence
                {
                    if let Some(after) = b.outline.rows.get(index + 1) {
                        self.select(Sel::point(after.range.start), true, w, cx);
                    } else if !self
                        .doc
                        .read(cx)
                        .slice
                        .as_ref()
                        .is_some_and(|s| s.has_next())
                    {
                        self.focus_tail(w, cx);
                    } else {
                        self.select(Sel::point(pos), true, w, cx);
                    }
                } else {
                    self.select(go(pos), true, w, cx);
                }
                self.goal_x = goal;
            }
            "escape" if !r.is_empty() => self.select(Sel::point(sel.head), false, w, cx),
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
    }
    fn vertical(&self, down: bool, step: Pixels, b: &Buffer) -> (usize, Option<Pixels>) {
        let i = b.outline.index(self.sel.head);
        if let Some(item) = self.map.borrow().get(&i) {
            let (pt, h) = item.layout.cursor(self.sel.head);
            let pos = pt + item.bounds.origin;
            let x = self.goal_x.unwrap_or(pos.x);
            let target = if down {
                pos.y + h + px(2.) + step
            } else {
                pos.y - px(2.) - step
            };
            if let Some(idx) = self.byte_at(point(x, target))
                && idx != self.sel.head
            {
                let row = b.outline.index(idx);
                if (row != i || target > item.bounds.top() && target < item.bounds.bottom())
                    && (down == (idx > self.sel.head))
                {
                    return (idx, Some(x));
                }
            }
        }
        let n = if step > px(0.) {
            (f32::from(step) / 30.).max(1.) as usize
        } else {
            1
        };
        if !down && i == 0 {
            return (0, self.goal_x);
        }
        if down && i + 1 == b.outline.rows.len() {
            return (b.text.len(), self.goal_x);
        }
        let at = if down {
            (i + n).min(b.outline.rows.len() - 1)
        } else {
            i.saturating_sub(n)
        };
        let row = &b.outline.rows[at];
        let col = self.sel.head.saturating_sub(b.outline.rows[i].range.start);
        (
            b.text
                .floor_char_boundary((row.range.start + col).min(row.range.end)),
            self.goal_x,
        )
    }
}
impl EntityInputHandler for Editor {
    fn accepts_text_input(&self, _: &mut Window, cx: &mut Cx) -> bool {
        self.editable(cx)
    }
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Cx,
    ) -> Option<String> {
        let s = &self.doc.read(cx).data.as_ref()?.text;
        let bytes = buffer::utf16_range(s, r);
        *actual = Some(buffer::byte_range(s, bytes.clone()));
        Some(s[bytes].into())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        cx: &mut Cx,
    ) -> Option<UTF16Selection> {
        let s = &self.doc.read(cx).data.as_ref()?.text;
        Some(UTF16Selection {
            range: buffer::byte_range(s, self.sel.range()),
            reversed: self.sel.head < self.sel.anchor,
        })
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, w: &mut Window, cx: &mut Cx) {
        if let Some(b) = &self.doc.read(cx).data {
            let sel = buffer::utf16_range(&b.text, r);
            self.select(
                Sel {
                    anchor: sel.start,
                    head: sel.end,
                },
                true,
                w,
                cx,
            );
        }
    }
    fn text_length_utf16(&mut self, _: &mut Window, cx: &mut Cx) -> Option<usize> {
        Some(self.doc.read(cx).data.as_ref()?.text.encode_utf16().count())
    }
    fn marked_text_range(&self, _: &mut Window, cx: &mut Cx) -> Option<Range<usize>> {
        let s = &self.doc.read(cx).data.as_ref()?.text;
        self.marked.clone().map(|r| buffer::byte_range(s, r))
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Cx) {
        self.finish_ime(w, cx);
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.composition(range, text, None, false, w, cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        sel: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        self.composition(range, text, sel, true, w, cx);
    }
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        cx: &mut Cx,
    ) -> Option<Bounds<Pixels>> {
        let b = self.doc.read(cx).data.as_ref()?;
        let r = buffer::utf16_range(&b.text, range);
        let map = self.map.borrow();
        let row = map.get(&b.outline.index(r.start))?;
        let (start, h) = row.layout.cursor(r.start);
        let (end, _) = row.layout.cursor(r.end);
        Some(Bounds::new(
            row.bounds.origin + start,
            size((end.x - start.x).max(px(1.)), h),
        ))
    }
    fn character_index_for_point(
        &mut self,
        pos: Point<Pixels>,
        _: &mut Window,
        cx: &mut Cx,
    ) -> Option<usize> {
        let s = &self.doc.read(cx).data.as_ref()?.text;
        let pos = self.byte_at(pos)?;
        Some(s[..s.floor_char_boundary(pos)].encode_utf16().count())
    }
}
