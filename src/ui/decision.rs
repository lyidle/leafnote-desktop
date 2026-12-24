//! Confirm within the invoking window. Tray actions use an independent
//! desktop prompt so that a hidden workspace can stay hidden.
use gpui_kit::{
    component::{
        ActiveTheme as _, WindowExt,
        button::{Button, ButtonVariants},
    },
    prelude::FluentBuilder as _,
    *,
};

#[derive(Default)]
struct Pending {
    host: Option<AnyWindowHandle>,
    inline: Option<Entity<Prompt>>,
    prior_focus: Option<FocusHandle>,
    #[cfg(all(feature = "qa", debug_assertions))]
    extent: Size<Pixels>,
}
impl Global for Pending {}

#[cfg(any(test, all(feature = "qa", debug_assertions)))]
pub(super) fn current(cx: &App) -> AnyWindowHandle {
    cx.global::<Pending>().host.expect("confirmation host")
}

#[cfg(all(feature = "qa", debug_assertions))]
pub(super) fn preferred(cx: &App) -> Size<Pixels> {
    cx.global::<Pending>().extent
}

pub(super) fn inline(w: &Window, cx: &App) -> bool {
    cx.try_global::<Pending>()
        .is_some_and(|p| p.inline.is_some() && p.host == Some(w.window_handle()))
}

pub(super) fn raise(cx: &mut App) -> bool {
    let Some(pending) = cx.try_global::<Pending>() else {
        return false;
    };
    if let Some(window) = pending.host {
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, w, _| w.activate_window());
        });
    }
    true
}

pub(super) fn shield(w: &Window, cx: &App) -> Option<Div> {
    let pending = cx.try_global::<Pending>()?;
    let layer = div().absolute().inset_0().occlude().overflow_hidden();
    if let Some(prompt) = &pending.inline
        && pending.host == Some(w.window_handle())
    {
        return Some(layer.child(prompt.clone()));
    }
    Some(layer.on_mouse_down(MouseButton::Left, |_, _, cx| {
        raise(cx);
        cx.stop_propagation();
    }))
}

fn fit(work: Bounds<Pixels>, requested: Size<Pixels>) -> Bounds<Pixels> {
    let size = size(
        requested.width.min(work.size.width),
        requested.height.min(work.size.height),
    );
    Bounds::new(
        work.origin
            + point(
                (work.size.width - size.width) / 2.,
                (work.size.height - size.height) / 2.,
            ),
        size,
    )
}

pub(super) fn desktop_options(size: Size<Pixels>, cx: &App) -> WindowOptions {
    let display = super::tray::prompt_display(cx).or_else(|| cx.primary_display());
    WindowOptions {
        window_bounds: display
            .as_ref()
            .map(|d| WindowBounds::Windowed(fit(d.visible_bounds(), size))),
        display_id: display.map(|d| d.id()),
        titlebar: None,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..super::window_options()
    }
}

#[cfg(test)]
mod tests {
    use super::{Question, fit};

