use super::*;
use crate::domain::appearance::{Padding, Typography};
#[derive(Clone, Copy, Debug)]
enum Area {
    Page,
    Callout,
    Inline,
}
impl Area {
    fn inset(self, t: &mut Typography) -> &mut Padding {
        match self {
            Self::Page => &mut t.page,
            Self::Callout => &mut t.callout,
            Self::Inline => &mut t.inline,
        }
    }
}
#[derive(Clone, Copy, Debug)]
enum Metric {
    Size,
    Leading,
    Gap,
    Inset(Area, usize),
}
impl Metric {
    fn limits(self) -> (u8, u8) {
        match self {
            Self::Size => (12, 42),
            Self::Leading => (0, 36),
            Self::Gap => (0, 48),
            Self::Inset(area, _) => (
                0,
                match area {
                    Area::Page => 96,
                    Area::Callout => 64,
                    Area::Inline => 24,
                },
            ),
        }
    }
    fn set(self, v: u8, t: &mut Typography) {
        match self {
            Self::Size => t.size = v,
            Self::Leading => t.leading = v,
            Self::Gap => t.gap = v,
            Self::Inset(area, n) => area.inset(t).set(n, v),
        }
    }
}
fn step(n: usize, metric: Metric, v: u8, i: Ink, cx: &Cx) -> Div {
    let (lo, hi) = metric.limits();
    stepper(
        format!("{metric:?}"),
        v.into(),
        (lo.into(), hi.into()),
        i,
        cx,
        move |s, next, cx| s.profile(n, |p| metric.set(next as u8, &mut p.typography), cx),
    )
}

pub(super) fn stepper(
    id: impl AsRef<str>,
    v: i32,
    (lo, hi): (i32, i32),
    i: Ink,
    cx: &Cx,
    change: impl Fn(&Room, i32, &mut Cx) + Copy + 'static,
) -> Div {
    let id = id.as_ref();
    let button = |op: i32| {
        let glyph = if op > 0 { "plus" } else { "minus" };
        let enabled = if op > 0 { v < hi } else { v > lo };
        let mut b = tool(
            format!("step-{glyph}-{id}"),
            glyph,
            if op > 0 {
                tr("增加，按住 Shift 加 5")
            } else {
                tr("减少，按住 Shift 减 5")
            },
            i,
        )
        .size(px(27.));
        if enabled {
            b = b.on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
                let delta = if w.modifiers().shift { 5 } else { 1 };
                change(s, (v + op * delta).clamp(lo, hi), cx);
            }));
        } else {
            b = b.opacity(0.32);
        }
        b
    };
    row()
        .gap(px(4.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgb(i.border))
        .p(px(2.))
        .child(button(-1))
        .child(label(v.to_string(), 15., i.text).w(px(30.)).text_center())
        .child(button(1))
}
impl Room {
    pub(super) fn spacing(&self, p: &Preferences, i: Ink, cx: &Cx) -> Div {
        let n = p.target;
        let t = &self.book.read(cx).config.profiles[n].typography;
        let mut body = col().gap(px(15.)).child(
            panel(i)
                .child(
                    row()
                        .child(strong(tr("正文"), 18., i.text))
                        .child(grow())
                        .child(
                            action(
                                "reset-metrics",
                                tr("重置排版"),
                                "rotate-ccw",
                                i.text,
                                i.highlight(),
                            )
                            .on_click(cx.listener(
                                move |s, _, _, cx| {
                                    s.profile(
                                        n,
                                        |p| {
                                            let defaults = Typography::default();
                                            p.typography.size = defaults.size;
                                            p.typography.leading = defaults.leading;
                                            p.typography.gap = defaults.gap;
                                        },
                                        cx,
                                    );
                                },
                            )),
                        ),
                )
                .child(
                    row().w_full().flex_wrap().gap(px(18.)).children(
                        [
                            (tr("字号"), Metric::Size, t.size),
                            (tr("行距"), Metric::Leading, t.leading),
                            (tr("换行间距"), Metric::Gap, t.gap),
                        ]
                        .into_iter()
                        .map(|(name, m, value)| {
                            row()
                                .gap(px(8.))
                                .child(label(name, 15., i.text))
                                .child(step(n, m, value, i, cx))
                        }),
                    ),
                )
                .child(
                    col()
                        .bg(rgb(i.bg))
                        .p(px(13.))
                        .rounded(px(8.))
                        .gap(px(f32::from(t.gap)))
                        .child(
                            label(tr("一页墨色，记下今天的想法。"), f32::from(t.size), i.text)
                                .line_height(px(t.line_height())),
                        )
                        .child(
                            label(tr("新的段落，从这里开始。"), f32::from(t.size), i.text)
                                .line_height(px(t.line_height())),
                        ),
                ),
        );
        for (area, title, padding) in [
            (Area::Page, tr("笔记区域内边距"), t.page),
            (Area::Callout, tr("提示块内边距"), t.callout),
            (Area::Inline, tr("行内代码内边距"), t.inline),
        ] {
            let mut fields = row().flex_wrap().gap(px(15.));
            for (k, name) in [tr("上"), tr("右"), tr("下"), tr("左")]
                .into_iter()
                .enumerate()
            {
                if padding.linked && k != 0 {
                    break;
                }
                fields = fields.child(
                    row()
                        .gap(px(5.))
                        .child(label(
                            if padding.linked { tr("四边") } else { name },
                            14.,
                            i.sub,
                        ))
                        .child(step(n, Metric::Inset(area, k), padding.sides[k], i, cx)),
                );
            }
            body = body.child(
                panel(i)
                    .child(
                        row()
                            .gap(px(6.))
                            .child(strong(title, 16., i.text))
                            .child(label("px", 13., i.sub))
                            .child(grow())
                            .child(
                                hit(format!("link-{area:?}"), i)
                                    .hover(move |s| s.bg(rgb(i.hover())))
                                    .h(px(30.))
                                    .gap(px(7.))
                                    .px(px(7.))
                                    .child(icon(
                                        if padding.linked { "link" } else { "unlink" },
                                        15.,
                                        i.highlight(),
                                    ))
                                    .child(label(
                                        if padding.linked {
                                            tr("四边联动")
                                        } else {
                                            tr("分别调整")
                                        },
                                        14.,
                                        i.highlight(),
                                    ))
                                    .child(switch(padding.linked, i))
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.profile(n, |p| area.inset(&mut p.typography).toggle(), cx)
                                    })),
                            )
                            .child(
                                action(
                                    format!("reset-{area:?}"),
                                    tr("重置"),
                                    "rotate-ccw",
                                    i.text,
                                    i.highlight(),
                                )
                                .on_click(cx.listener(
                                    move |s, _, _, cx| {
                                        s.profile(
                                            n,
                                            |p| {
                                                *area.inset(&mut p.typography) =
                                                    *area.inset(&mut Typography::default())
                                            },
                                            cx,
                                        )
                                    },
                                )),
                            ),
                    )
                    .child(fields),
            );
        }
        body.child(label(
            tr("联动时采用上边距的值。按住 Shift 点击加减，每次调整 5 像素。"),
            14.,
            i.sub,
        ))
    }
}
