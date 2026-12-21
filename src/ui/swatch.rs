//! Short-lived color editor. No settings are changed until the user confirms.
use gpui_kit::{
    component::{
        ActiveTheme as _, WindowExt,
        input::{InputEvent, InputState},
        slider::{Slider, SliderEvent, SliderState},
    },
    *,
};

use crate::i18n::tr;
struct Swatch {
    original: u32,
    automatic: u32,
    current: u32,
    reset: bool,
    invalid: bool,
    hex: Entity<InputState>,
    channels: [Entity<SliderState>; 3],
}

fn channel(color: u32, n: usize) -> f32 {
    ((color >> (16 - 8 * n)) & 255) as f32
}
fn parse(value: &str) -> Option<u32> {
    let t = value.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    (t.len() == 6 && t.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(t, 16).ok())
        .flatten()
}
impl Swatch {
    fn new(original: u32, automatic: u32, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let hex = cx.new(|cx| InputState::new(w, cx).default_value(format!("#{original:06X}")));
        let channels = std::array::from_fn(|n| {
            cx.new(|_| {
                SliderState::new()
                    .min(0.)
                    .max(255.)
                    .step(1.)
                    .default_value(channel(original, n))
            })
        });
        cx.subscribe_in(&hex, w, |s, field, event: &InputEvent, w, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            if let Some(next) = parse(field.read(cx).value().as_str()) {
                if next != s.current {
                    s.current = next;
                    s.reset = false;
                    for (n, ch) in s.channels.iter().enumerate() {
                        ch.update(cx, |c, cx| c.set_value(channel(next, n), w, cx));
                    }
                }
                s.invalid = false;
            } else {
                s.invalid = true;
            }
            cx.notify();
        })
        .detach();
        for (n, ch) in channels.iter().enumerate() {
            cx.subscribe_in(ch, w, move |s, _, event: &SliderEvent, w, cx| {
                if let SliderEvent::Change(value) = event {
                    let shift = 16 - 8 * n;
                    s.current =
                        (s.current & !(255 << shift)) | ((value.start().round() as u32) << shift);
                    s.reset = false;
                    s.invalid = false;
                    s.hex.update(cx, |f, cx| {
                        f.set_value(format!("#{:06X}", s.current), w, cx)
                    });
                    cx.notify();
                }
            })
            .detach();
        }
        Self {
            original,
            automatic,
            current: original,
            reset: false,
            invalid: false,
            hex,
            channels,
        }
    }
}
impl Render for Swatch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let i = cx.theme().colors;
        let mut body = div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(13.))
            .child(
                div()
                    .w_full()
                    .h(px(68.))
                    .flex()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(i.border)
                    .child(
                        div()
                            .h_full()
                            .flex_1()
                            .rounded_l(px(9.))
                            .bg(rgb(self.original)),
                    )
                    .child(
                        div()
                            .h_full()
                            .flex_1()
                            .rounded_r(px(9.))
                            .bg(rgb(self.current)),
                    ),
            )
            .child(crate::ui::popup::field(&self.hex).aria_label("HEX"));
        for (n, ch) in self.channels.iter().enumerate() {
            let name = ["R", "G", "B"][n];
            body = body.child(
                div()
                    .flex()
                    .gap(px(14.))
                    .items_center()
                    .text_color(i.foreground)
                    .child(name)
                    .child(
                        div()
                            .flex_1()
                            .child(Slider::new(ch).accessibility_label(name)),
                    )
                    .child(
                        div()
                            .w(px(32.))
                            .text_right()
                            .child(format!("{:.0}", channel(self.current, n))),
                    ),
            );
        }
        let accent = i.primary;
        body.child(
            div()
                .flex()
                .justify_between()
                .text_size(px(13.))
                .child(div().text_color(i.danger).child(if self.invalid {
                    tr("请检查颜色数值")
                } else {
                    ""
                }))
                .child(
                    div()
                        .id("reset-swatch")
                        .debug_selector(|| "reset-swatch".into())
                        .cursor_pointer()
                        .text_color(if self.reset {
                            accent
                        } else {
                            i.muted_foreground
                        })
                        .hover(move |s| s.text_color(accent))
                        .child(if self.reset {
                            tr("使用自动配色")
                        } else {
                            tr("恢复自动配色")
                        })
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.reset = true;
                            s.invalid = false;
                            s.current = s.automatic;
                            for (n, ch) in s.channels.iter().enumerate() {
                                ch.update(cx, |v, cx| v.set_value(channel(s.current, n), w, cx));
                            }
                            s.hex.update(cx, |v, cx| {
                                v.set_value(format!("#{:06X}", s.current), w, cx)
                            });
                            cx.notify();
                        })),
                ),
        )
    }
}
pub(super) fn open(
    name: &'static str,
    original: u32,
    automatic: u32,
    w: &mut Window,
    cx: &mut App,
    apply: impl Fn(Option<u32>, &mut Window, &mut App) + 'static,
) {
    if w.has_active_dialog(cx) {
        return;
    }
    let state = cx.new(|cx| Swatch::new(original, automatic, w, cx));
    let apply = std::rc::Rc::new(apply);
    w.open_alert_dialog(cx, move |d, _, _| {
        let state = state.clone();
        let apply = apply.clone();
        d.confirm()
            .title(name)
            .width(px(376.))
            .description(state.clone())
            .ok_text(tr("确认"))
            .cancel_text(tr("取消"))
            .on_ok(move |_, w, cx| {
                let s = state.read(cx);
                if s.invalid {
                    return false;
                }
                apply((!s.reset).then_some(s.current), w, cx);
                true
            })
    });
}

#[cfg(test)]
mod tests {
    use super::{channel, parse};
    #[test]
    fn exact_hex_and_channel_round_trip() {
        assert_eq!(parse("#0055FF"), Some(0x0055ff));
        assert_eq!([0, 1, 2].map(|n| channel(0x0055ff, n)), [0., 85., 255.]);
        for bad in ["", "fff", "+ff009", "#0080zz", "aabbccdd"] {
            assert_eq!(parse(bad), None);
        }
    }
}
