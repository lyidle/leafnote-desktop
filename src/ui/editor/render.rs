use super::*;
use crate::i18n::tf;
use crate::ui::popup;

impl Editor {
    fn line(&self, index: usize, ink: Ink, dark: bool, w: &mut Window, cx: &mut Cx) -> AnyElement {
        let doc = self.doc.read(cx);
        let Some(data) = &doc.data else {
            return div().into_any_element();
        };
        let Some(row_info) = data.outline.rows.get(index) else {
            return div().into_any_element();
        };
        let focused = self.focus.is_focused(w);
        let caret = (focused
            && self.editable(cx)
            && self.sel.range().is_empty()
            && data.outline.index(self.sel.head) == index)
            .then_some(self.sel.head);
        let profile = &self.session.read(cx).config.profiles[self.sticky as usize];
        let mut plan =
            plan::Plan::new(data, index, self.view, caret, &Theme { profile, ink, dark });
        let embeds = if self.view != View::Edit && !row_info.code() {
            data.images_on(row_info.range.clone())
        } else {
            &[]
        };
        // Keep an embedded image inside the same callout fill, with the
        // configured bottom inset after the image instead of before it.
        let tail = if embeds.is_empty() {
            px(0.)
        } else {
            px(std::mem::take(&mut plan.insets[2]))
        };
        let height = self.pictures_height(embeds) + tail;
        let language = if let Kind::OpenFence(id) = row_info.kind
            && self.view != View::Edit
            && !row_info.continuation
        {
            if caret.is_some() {
                plan.insets[1] += 146.;
            }
            Some(self.language_header(index, id, &plan, w, cx))
        } else {
            None
        };
        let el = layout::LineElement {
            task_enabled: plan.checkbox.is_some() && self.editable(cx) && doc.composing.is_none(),
            plan: Rc::new(plan),
            index,
            pictures: height,
            map: self.map.clone(),
            caret: caret.map(|at| caret::Cursor {
                at,
                editor: cx.entity_id(),
                rev: data.rev,
                view: self.view,
                steady: self.dragging || doc.composing.is_some(),
            }),
            selection: (!self.sel.range().is_empty()).then(|| self.sel.range()),
            hits: self.hits.clone(),
            marked: self.marked.clone(),
        };
        if let Some(header) = language {
            return col()
                .relative()
                .w_full()
                .child(el)
                .child(header)
                .into_any_element();
        }
        if embeds.is_empty() {
            return el.into_any_element();
        }
        let editor = cx.entity();
        let pictures = canvas(
            move |bounds, w, cx| {
                editor.update(cx, |s, cx| s.visible_pictures(index, bounds, ink, w, cx))
            },
            |_, pictures, w, cx| {
                for mut picture in pictures {
                    picture.paint(w, cx);
                }
            },
        )
        .w_full()
        .h(height)
        .flex_shrink_0();
        col().w_full().child(el).child(pictures).into_any_element()
    }
}

