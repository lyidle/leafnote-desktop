use super::*;
use crate::domain::appearance::on_color;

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
                Input::new(state)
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
        let mut quick = row().w_full().justify_between();
        for (n, color) in [
            0x5264dc, 0x1677ff, 0x0891b2, 0x059669, 0xe48c20, 0xe55754, 0xd34a97, 0x8952d9,
            0x525b70,
        ]
        .into_iter()
        .enumerate()
        {
            let selected = self.seed.rgb() == color;
            quick = quick.child(
                row()
                    .control_id(format!("quick-{n}"))
                    .role(Role::RadioButton)
                    .aria_label(format!("#{color:06X}"))
                    .aria_toggled(selected.into())
                    .size(px(if compact { 21. } else { 25. }))
                    .rounded_full()
                    .bg(rgb(color))
                    .cursor_pointer()
                    .justify_center()
                    .when(selected, |s| s.child(icon("check", 15., on_color(color))))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if let Some(d) = s.draft_mut() {
                            d.set_seed(Hsb::from_rgb(color), w, cx);
                        }
                    })),
            );
        }
        let invalid = self.invalid.contains(&true);
        let hint = if invalid {
            tr("请检查颜色数值和范围")
        } else {
            match format {
                Format::Hex => tr("输入六位色值，可包含 #"),
                Format::Hsb => tr("色相 0–360°，饱和度与亮度 0–100%"),
                Format::Rgb => tr("各通道范围 0–255"),
            }
        };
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
                        s.msg(tr("已复制当前颜色"), cx);
                    }),
                ),
            ))
            .child(fields)
            .child(label(hint, 12., if invalid { i.danger() } else { i.sub }).line_height(px(18.)))
            .child(quick)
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
                .on_click(cx.listener(move |s, _, _, cx| {
                    if let Some(d) = s.draft_mut()
                        && d.tune.tone != n as u8
                    {
                        d.tune.tone = n as u8;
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
            div().child(field(
                "scheme-name",
                tr("为配色命名"),
                &self.name,
                false,
                i,
                cx,
            ))
        };
        let mut palette = row().h(px(34.)).w_full().gap(px(3.));
        for (n, color) in [
            i.text,
            i.accent,
            self.seed.themed(self.tune).rgb(),
            i.tint(),
            i.bg,
        ]
        .into_iter()
        .enumerate()
        {
            let band = div().h_full().flex_1().bg(rgb(color));
            palette = palette.child(match n {
                0 => band.rounded_l(px(7.)),
                4 => band.rounded_r(px(7.)),
                _ => band,
            });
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
                            .child(label(tr("实时预览"), 13., i.sub).flex_shrink_0())
                            .child(grow().child(name)),
                    )
                    .child(palette),
            )
            .child(strong(tr("外观模式"), 15., i.text))
            .child(modes(target, self.mode, i, compact, cx))
            .child(strong(tr("调色板风格"), 15., i.text))
            .child(tones)
            .child(
                hit("reverse-hue", i)
                    .aria_label(tr("反转色相"))
                    .aria_toggled(self.tune.flip.into())
                    .h(px(36.))
                    .w_full()
                    .justify_between()
                    .child(strong(tr("反转色相"), 14., i.text))
                    .child(switch(self.tune.flip, i))
                    .on_click(cx.listener(|s, _, _, cx| {
                        if let Some(d) = s.draft_mut() {
                            d.tune.flip = !d.tune.flip;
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
