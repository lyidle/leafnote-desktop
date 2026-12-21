//! Keep the sort field and its direction independent. Choosing the current
//! field again does not silently reverse the list.
use super::*;
use crate::ui::popup::MenuHint as _;

fn glyph(sort: Sort) -> &'static str {
    match sort {
        Sort::Modified => "file-clock",
        Sort::Kind => "file-type",
        Sort::Size => "arrow-down-wide-narrow",
        Sort::Name => "type",
        Sort::Manual => "grip-vertical",
    }
}

fn directions(sort: Sort) -> Option<[(&'static str, bool); 2]> {
    Some(match sort {
        Sort::Modified => [("最新在前", true), ("最早在前", false)],
        Sort::Size => [("从大到小", true), ("从小到大", false)],
        Sort::Kind | Sort::Name => [("升序", false), ("降序", true)],
        Sort::Manual => return None,
    })
}

impl Room {
    pub(in crate::ui) fn sort_picker(
        &self,
        i: Ink,
        align_right: bool,
        cx: &Cx,
    ) -> impl IntoElement + use<> {
        let config = &self.book.read(cx).config;
        let sort = config.sort;
        let field = tr(sort.label());
        let desc = config.descending;
        let weak = cx.weak_entity();
        let direction = directions(sort).and_then(|choices| {
            choices
                .into_iter()
                .find(|(_, flag)| *flag == desc)
                .map(|(key, _)| tr(key))
        });
        let hint = direction.map_or_else(
            || tr("自定义顺序").to_owned(),
            |d| tf("{0} · {1}", &[&field, &d]),
        );
        let color = i.sub;
        let arrow = "chevron-down";
        // Only the foreground changes while hovering or opening the menu.
        popup::trigger(align_right, |anchor| {
            Button::new("sort-menu")
                .custom(
                    component::button::ButtonCustomVariant::new(cx)
                        .foreground(rgb(color).into())
                        .hover_foreground(rgb(i.highlight()).into()),
                )
                .cursor_pointer()
                .small()
                .compact()
                .accessibility_label(tf("排序方式 · {0}", &[&hint]))
                .child(
                    row()
                        .control_id("sort-trigger")
                        .gap(px(5.))
                        .h(px(26.))
                        .text_size(px(14.))
                        .when(sort != Sort::Manual, |v| {
                            v.child(icon(glyph(sort), 15., color))
                        })
                        .child(field)
                        .child(icon(arrow, 13., color))
                        .menu_hint(move |w, cx| {
                            component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                        }),
                )
                .on_click(move |_, w, cx| {
                    let mut rows = vec![];
                    for (mode, name) in Sort::ALL {
                        let target = weak.clone();
                        let active = sort == mode;
                        let icon = if mode == Sort::Manual {
                            "arrow-up-down"
                        } else {
                            glyph(mode)
                        };
                        rows.push(
                            popup::Item::new(
                                format!("sort-choice-{}", glyph(mode)),
                                icon,
                                tr(name),
                                move |_, cx| {
                                    if !active {
                                        let descending =
                                            matches!(mode, Sort::Modified | Sort::Size);
                                        let _ = target
                                            .update(cx, |s, cx| s.sort_by(mode, descending, cx));
                                    }
                                },
                            )
                            .checked(active),
                        );
                    }
                    if let Some(options) = directions(sort) {
                        for (index, (name, descending)) in options.into_iter().enumerate() {
                            let target = weak.clone();
                            let icon = if descending { "arrow-down" } else { "arrow-up" };
                            let choice = popup::Item::new(
                                format!("sort-choice-{icon}"),
                                icon,
                                tr(name),
                                move |_, cx| {
                                    if desc != descending {
                                        let _ = target
                                            .update(cx, |s, cx| s.sort_by(sort, descending, cx));
                                    }
                                },
                            )
                            .checked(desc == descending);
                            rows.push(if index == 0 {
                                choice.separate()
                            } else {
                                choice
                            });
                        }
                    }
                    popup::open(anchor(), rows, i.menu(), w, cx);
                })
        })
    }
    pub(in crate::ui) fn set_library_view(&self, view: LibraryView, cx: &mut Cx) {
        if self.book.read(cx).config.browser.view != view {
            self.config(|c| c.browser.view = view, cx);
        }
    }
    pub(in crate::ui) fn toggle_library_view(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.sidebar.open {
            self.toggle_sidebar(w, cx);
        }
        self.set_library_view(
            match self.book.read(cx).config.browser.view {
                LibraryView::Details => LibraryView::Tiles,
                LibraryView::Tiles => LibraryView::Details,
            },
            cx,
        );
    }
    pub(super) fn sorting(&self, i: Ink, width: f32, raised: bool, cx: &Cx) -> Div {
        let current = self.book.read(cx).config.browser.view;
        let compact = !self.sticky && width < COMPACT_WIDTH;
        let mut views = row()
            .flex_shrink_0()
            .p(px(2.))
            .gap(px(1.))
            .rounded(px(8.))
            .bg(rgb(if self.sticky { i.bg } else { i.hover() }));
        for (mode, id, glyph, label) in [
            (LibraryView::Details, "show-details", "list", tr("详细列表")),
            (LibraryView::Tiles, "show-tiles", "layout-grid", tr("平铺")),
        ] {
            let active = current == mode;
            let key = self.book.read(cx).config.keys.key(Cmd::Layout);
            let hint = if key.is_empty() || active {
                label.to_string()
            } else {
                tf("{0}   {1}", &[&label, &key])
            };
            let mut item = hit(id, i)
                .role(Role::RadioButton)
                .aria_label(label)
                .aria_toggled(active.into())
                .w(px(if compact { 24. } else { 28. }))
                .h(px(24.))
                .rounded(px(6.))
                .menu_hint(move |w, cx| component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
                .child(icon(glyph, 16., if active { i.highlight() } else { i.sub }))
                .on_click(cx.listener(move |s, _, _, cx| s.set_library_view(mode, cx)));
            if active {
                item = item.bg(rgb(i.paper)).shadow_xs();
            }
            views = views.child(item);
        }
        let mut tools = row()
            .h(px(if self.sticky { 36. } else { 44. }))
            .flex_shrink_0()
            .gap(px(if compact { 1. } else { 4. }));
        if !self.sticky {
            tools = tools.px(px(if compact { 6. } else { 12. }));
        }
        if !raised {
            tools = tools.child(self.sort_picker(i, self.sticky, cx));
        }
        if !self.sticky {
            tools = tools.child(grow());
        }
        tools = tools.child(views);
        if !compact {
            tools =
                tools.child(self.command_button("side-refresh", "refresh-cw", Cmd::Refresh, i, cx));
        }
        tools
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn sort_labels_and_directions() {
        assert_eq!(Sort::Modified.label(), "修改时间");
        assert_eq!(directions(Sort::Modified).unwrap()[0], ("最新在前", true));
        assert_eq!(directions(Sort::Size).unwrap()[1], ("从小到大", false));
        assert!(directions(Sort::Manual).is_none());
        for (field, text) in Sort::ALL {
            assert!(!text.contains("排序"));
            assert!(!glyph(field).is_empty());
        }
    }
}
