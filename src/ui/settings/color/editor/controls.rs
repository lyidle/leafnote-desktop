use super::*;
use crate::ui::popup::MenuHint as _;

fn field(
    id: impl Into<SharedString>,
    name: &'static str,
    state: &Entity<InputState>,
    invalid: bool,
    i: Ink,
    cx: &Cx,
) -> Stateful<Div> {
    let border = if invalid { i.danger() } else { i.border };
    let focus = state.read(cx).focus_handle(cx);
    row()
        .control_id(id)
        .min_w_0()
        .w_full()
        .h(px(35.))
        .px(px(8.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgb(border))
        .bg(rgb(i.paper))
        .in_focus(move |s| s.border_color(rgb(if invalid { border } else { i.accent })))
        .on_mouse_down_out(move |e, w, cx| {
            if e.button == MouseButton::Left && focus.is_focused(w) {
                w.blur(cx);
            }
        })
        .child(
            grow().child(
                crate::ui::popup::field(state)
                    .aria_label(name)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .p_0()
                    .text_size(px(14.))
                    .text_color(rgb(i.text)),
            ),
        )
}

impl Draft {
    pub(super) fn spectrum(&self, i: Ink, compact: bool, cx: &Cx) -> Div {
        let format = self.format();
        let mut formats = row().flex_1().min_w_0().gap(px(4.));
        for (n, value) in Format::ALL.into_iter().enumerate() {
            formats = formats.child(
                option(format!("fmt-{n}"), value.name(), "", i, format == value)
                    .h(px(32.))
                    .px(px(3.))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if let Some(d) = s.draft_mut()
                            && d.format() != value
                        {
                            d.tune.format = n as u8;
                            d.sync(w, cx);
                        }
                    })),
            );
        }
        let names: &[&'static str] = match format {
            Format::Hex => &[tr("十六进制")],
            Format::Hsb => &["H  °", "S  %", "B  %"],
            Format::Rgb => &["R", "G", "B"],
        };
        let mut fields = row().w_full().gap(px(9.));
        for (k, &name) in names.iter().enumerate() {
            fields = fields.child(
                col()
                    .gap(px(5.))
                    .min_w_0()
                    .flex_1()
                    .child(label(name, 12., i.sub))
                    .child(field(
                        format!("scheme-value-{k}"),
                        name,
                        &self.fields[k],
                        self.invalid[k],
                        i,
                        cx,
                    )),
            );
        }
        let invalid = self.invalid.contains(&true);
        panel(i)
            .when(compact, |s| s.flex_1().min_w_0().p(px(12.)))
            .when(!compact, |s| s.w(px(362.)).p(px(21.)))
            .gap(px(if compact { 8. } else { 14. }))
            .child(strong(tr("主要颜色"), 16., i.text))
            .child(
                self.pointer
                    .spectrum(self.seed, Some(if compact { 122. } else { 176. }), i, cx),
            )
            .child(row().w_full().gap(px(10.)).child(formats).child(
                color_button("copy-color", tr("复制"), "copy", i, false, compact).on_click(
                    cx.listener(|s, _, _, cx| {
                        let Some(d) = s.draft_mut() else { return };
                        if d.invalid.contains(&true) {
                            s.msg(tr("请检查颜色数值"), cx);
                            return;
                        }
                        let text = d.seed.formatted(d.format());
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        s.success(tr("已复制当前颜色"), cx);
                    }),
                ),
            ))
            .child(fields)
            .when(invalid, |s| {
                s.child(label(tr("请检查颜色数值和范围"), 12., i.danger()))
            })
    }

    pub(super) fn tuning(&self, target: usize, i: Ink, compact: bool, cx: &Cx) -> Div {
        let mut tones = row().w_full().gap(px(if compact { 4. } else { 6. }));
        for (n, title) in [tr("原色"), tr("柔和"), tr("鲜明"), tr("单色")]
            .into_iter()
            .enumerate()
        {
            tones = tones.child(
                option(
                    format!("tone{n}"),
                    title,
                    "",
                    i,
                    self.tune.tone as usize == n,
                )
                .px(px(3.))
                .on_click(cx.listener(move |s, _, w, cx| {
                    if let Some(d) = s.draft_mut()
                        && d.tune.tone != n as u8
                    {
                        d.tune.tone = n as u8;
                        s.dissolve(w, cx);
                        cx.notify();
                    }
                })),
            );
        }
        let mut contrast = row().w_full().gap(px(9.));
        for (dir, glyph) in [(-1, "minus"), (1, "plus")] {
            if dir == 1 {
                let pos = (f32::from(self.tune.contrast) + 100.) / 200.;
                contrast = contrast.child(grow().child(self.pointer.contrast(pos, i, cx)));
            }
            contrast = contrast.child(
                color_button(format!("contrast{dir}"), "", glyph, i, false, compact)
                    .aria_label(if dir == 1 {
                        tr("提高对比度")
                    } else {
                        tr("降低对比度")
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if let Some(d) = s.draft_mut() {
                            d.set_contrast(d.tune.contrast + dir * 5, cx);
                        }
                    })),
            );
        }
        let name = if presets::original(&self.previous).is_some() {
            strong(scheme_label(&self.previous), 16., i.text).truncate()
        } else {
            row()
                .gap(px(5.))
                .child(label("*", 14., i.danger()))
                .child(field(
                    "scheme-name",
                    tr("为配色命名"),
                    &self.name,
                    self.name_error.is_some(),
                    i,
                    cx,
                ))
        };
        let mut bar = row().h(px(34.)).w_full().gap(px(3.));
        for (n, c) in [i.text, i.accent, i.sub, i.tint(), i.bg, i.paper]
            .into_iter()
            .enumerate()
        {
            let name = [
                tr("正文颜色"),
                tr("强调色"),
                tr("辅助文字"),
                tr("选中底色"),
                tr("页面背景"),
                tr("卡片背景"),
            ][n];
            // The last sample is the card itself. A subtle keyline keeps
            // matching colors visible without changing their actual fill.
            let on = crate::domain::tones::on_color(c);
            let faint = crate::domain::tones::contrast(c, i.paper) < 1.4;
            let edge = crate::domain::color::blend(c, on, if faint { 18 } else { 4 });
            let group = SharedString::from(format!("preview-swatch-{n}"));
            let band = div()
                .h_full()
                .flex_1()
                .bg(rgb(c))
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(rgb(edge))
                .rounded(px(6.));
            bar = bar.child(
                band.control_id(format!("preview-color-{n}"))
                    .role(Role::Button)
                    .aria_label(name)
                    .cursor_pointer()
                    .group(group.clone())
                    .hover(move |s| s.border_color(rgb(on)))
                    .child(
                        svg()
                            .path("icons/pencil.svg")
                            .size(px(14.))
                            .text_color(rgb(on))
                            .invisible()
                            .group_hover(group, |v| v.visible()),
                    )
                    .menu_hint(move |w, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(format!("{name}  #{c:06X}"))
                            .build(w, cx)
                    })
                    .on_click(cx.listener(move |v, _, w, cx| v.refine_color(n, name, w, cx))),
            );
        }
        panel(i)
            .flex_1()
            .min_w_0()
            .gap(px(if compact { 9. } else { 15. }))
            .p(px(if compact { 12. } else { 21. }))
            .child(
                col()
                    .gap(px(10.))
                    .child(
                        row()
                            .h(px(35.))
                            .gap(px(12.))
                            .child(
                                action(
                                    "refine-color",
                                    tr("实时预览"),
                                    "pencil",
                                    i.sub,
                                    i.highlight(),
                                )
                                .px_0()
                                .on_click(
                                    cx.listener(|v, _, w, cx| {
                                        v.refine_color(1, tr("强调色"), w, cx)
                                    }),
                                ),
                            )
                            .child(grow().child(name)),
                    )
                    .children(
                        self.name_error
                            .clone()
                            .map(|msg| label(msg, 12., i.danger())),
                    )
                    .child(bar),
            )
            .child(strong(tr("外观模式"), 15., i.text))
            .child(modes(target, self.mode, i, compact, cx))
            .child(strong(tr("调色板风格"), 15., i.text))
            .child(tones)
            .child(
                row()
                    .control_id("reverse-hue")
                    .cursor_pointer()
                    .aria_label(tr("反转色相"))
                    .aria_toggled(self.tune.flip.into())
                    .h(px(36.))
                    .w_full()
                    .justify_between()
                    .child(strong(tr("反转色相"), 14., i.text))
                    .child(switch(self.tune.flip, i))
                    .on_click(cx.listener(|s, _, w, cx| {
                        if let Some(d) = s.draft_mut() {
                            d.tune.flip = !d.tune.flip;
                            s.dissolve(w, cx);
                            cx.notify();
                        }
                    })),
            )
            .child(
                row()
                    .justify_between()
                    .child(strong(tr("对比度"), 14., i.text))
                    .child(strong(format!("{}%", self.tune.contrast), 13., i.accent)),
            )
            .child(contrast)
    }
}

impl Room {
    fn refine_color(&mut self, n: usize, title: &'static str, w: &mut Window, cx: &mut Cx) {
        let (ink, dark) = self.ink(w, cx);
        let Some(d) = self.draft_mut() else {
            return;
        };
        let mut tune = d.tune;
        tune.overrides[dark as usize][n] = None;
        let natural = Ink::seed(d.seed.rgb(), tune, presets::original(&d.previous), dark);
        let values = |i: Ink| [i.text, i.accent, i.sub, i.tint(), i.bg, i.paper];
        let owner = cx.weak_entity();
        crate::ui::swatch::open(
            title,
            values(ink)[n],
            values(natural)[n],
            w,
            cx,
            move |value, w, cx| {
                let _ = owner.update(cx, |v, cx| {
                    let Some(d) = v.draft_mut() else {
                        return;
                    };
                    d.tune.overrides[dark as usize][n] = value;
                    cx.notify();
                    v.dissolve(w, cx);
                });
            },
        );
    }
}