    #[gpui_kit::test]
    fn wrapped_details_expand_the_dialog_only_until_the_scroll_limit(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.update(|cx| {
            let mut q = Question {
                title: "Title",
                detail: "Short".into(),
                accept: "OK",
                alternative: None,
            };
            let short = q.size(px(480.), cx);
            q.detail = "Save changes to the file? ".repeat(5);
            let wide = q.size(px(480.), cx);
            let narrow = q.size(px(270.), cx);
            assert!(wide.height > short.height && narrow.height >= wide.height);
            q.detail = "A long name\n".repeat(100);
            assert_eq!(q.size(px(480.), cx).height, px(306.));
        });
    }
    use gpui_kit::{Bounds, point, px, size};
    #[test]
    fn desktop_dialog_fits_the_work_area_on_either_side_of_primary() {
        for x in [-1520., 1920.] {
            let area = Bounds::new(point(px(x), px(-48.)), size(px(680.), px(250.)));
            let dialog = fit(area, size(px(480.), px(300.)));
            assert_eq!(dialog.left(), px(x + 100.));
            assert_eq!(dialog.top(), area.top());
            assert_eq!(dialog.bottom(), area.bottom());
            assert_eq!(fit(area, size(px(1024.), px(600.))), area);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Answer {
    Alternative,
    Cancel,
    Accept,
}

pub(super) struct Question {
    pub title: &'static str,
    pub detail: String,
    pub accept: &'static str,
    pub alternative: Option<&'static str>,
}

struct Prompt {
    extent: Size<Pixels>,
    inline: bool,
    enter: super::motion::Motion,
    question: Question,
    buttons: [FocusHandle; 3],
    result: async_channel::Sender<Answer>,
}

impl Question {
    fn size(&self, available: Pixels, cx: &App) -> Size<Pixels> {
        let width = available.clamp(px(1.), px(480.));
        // Match the detail style and subtract the card insets. Leave a little
        // room for word wrapping, glyph fallback and fractional display scaling.
        let content = (width - px(50.)).max(px(20.));
        let mut wrapper = cx
            .text_system()
            .line_wrapper(font(super::font::family(cx)), px(14.));
        let mut lines = 0usize;
        for line in self.detail.lines() {
            lines += 1 + wrapper
                .wrap_line(
                    &[LineFragment::text(line)],
                    content,
                    IndentAdjustment::NoIndent,
                )
                .take(7)
                .count();
            if lines >= 8 {
                break;
            }
        }
        size(
            width,
            px(180. + lines.saturating_sub(2).min(6) as f32 * 21.),
        )
    }

    pub(super) fn open(
        self,
        owner: Option<AnyWindowHandle>,
        cx: &mut App,
        done: impl FnOnce(Answer, &mut App) + 'static,
    ) {
        if raise(cx) {
            return;
        }
        cx.set_global(Pending::default());
        let (tx, rx) = async_channel::bounded(1);
        let size = self.size(px(480.), cx);
        let build = move |w: &mut Window, cx: &mut App| {
            if owner.is_some() {
                w.clear_notifications(cx);
            }
            let buttons = std::array::from_fn(|_| cx.focus_handle());
            // Default to saving changes, but never to an irreversible exit.
            let default = if self.alternative.is_some() {
                Answer::Accept
            } else {
                Answer::Cancel
            };
            let prior_focus = w.focused(cx);
            let pending = cx.global_mut::<Pending>();
            pending.host = Some(w.window_handle());
            pending.prior_focus = prior_focus;
            #[cfg(all(feature = "qa", debug_assertions))]
            {
                pending.extent = size;
            }
            buttons[default as usize].focus(w, cx);
            cx.new(|_| Prompt {
                extent: size,
                question: self,
                buttons,
                inline: owner.is_some(),
                enter: Default::default(),
                result: tx,
            })
        };
        // The caller may still be rendering or handling input in the owner.
        let opening = if let Some(owner) = owner {
            cx.defer(move |cx| {
                if let Ok(panel) = owner.update(cx, |_, w, cx| build(w, cx)) {
                    cx.global_mut::<Pending>().inline = Some(panel);
                    cx.refresh_windows();
                }
            });
            None
        } else {
            let options = desktop_options(size, cx);
            let activate = options.focus && options.show;
            Some(gpui_kit::open_window(options, cx, move |w, cx| {
                #[cfg(target_os = "linux")]
                crate::linux::use_app_title(w, false);
                w.set_window_title(super::lifecycle::name());
                if activate {
                    w.activate_window();
                }
                build(w, cx)
            }))
        };
        cx.refresh_windows();
        let closed = owner.map(|host| {
            cx.on_window_closed(move |cx, id| {
                if host.window_id() == id {
                    cx.global_mut::<Pending>().inline.take();
                }
            })
        });
        cx.spawn(async move |cx| {
            if let Some(opening) = opening
                && let Err(error) = opening.await
            {
                cx.update(|cx| super::failure::show(None, error.to_string(), cx));
            }
            // Dropping the last view (including OS close) cancels the question.
            let answer = rx.recv().await.unwrap_or(Answer::Cancel);
            drop(closed);
            cx.update(|cx| {
                let pending = cx.remove_global::<Pending>();
                if let (Some(owner), Some(focus)) = (owner, pending.prior_focus) {
                    let _ = owner.update(cx, |_, w, cx| focus.focus(w, cx));
                }
                cx.refresh_windows();
                done(answer, cx);
            });
        })
        .detach();
    }
}

impl Prompt {
    fn finish(&self, answer: Answer, w: &mut Window) {
        let _ = self.result.try_send(answer);
        if !self.inline {
            w.remove_window();
        }
    }
}

impl Render for Prompt {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.enter.set(true);
        let level = self.enter.frame(w, cx);
        let colors = &cx.theme().colors;
        let q = &self.question;
        let cancel = crate::i18n::tr("取消");
        let button = |id: &'static str, label: &'static str, answer| {
            Button::new(id)
                .label(label)
                .track_focus(&self.buttons[answer as usize])
                .on_click(cx.listener(move |s, _, w, _| s.finish(answer, w)))
        };
        let content = div()
            .id("decision-body")
            .debug_selector(|| "decision-body".into())
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .border_1()
            .border_color(colors.border)
            .bg(colors.background)
            .text_color(colors.foreground)
            .font_family(super::font::family(cx))
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                let m = e.keystroke.modifiers;
                if m.alt || m.platform || m.control {
                    return;
                }
                let all = [Answer::Alternative, Answer::Cancel, Answer::Accept];
                let choices = &all[usize::from(s.question.alternative.is_none())..];
                let index = choices
                    .iter()
                    .position(|&a| s.buttons[a as usize].is_focused(w));
                match (e.keystroke.key.as_str(), index) {
                    ("escape", _) if !m.shift => s.finish(Answer::Cancel, w),
                    ("enter" | "space", Some(i)) if !m.shift && !e.is_held => {
                        s.finish(choices[i], w)
                    }
                    ("tab", Some(i)) => {
                        let delta = if m.shift { choices.len() - 1 } else { 1 };
                        let choice = choices[(i + delta) % choices.len()];
                        s.buttons[choice as usize].focus(w, cx);
                    }
                    _ => return,
                }
                w.prevent_default();
                cx.stop_propagation();
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p(px(20.))
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(q.title),
                    )
                    .child(
                        div()
                            .id("decision-detail")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .text_color(colors.muted_foreground)
                            .text_size(px(14.))
                            .line_height(px(21.))
                            .child(q.detail.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .flex_wrap()
                            .gap(px(10.))
                            .flex_shrink_0()
                            .children(q.alternative.map(|text| {
                                button("alternative", text, Answer::Alternative)
                                    .danger()
                                    .outline()
                            }))
                            .child(
                                button("cancel", cancel, Answer::Cancel)
                                    .when(q.alternative.is_none(), |v| v.primary()),
                            )
                            .child(button("confirm", q.accept, Answer::Accept).map(|v| {
                                if q.alternative.is_some() {
                                    v.primary()
                                } else {
                                    v.danger().outline()
                                }
                            })),
                    ),
            );
        if !self.inline {
            return div()
                .size_full()
                .bg(colors.background)
                .child(content.opacity(level));
        }
        let width = (w.viewport_size().width - px(24.)).clamp(px(1.), px(480.));
        if self.extent.width != width {
            self.extent = self.question.size(width, cx);
        }
        let bounds = self.extent;
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(12.))
            .bg(rgba(0x10182752))
            .opacity(level)
            .child(
                div()
                    .w(bounds.width)
                    .h(bounds.height)
                    .max_w(relative(1.))
                    .max_h(relative(1.))
                    .rounded(px(14.))
                    .shadow_lg()
                    .child(content.rounded(px(14.))),
            )
    }
}
