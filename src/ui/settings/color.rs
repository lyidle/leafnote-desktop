//! The window theme uses one seed. Code and callout overrides are optional
//! per-mode decorations and keep their small, on-demand swatch popovers.
use super::*;
use crate::domain::{
    appearance::Paint,
    color::{Hsb, Tuning},
    presets::{self, GROUPS, Scheme},
};
mod code;
mod editor;
mod library;
mod picker;
mod value;
mod widgets;
pub(super) use code::CodeDraft;
pub(super) use editor::Draft;
pub(super) use picker::Picker;
use widgets::{color_button, modes, scheme_label, section_head};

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
    Appearance(usize),
}
impl Slot {
    fn save(self, syntax: &mut crate::domain::appearance::Syntax, i: Ink, c: u32) {
        match self {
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
    pub(super) fn callouts(&self, p: &mut Preferences, i: Ink, w: &mut Window, cx: &mut Cx) -> Div {
        let n = p.target;
        let dark = self.book.read(cx).config.profiles[n]
            .mode
            .dark(system_dark(w));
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
            tr("类型"),
            settings_input(key_field, tr("如 TODO"), w, cx),
            p.callout_errors[0],
            "callout-key-error",
            i,
        );
        let name_input = validated_input(
            tr("名称"),
            settings_input(name_field, tr("如 待办"), w, cx),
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
                    tool(format!("reset-callout-{k}"), "rotate-ccw", tr("重置"), i).on_click(
                        cx.listener(move |s, _, _, cx| {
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
                        }),
                    ),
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
