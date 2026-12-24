//! Language completion belongs to the focused editor. The only document
//! change is a normal, undoable replacement of the opening info word.
use super::*;
use crate::markdown::language::{self, Language};
use crate::ui::motion::Motion;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder;

pub(super) struct Menu {
    motion: Motion,
    visibility: f32,
    row: usize,
    revision: u64,
    range: Range<usize>,
    field: Option<Entity<InputState>>,
    current: Option<&'static str>,
    options: Vec<Language>,
    selected: usize,
    scroll: UniformListScrollHandle,
}

fn display(lang: Language) -> &'static str {
    match lang.id {
        "" => tr("自动识别"),
        "text" => tr("纯文本"),
        _ => lang.name,
    }
}
impl Menu {
    pub(super) fn frame(&mut self, w: &mut Window, cx: &App) -> bool {
        self.visibility = self.motion.frame(w, cx);
        self.motion.target() || self.motion.running()
    }

    fn open(slot: &mut Option<Self>, row: usize, data: &Buffer, field: Option<Entity<InputState>>) {
        let Some(range) = data
            .outline
            .rows
            .get(row)
            .and_then(|r| r.language_key(&data.text))
        else {
            return;
        };
        let mut motion = slot
            .as_mut()
            .filter(|m| m.row == row && m.field.is_some() == field.is_some())
            .map(|m| std::mem::take(&mut m.motion))
            .unwrap_or_default();
        motion.set(true);
        let word = &data.text[range.clone()];
        let query = if field.is_some() { "" } else { word };
        let mut menu = Self {
            motion,
            visibility: 0.,
            row,
            range,
            revision: data.rev,
            current: language::lookup(word).map(|l| l.id),
            field,
            options: Vec::new(),
            selected: 0,
            scroll: UniformListScrollHandle::new(),
        };
        menu.filter(query);
        if menu.options.is_empty() {
            if let Some(previous) = slot {
                previous.motion = menu.motion;
                previous.motion.set(false);
            }
        } else {
            *slot = Some(menu);
        }
    }

    fn filter(&mut self, query: &str) {
        let manual = self.field.is_some();
        self.options = language::choices(query, manual);
        // Keep Auto and Plain text at the top. Show the current language
        // alongside them, even when it would normally be off-screen.
        let mut selected = 0;
        if manual
            && query.trim().is_empty()
            && let Some(index) = self.options.iter().position(|l| Some(l.id) == self.current)
        {
            selected = index.min(2);
            self.options[selected..=index].rotate_right(1);
        }
        self.highlight(selected);
    }
    fn highlight(&mut self, index: usize) {
        self.selected = index;
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
    }
}

impl Editor {
    #[cfg(test)]
    pub(in crate::ui) fn language_search(&self) -> Option<Entity<InputState>> {
        self.language_menu.as_ref()?.field.clone()
    }

    pub(in crate::ui) fn choosing_language(&self) -> bool {
        self.language_menu
            .as_ref()
            .is_some_and(|m| m.motion.target())
    }

    pub(super) fn dismiss_suggestions(&mut self) {
        if let Some(menu) = &mut self.language_menu
            && menu.field.is_none()
        {
            menu.motion.set(false);
        }
    }

