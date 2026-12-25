//! The list keeps its own scroll position while a draft is open. Rows are
//! built only for the visible range, including after large batch imports.
mod exchange;

use super::*;
use crate::domain::appearance::{Code, CodeTheme};
const CODE_GROUPS: [&str; 2] = ["预设配色", "自定义配色"];

enum Palette {
    Window(Scheme),
    Code(CodeTheme),
}
use crate::ui::popup::MenuHint as _;
use gpui_kit::component::{
    Sizable,
    tab::{Tab, TabBar},
};

enum Entry {
    Heading(&'static str, usize),
    Scheme(usize, Palette, bool),
    Empty,
}

impl Preferences {
    fn color_groups(
        &self,
    ) -> (
        &'static [&'static str],
        Option<usize>,
        &OnceCell<UniformListScrollHandle>,
    ) {
        if self.page == Page::Code {
            (&CODE_GROUPS, self.code_group, &self.code_scroll)
        } else {
            (&GROUPS, self.color_group, &self.color_scroll)
        }
    }
    pub(super) fn filter_colors(&mut self, group: Option<usize>, row: usize) {
        if self.page == Page::Code {
            self.code_group = group;
        } else {
            self.color_group = group;
        }
        self.color_groups()
            .2
            .get_or_init(UniformListScrollHandle::new)
            .scroll_to_item(
                row,
                if row == 0 {
                    ScrollStrategy::Top
                } else {
                    ScrollStrategy::Bottom
                },
            );
    }

    pub(super) fn show_custom(&mut self, count: usize) {
        self.filter_colors(Some(3), count);
    }

    pub(super) fn color_tabs(&self, name: &str, compact: bool, i: Ink, cx: &Cx) -> TabBar {
        let (groups, group, _) = self.color_groups();
        let tabs = std::iter::once("全部")
            .chain(groups.iter().copied())
            .enumerate()
            .map(|(k, title)| {
                Tab::new()
                    .cursor_pointer()
                    .aria_label(tr(title))
                    .child(div().control_id(format!("group-{k}")).child(tr(title)))
            });
        let tabs = TabBar::new("color-tabs")
            .underline()
            .small()
            .max_width(px(185.))
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .children(tabs)
            .selected_index(group.map_or(0, |g| g + 1))
            .on_click(cx.listener(|s, n: &usize, _, cx| {
                if let Some(p) = &mut s.preferences {
                    p.filter_colors(n.checked_sub(1), 0);
                    cx.notify();
                }
            }));
        let current = tf("当前 · {0}", &[&name]);
        tabs.suffix(
            label(current, 12., i.sub)
                .max_w(px(if compact { 118. } else { 220. }))
                .truncate(),
        )
    }
}

impl Room {
    pub(in crate::ui) fn delete_scheme(&mut self, target: usize, name: &str, cx: &mut Cx) {
        let mut colors = self.book.read(cx).config.profiles[target].colors.clone();
        let result = colors
            .remove(name)
            .map(|()| self.profile(target, |p| p.colors = colors, cx));
        self.result(result, tr("已删除配色"), cx);
    }

