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

pub(super) fn color_button(
    id: impl Into<SharedString>,
    name: &'static str,
    glyph: &'static str,
    i: Ink,
    main: bool,
    compact: bool,
) -> Stateful<Div> {
    if name.is_empty() {
        return action(id, name, glyph, i.text, i.highlight())
            .size(px(34.))
            .px_0();
    }
    let glyph = if compact { "" } else { glyph };
    button(id, name, glyph, i, main)
        .aria_label(name)
        .px(px(if compact { 8. } else { 13. }))
}

pub(super) fn modes(target: usize, current: Mode, i: Ink, compact: bool, cx: &Cx) -> Div {
    let mut choices = segments("color-mode", i).w_full();
    for (mode, name, glyph) in [
        (Mode::System, tr("跟随系统"), "monitor"),
        (Mode::Light, tr("浅色"), "sun"),
        (Mode::Dark, tr("暗色"), "moon"),
    ] {
        choices = choices.item(
            current == mode,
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
    row().w_full().child(choices)
}

impl Preferences {
    // A palette draft owns its preview until Save. Other pages edit the
    // selected window's appearance directly, including changes from its title bar.
    pub(super) fn appearance(&self, config: &Settings) -> (Mode, bool) {
        self.code_draft
            .as_ref()
            .map_or((config.profiles[self.target].mode, config.sync_mode), |d| {
                (d.mode, d.sync_mode)
            })
    }
}

impl Room {
    pub(in crate::ui::settings) fn mode_card(
        &self,
        p: &Preferences,
        compact: bool,
        i: Ink,
        cx: &Cx,
    ) -> Div {
        let target = p.target;
        let (mode, linked) = p.appearance(&self.book.read(cx).config);
        let sync = hit("sync-mode", i)
            .h(px(36.))
            .flex_shrink_0()
            .gap(px(7.))
            .px(px(6.))
            .role(Role::Switch)
            .aria_label(tr("同步明暗"))
            .aria_toggled(linked.into())
            .child(label(tr("同步明暗"), 14., i.text))
            .child(switch(linked, i))
            .on_click(cx.listener(move |s, _, w, cx| {
                if let Some(d) = s.preferences.as_mut().and_then(|p| p.code_draft.as_mut()) {
                    d.sync_mode = !linked;
                    cx.notify();
                } else {
                    let before = s.ink(w, cx).0;
                    s.config(|cfg| cfg.set_sync_mode(target, !linked), cx);
                    s.transition_from(before, w, cx);
                }
            }));
        panel(i)
            .flex_row()
            .items_center()
            .p_0()
            .h(px(60.))
            .flex_shrink_0()
            .px(px(14.))
            .gap(px(10.))
            .child(strong(tr("外观模式"), 14., i.text).flex_shrink_0())
            .child(grow())
            .child(
                div()
                    .w(px(if compact { 268. } else { 352. }))
                    .child(modes(target, mode, i, compact, cx)),
            )
            .child(sync)
    }
}