    pub(super) fn close_languages(&mut self, focus: bool, w: &mut Window, cx: &mut Cx) {
        if let Some(menu) = &mut self.language_menu
            && menu.motion.target()
        {
            menu.motion.set(false);
            if focus && menu.field.is_some() {
                self.focus.focus(w, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn suggest_language(&mut self, w: &Window, cx: &mut Cx) {
        if self.view != View::Live
            || !self.sel.range().is_empty()
            || !self.focus.is_focused(w)
            || self.marked.is_some()
        {
            return;
        }
        let Some(data) = self.doc.read(cx).data.as_ref() else {
            return;
        };
        let row = data.outline.index(self.sel.head);
        if let Some(range) = data.outline.rows[row].language_key(&data.text)
            && !range.is_empty()
            && range.end == self.sel.head
            && range.len() <= 64
        {
            Menu::open(&mut self.language_menu, row, data, None);
            cx.notify();
        }
    }

    fn open_languages(&mut self, row: usize, caption: String, w: &mut Window, cx: &mut Cx) {
        if self.view != View::Live || !self.editable(cx) || self.doc.read(cx).composing.is_some() {
            return;
        }
        self.dragging = false;
        let field = cx.new(|cx| InputState::new(w, cx).placeholder(caption));
        cx.subscribe_in(&field, w, |s, field, event: &InputEvent, w, cx| {
            let Some(menu) = &mut s.language_menu else {
                return;
            };
            if !menu.motion.target() || menu.field.as_ref() != Some(field) {
                return;
            }
            match event {
                InputEvent::Change => {
                    menu.filter(&field.read(cx).value());
                    cx.notify();
                }
                InputEvent::Blur => s.close_languages(false, w, cx),
                _ => {}
            }
        })
        .detach();
        if let Some(data) = &self.doc.read(cx).data {
            Menu::open(&mut self.language_menu, row, data, Some(field.clone()));
            if self.choosing_language() {
                field.update(cx, |state, cx| state.focus(w, cx));
                cx.notify();
            }
        }
    }

    pub(in crate::ui) fn language_key(
        &mut self,
        k: &Keystroke,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let Some(menu) = &mut self.language_menu else {
            return false;
        };
        if !menu.motion.target()
            || k.modifiers.modified()
            || k.modifiers.shift
            || self.marked.is_some()
        {
            return false;
        }
        if !menu.field.as_ref().map_or_else(
            || self.focus.is_focused(w),
            |f| !f.read(cx).is_composing() && f.read(cx).focus_handle(cx).is_focused(w),
        ) {
            return false;
        }
        let len = menu.options.len();
        match k.key.as_str() {
            "escape" => self.close_languages(true, w, cx),
            "up" | "down" if len > 0 => {
                let delta = if k.key == "up" { len - 1 } else { 1 };
                menu.highlight((menu.selected + delta) % len);
                cx.notify();
            }
            "enter" | "tab" => {
                if let Some(lang) = menu.options.get(menu.selected).copied() {
                    self.select_language(lang, k.key == "enter", w, cx);
                }
            }
            _ => return false,
        }
        true
    }

    fn select_language(&mut self, lang: Language, enter: bool, w: &mut Window, cx: &mut Cx) {
        let editable = self.editable(cx);
        let Some(menu) = self.language_menu.as_mut().filter(|m| m.motion.target()) else {
            return;
        };
        menu.motion.set(false);
        let completing = menu.field.is_none();
        self.focus.focus(w, cx);
        cx.notify();
        let note = self.doc.read(cx);
        if !editable || note.composing.is_some() || self.view != View::Live {
            return;
        }
        let Some(b) = &note.data else { return };
        if b.rev != menu.revision
            || b.outline
                .rows
                .get(menu.row)
                .and_then(|r| r.language_key(&b.text))
                != Some(menu.range.clone())
        {
            return;
        }
        let range = menu.range.clone();
        let current = &b.text[range.clone()];
        let row = &b.outline.rows[menu.row];
        let word = if lang.id.is_empty() && !b.text[range.end..row.range.end].trim().is_empty() {
            // Keep trailing fence attributes out of the language slot.
            "auto"
        } else if language::canonical(current) == lang.id {
            current
        } else {
            lang.id
        };
        let mut sel = self.sel;
        sel.shift(range.clone(), word.len());
        if completing {
            sel = Sel::point(range.start + word.len());
            if enter && row.range.end == range.end {
                // Complete and enter a newly typed block in one undo step,
                // without adding blank lines to an existing block.
                if let Some(next) = b.outline.rows.get(menu.row + 1)
                    && matches!(next.kind, Kind::Code(_))
                    && b.outline.rows[menu.row + 1..]
                        .iter()
                        .any(|r| r.kind == Kind::CloseFence)
                {
                    sel = Sel::point(next.range.start);
                    sel.shift(range.clone(), word.len());
                } else {
                    let (_, rest, _) = b.newline(self.sel, false);
                    sel = Sel::point(sel.head + 1);
                    let replacement = format!("{word}{rest}");
                    self.edit(range, &replacement, sel, false, w, cx);
                    return;
                }
            }
        }
        if word != current {
            let replacement = word.to_owned();
            self.apply_change(range, &replacement, sel, false, cx);
            w.notify_text_input_changed(&self.focus);
        }
        self.select(sel, completing, w, cx);
    }

    pub(super) fn language_header(
        &self,
        index: usize,
        id: usize,
        plan: &plan::Plan,
        w: &Window,
        cx: &Cx,
    ) -> Div {
        let note = self.doc.read(cx);
        let data = note.data.as_ref().unwrap();
        let key = data.outline.rows[index].language_key(&data.text).unwrap();
        let source = language::canonical(&data.text[key]);
        let effective = data.outline.language(id, &data.text);
        let menu = self
            .language_menu
            .as_ref()
            .filter(|m| m.row == index && (m.revision == data.rev || !m.motion.target()));
        let expanded = menu.is_some_and(|m| m.field.is_some());
        let editing = menu
            .filter(|m| m.motion.target())
            .and_then(|m| m.field.as_ref());
        let title = match language::lookup(effective) {
            Some(lang) => display(lang),
            // Don't repeat an incomplete word such as "h" as the language
            // name while the editor is already offering completions for it.
            None if menu.is_some() && !expanded => tr("代码语言"),
            None => effective,
        };
        let caption = if source.is_empty() && !effective.is_empty() {
            crate::i18n::tf("自动 · {0}", &[&title])
        } else {
            title.to_owned()
        };
        let i = plan.ink;
        let pad = plan.page[1];
        let mut head = row()
            .absolute()
            .top(px(plan.block_top + 3.))
            .right(px(pad + 7.))
            .h(px(24.));
        let button = hit(format!("language-{index}"), i)
            .aria_label(if caption == tr("代码语言") {
                caption.clone()
            } else {
                format!("{} · {caption}", tr("代码语言"))
            })
            .gap(px(5.))
            .px(px(7.))
            .h_full()
            .max_w(px(141.))
            .child(
                strong(caption.clone(), 12., plan.code.comment)
                    .min_w_0()
                    .truncate(),
            );
        if let Some(field) = editing {
            // Reuse the language label as the typing surface. Keeping a real
            // input here preserves composition without a search row in the list.
            head = head.child(
                div()
                    .control_id(format!("language-{index}"))
                    .relative()
                    .occlude()
                    .child(
                        div()
                            .control_id("language-filter")
                            .occlude()
                            .w(px(137.))
                            .h_full()
                            .overflow_hidden()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(
                                crate::ui::popup::field(field)
                                    .appearance(false)
                                    .bordered(false)
                                    .focus_bordered(false)
                                    .h(px(24.)),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .occlude()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|s, _, w, cx| {
                                    w.prevent_default();
                                    cx.stop_propagation();
                                    s.close_languages(false, w, cx);
                                    s.focus.focus(w, cx);
                                }),
                            ),
                    ),
            );
        } else if self.view == View::Live && self.editable(cx) && note.composing.is_none() {
            head = head.child(
                button
                    .occlude()
                    .hover(move |s| s.bg(rgba((i.accent << 8) | 0x18)))
                    .child(icon("chevron-down", 13., plan.code.comment))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                            s.open_languages(index, caption.clone(), w, cx);
                        }),
                    ),
            );
        } else {
            head = head.child(button.cursor_default().role(Role::Label));
        }
        let mut layer = div().absolute().inset_0().child(head);
        if let Some(menu) = menu {
            // The list measures its rows after render. Anchor to the actual
            // button or shaped caret in this frame, including wrapped lines.
            let map = self.map.clone();
            let caret = self.sel.head;
            let top = plan.block_top;
            let panel = self.language_panel(menu, i, w, cx);
            let gap = 2. + 2. * menu.visibility;
            let popup = canvas(
                move |_, w, cx| {
                    let rows = map.borrow();
                    let row = rows.get(&index)?;
                    let (origin, height, anchor, corner) = if expanded {
                        (
                            point(
                                row.bounds.right() - px(pad + 7.),
                                row.bounds.top() + px(top + 3.),
                            ),
                            px(24.),
                            Anchor::TopRight,
                            Anchor::BottomRight,
                        )
                    } else {
                        let (pos, height) = row.layout.cursor(caret);
                        (
                            row.bounds.origin + pos,
                            height,
                            Anchor::TopLeft,
                            Anchor::BottomLeft,
                        )
                    };
                    drop(rows);
                    let mut popup = anchored()
                        .anchor(anchor)
                        .attach(Bounds::new(origin, size(px(0.), height)), corner)
                        .offset(point(px(0.), px(gap)))
                        .snap_to_window_with_margin(px(7.))
                        .child(panel)
                        .into_any_element();
                    popup.prepaint_as_root(Point::default(), w.viewport_size().into(), w, cx);
                    Some(popup)
                },
                |_, popup, w, cx| {
                    if let Some(mut popup) = popup {
                        popup.paint(w, cx);
                    }
                },
            )
            .absolute()
            .inset_0();
            layer = layer.child(deferred(popup).with_priority(gpui_kit::base::POPUP_PRIORITY));
        }
        layer
    }

