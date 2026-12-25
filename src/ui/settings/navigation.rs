use super::*;

pub(super) fn sidebar(current: Page, i: Ink, w: &Window, cx: &mut Cx) -> (Div, &'static str) {
    let width = if i18n::tag() == "en" && w.viewport_size().width >= px(1024.) {
        224.
    } else if w.viewport_size().width < px(940.) {
        166.
    } else {
        180.
    };
    let top = hit("leave-settings", i)
        .h(px(43.))
        .px(px(10.))
        .gap(px(10.))
        .justify_start()
        .hover(move |s| s.bg(rgb(i.hover())))
        .child(icon("arrow-left", 17., i.text))
        .child(strong(tr("返回笔记"), 15., i.text).min_w_0().truncate())
        .on_click(cx.listener(|s, _, w, cx| s.command(Cmd::Settings, w, cx)));
    let mut list = col()
        .id("settings-nav")
        .gap(px(5.))
        .size_full()
        .pr(px(RAIL));
    let mut title = "";
    for (page, name, glyph) in PAGES {
        let name = tr(name);
        let active = page == current;
        if active {
            title = name;
        }
        let text = if active { i.highlight() } else { i.text };
        let mut item = hit(format!("prefs-{page:?}"), i)
            .hover(move |s| s.bg(rgb(i.hover())))
            .justify_start()
            .h(px(40.))
            .px(px(10.))
            .gap(px(10.))
            .child(icon(glyph, 16., if active { text } else { i.sub }))
            .child(
                label(name, 14., text)
                    .min_w_0()
                    .flex_1()
                    .line_height(px(17.))
                    .line_clamp(2),
            )
            .on_click(cx.listener(move |s, _, w, cx| {
                if let Some(p) = &mut s.preferences {
                    p.page = page;
                    p.invalidate();
                    if page == Page::Associations {
                        s.refresh_links(cx);
                    }
                    s.focus.focus(w, cx);
                    cx.notify();
                }
            }));
        if active {
            item = item.bg(rgb(i.tint()));
        }
        list = list.child(item);
    }
    let side = col()
        .w(px(width))
        .h_full()
        .flex_shrink_0()
        .bg(rgb(i.paper))
        .border_r_1()
        .border_color(rgb(i.border))
        .p(px(12.))
        .gap(px(6.))
        .child(top)
        .child(
            div()
                .mx(px(10.))
                .my(px(4.))
                .h(px(1.))
                .flex_shrink_0()
                .bg(rgb(i.border)),
        )
        .child(
            scroll_pane("settings-nav-bar", i, list)
                .flex_1()
                .mr(-px(12.)),
        );
    (side, title)
}
