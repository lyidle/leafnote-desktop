//! The window theme uses one seed. Code and callout overrides are optional
//! per-mode decorations and keep their small, on-demand swatch popovers.
use super::*;
use crate::domain::{
    appearance::{Code, Paint},
    color::{Hsb, Tuning},
    presets::{self, GROUPS, Library, Scheme},
};
use gpui_kit::component::WindowExt;
mod editor;
mod library;
mod picker;
mod value;
mod widgets;
pub(super) use editor::Draft;
pub(super) use picker::Picker;
use widgets::{color_button, modes, option, scheme_label, section_head};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Slot {
    Keyword,
    Comment,
    String,
    Number,
    CodeText,
    CodeBg,
    InlineText,
    InlineBg,
    Callout(usize, bool),
}
impl Slot {
    fn save(self, profile: &mut Profile, dark: bool, c: u32) {
        let i = profile.colors.ink(dark);
        let syntax = &mut profile.syntax[dark as usize];
        match self {
            Self::Callout(n, back) => {
                if let Some(callout) = profile.callouts.get_mut(n) {
                    let paint = &mut callout.colors[dark as usize];
                    if back {
                        paint.bg = c;
                    } else {
                        paint.fg = c;
                    }
                }
            }
            Self::InlineText | Self::InlineBg => {
                let mut paint = syntax.inline(i);
                if self == Self::InlineText {
                    paint.fg = c;
                } else {
                    paint.bg = c;
                }
                syntax.inline = Some(paint);
            }
            _ => {
                let code = syntax.code.get_or_insert(i.code);
                match self {
                    Self::CodeText => code.area.fg = c,
                    Self::CodeBg => code.area.bg = c,
                    Self::Keyword => code.keyword = c,
                    Self::Comment => code.comment = c,
                    Self::String => code.string = c,
                    Self::Number => code.number = c,
                    _ => unreachable!(),
                }
            }
        }
    }
}
impl Preferences {
    fn color_grid(&self, items: &[(&'static str, Slot, u32)], i: Ink, cx: &Cx) -> Div {
        let mut fields = row().w_full().flex_wrap().gap(px(12.));
        for &(name, slot, color) in items {
            fields = fields.child(
                row()
                    .w(px(250.))
                    .justify_between()
                    .gap(px(5.))
                    .child(label(name, 15., i.text))
                    .child(self.swatch(slot, name, color, i, cx)),
            );
        }
        fields
    }
}
impl Room {
    pub(super) fn code_colors(&self, p: &Preferences, i: Ink, w: &mut Window, cx: &mut Cx) -> Div {
        let (n, dark) = (p.target, p.dark);
        let name = p
            .code_name
            .get_or_init(|| {
                let state = cx.new(|cx| InputState::new(w, cx));
                cx.subscribe(&state, |s, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change)
                        && let Some(p) = &mut s.preferences
                        && p.code_error.take().is_some()
                    {
                        cx.notify();
                    }
                })
                .detach();
                state
            })
            .clone();
        let input = validated_input(
            settings_input(&name, tr("自定义主题名称"), w, cx),
            p.code_error.as_deref(),
            "code-name-error",
            i,
        );
        let profile = &self.book.read(cx).config.profiles[n];
        let v = &profile.syntax[dark as usize];
        let ink = profile.colors.ink(dark);
        let c = v.code(ink);
        let Paint { fg, bg } = v.inline(ink);
        let mut choices = row().flex_wrap().gap(px(5.));
        for (k, name) in Code::STYLES.into_iter().enumerate() {
            let value = (k != 0).then(|| Code::preset(k, dark));
            choices = choices.child(
                pill(format!("code-{k}"), tr(name), i, v.code == value).on_click(cx.listener(
                    move |s, _, _, cx| {
                        s.profile(n, |p| p.syntax[dark as usize].code = value, cx);
                        if let Some(p) = &mut s.preferences {
                            p.invalidate();
                        }
                    },
                )),
            );
        }
        let mut custom = col().gap(px(5.));
        for (j, theme) in profile.code_themes.iter().enumerate() {
            let value = theme.styles.clone();
            let active = value == profile.syntax;
            let title = theme.name.clone();
            let remove = title.clone();
            let code = value[dark as usize].code(ink);
            let swatches = row().rounded(px(5.)).overflow_hidden().children(
                [code.area.bg, code.keyword, code.string, code.number]
                    .map(|color| div().w(px(15.)).h(px(23.)).bg(rgb(color))),
            );
            custom = custom.child(
                row()
                    .gap(px(6.))
                    .child(
                        hit(format!("use-code-{j}"), i)
                            .min_w_0()
                            .flex_1()
                            .justify_start()
                            .gap(px(10.))
                            .h(px(34.))
                            .px(px(8.))
                            .hover(move |v| v.bg(rgb(i.hover())))
                            .when(active, |v| v.bg(rgb(i.tint())))
                            .child(swatches)
                            .child(
                                label(title, 14., if active { i.highlight() } else { i.text })
                                    .truncate(),
                            )
                            .when(active, |v| v.child(icon("check", 14., i.highlight())))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.profile(n, |p| p.syntax = value.clone(), cx);
                                if let Some(p) = &mut s.preferences {
                                    p.picker = None;
                                }
                            })),
                    )
                    .child(
                        tool(
                            format!("export-code-{j}"),
                            "download",
                            tr("导出代码主题"),
                            i,
                        )
                        .on_click(cx.listener(move |s, _, w, cx| {
                            if let Some(theme) = s.book.read(cx).config.profiles[n]
                                .code_themes
                                .get(j)
                                .cloned()
                            {
                                s.export_section(Payload::CodeTheme(theme), w, cx);
                            }
                        })),
                    )
                    .child(
                        tool(format!("remove-code-{j}"), "trash", tr("删除代码主题"), i).on_click(
                            cx.listener(move |_, _, w, cx| {
                                let owner = cx.weak_entity();
                                let name = remove.clone();
                                w.open_alert_dialog(cx, move |d, _, _| {
                                    let name = name.clone();
                                    let owner = owner.clone();
                                    d.confirm()
                                        .title(tr("删除代码主题"))
                                        .description(tf(
                                            "删除「{0}」？当前代码样式会保留。",
                                            &[&name],
                                        ))
                                        .ok_text(tr("删除"))
                                        .cancel_text(tr("取消"))
                                        .on_ok(move |_, _, cx| {
                                            let _ = owner.update(cx, |s, cx| {
                                                s.profile(
                                                    n,
                                                    |p| p.code_themes.retain(|t| t.name != name),
                                                    cx,
                                                )
                                            });
                                            true
                                        })
                                });
                            }),
                        ),
                    ),
            );
        }
        let save = row()
            .items_start()
            .gap(px(10.))
            .child(grow().child(input))
            .child(
                button("save-code", tr("另存为主题"), "plus", i, false).on_click(cx.listener(
                    move |s, _, w, cx| {
                        let value = name.read(cx).value();
                        let mut copy = s.book.read(cx).config.profiles[n].clone();
                        if let Err(e) = copy.save_code_theme(&value) {
                            if let Some(p) = &mut s.preferences {
                                p.code_error = Some(e.to_string());
                            }
                            name.update(cx, |field, cx| field.focus(w, cx));
                            cx.notify();
                            return;
                        }
                        s.profile(n, |profile| profile.code_themes = copy.code_themes, cx);
                        name.update(cx, |v, cx| v.set_value("", w, cx));
                    },
                )),
            );
        let sample = col()
            .bg(rgb(c.area.bg))
            .rounded(px(8.))
            .p(px(16.))
            .gap(px(8.))
            .child(label(tr("// 记录第一条笔记"), 15., c.comment))
            .child(
                row()
                    .gap(px(6.))
                    .child(label("let", 16., c.keyword))
                    .child(label("note =", 16., c.area.fg))
                    .child(label(format!("(\"{}\",", tr("墨页")), 16., c.string))
                    .child(label("1", 16., c.number))
                    .child(label(")", 16., c.area.fg)),
            );
        col()
            .gap(px(16.))
            .child(
                panel(i)
                    .child(
                        row()
                            .child(strong(tr("代码块"), 18., i.text))
                            .child(grow())
                            .child(
                                action(
                                    "reset-code",
                                    tr("重置"),
                                    "rotate-ccw",
                                    i.text,
                                    i.highlight(),
                                )
                                .on_click(cx.listener(
                                    move |s, _, _, cx| {
                                        s.profile(n, |p| p.syntax[dark as usize].code = None, cx);
                                        if let Some(p) = &mut s.preferences {
                                            p.picker = None;
                                        }
                                    },
                                )),
                            ),
                    )
                    .child(choices)
                    .child(sample)
                    .child(p.color_grid(
                        &[
                            (tr("文字"), Slot::CodeText, c.area.fg),
                            (tr("背景"), Slot::CodeBg, c.area.bg),
                            (tr("关键字"), Slot::Keyword, c.keyword),
                            (tr("字符串"), Slot::String, c.string),
                            (tr("数字"), Slot::Number, c.number),
                            (tr("注释"), Slot::Comment, c.comment),
                        ],
                        i,
                        cx,
                    )),
            )
            .child(
                panel(i)
                    .child(
                        row()
                            .gap(px(18.))
                            .child(strong(tr("行内代码"), 18., i.text))
                            .child(
                                label("let note = 1", 16., fg)
                                    .bg(rgb(bg))
                                    .px(px(8.))
                                    .py(px(3.))
                                    .rounded(px(6.)),
                            )
                            .child(grow())
                            .map(|line| {
                                line.child(
                                    action(
                                        "reset-inline",
                                        tr("重置"),
                                        "rotate-ccw",
                                        i.text,
                                        i.highlight(),
                                    )
                                    .on_click(cx.listener(
                                        move |s, _, _, cx| {
                                            s.profile(
                                                n,
                                                |p| p.syntax[dark as usize].inline = None,
                                                cx,
                                            );
                                            if let Some(p) = &mut s.preferences {
                                                p.invalidate();
                                            }
                                        },
                                    )),
                                )
                            }),
                    )
                    .child(p.color_grid(
                        &[
                            (tr("文字"), Slot::InlineText, fg),
                            (tr("背景"), Slot::InlineBg, bg),
                        ],
                        i,
                        cx,
                    )),
            )
            .child(
                panel(i)
                    .child(explanation(
                        tr("自定义代码主题"),
                        tr("保存深浅两套代码块和行内代码样式，点击名称即可应用。"),
                        i,
                    ))
                    .child(save)
                    .child(custom),
            )
    }
    pub(super) fn callouts(&self, p: &mut Preferences, i: Ink, w: &mut Window, cx: &mut Cx) -> Div {
        let (n, dark) = (p.target, p.dark);
        let [key_field, name_field] = p.callout_fields.get_or_init(|| {
            std::array::from_fn(|index| {
                let field = cx.new(|cx| InputState::new(w, cx));
                cx.subscribe(&field, move |s, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change)
                        && let Some(p) = &mut s.preferences
                        && p.callout_errors[index].take().is_some()
                    {
                        cx.notify();
                    }
                })
                .detach();
                field
            })
        });
        let key_input = validated_input(
            settings_input(key_field, tr("类型，如 TODO"), w, cx),
            p.callout_errors[0],
            "callout-key-error",
            i,
        );
        let name_input = validated_input(
            settings_input(name_field, tr("名称，如 待办"), w, cx),
            p.callout_errors[1],
            "callout-name-error",
            i,
        );
        let list = self.book.read(cx).config.profiles[n].callouts.clone();
        let mut body = col().gap(px(15.)).child(
            panel(i)
                .child(explanation(
                    tr("自定义提示块"),
                    tr("例如输入 > [!TIP] 今日提示，然后在下一行用 > 继续正文。"),
                    i,
                ))
                .child(
                    row()
                        .gap(px(12.))
                        .items_start()
                        .child(grow().child(key_input))
                        .child(grow().child(name_input))
                        .child(
                            button("add-callout", tr("新增类型"), "plus", i, true).on_click(
                                cx.listener(move |s, _, w, cx| {
                                    let Some(p) = &s.preferences else { return };
                                    let Some([key_field, name_field]) = p.callout_fields.get()
                                    else {
                                        return;
                                    };
                                    let key = key_field.read(cx).value();
                                    let label = name_field.read(cx).value();
                                    let mut profile = s.book.read(cx).config.profiles[n].clone();
                                    match profile.add_callout(&key, &label) {
                                        Err(errors) => {
                                            let field = if errors[0].is_some() {
                                                key_field
                                            } else {
                                                name_field
                                            };
                                            field.update(cx, |state, cx| state.focus(w, cx));
                                            if let Some(p) = &mut s.preferences {
                                                p.callout_errors = errors;
                                            }
                                            cx.notify();
                                        }
                                        Ok(()) => {
                                            name_field.update(cx, |v, cx| v.set_value("", w, cx));
                                            key_field.update(cx, |v, cx| v.set_value("", w, cx));
                                            let item = profile.callouts.pop().unwrap();
                                            s.profile(n, |p| p.callouts.insert(0, item), cx);
                                            if let Some(p) = &mut s.preferences {
                                                p.invalidate();
                                            }
                                            s.success(tr("已新增提示块类型"), cx);
                                        }
                                    }
                                }),
                            ),
                        ),
                ),
        );
        let builtins = Profile::default().callouts;
        for (k, item) in list.into_iter().enumerate() {
            let Paint { fg, bg } = item.colors[dark as usize];
            let preview = row()
                .rounded(px(6.))
                .px(px(13.))
                .min_h(px(40.))
                .min_w_0()
                .flex_wrap()
                .gap(px(14.))
                .border_l_2()
                .border_color(rgb(fg))
                .bg(rgb(bg))
                .flex_1()
                .child(label(format!("[!{}]", item.key.to_uppercase()), 14., fg));
            let default = builtins
                .iter()
                .find(|b| b.key == item.key)
                .cloned()
                .unwrap_or_else(|| {
                    crate::domain::appearance::Callout::new(
                        &item.key,
                        &item.label,
                        0x5264dc,
                        0xb4c5ff,
                    )
                });
            let mut header = row()
                .gap(px(8.))
                .child(
                    strong(item.display_label().to_owned(), 16., i.text)
                        .min_w_0()
                        .truncate(),
                )
                .child(grow())
                .child(
                    tool(
                        format!("export-callout-{k}"),
                        "download",
                        tr("导出提示块"),
                        i,
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if let Some(item) =
                            s.book.read(cx).config.profiles[n].callouts.get(k).cloned()
                        {
                            s.export_section(Payload::Callout(item), w, cx);
                        }
                    })),
                )
                .child(
                    action(
                        format!("reset-callout-{k}"),
                        tr("重置"),
                        "rotate-ccw",
                        i.text,
                        i.highlight(),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.profile(
                            n,
                            |v| {
                                if let Some(c) =
                                    v.callouts.iter_mut().find(|c| c.key == default.key)
                                {
                                    c.colors[dark as usize] = default.colors[dark as usize];
                                }
                            },
                            cx,
                        );
                        if let Some(p) = &mut s.preferences {
                            p.picker = None;
                        }
                    })),
                );
            if !builtins.iter().any(|d| d.key == item.key) {
                header = header.child(
                    tool(
                        format!("remove-callout-{k}"),
                        "trash",
                        tr("移除提示块样式，保留笔记原文"),
                        i,
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.profile(n, |v| v.callouts.retain(|d| d.key != item.key), cx);
                        if let Some(p) = &mut s.preferences {
                            p.invalidate();
                        }
                    })),
                );
            }
            body = body.child(
                panel(i)
                    .child(header)
                    .child(preview.flex_none().w_full())
                    .child(p.color_grid(
                        &[
                            (tr("文字"), Slot::Callout(k, false), fg),
                            (tr("背景"), Slot::Callout(k, true), bg),
                        ],
                        i,
                        cx,
                    )),
            );
        }
        body
    }
}