    fn language_panel(&self, menu: &Menu, i: Ink, w: &Window, cx: &Cx) -> impl IntoElement + use<> {
        let panel = col()
            .opacity(menu.visibility)
            .control_id("code-languages")
            .occlude()
            .w(px(254.))
            .p(px(6.))
            .gap(px(5.))
            .bg(rgb(i.paper))
            .cursor_default()
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(i.border))
            .shadow_lg()
            .when(menu.motion.target(), |p| {
                p.on_mouse_down_out(cx.listener(|s, _, w, cx| s.close_languages(false, w, cx)))
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation());
        let manual = menu.field.is_some();
        let total = menu.options.len();
        if total == 0 {
            return panel.child(label(tr("没有匹配的语言"), 13., i.sub).p(px(8.)));
        }
        let selected = menu.selected;
        let rows = menu.options.clone();
        let checked = manual.then_some(menu.current).flatten();
        let editor = cx.entity();
        let list = uniform_list("code-language-list", total, move |range, _, cx| {
            editor.update(cx, |_, cx| {
                range
                    .map(|j| {
                        let lang = rows[j];
                        let name = display(lang);
                        let color = if j == selected { i.highlight() } else { i.text };
                        let glyph = match lang.id {
                            "" => "search",
                            "text" => "type",
                            "bash" | "powershell" | "batch" => "square-code",
                            _ => "code",
                        };
                        let mut line = hit(
                            format!(
                                "language-item-{}",
                                if lang.id.is_empty() { "auto" } else { lang.id }
                            ),
                            i,
                        )
                        .w_full()
                        .h(px(29.))
                        .gap(px(9.))
                        .px(px(8.))
                        .aria_label(name)
                        .justify_start()
                        .bg(rgb(if j == selected { i.tint() } else { i.paper }))
                        .hover(move |s| s.bg(rgb(i.hover())))
                        .child(icon(
                            glyph,
                            15.,
                            if j == selected { i.highlight() } else { i.sub },
                        ))
                        .child(label(name, 14., color).min_w_0().truncate())
                        .child(grow());
                        if checked == Some(lang.id) {
                            line = line.child(icon("check", 14., i.highlight()))
                        }
                        line.child(label(lang.suffix, 12., i.sub).flex_shrink_0())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, _, w, cx| {
                                    cx.stop_propagation();
                                    w.prevent_default();
                                    s.select_language(lang, false, w, cx);
                                }),
                            )
                    })
                    .collect::<Vec<_>>()
            })
        })
        .track_scroll(&menu.scroll)
        .size_full();
        let room = f32::from(w.viewport_size().height) * 0.48 - 22.;
        let max_rows = (room / 29.).floor().clamp(2., 6.) as usize;
        panel.child(with_bar(
            div()
                .relative()
                .w_full()
                .h(px(29. * total.min(max_rows) as f32))
                .pr(px(if total > max_rows { RAIL } else { 0. }))
                .overflow_hidden()
                .child(list),
            "language-scroll",
            &menu.scroll,
            i,
        ))
    }
}
