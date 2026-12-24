use super::*;
use crate::ui::popup::MenuHint as _;
use gpui_kit::base::ElementExt;
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
enum Track {
    Plane,
    Hue,
    Contrast,
}

/// Pointer geometry and capture last as long as the open editor, including the
/// interval between a press and the next paint.
#[derive(Default, Clone)]
pub(in crate::ui::settings::color) struct Pointer(Rc<Gesture>);

#[derive(Default)]
struct Gesture {
    bounds: [Cell<Bounds<Pixels>>; 3],
    drag: Cell<Option<Track>>,
}

fn gradient(a: u32, b: u32) -> Background {
    linear_gradient(
        90.,
        linear_color_stop(rgb(a), 0.),
        linear_color_stop(rgb(b), 1.),
    )
}

fn thumb(color: u32) -> Div {
    div()
        .absolute()
        .size(px(14.))
        .ml(px(-7.))
        .mt(px(-7.))
        .rounded_full()
        .bg(rgb(color))
        .border_2()
        .border_color(rgb(0xffffff))
        .shadow_md()
}

impl Track {
    fn at(self, seed: Hsb, bounds: Bounds<Pixels>, point: Point<Pixels>) -> Hsb {
        let x = ((point.x - bounds.left()) / bounds.size.width).clamp(0., 1.);
        match self {
            Self::Contrast => seed,
            Self::Hue => Hsb {
                hue: x * 360.,
                ..seed
            },
            Self::Plane => Hsb {
                saturation: x,
                brightness: 1. - ((point.y - bounds.top()) / bounds.size.height).clamp(0., 1.),
                ..seed
            },
        }
    }

    fn interactive(self, track: Div, pointer: &Pointer, theme: bool, cx: &Cx) -> Stateful<Div> {
        let pointer = pointer.0.clone();
        let drag = pointer.clone();
        // The theme editor stays mounted behind a swatch popover.
        let (id, name) = match self {
            Self::Plane => (
                if theme { "theme-plane" } else { "color-plane" },
                tr("饱和度与亮度"),
            ),
            Self::Hue => (if theme { "theme-hue" } else { "color-hue" }, tr("色相")),
            Self::Contrast => ("theme-contrast", tr("对比度")),
        };
        track
            .control_id(id)
            .relative()
            .cursor_pointer()
            .aria_label(name)
            .on_prepaint(move |area, _, _| pointer.bounds[self as usize].set(area))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, event: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    drag.drag.set(Some(self));
                    drag.move_thumb(s, event.position, w, cx);
                }),
            )
    }
}

impl Gesture {
    fn move_thumb(
        self: &Rc<Self>,
        room: &mut Room,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(track) = self.drag.get() else { return };
        let area = self.bounds[track as usize].get();
        if area.size.width <= px(0.) || area.size.height <= px(0.) {
            return;
        }
        if let Some(d) = room.preferences.as_mut().and_then(|p| p.draft.as_mut())
            && Rc::ptr_eq(self, &d.pointer.0)
        {
            match track {
                Track::Contrast => {
                    let x = ((position.x - area.left()) / area.size.width).clamp(0., 1.);
                    d.set_contrast((x * 200. - 100.).round() as i16, cx);
                }
                _ => d.set_seed(track.at(d.seed, area, position), w, cx),
            }
        } else {
            room.edit_picker(cx, |p, cx| {
                if !Rc::ptr_eq(self, &p.pointer.0) {
                    return;
                }
                let next = track.at(p.color, area, position);
                if next != p.color || p.invalid.is_some() {
                    p.color = next;
                    p.sync_fields(w, cx);
                }
            });
        }
    }
}

impl Pointer {
    pub(in crate::ui::settings::color) fn contrast(
        &self,
        pos: f32,
        i: Ink,
        cx: &Cx,
    ) -> Stateful<Div> {
        let bar = row()
            .w_full()
            .h(px(27.))
            .child(
                div()
                    .w_full()
                    .h(px(10.))
                    .rounded_full()
                    .bg(rgb(i.border))
                    .child(
                        div()
                            .h_full()
                            .w(relative(pos))
                            .rounded_full()
                            .bg(rgb(i.accent)),
                    ),
            )
            .child(thumb(i.accent).left(relative(pos)).top(relative(0.5)));
        Track::Contrast.interactive(bar, self, true, cx)
    }

    pub(in crate::ui::settings::color) fn spectrum(
        &self,
        color: Hsb,
        editor_height: Option<f32>,
        i: Ink,
        cx: &Cx,
    ) -> Div {
        let large = editor_height.is_some();
        let hue = Hsb::pure(color.hue).rgb();
        let plane = div()
            .w_full()
            .h(px(editor_height.unwrap_or(156.)))
            .rounded(px(6.))
            .bg(gradient(0xffffff, hue))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(6.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(rgba(0), 0.),
                        linear_color_stop(rgb(0), 1.),
                    ))
                    .border_1()
                    .border_color(rgba(0x0000000c)),
            )
            .child(
                thumb(color.rgb())
                    .left(relative(color.saturation))
                    .top(relative(1. - color.brightness)),
            );
        let mut rainbow = row().w_full().h(px(if large { 12. } else { 9. }));
        for n in 0..6 {
            let start = Hsb::pure(n as f32 * 60.).rgb();
            let end = Hsb::pure((n + 1) as f32 * 60.).rgb();
            let segment = div().flex_1().h_full().bg(gradient(start, end));
            rainbow = rainbow.child(match n {
                0 => segment.rounded_l(px(5.)),
                5 => segment.rounded_r(px(5.)),
                _ => segment,
            });
        }
        let band = row().h(px(26.)).flex_1().min_w_0().child(rainbow).child(
            thumb(hue)
                .left(relative(color.hue / 360.))
                .top(relative(0.5)),
        );
        let mut strip = row()
            .w_full()
            .gap(px(13.))
            .child(Track::Hue.interactive(band, self, large, cx));
        if !large {
            let hex = format!("#{:06X}", color.rgb());
            let copy = hit("color-copy", i)
                .aria_label(tr("复制颜色值"))
                .menu_hint(|w, cx| component::tooltip::Tooltip::new(tr("复制颜色值")).build(w, cx))
                .child(sample(color.rgb(), 26.))
                .on_click(cx.listener(move |s, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(hex.clone()));
                    s.success(tf("已复制 · {0}", &[&hex]), cx);
                }));
            strip = strip.child(copy);
        }
        col()
            .relative()
            .gap(px(if editor_height.is_some_and(|h| h > 150.) {
                14.
            } else {
                10.
            }))
            .child(Track::Plane.interactive(plane, self, large, cx))
            .child(strip)
            .child(self.capture(cx))
    }

    fn capture(&self, cx: &Cx) -> impl IntoElement + use<> {
        let drag = self.0.clone();
        let view = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, _, w, _| {
                // Capture outside the hitbox too. The cheap guards skip all
                // entity updates when the user is just hovering.
                let motion = drag.clone();
                let moved = view.clone();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                    if !phase.capture() || motion.drag.get().is_none() {
                        return;
                    }
                    if e.pressed_button != Some(MouseButton::Left) {
                        motion.drag.set(None);
                        return;
                    }
                    let _ = moved.update(cx, |room, cx| {
                        motion.move_thumb(room, e.position, w, cx);
                    });
                });
                w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                    if phase.capture() && e.button == MouseButton::Left && drag.drag.get().is_some()
                    {
                        let _ = view.update(cx, |room, cx| {
                            drag.move_thumb(room, e.position, w, cx);
                        });
                        drag.drag.set(None);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }
}
