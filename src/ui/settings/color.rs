//! The window theme uses one seed. Code and callout overrides are optional
//! per-mode decorations and keep their small, on-demand swatch popovers.
use super::*;
use crate::domain::{
    appearance::{Code, Paint},
    color::{Hsb, Tuning},
    presets::{self, GROUPS, Library, Scheme},
};
mod editor;
mod library;
mod picker;
mod value;
mod widgets;
pub(super) use editor::Draft;
pub(super) use picker::Picker;
use widgets::{action, color_button, modes, option, scheme_label, section_head};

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
    pub(super) fn code_colors(&self, p: &Preferences, i: Ink, cx: &mut Cx) -> Div {
        let (n, dark) = (p.target, p.dark);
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
                    .child(strong(tr("代码块"), 18., i.text))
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
                            .when(v.inline.is_some(), |line| {
                                line.child(pill("reset-inline", tr("还原颜色"), i, false).on_click(
                                    cx.listener(move |s, _, _, cx| {
                                        s.profile(n, |p| p.syntax[dark as usize].inline = None, cx);
                                        if let Some(p) = &mut s.preferences {
                                            p.invalidate();
                                        }
                                    }),
                                ))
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
    }
    pub(super) fn callouts(&self, p: &mut Preferences, i: Ink, w: &mut Window, cx: &mut Cx) -> Div {
        let (n, dark) = (p.target, p.dark);
        let [key_field, name_field] = p
            .callout_fields
            .get_or_init(|| std::array::from_fn(|_| cx.new(|cx| InputState::new(w, cx))));
        let key_input = settings_input(key_field, tr("类型，如 TODO"), w, cx);
        let name_input = settings_input(name_field, tr("名称，如 待办"), w, cx);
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
                                        Err(e) => s.msg(e.to_string(), cx),
                                        Ok(()) => {
                                            name_field.update(cx, |v, cx| v.set_value("", w, cx));
                                            key_field.update(cx, |v, cx| v.set_value("", w, cx));
                                            let item = profile.callouts.pop().unwrap();
                                            s.profile(n, |p| p.callouts.insert(0, item), cx);
                                            if let Some(p) = &mut s.preferences {
                                                p.invalidate();
                                            }
                                            s.msg(tr("已新增提示块类型"), cx);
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
                .child(strong(item.display_label().to_owned(), 16., fg))
                .child(label(format!("[!{}]", item.key.to_uppercase()), 14., fg));
            let mut header = row().gap(px(8.)).child(preview);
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
            body = body.child(panel(i).child(header).child(p.color_grid(
                &[
                    (tr("文字"), Slot::Callout(k, false), fg),
                    (tr("背景"), Slot::Callout(k, true), bg),
                ],
                i,
                cx,
            )));
        }
        body
    }
}