    fn scheme_row(
        &self,
        target: usize,
        palette: &Palette,
        k: usize,
        i: Ink,
        w: &Window,
        cx: &Cx,
    ) -> Stateful<Div> {
        let compact = w.viewport_size().width < px(960.);
        let profile = &self.book.read(cx).config.profiles[target];
        let (name, display, selected, preset, changed, [base, primary, other]) = match palette {
            Palette::Window(scheme) => {
                let preset = presets::original(&scheme.name);
                (
                    scheme.name.clone(),
                    scheme_label(&scheme.name),
                    profile.colors.active_name() == scheme.name,
                    preset.is_some(),
                    preset.is_some_and(|p| p.scheme() != *scheme),
                    scheme.sample(),
                )
            }
            Palette::Code(theme) => {
                let preset = CodeTheme::original(&theme.name);
                let dark = profile.mode.dark(system_dark(w));
                let style = &theme.styles[dark as usize];
                let ink = profile.colors.ink(dark);
                let code = style.code(ink);
                (
                    theme.name.clone(),
                    theme.caption().to_owned(),
                    profile.code.active().name == theme.name,
                    preset.is_some(),
                    preset.is_some_and(|p| p != *theme),
                    [code.area.fg, code.keyword, code.string],
                )
            }
        };
        let code = matches!(palette, Palette::Code(_));
        let swatch = row()
            .relative()
            .w(px(62.))
            .h(px(29.))
            .flex_shrink_0()
            .child(div().w(px(18.)).h_full().rounded_l(px(8.)).bg(rgb(base)))
            .child(div().w(px(25.)).h_full().bg(rgb(primary)))
            .child(div().flex_1().h_full().rounded_r(px(8.)).bg(rgb(other)))
            // Keep the full silhouette when a segment matches the selected row.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgba((i.text << 8) | 0x20)),
            );
        let mut pick = row()
            .control_id(format!("swatch-{k}"))
            .role(Role::RadioButton)
            .aria_label(display.clone())
            .aria_toggled(selected.into())
            .cursor_pointer()
            .flex_1()
            .min_w_0()
            .pl(px(4.))
            .h_full()
            .gap(px(if compact { 8. } else { 13. }))
            .child(swatch)
            .child(
                strong(
                    display.clone(),
                    14.,
                    if selected { i.highlight() } else { i.text },
                )
                .min_w_0()
                .truncate(),
            )
            .menu_hint(move |w, cx| component::tooltip::Tooltip::new(display.clone()).build(w, cx));
        if changed {
            pick = pick.child(label(tr("已调整"), 12., i.sub).flex_shrink_0());
        }
        if selected {
            pick = pick.child(grow()).child(
                row()
                    .gap(px(8.))
                    .flex_shrink_0()
                    .child(icon("check", 16., i.highlight()))
                    .child(strong(tr("使用中"), 12., i.highlight()).flex_shrink_0()),
            );
        }
        let select_name = name.clone();
        let mut line = row()
            .id(("scheme-row", k))
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(|_, w, _| w.refresh())
            .w_full()
            .min_w_0()
            .h(px(52.))
            .px(px(9.))
            .rounded(px(9.))
            .gap(px(6.))
            .bg(rgb(if selected { i.tint() } else { i.paper }))
            .hover(move |s| {
                s.bg(rgb(if selected {
                    crate::domain::color::blend(i.tint(), i.accent, 8)
                } else {
                    i.bg
                }))
            })
            .child(pick.on_click(cx.listener(move |s, _, w, cx| {
                let name = &select_name;
                if selected {
                    return;
                }
                if code {
                    s.pick_code(target, name, cx);
                } else {
                    let mut next = s.book.read(cx).config.profiles[target].colors.clone();
                    match next.select(name) {
                        Ok(()) => {
                            s.profile(target, |p| p.colors = next, cx);
                            s.dissolve(w, cx);
                            s.notice = None;
                        }
                        Err(e) => s.result(Err(e), "", cx),
                    }
                }
            })));
        for (id, text, glyph) in [
            (0, tr("编辑"), "pencil"),
            (1, tr("导出"), "download"),
            (2, tr("删除"), "trash"),
        ] {
            if id == 2 && preset {
                continue;
            }
            let name = name.clone();
            let hover = if id == 2 { i.danger() } else { i.highlight() };
            let control = tool_with_hover(format!("color-action-{k}-{id}"), glyph, text, i, hover);
            line = line.child(control.on_click(cx.listener(move |s, _, w, cx| match id {
                _ if code => s.code_action(target, &name, id, w, cx),
                0 => s.begin_scheme(Some(&name), false, w, cx),
                1 => s.export_colors(target, Some(name.clone()), w, cx),
                _ => {
                    s.dialog = Some(Dialog::DeleteScheme(target, name.clone()));
                    s.focus.focus(w, cx);
                    cx.notify();
                }
            })));
        }
        line
    }

    pub(super) fn color_list(&self, prefs: &Preferences, i: Ink, cx: &Cx) -> Div {
        let (titles, filter, handle) = prefs.color_groups();
        let scroll = handle.get_or_init(UniformListScrollHandle::new);
        let mut groups: Vec<Vec<_>> = (0..titles.len()).map(|_| Vec::new()).collect();
        let profile = &self.book.read(cx).config.profiles[prefs.target];
        let code = prefs.page == Page::Code;
        if code {
            for (index, theme) in profile.code.items().into_iter().enumerate() {
                groups[usize::from(index >= Code::STYLES.len())]
                    .push((index, Palette::Code(theme)));
            }
        } else {
            for (index, scheme) in profile.colors.items().into_iter().enumerate() {
                let group = presets::original(&scheme.name).map_or(3, |p| p.group);
                groups[group].push((index, Palette::Window(scheme)));
            }
        }
        let mut entries = Vec::new();
        let state = scroll.0.borrow();
        let step = state.last_item_size.map_or(px(54.), |s| s.item.height);
        let offset = -state.base_handle.offset().y;
        drop(state);
        let mut sticky: Option<Div> = None;
        for (group, rows) in groups.into_iter().enumerate() {
            if filter.is_some_and(|g| g != group) {
                continue;
            }
            let count = rows.len();
            let name = tr(titles[group]);
            sticky = sticky.or_else(|| pinned_heading(offset, step, entries.len(), count, name, i));
            entries.push(Entry::Heading(name, count));
            if count == 0 {
                entries.push(Entry::Empty);
            }
            for (n, (k, scheme)) in rows.into_iter().enumerate() {
                entries.push(Entry::Scheme(k, scheme, n + 1 == count));
            }
        }
        let target = prefs.target;
        let view = cx.entity();
        let list = uniform_list("scheme-list", entries.len(), move |range, w, cx| {
            view.update(cx, |s, cx| {
                range
                    .filter_map(|index| {
                        let card = col()
                            .w_full()
                            .h(px(54.))
                            .px(px(9.))
                            .bg(rgb(i.paper))
                            .border_x_1()
                            .border_color(rgb(i.border))
                            .justify_center();
                        Some(strip(match entries.get(index)? {
                            Entry::Heading(name, count) => col()
                                .h(px(54.))
                                .w_full()
                                .justify_end()
                                .child(group_heading(name, *count, i)),
                            Entry::Scheme(k, scheme, last) => card
                                .when(*last, |c| c.rounded_b(px(13.)).border_b_1())
                                .child(s.scheme_row(target, scheme, *k, i, w, cx)),
                            Entry::Empty => card.rounded_b(px(13.)).border_b_1().child(
                                action(
                                    "custom-empty",
                                    tr("创建第一套配色"),
                                    "plus",
                                    i.accent,
                                    i.text,
                                )
                                .w_full()
                                .h(px(40.))
                                .text_size(px(13.))
                                .bg(rgb(i.bg))
                                .on_click(cx.listener(
                                    move |s, _, w, cx| {
                                        if code {
                                            s.begin_code(None, false, w, cx)
                                        } else {
                                            s.begin_scheme(None, false, w, cx)
                                        }
                                    },
                                )),
                            ),
                        }))
                    })
                    .collect::<Vec<_>>()
            })
        })
        .track_scroll(scroll)
        .size_full();
        with_bar(
            grow()
                .relative()
                .overflow_hidden()
                .child(list)
                .children(sticky),
            "colors-scroll",
            scroll,
            i,
        )
    }

    pub(in crate::ui::settings) fn theme_view(
        &self,
        p: &Preferences,
        i: Ink,
        w: &Window,
        cx: &Cx,
    ) -> Div {
        let target = p.target;
        if let Some(d) = p.draft.as_ref() {
            return self.edit_scheme(d, p, i, w, cx);
        }
        let config = &self.book.read(cx).config;
        let profile = &config.profiles[target];
        let compact = w.viewport_size().width < px(1000.);
        let head = section_head(
            tr("外观设置"),
            tr("点击配色即可应用，点击右侧铅笔编辑。"),
            i,
            compact,
        )
        .child(
            tool("import-color", "upload", tr("导入配色"), i)
                .size(px(34.))
                .on_click(cx.listener(move |s, _, w, cx| s.import_colors(target, w, cx))),
        )
        .child(
            tool("export-colors", "download", tr("导出全部"), i)
                .size(px(34.))
                .on_click(cx.listener(move |s, _, w, cx| s.export_colors(target, None, w, cx))),
        )
        .child(
            color_button("new-color", tr("新增配色"), "plus", i, true, compact)
                .on_click(cx.listener(|s, _, w, cx| s.begin_scheme(None, false, w, cx))),
        );
        col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .gap(px(if compact { 9. } else { 13. }))
            .child(strip(head))
            .child(strip(self.target_header(p, compact, i, cx)))
            .child(strip(p.color_tabs(
                &scheme_label(profile.colors.active_name()),
                compact,
                i,
                cx,
            )))
            .child(self.color_list(p, i, cx))
    }
}
