//! Independent, movable report window. A burst of failures updates one window;
//! the originating view keeps its selection and unsaved state.
use crate::i18n::tr;
use gpui_kit::{
    component::{ActiveTheme as _, TitleBar},
    prelude::FluentBuilder,
    *,
};
use std::collections::VecDeque;

#[derive(Default)]
struct Reports {
    window: Option<AnyWindowHandle>,
    opening: bool,
    entries: VecDeque<String>,
}
impl Global for Reports {}
struct Report {
    focus: FocusHandle,
}
const TITLE: &str = "墨页";

pub(super) fn interrupted(cx: &mut App) {
    show(
        tr("上次运行未正常结束，可能发生了强制退出或断电。可在「存储与迁移」中导出日志。")
            .to_owned(),
        cx,
    )
}
pub(super) fn show(message: String, cx: &mut App) {
    if crate::incident::silent() || cx.is_test() {
        return;
    }
    cx.defer(move |cx| spawn(message, cx));
}
fn spawn(message: String, cx: &mut App) {
    if cx.try_global::<Reports>().is_none() {
        cx.set_global(Reports::default());
        cx.on_window_closed(|cx, id| {
            if cx
                .global::<Reports>()
                .window
                .is_some_and(|window| window.window_id() == id)
            {
                cx.set_global(Reports::default());
            }
        })
        .detach();
    }
    let state = cx.global_mut::<Reports>();
    let text = message.chars().take(2048).collect::<String>();
    if state.entries.front() != Some(&text) {
        state.entries.push_front(text);
        state.entries.truncate(8);
    }
    if state.opening {
        return;
    }
    if let Some(handle) = state.window
        && handle
            .update(cx, |_, w, _| {
                w.activate_window();
                w.refresh();
            })
            .is_ok()
    {
        return;
    }
    cx.global_mut::<Reports>().opening = true;
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(tr(TITLE).into()),
            ..TitleBar::title_bar_options()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(480.), px(280.)),
            cx,
        ))),
        window_min_size: Some(size(px(366.), px(226.))),
        ..TitleBar::window_options()
    };
    let task = gpui_kit::open_window(options, cx, move |w, cx| {
        let state = cx.global_mut::<Reports>();
        state.window = Some(w.window_handle());
        state.opening = false;
        w.activate_window();
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        cx.new(|_| Report { focus })
    });
    cx.spawn(async move |cx| {
        if task.await.is_err() {
            cx.update(|cx| {
                let message = cx.global::<Reports>().entries.front().cloned();
                cx.set_global(Reports::default());
                if let Some(text) = message {
                    crate::native_report::show(tr(TITLE), &text, tr("关闭窗口"));
                }
            })
        }
    })
    .detach();
}

impl Render for Report {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let (bg, fg, sub, accent, on, danger) = (
            colors.background,
            colors.foreground,
            colors.muted_foreground,
            colors.primary,
            colors.primary_foreground,
            colors.danger,
        );
        let entries = &cx.global::<Reports>().entries;
        let copied = entries.iter().cloned().collect::<Vec<_>>().join("\n\n");
        div()
            .track_focus(&self.focus)
            .capture_key_down(|e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    w.remove_window();
                }
            })
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .text_color(fg)
            .child(
                TitleBar::new()
                    .bg(bg)
                    .when(cfg!(target_os = "macos"), |v| {
                        v.window_controls(false).pl(px(78.))
                    })
                    .child(div().text_color(sub).text_size(px(13.)).child(tr(TITLE))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .px(px(22.))
                    .py(px(16.))
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(
                                svg()
                                    .path("icons/circle-alert.svg")
                                    .size(px(21.))
                                    .text_color(danger),
                            )
                            .child(tr("操作未完成")),
                    )
                    .child(
                        div()
                            .id("incident-details")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .text_size(px(14.))
                            .line_height(px(22.))
                            .children(entries.iter().enumerate().map(|(n, text)| {
                                div()
                                    .pb(px(8.))
                                    .text_color(if n == 0 { fg } else { sub })
                                    .child(text.clone())
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(14.))
                            .text_size(px(14.))
                            .child(
                                div()
                                    .id("copy-incident")
                                    .role(Role::Button)
                                    .tab_index(0)
                                    .cursor_pointer()
                                    .text_color(sub)
                                    .hover(move |s| s.text_color(accent))
                                    .child(tr("复制详情"))
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copied.clone(),
                                        ))
                                    }),
                            )
                            .child(
                                div()
                                    .id("dismiss-incident")
                                    .cursor_pointer()
                                    .role(Role::Button)
                                    .tab_index(0)
                                    .bg(accent)
                                    .text_color(on)
                                    .px(px(20.))
                                    .py(px(7.))
                                    .rounded(px(8.))
                                    .hover(|v| v.opacity(0.9))
                                    .child(tr("关闭窗口"))
                                    .on_click(|_, w, _| w.remove_window()),
                            ),
                    ),
            )
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::{Reports, spawn};
    use gpui_kit::{App, Empty, TestAppContext, px, size};
    #[gpui_kit::test]
    fn reports_have_one_independent_window_and_clear_on_dismiss(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let origin = cx.open_window(size(px(720.), px(520.)), |_, _| Empty);
        let post = |message: String, cx: &mut App| spawn(message, cx);
        cx.update(|cx| {
            for index in 0..10 {
                post(index.to_string(), cx);
            }
        });
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 2);
        let report = cx.update(|cx| cx.global::<Reports>().window.unwrap());
        assert_ne!(report.window_id(), origin.window_id());
        cx.update(|cx| {
            post("10".into(), cx);
            post("10".into(), cx);
            let entries = &cx.global::<Reports>().entries;
            assert_eq!(entries.len(), 8);
            assert_eq!(*entries.front().unwrap(), "10");
        });
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 2);
        cx.simulate_keystrokes(report, "escape");
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        assert_eq!(cx.windows()[0].window_id(), origin.window_id());
        cx.update(|cx| assert!(cx.global::<Reports>().entries.is_empty()));
    }
}
