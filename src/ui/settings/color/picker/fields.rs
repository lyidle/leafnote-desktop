use super::*;
use crate::ui::popup::MenuHint as _;
use component::Sizable;

impl Picker {
    pub(super) fn set_format(&mut self, format: Format, w: &mut Window, cx: &mut Cx) {
        self.menu = false;
        self.format = format;
        self.invalid = None;
        self.fields.clear();
        let values = self.color.fields(format);
        for (index, _) in format.channels().iter().enumerate() {
            let field = cx.new(|cx| InputState::new(w, cx).default_value(values[index].clone()));
            let watch = cx.subscribe_in(&field, w, Room::color_input);
            self.fields.push((field, watch));
        }
    }

    pub(super) fn sync_fields(&mut self, w: &mut Window, cx: &mut Cx) {
        self.invalid = None;
        for ((field, _), value) in self.fields.iter().zip(self.color.fields(self.format)) {
            if field.read(cx).value().as_ref() != value {
                field.update(cx, |s, cx| s.set_value(value, w, cx));
            }
        }
    }

    fn format_menu(&self, i: Ink, cx: &Cx) -> Popover {
        let text = if self.menu { i.highlight() } else { i.text };
        let trigger = Button::new("channel-format")
            .accessibility_label(tr("颜色格式"))
            .child(
                row()
                    .control_id("color-format")
                    .h(px(30.))
                    .gap(px(4.))
                    .cursor_pointer()
                    .child(label(self.format.name(), 13., text))
                    .child(icon("chevron-down", 13., i.sub)),
            );
        let mut menu = Popover::new("color-formats")
            .open(self.menu)
            .on_open_change(cx.listener(|s, open: &bool, _, cx| {
                s.edit_picker(cx, |picker, _| picker.menu = *open);
            }))
            .anchor(Anchor::BottomLeft)
            .appearance(false)
            .bg(rgb(i.paper))
            .border_1()
            .border_color(rgb(i.border))
            .rounded(px(8.))
            .shadow_md()
            .p(px(4.))
            .w(px(92.))
            .trigger(trigger);
        if self.menu {
            for format in Format::ALL {
                let on = self.format == format;
                let mut item = hit(format!("color-{}", format.name()), i)
                    .h(px(28.))
                    .w_full()
                    .px(px(8.))
                    .justify_between()
                    .child(label(
                        format.name(),
                        13.,
                        if on { i.highlight() } else { i.text },
                    ));
                if on {
                    item = item
                        .bg(rgb(i.tint()))
                        .child(icon("check", 13., i.highlight()));
                }
                menu = menu.child(item.on_click(cx.listener(move |s, _, w, cx| {
                    s.edit_picker(cx, |picker, cx| picker.set_format(format, w, cx));
                })));
            }
        }
        menu
    }

    pub(super) fn inputs(&self, i: Ink, cx: &Cx) -> Div {
        let mut inputs = row().w_full().gap(px(5.)).child(self.format_menu(i, cx));
        for (n, ((field, _), &channel)) in
            self.fields.iter().zip(self.format.channels()).enumerate()
        {
            let hex = self.format == Format::Hex;
            let invalid = self.invalid == Some(n);
            let mut cell = row()
                .control_id(format!("color-value-{n}"))
                .flex_1()
                .min_w_0()
                .h(px(30.))
                .px(px(if hex { 8. } else { 6. }))
                .gap(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(if invalid { i.danger() } else { i.border }))
                .in_focus(move |s| {
                    s.border_color(rgb(if invalid { i.danger() } else { i.accent }))
                });
            if !hex {
                cell = cell.child(label(channel, 12., i.sub));
            }
            if invalid {
                cell = cell.menu_hint(|w, cx| {
                    component::tooltip::Tooltip::new(tr("颜色值超出范围或格式有误")).build(w, cx)
                });
            }
            let input = crate::ui::popup::field(field)
                .aria_label(if hex {
                    tr("六位十六进制颜色")
                } else {
                    channel
                })
                .small()
                .appearance(false)
                .bordered(false)
                .focus_bordered(false)
                .p_0()
                .text_size(px(14.))
                .text_color(rgb(i.text));
            inputs = inputs.child(cell.child(grow().child(input)));
        }
        inputs
    }
}

impl Room {
    fn color_input(
        &mut self,
        field: &Entity<InputState>,
        event: &InputEvent,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(picker) = self.preferences.as_ref().and_then(|p| p.picker.as_ref()) else {
            return;
        };
        let Some(index) = picker.fields.iter().position(|(f, _)| f == field) else {
            return;
        };
        match event {
            InputEvent::Change => {
                let text = field.read(cx).value();
                self.edit_picker(cx, |picker, _| {
                    if let Some(value) = picker.color.edit(picker.format, index, &text) {
                        picker.color = value;
                        picker.invalid = None;
                    } else {
                        picker.invalid = Some(index);
                    }
                });
            }
            InputEvent::PressEnter { .. } if picker.invalid.is_some() => {
                self.msg(tr("颜色值超出范围或格式有误"), cx);
            }
            InputEvent::PressEnter { .. } => {
                if let Some(p) = &mut self.preferences {
                    p.dismiss_color();
                }
                cx.notify();
            }
            InputEvent::Blur => self.edit_picker(cx, |picker, cx| picker.sync_fields(w, cx)),
            InputEvent::Focus => {}
        }
    }
}
