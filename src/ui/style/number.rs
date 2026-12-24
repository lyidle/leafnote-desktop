//! The draft is local to the field. Commit once on blur (including Enter)
//! so partially typed numbers never reach the preferences or audio engine.
use super::*;
use gpui_kit::component::input::{InputEvent, InputState};

type Change = Box<dyn Fn(&i32, &mut Window, &mut App)>;

struct Draft {
    field: Entity<InputState>,
    value: i32,
    bounds: (i32, i32),
    change: Change,
}

fn parse(text: &str, current: i32, (min, max): (i32, i32)) -> i32 {
    text.parse::<i64>()
        .map(|v| v.clamp(min.into(), max.into()) as i32)
        .unwrap_or(current)
}

#[derive(IntoElement)]
struct Number {
    id: SharedString,
    value: i32,
    bounds: (i32, i32),
    change: Change,
}

pub(crate) fn number(
    id: impl Into<SharedString>,
    value: i32,
    bounds: (i32, i32),
    change: impl Fn(&i32, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    Number {
        id: id.into(),
        value,
        bounds,
        change: Box::new(change),
    }
}

impl RenderOnce for Number {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            value,
            bounds,
            change,
        } = self;
        let draft = w.use_keyed_state(id.clone(), cx, |w, cx| {
            let field = cx.new(|cx| {
                InputState::new(w, cx)
                    .default_value(value.to_string())
                    .validate(|s, _| {
                        s.len() <= 12
                            && s.strip_prefix('-')
                                .unwrap_or(s)
                                .bytes()
                                .all(|b| b.is_ascii_digit())
                    })
            });
            cx.subscribe_in(
                &field,
                w,
                |d: &mut Draft, field, event: &InputEvent, w, cx| match event {
                    InputEvent::PressEnter { .. } => w.blur(cx),
                    InputEvent::Blur => {
                        let next = parse(&field.read(cx).value(), d.value, d.bounds);
                        field.update(cx, |f, cx| f.set_value(next.to_string(), w, cx));
                        if next != d.value {
                            (d.change)(&next, w, cx);
                        }
                    }
                    _ => {}
                },
            )
            .detach();
            Draft {
                field,
                value,
                bounds,
                change: Box::new(|_, _, _| {}),
            }
        });
        let field = draft.update(cx, |d, cx| {
            d.change = change;
            if d.value != value || d.bounds != bounds {
                d.value = value;
                d.bounds = bounds;
                d.field
                    .update(cx, |f, cx| f.set_value(value.to_string(), w, cx));
            }
            d.field.clone()
        });
        let input = crate::ui::popup::field(&field)
            .appearance(false)
            .bordered(false)
            .focus_bordered(false)
            .p_0()
            .h(px(26.))
            .text_center()
            .text_size(px(14.));
        let focus = field.read(cx).focus_handle(cx);
        let active = focus.is_focused(w);
        let capture = focus;
        let mut wrap = div()
            .control_id(id)
            .key_context("NumberDraft")
            .h(px(26.))
            .w_full()
            .min_w_0()
            .rounded(px(4.))
            .capture_key_down(move |e, w, cx| {
                if e.keystroke.key == "escape" && !field.read(cx).is_composing() {
                    cx.stop_propagation();
                    w.prevent_default();
                    field.update(cx, |f, cx| f.set_value(value.to_string(), w, cx));
                    w.blur(cx);
                }
            })
            .on_mouse_down_out(move |_, w, cx| {
                if capture.is_focused(w) {
                    w.blur(cx);
                }
            });
        if active {
            use gpui_kit::component::ActiveTheme;
            wrap = wrap.bg(cx.theme().accent);
        }
        wrap.child(input)
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn partial_numbers_revert_and_bounds_allow_manual_precision() {
        for input in ["", "-", "x", "1.5"] {
            assert_eq!(parse(input, 68, (40, 200)), 68);
        }
        assert_eq!(parse("1", 68, (40, 200)), 40);
        assert_eq!(parse("999", 68, (40, 200)), 200);
        assert_eq!(parse("-73", 0, (-100, 100)), -73);
    }
}
