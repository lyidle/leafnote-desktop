//! One library supplies block and inline colors for both appearances.
//! Editing is local to this page until Save and apply.
use super::*;
use crate::domain::appearance::{Code, CodeTheme, Syntax};
use gpui_kit::component::WindowExt;

pub(in crate::ui::settings) struct CodeDraft {
    previous: String,
    pub(super) mode: Mode,
    pub(super) sync_mode: bool,
    name: Option<Entity<InputState>>,
    error: Option<(String, String)>,
    pub(super) styles: [Syntax; 2],
    scroll: ScrollHandle,
}

#[cfg(test)]
impl Preferences {
    pub(in crate::ui) fn code_preview(&self) -> &[Syntax; 2] {
        &self
            .code_draft
            .as_ref()
            .expect("code palette editor")
            .styles
    }
}

impl Room {
    pub(super) fn pick_code(&mut self, n: usize, name: &str, cx: &mut Cx) {
        let mut next = self.book.read(cx).config.profiles[n].code.clone();
        match next.select(name) {
            Ok(()) => {
                self.profile(n, |p| p.code = next, cx);
                self.notice = None;
            }
            Err(e) => self.result(Err(e), "", cx),
        }
    }

    pub(super) fn code_action(
        &mut self,
        target: usize,
        name: &str,
        action: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let library = &self.book.read(cx).config.profiles[target].code;
        let Some(theme) = library.get(name) else {
            return;
        };
        match action {
            0 => self.begin_code(Some(name), false, w, cx),
            1 => self.export_section(Payload::CodeTheme(theme), w, cx),
            _ => {
                let description = if library.active().name == name {
                    tf("删除「{0}」并切换到默认配色？", &[&name])
                } else {
                    tf("确认删除「{0}」？", &[&name])
                };
                let owner = cx.weak_entity();
                w.open_alert_dialog(cx, move |dialog, _, _| {
                    let dialog = dialog.entrance(gpui_kit::component::dialog::DialogEntrance::Fade);
                    let owner = owner.clone();
                    let name = theme.name.clone();
                    dialog
                        .confirm()
                        .centered()
                        .title(tr("删除代码主题"))
                        .description(description.clone())
                        .ok_text(tr("删除"))
                        .cancel_text(tr("取消"))
                        .on_ok(move |_, _, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                let mut library =
                                    s.book.read(cx).config.profiles[target].code.clone();
                                let result = library
                                    .remove(&name)
                                    .map(|()| s.profile(target, |p| p.code = library, cx));
                                s.result(result, tr("已删除配色"), cx);
                            });
                            true
                        })
                });
            }
        }
    }

    pub(super) fn begin_code(
        &mut self,
        previous: Option<&str>,
        reset: bool,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(p) = self.preferences.as_mut() else {
            return;
        };
        let config = &self.book.read(cx).config;
        let (mode, sync_mode) = p.appearance(config);
        let library = &config.profiles[p.target].code;
        let seed = match previous {
            Some(name) => {
                let Some(t) = library.get(name) else { return };
                if reset {
                    CodeTheme::original(name).unwrap_or(t)
                } else {
                    t
                }
            }
            None => library.active(),
        };
        let previous = previous.unwrap_or_default().to_owned();
        let name = if Code::STYLES.contains(&previous.as_str()) {
            self.focus.focus(w, cx);
            None
        } else {
            let input = cx.new(|cx| {
                InputState::new(w, cx)
                    .default_value(previous.clone())
                    .placeholder(tr("为配色命名"))
            });
            cx.subscribe_in(&input, w, |s, field, event: &InputEvent, w, cx| {
                let Some(d) = s
                    .preferences
                    .as_mut()
                    .and_then(|p| p.code_draft.as_deref_mut())
                else {
                    return;
                };
                if d.name.as_ref() != Some(field) {
                    return;
                }
                match event {
                    // Enter can emit Change after PressEnter with the same
                    // value. Only clear validation on an actual edit.
                    InputEvent::Change
                        if d.error.as_ref().is_some_and(|(invalid, _)| {
                            field.read(cx).value().trim() != invalid
                        }) =>
                    {
                        d.error = None;
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => s.save_code(w, cx),
                    _ => {}
                }
            })
            .detach();
            input.update(cx, |field, cx| field.focus(w, cx));
            Some(input)
        };
        p.picker = None;
        p.code_draft = Some(Box::new(CodeDraft {
            previous,
            mode,
            sync_mode,
            name,
            error: None,
            styles: seed.styles,
            scroll: ScrollHandle::new(),
        }));
        self.notice = None;
        cx.notify();
    }

    pub(in crate::ui) fn cancel_code(&mut self, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(p) = self.preferences.as_mut() else {
            return false;
        };
        if p.code_draft.take().is_none() {
            return false;
        }
        p.picker = None;
        self.focus.focus(w, cx);
        cx.notify();
        true
    }

    fn save_code(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(p) = &mut self.preferences else {
            return;
        };
        let Some(d) = p.code_draft.as_mut() else {
            return;
        };
        let target = p.target;
        let mut library = self.book.read(cx).config.profiles[target].code.clone();
        let name = d.name.as_ref().map_or_else(
            || d.previous.clone(),
            |f| f.read(cx).value().trim().to_owned(),
        );
        let theme = CodeTheme {
            name,
            styles: d.styles.clone(),
        };
        if let Err(e) = library.save(&d.previous, theme) {
            if let Some(field) = &d.name {
                d.error = Some((field.read(cx).value().trim().to_owned(), e.to_string()));
                field.update(cx, |f, cx| f.focus(w, cx));
            } else {
                self.result(Err(e), "", cx);
            }
            cx.notify();
            return;
        }
        let (mode, linked) = (d.mode, d.sync_mode);
        if d.previous.is_empty() {
            p.filter_colors(Some(1), library.items().len() - Code::STYLES.len());
        }
        let before = self.ink(w, cx).0;
        self.config(
            |cfg| {
                cfg.sync_mode = linked;
                cfg.set_mode(target, mode);
                cfg.change_profile(target, |profile| profile.code = library);
            },
            cx,
        );
        self.cancel_code(w, cx);
        self.transition_from(before, w, cx);
        self.success(tr("配色已保存"), cx);
    }

    pub(in crate::ui::settings) fn code_colors(
        &self,
        p: &Preferences,
        i: Ink,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let compact = w.viewport_size().width < px(1000.) || w.viewport_size().height < px(650.);
        if let Some(d) = &p.code_draft {
            return self.edit_code(p, d, i, w, cx);
        }
        let profile = &self.book.read(cx).config.profiles[p.target];
        let active = profile.code.active();
        let head = section_head(
            tr("代码样式"),
            tr("点击配色即可应用，点击右侧铅笔编辑。"),
            i,
            compact,
        )
        .child(self.transfer_actions(Part::Code, p.target, i, cx))
        .child(
            color_button("new-code", tr("新增配色"), "plus", i, true, compact)
                .on_click(cx.listener(|s, _, w, cx| s.begin_code(None, false, w, cx))),
        );
        col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .gap(px(if compact { 9. } else { 13. }))
            .child(strip(head))
            .child(strip(self.target_header(p, compact, i, cx)))
            .child(strip(p.color_tabs(active.caption(), compact, i, cx)))
            .child(self.color_list(p, i, cx))
    }

    fn edit_code(
        &self,
        p: &Preferences,
        d: &CodeDraft,
        i: Ink,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let compact = w.viewport_size().width < px(1000.) || w.viewport_size().height < px(650.);
        let previous = d.previous.clone();
        let preset = CodeTheme::original(&previous);
        let header = section_head(
            if previous.is_empty() {
                tr("新增配色")
            } else {
                tr("编辑配色")
            },
            if p.target == 0 {
                tr("实时预览，保存后应用到主窗口。")
            } else {
                tr("实时预览，保存后应用到便签。")
            },
            i,
            compact,
        )
        .child(
            tool(
                "reset-code-theme",
                "rotate-ccw",
                if preset.is_some() {
                    tr("还原预设")
                } else {
                    tr("重置")
                },
                i,
            )
            .size(px(34.))
            .on_click(cx.listener(move |s, _, w, cx| {
                s.begin_code(
                    (!previous.is_empty()).then_some(previous.as_str()),
                    true,
                    w,
                    cx,
                )
            })),
        )
        .child(
            color_button("cancel-code", tr("取消"), "", i, false, compact).on_click(cx.listener(
                |s, _, w, cx| {
                    s.cancel_code(w, cx);
                },
            )),
        )
        .child(
            color_button("save-code", tr("保存并使用"), "check", i, true, compact)
                .on_click(cx.listener(|s, _, w, cx| s.save_code(w, cx))),
        );
        let dark = d.mode.dark(system_dark(w));
        let ink = self.book.read(cx).config.profiles[p.target]
            .colors
            .ink(dark);
        let style = &d.styles[dark as usize];
        let code = style.code(ink);
        let inline = style.inline(ink);
        let pad = px(if compact { 12. } else { 17. });
        let gap = px(if compact { 10. } else { 14. });
        let mut heading = row()
            .w_full()
            .gap(gap)
            .flex_shrink_0()
            .child(strong(tr("实时预览"), 15., i.text))
            .child(grow());
        if let Some(name) = &d.name {
            let input = validated_input(
                tr("名称"),
                settings_input(name, tr("为配色命名"), w, cx),
                d.error.as_ref().map(|(_, message)| message.as_str()),
                "code-name-error",
                i,
            );
            heading = heading.child(div().w(relative(0.5)).child(input.control_id("code-name")));
        } else if let Some(theme) = preset {
            heading = heading.child(strong(theme.caption().to_owned(), 14., i.sub));
        }
        let sample = col()
            .rounded(px(8.))
            .bg(rgb(code.area.bg))
            .px(pad)
            .py(px(if compact { 7. } else { 11. }))
            .gap(px(4.))
            .child(
                row()
                    .justify_between()
                    .child(code_line(tr("// 记录第一条笔记"), code, compact))
                    .child(label("JavaScript", 12., code.comment)),
            )
            .child(code_line(
                "const note = { title: \"Leafnote\", count: 1 };",
                code,
                compact,
            ));
        let document = col()
            .w_full()
            .flex_shrink_0()
            .p(px(if compact { 9. } else { 12. }))
            .gap(px(if compact { 7. } else { 10. }))
            .bg(rgb(ink.paper))
            .border_1()
            .border_color(rgb(i.border))
            .rounded(px(10.))
            .child(
                row()
                    .gap(px(9.))
                    .child(label(tr("行内代码"), 14., ink.text))
                    .child(inline_sample(inline)),
            )
            .child(sample);
        let section = |title, id, hint, inline| {
            row()
                .justify_between()
                .child(strong(title, 16., i.text))
                .child(
                    tool(id, "rotate-ccw", hint, i).on_click(cx.listener(move |s, _, _, cx| {
                        if let Some(p) = &mut s.preferences
                            && let Some(d) = &mut p.code_draft
                        {
                            let syntax = &mut d.styles[dark as usize];
                            if inline {
                                syntax.inline = None;
                            } else {
                                syntax.code = None;
                            }
                            p.picker = None;
                            cx.notify();
                        }
                    })),
                )
        };
        let grid = |items: &[(&'static str, Slot, u32)]| {
            let mut rows = col().w_full().gap(px(if compact { 7. } else { 10. }));
            let columns = if w.viewport_size().width < px(940.) {
                2
            } else {
                3
            };
            for group in items.chunks(columns) {
                rows = rows.child(
                    row()
                        .w_full()
                        .gap(px(if compact { 15. } else { 24. }))
                        .children(group.iter().map(|&(name, slot, color)| {
                            row()
                                .flex_1()
                                .min_w_0()
                                .justify_between()
                                .gap(px(8.))
                                .child(label(name, 14., i.text).min_w_0().truncate())
                                .child(p.swatch(slot, name, color, i, cx))
                        })),
                );
            }
            rows
        };
        let fields = panel(i)
            .w_full()
            .flex_shrink_0()
            .px(pad)
            .py(px(if compact { 9. } else { 12. }))
            .gap(px(if compact { 6. } else { 9. }))
            .child(section(
                tr("代码块"),
                "reset-code",
                tr("重置代码块配色"),
                false,
            ))
            .child(grid(&[
                (tr("文字"), Slot::CodeText, code.area.fg),
                (tr("背景"), Slot::CodeBg, code.area.bg),
                (tr("关键字"), Slot::Keyword, code.keyword),
                (tr("字符串"), Slot::String, code.string),
                (tr("数字"), Slot::Number, code.number),
                (tr("注释"), Slot::Comment, code.comment),
            ]))
            .child(rule(i))
            .child(section(
                tr("行内代码"),
                "reset-inline",
                tr("重置行内代码配色"),
                true,
            ))
            .child(grid(&[
                (tr("文字"), Slot::InlineText, inline.fg),
                (tr("背景"), Slot::InlineBg, inline.bg),
            ]));
        let cards = col()
            .w_full()
            .gap(gap)
            .flex_shrink_0()
            .child(heading)
            .child(document)
            .child(fields);
        let body = col()
            .id("edit-code-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&d.scroll)
            .child(strip(cards));
        col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .gap(gap)
            .child(strip(header))
            .child(strip(self.mode_card(p, compact, i, cx)))
            .child(with_bar(
                grow().relative().overflow_hidden().child(body),
                "edit-code-bar",
                &d.scroll,
                i,
            ))
    }
}

fn inline_sample(p: Paint) -> Div {
    label("note.title", 14., p.fg)
        .rounded(px(5.))
        .bg(rgb(p.bg))
        .px(px(7.))
        .py(px(4.))
        .flex_shrink_0()
}

fn code_line(text: &'static str, code: Code, compact: bool) -> Div {
    use crate::markdown::inline::{Token, highlight};
    let runs = highlight(text, 0..text.len(), "javascript")
        .into_iter()
        .map(|piece| {
            let color = match piece.face.token {
                Token::Keyword => code.keyword,
                Token::String => code.string,
                Token::Number => code.number,
                Token::Comment => code.comment,
                _ => code.area.fg,
            };
            (
                piece.range,
                HighlightStyle {
                    color: Some(rgb(color).into()),
                    ..Default::default()
                },
            )
        });
    row()
        .text_size(px(if compact { 14. } else { 16. }))
        .text_color(rgb(code.area.fg))
        .bg(rgb(code.area.bg))
        .line_height(px(if compact { 21. } else { 25. }))
        .child(StyledText::new(text).with_highlights(runs))
}
