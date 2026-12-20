//! One editor for the currently open swatch. Closed rows own no text inputs.
mod fields;
mod spectrum;

use super::{
    value::{Format, Hsb},
    *,
};
use crate::domain::appearance::on_color;
use component::popover::Popover;
use gpui_kit::base::Button;
pub(super) use spectrum::Pointer;

pub(in crate::ui::settings) struct Picker {
    slot: Slot,
    color: Hsb,
    format: Format,
    fields: Vec<(Entity<InputState>, Subscription)>,
    invalid: Option<usize>,
    pointer: Pointer,
    menu: bool,
    above: bool,
}

impl Picker {
    fn new(slot: Slot, color: u32, w: &mut Window, cx: &mut Cx) -> Self {
        let mut picker = Self {
            slot,
            color: Hsb::from_rgb(color),
            format: Format::Hex,
            fields: Vec::new(),
            invalid: None,
            pointer: Pointer::default(),
            menu: false,
            above: w.mouse_position().y > w.viewport_size().height / 2.,
        };
        picker.set_format(Format::Hex, w, cx);
        picker
    }

    fn panel(&self, i: Ink, cx: &Cx) -> Div {
        col()
            .gap(px(10.))
            .w_full()
            .font_family(font::FAMILY)
            .child(self.pointer.spectrum(self.color, None, i, cx))
            .child(self.inputs(i, cx))
            .on_scroll(|_, _, cx| cx.stop_propagation())
    }
}

fn sample(color: u32, size: f32) -> Div {
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(4.))
        .bg(rgb(color))
        .border_1()
        .border_color(rgba((on_color(color) << 8) | 0x26))
}

impl Preferences {
    pub(in crate::ui) fn dismiss_color(&mut self) -> bool {
        let Some(picker) = self.picker.as_mut() else {
            return false;
        };
        if picker.menu {
            picker.menu = false;
        } else {
            self.picker = None;
        }
        true
    }

    pub(super) fn swatch(
        &self,
        slot: Slot,
        name: &'static str,
        color: u32,
        i: Ink,
        cx: &Cx,
    ) -> Popover {
        let active = self.picker.as_ref().filter(|p| p.slot == slot);
        let anchor = if active.is_some_and(|p| p.above) {
            Anchor::BottomCenter
        } else {
            Anchor::TopCenter
        };
        let trigger = Button::new("color-trigger")
            .accessibility_label(format!("{name} #{color:06X}"))
            .child(
                row()
                    .control_id(format!("color-{slot:?}"))
                    .w(px(116.))
                    .h(px(32.))
                    .pl(px(5.))
                    .gap(px(8.))
                    .cursor_pointer()
                    .bg(rgb(i.paper))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(rgb(if active.is_some() { i.accent } else { i.border }))
                    .hover(move |s| s.border_color(rgb(i.accent)))
                    .child(sample(color, 21.))
                    .child(label(format!("#{color:06X}"), 14., i.text)),
            );
        let mut popover = Popover::new(SharedString::from(format!("palette-{slot:?}")))
            .trigger(trigger)
            .open(active.is_some())
            .anchor(anchor)
            .arrow(true)
            .offset(px(4.))
            .appearance(false)
            .bg(rgb(i.paper))
            .border_1()
            .border_color(rgb(i.border))
            .shadow_lg()
            .rounded(px(10.))
            .p(px(12.))
            .w(px(266.))
            .on_open_change(cx.listener(move |s, open: &bool, w, cx| {
                let Some(p) = &mut s.preferences else { return };
                if *open {
                    p.picker = Some(Picker::new(slot, color, w, cx));
                } else if p.picker.as_ref().is_some_and(|a| a.slot == slot) {
                    p.picker = None;
                }
                cx.notify();
            }));
        if let Some(picker) = active {
            popover = popover.child(picker.panel(i, cx));
        }
        popover
    }
}

impl Room {
    fn edit_picker(&mut self, cx: &mut Cx, edit: impl FnOnce(&mut Picker, &mut Cx)) {
        let Some(p) = &mut self.preferences else {
            return;
        };
        let Some(picker) = &mut p.picker else { return };
        let before = picker.color.rgb();
        edit(picker, cx);
        let next = picker.color.rgb();
        if next != before {
            let (target, dark, slot) = (p.target, p.dark, picker.slot);
            self.profile(target, |profile| slot.save(profile, dark, next), cx);
        }
        cx.notify();
    }
}
