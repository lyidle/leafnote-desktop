//! Keep related errors together. Use the originating view for foreground
//! work and a bounded desktop report when running from the tray or at startup.
use crate::i18n::tr;
use gpui_kit::{
    component::{
        ActiveTheme as _, WindowExt,
        button::{Button, ButtonVariants},
        dialog::DialogId,
    },
    *,
};
use std::collections::VecDeque;

#[derive(Default)]
struct Reports {
    window: Option<AnyWindowHandle>,
    dialog: Option<DialogId>,
    opening: bool,
    entries: VecDeque<String>,
}
impl Global for Reports {}
struct Report {
    focus: Option<FocusHandle>,
}
const TITLE: &str = "墨页";

pub(super) fn interrupted(cx: &mut App) {
    show(
        None,
        tr("上次运行未正常结束，可能发生了强制退出或断电。可在「存储与迁移」中导出日志。")
            .to_owned(),
        cx,
    )
}
pub(super) fn show(owner: Option<AnyWindowHandle>, message: String, cx: &mut App) {
    if crate::incident::silent() || cx.is_test() {
        return;
    }
    cx.defer(move |cx| spawn(owner, message, cx));
}
fn spawn(owner: Option<AnyWindowHandle>, message: String, cx: &mut App) {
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
    let dialog = state.dialog;
    if let Some(handle) = state.window
        && handle
            .update(cx, |_, w, cx| {
                if let Some(id) = dialog {
                    // A hidden workspace must not reappear for a tray or startup error.
                    if owner != Some(handle) || !(cx.is_test() || super::tray::shown(w)) {
                        w.close_dialog_by_id(id, cx);
                        return false;
                    }
                } else {
                    w.activate_window();
                }
                w.refresh();
                true
            })
            .unwrap_or(false)
    {
        return;
    }
    let extent = size(px(480.), px(224.));
    if let Some(host) = owner
        && host
            .update(cx, |_, w, cx| {
                if !(cx.is_test() || super::tray::shown(w)) {
                    return false;
                }
                let report = cx.new(|_| Report { focus: None });
                let id = w.open_dialog(cx, move |d, w, _| {
                    let d = d.entrance(gpui_kit::component::dialog::DialogEntrance::Fade);
                    let height = extent
                        .height
                        .min((w.viewport_size().height - px(48.)).max(px(0.)));
                    d.centered()
                        .width(extent.width)
                        .p_0()
                        .close_button(false)
                        .overlay_closable(false)
                        .on_close(|_, _, cx| cx.set_global(Reports::default()))
                        .child(
                            div()
                                .w_full()
                                .h(height)
                                .overflow_hidden()
                                .child(report.clone()),
                        )
                });
                let state = cx.global_mut::<Reports>();
                state.window = Some(host);
                state.dialog = Some(id);
                true
            })
            .unwrap_or(false)
    {
        return;
    }
    let state = cx.global_mut::<Reports>();
    state.dialog = None;
    state.window = None;
    state.opening = true;
    let options = super::decision::desktop_options(extent, cx);
    let activate = options.focus && options.show;
    let task = gpui_kit::open_window(options, cx, move |w, cx| {
        #[cfg(target_os = "linux")]
        crate::linux::use_app_title(w, false);
        w.set_window_title(tr(TITLE));
        let state = cx.global_mut::<Reports>();
        state.window = Some(w.window_handle());
        state.opening = false;
        if activate {
            w.activate_window();
        }
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        cx.new(|_| Report { focus: Some(focus) })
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

fn dismiss(w: &mut Window, cx: &mut App) {
    if let Some(id) = cx.global::<Reports>().dialog {
        w.close_dialog_by_id(id, cx);
        cx.set_global(Reports::default());
    } else {
        w.remove_window();
    }
}

impl Render for Report {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let (bg, fg, sub, danger) = (
            colors.background,
            colors.foreground,
            colors.muted_foreground,
            colors.danger,
        );
        let entries = &cx.global::<Reports>().entries;
        let copied = entries.iter().cloned().collect::<Vec<_>>().join("\n\n");
        let mut body = div();
        if let Some(focus) = &self.focus {
            body = body
                .track_focus(focus)
                .border_1()
                .border_color(colors.border)
                .capture_key_down(|e: &KeyDownEvent, w, cx| {
                    if e.keystroke.key == "escape" {
                        cx.stop_propagation();
                        dismiss(w, cx);
                    }
                });
        }
        body.size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .text_color(fg)
            .overflow_hidden()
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
                            .flex_wrap()
                            .flex_shrink_0()
                            .gap(px(10.))
                            .child(Button::new("copy-incident").label(tr("复制详情")).on_click(
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
                                },
                            ))
                            .child(
                                Button::new("dismiss-incident")
                                    .primary()
                                    .label(tr("知道了"))
                                    .on_click(|_, w, cx| dismiss(w, cx)),
                            ),
                    ),
            )
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::{Reports, spawn};
    use gpui_kit::{
        App, AppContext, Empty, TestAppContext, base::Root, component::WindowExt, px, size,
    };

    #[gpui_kit::test]
    fn foreground_report_stays_in_its_owner_and_returns_focus(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let origin = cx.open_window(size(px(360.), px(230.)), |w, cx| {
            let view = cx.new(|_| Empty);
            Root::new(view, w, cx)
        });
        let host = origin.update(cx, |_, w, _| w.window_handle()).unwrap();
        cx.update(|cx| spawn(Some(host), "test".into(), cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        origin
            .update(cx, |_, w, cx| assert!(w.has_active_dialog(cx)))
            .unwrap();
        cx.simulate_keystrokes(host, "escape");
        cx.run_until_parked();
        origin
            .update(cx, |_, w, cx| assert!(!w.has_active_dialog(cx)))
            .unwrap();
        assert_eq!(cx.windows().len(), 1);
        cx.update(|cx| assert!(cx.global::<Reports>().entries.is_empty()));
    }

    #[gpui_kit::test]
    fn reports_have_one_independent_window_and_clear_on_dismiss(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let origin = cx.open_window(size(px(720.), px(520.)), |_, _| Empty);
        let post = |message: String, cx: &mut App| spawn(None, message, cx);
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