impl Render for Editor {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        if let Some(menu) = &mut self.language_menu
            && !menu.frame(w, cx)
        {
            self.language_menu = None;
        }
        self.follow_bar(w, cx);
        let book = self.session.read(cx);
        let profile = &book.config.profiles[self.sticky as usize];
        let dark = profile.mode.dark(system_dark(w));
        let ink = profile.colors.ink(dark);
        let t = &profile.typography;
        self.list.prepare(
            self.doc.read(cx).slice.as_ref(),
            t.line_height() + t.gap as f32,
        );
        if self
            .style
            .as_ref()
            .is_none_or(|(old, view)| *old != profile.typography || self.view != *view)
        {
            self.list.remeasure();
            self.style = Some((profile.typography.clone(), self.view));
        }
        let view = cx.entity();
        let handler = view.clone();
        let focus = self.focus.clone();
        let edit = self.editable(cx);
        let menu = cx.weak_entity();
        let map = self.map.clone();
        let decor = self.map.clone();
        let scrolling = self.list.clone();
        let raw = div()
            .control_id("markdown")
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .key_context("LeafEditor")
            .overflow_hidden()
            .pr(px(RAIL))
            .bg(rgb(ink.paper))
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key))
            .on_scroll(cx.listener(Self::scroll_edge))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if std::mem::take(&mut s.dragging) {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if std::mem::take(&mut s.dragging) {
                        cx.notify();
                    }
                }),
            )
            .child(
                canvas(
                    move |_, _, _| {
                        map.borrow_mut().clear();
                    },
                    move |bounds, _, w, cx| {
                        layout::paint_blocks(&decor, w);
                        if edit {
                            w.handle_input(
                                &focus,
                                ElementInputHandler::new(bounds, handler.clone()),
                                cx,
                            );
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                list(self.list.rows.clone(), move |index, w, cx| {
                    view.update(cx, |s, cx| s.line(index, ink, dark, w, cx))
                })
                .size_full(),
            )
            .child(
                canvas(move |_, w, _| scrolling.supply_hints(w), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            );
        let raw = if let Some(percent) = self.list.dragging_percent() {
            let height = self.list.viewport_bounds().size.height.max(px(36.));
            let y = w.mouse_position().y - self.list.viewport_bounds().top() - px(14.);
            raw.child(
                label(tf("{0}%", &[&percent]), 13., ink.inverse())
                    .absolute()
                    .right(px(RAIL + 6.))
                    .top(y.clamp(px(0.), height - px(32.)))
                    .rounded(px(6.))
                    .px(px(8.))
                    .py(px(3.))
                    .bg(rgb(ink.accent)),
            )
        } else {
            raw
        };
        let raw = if self.markers.is_empty() {
            raw
        } else {
            let ticks = self.markers.clone();
            raw.child(
                canvas(
                    |_, _, _| {},
                    move |b, _, w, _| {
                        let mut last = b.top() - px(3.);
                        for &pct in ticks.iter() {
                            let y = b.top() + (b.size.height - px(2.)) * pct;
                            if y - last < px(2.) {
                                continue;
                            }
                            last = y;
                            let bounds =
                                Bounds::new(point(b.left(), y), size(b.size.width, px(2.)));
                            w.paint_quad(fill(bounds, rgba((ink.accent << 8) | 0xcf)));
                        }
                    },
                )
                .absolute()
                .right(px(RAIL))
                .top_0()
                .bottom_0()
                .w(px(4.)),
            )
        };
        let raw = with_bar(raw, "markdown-scroll", &self.list, ink);
        raw.on_mouse_down(MouseButton::Right, move |event, w, cx| {
            cx.stop_propagation();
            let mut items = vec![];
            if edit && let Some(types) = callouts::menu(&menu, event.position, cx) {
                items.push(types);
            }
            let Ok(bindings) = menu.read_with(cx, |s, cx| s.session.read(cx).config.keys.clone())
            else {
                return;
            };
            let item = |cmd: Cmd, icon| {
                let target = menu.clone();
                let row =
                    popup::Item::new(format!("edit-{cmd:?}"), icon, cmd.label(), move |w, cx| {
                        let _ = target.update(cx, |s, cx| {
                            s.focus.focus(w, cx);
                            if matches!(cmd, Cmd::Save | Cmd::InsertImage) {
                                cx.emit(Action::Command(cmd));
                            } else {
                                s.command(cmd, w, cx);
                            }
                        });
                    });
                if bindings.key(cmd).is_empty() {
                    row
                } else {
                    row.hint(bindings.key(cmd).to_owned())
                }
            };
            for (cmd, icon) in [
                (Cmd::Undo, "undo"),
                (Cmd::Redo, "redo"),
                (Cmd::Cut, "scissors"),
                (Cmd::Copy, "copy"),
                (Cmd::Paste, "clipboard"),
                (Cmd::SelectAll, "square"),
                (Cmd::Bold, "bold"),
                (Cmd::Italic, "italic"),
                (Cmd::Code, "code"),
                (Cmd::Link, "link"),
                (Cmd::InsertImage, "image-plus"),
                (Cmd::Task, "list-checks"),
                (Cmd::Save, "save"),
            ] {
                if !edit && !matches!(cmd, Cmd::Copy | Cmd::SelectAll) {
                    continue;
                }
                let row = item(cmd, icon);
                items.push(
                    if matches!(cmd, Cmd::Cut | Cmd::Bold | Cmd::Save)
                        || cmd == Cmd::Undo && !items.is_empty()
                    {
                        row.separate()
                    } else {
                        row
                    },
                );
            }
            if edit {
                let rows = [
                    (Cmd::Heading1, "heading"),
                    (Cmd::Heading2, "heading"),
                    (Cmd::Heading3, "heading"),
                    (Cmd::Heading4, "heading"),
                    (Cmd::Heading5, "heading"),
                    (Cmd::Heading6, "heading"),
                    (Cmd::Bullets, "list"),
                    (Cmd::Numbers, "list-ordered"),
                    (Cmd::Quote, "quote"),
                    (Cmd::Fence, "square-code"),
                ]
                .map(|(cmd, icon)| item(cmd, icon))
                .into();
                items.push(
                    popup::Item::new("paragraph", "type", tr("段落格式"), |_, _| {}).submenu(rows),
                );
            }
            popup::open(event.position, items, ink.menu(), w, cx);
        })
    }
}
