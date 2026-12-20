use super::*;

pub(super) fn scheme_label(name: &str) -> String {
    presets::original(name).map_or_else(|| name.to_owned(), |p| tr(p.name).to_owned())
}

pub(super) fn section_head(
    title: &'static str,
    detail: &'static str,
    i: Ink,
    compact: bool,
) -> Div {
    row()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap(px(if compact { 6. } else { 10. }))
        .child(
            col()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(strong(title, if compact { 20. } else { 23. }, i.text).truncate())
                .child(
                    label(detail, 12., i.sub)
                        .min_w_0()
                        .w_full()
                        .line_height(px(18.)),
                ),
        )
}

pub(super) fn action(
    id: impl Into<SharedString>,
    name: &'static str,
    glyph: &'static str,
    fg: u32,
    hover: u32,
) -> Stateful<Div> {
    let id = id.into();
    let mut a = row()
        .control_id(id.clone())
        .role(Role::Button)
        .aria_label(name)
        .group(id.clone())
        .cursor_pointer()
        .justify_center()
        .flex_shrink_0()
        .rounded(px(7.))
        .h(px(30.))
        .px(px(8.))
        .gap(px(5.))
        .text_size(px(12.))
        .text_color(rgb(fg))
        .hover(move |s| s.text_color(rgb(hover)));
    if !glyph.is_empty() {
        a = a.child(icon(glyph, 14., fg).group_hover(id, move |s| s.text_color(rgb(hover))));
    }
    if !name.is_empty() {
        a = a.child(div().min_w_0().truncate().child(name));
    }
    a
}

pub(super) fn color_button(
    id: impl Into<SharedString>,
    name: &'static str,
    glyph: &'static str,
    i: Ink,
    main: bool,
    compact: bool,
) -> Stateful<Div> {
    let fg = if main { i.inverse() } else { i.text };
    let bg = if main { i.accent } else { i.paper };
    let hover = if main {
        crate::domain::color::blend(fg, bg, 10)
    } else {
        i.accent
    };
    action(
        id,
        name,
        if compact && !name.is_empty() {
            ""
        } else {
            glyph
        },
        fg,
        hover,
    )
    .bg(rgb(bg))
    .px(px(if compact { 8. } else { 13. }))
    .text_size(px(13.))
    .h(px(34.))
    .gap(px(7.))
    .font_weight(FontWeight::SEMIBOLD)
    .when(!main, |s| s.border_1().border_color(rgb(i.border)))
}

pub(super) fn option(
    id: impl Into<SharedString>,
    name: &'static str,
    glyph: &'static str,
    i: Ink,
    active: bool,
) -> Stateful<Div> {
    let (fg, hover, bg) = if active {
        (i.highlight(), i.text, i.tint())
    } else {
        (i.text, i.highlight(), i.bg)
    };
    action(id, name, glyph, fg, hover)
        .role(Role::RadioButton)
        .aria_toggled(active.into())
        .min_w_0()
        .flex_1()
        .h(px(36.))
        .px(px(6.))
        .bg(rgb(bg))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
}

pub(super) fn modes(target: usize, current: Mode, i: Ink, compact: bool, cx: &Cx) -> Div {
    let mut choices = row().w_full().gap(px(6.));
    for (mode, name, glyph) in [
        (Mode::System, tr("跟随系统"), "monitor"),
        (Mode::Light, tr("浅色"), "sun"),
        (Mode::Dark, tr("暗色"), "moon"),
    ] {
        choices = choices.child(
            option(
                format!("mode-{mode:?}"),
                name,
                if compact { "" } else { glyph },
                i,
                current == mode,
            )
            .on_click(cx.listener(move |s, _, w, cx| s.select_color_mode(target, mode, w, cx))),
        );
    }
    choices
}
