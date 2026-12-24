//! Brief feedback stays centred in the originating window. The root toast
//! manager owns focus, timers, transitions and replacement by severity.
use gpui_kit::{
    component::{ActiveTheme as _, WindowExt, notification::Notification},
    *,
};

pub(super) enum Message {
    Done(String),
    Warning(String),
    Error(String),
}

impl Message {
    pub(super) fn display(self, w: &mut Window, cx: &mut App) {
        let (slot, icon, color, text) = match self {
            Self::Done(text) => ("done", "check", 0x45b82b, text),
            Self::Warning(text) => ("warning", "", 0xe89a13, text),
            Self::Error(text) => ("error", "x", 0xe5484d, text),
        };
        let mut short = text.chars().take(140).collect::<String>();
        if short.len() < text.len() {
            short.push('…');
        }
        let text: SharedString = short
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .into();
        if text.is_empty() {
            return;
        }

        // Measure once with the same typeface as the message. A short confirmation
        // should occupy only its contents, not the whole notification stack.
        let mut style = w.text_style();
        style.font_family = cx.theme().font_family.clone();
        let line =
            w.text_system()
                .shape_line(text.clone(), px(14.), &[style.to_run(text.len())], None);
        let width = (line.width().ceil() + px(56.))
            .min(cx.theme().notification.width)
            .min((w.viewport_size().width - px(24.)).max(px(0.)));
        let note = Notification::new()
            .id1::<Message>(slot)
            .placement(Anchor::TopCenter)
            .autohide(true)
            .w(width)
            .max_w(relative(1.))
            .mx_auto()
            .rounded(px(9.))
            .border_0()
            .px(px(14.))
            .py(px(9.))
            .content(move |_, _, cx| {
                let mut mark = div()
                    .size(px(16.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgb(color))
                    .text_color(white());
                if icon.is_empty() {
                    mark = mark
                        .text_size(px(13.))
                        .font_weight(FontWeight::BOLD)
                        .child("!");
                } else {
                    mark = mark.child(
                        svg()
                            .path(format!("icons/{icon}.svg"))
                            .size(px(12.))
                            .text_color(white()),
                    );
                }
                div()
                    .debug_selector(|| "message-content".into())
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(cx.theme().colors.foreground)
                    .font_family(style.font_family.clone())
                    .text_size(px(14.))
                    .line_height(px(22.))
                    .child(mark)
                    .child(div().min_w_0().line_clamp(4).child(text.clone()))
                    .into_any_element()
            });
        w.defer(cx, move |w, cx| w.push_notification(note, cx));
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::Message;
    use gpui_kit::{
        AppContext, Empty, TestAppContext, VisualTestContext, base::Root, component::WindowExt, px,
        size, test::TestWindowExt,
    };

    #[gpui_kit::test]
    fn messages_fit_content_replace_in_place_and_keep_focus(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let origin = cx.open_window(size(px(330.), px(240.)), |w, cx| {
            let view = cx.new(|_| Empty);
            Root::new(view, w, cx)
        });
        let mut cx = VisualTestContext::from_window(origin.into(), cx);
        let editor = cx.update(|w, cx| {
            cx.set_reduce_motion(true);
            w.activate_window();
            let editor = cx.focus_handle();
            editor.focus(w, cx);
            editor
        });
        let mut show = |text| {
            cx.update(|w, cx| Message::Done(text).display(w, cx));
            for _ in 0..3 {
                cx.run_until_parked();
                cx.update(|w, cx| {
                    w.simulate_next_frame(cx);
                    w.render_frame(cx);
                });
            }
            cx.update(|w, cx| {
                assert!(editor.is_focused(w));
                assert_eq!(w.notifications(cx).len(), 1);
            });
            let bounds = cx.debug_bounds("message-content").unwrap();
            assert!((bounds.center().x - px(165.)).abs() < px(2.), "{bounds:?}");
            assert!(bounds.origin.y < px(80.));
            bounds.size
        };
        let short = show("Saved".into());
        assert!(short.width < px(125.));
        assert_eq!(show("Saved".into()), short);
        let long = show("Saved a copy of this note. ".repeat(10));
        assert!(long.width > short.width && long.width <= px(306.));
        assert!(long.height > short.height && long.height <= px(88.));

        cx.update(|w, cx| {
            Message::Warning("Check".into()).display(w, cx);
            Message::Error("Failed".into()).display(w, cx);
        });
        cx.run_until_parked();
        cx.update(|w, cx| assert_eq!(w.notifications(cx).len(), 3));
        for seconds in [6, 1] {
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(seconds));
            cx.run_until_parked();
        }
        cx.update(|w, cx| {
            assert!(w.notifications(cx).is_empty());
            assert!(editor.is_focused(w));
        });
    }
}
