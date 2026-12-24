//! Shared window chrome, document tools and status. Sticky notes change the
//! available actions, while sizing and styles follow the same layout.
use super::*;
use crate::i18n::{tf, tr};
use gpui_kit::prelude::FluentBuilder;

// Estimate 14 px captions the same way as tab titles. Avoid reshaping the
// whole toolbar on every edit just to choose between text and icons.
fn caption_width(text: &str) -> f32 {
    text.chars()
        .map(|ch| if ch.is_ascii() { 8. } else { 14. })
        .sum()
}

fn divider(i: Ink) -> Div {
    div()
        .w(px(1.))
        .flex_shrink_0()
        .h(px(16.))
        .mx(px(6.))
        .bg(rgb(i.border))
}

impl Room {
    pub(super) fn chrome(&self, w: &Window, i: Ink, dark: bool, cx: &Cx) -> TitleBar {
        use chrome::control;
        let mut left = row().gap(px(4.));
        let title = if self.sticky {
            let pin = control(self.command_button(
                "pin",
                if self.pinned { "pin" } else { "pin-off" },
                Cmd::Pin,
                if self.pinned {
                    Ink { sub: i.accent, ..i }
                } else {
                    i
                },
                cx,
            ));
            left = left
                .child(control(self.command_button(
                    "main-window",
                    "book-open",
                    Cmd::Main,
                    i,
                    cx,
                )))
                .child(pin);
            self.active
                .and_then(|k| self.tabs[k].path.file_stem())
                .map(|name| SharedString::from(name.to_string_lossy().into_owned()))
                .unwrap_or_else(|| tr("墨页便签").into())
        } else {
            #[cfg(windows)]
            {
                left = left
                    .pl(px(4.))
                    .child(divider(i).control_id("sticky-divider"));
            }
            if cfg!(windows) || self.preferences.is_none() {
                left = left.child(control(self.command_button(
                    "new-sticky",
                    "sticky-note",
                    Cmd::NewSticky,
                    i,
                    cx,
                )));
            }
            tr(NAME).into()
        };
        let width = px(if chrome::compact_title(w) { 24. } else { 30. });
        let buttons = row()
            .when(!self.sticky, |buttons| {
                let target = cx.weak_entity();
                let languages = chrome::language_menu(
                    self.book.read(cx).config.language,
                    Some(width),
                    false,
                    i,
                    cx,
                    move |language, w, cx| {
                        let _ = target.update(cx, |s, cx| s.change_language(language, w, cx));
                    },
                );
                buttons.child(
                    control(row().control_id("title-language").w(width).h(px(30.)))
                        .child(languages),
                )
            })
            .child(control(
                self.command_button(
                    "theme",
                    if dark { "sun" } else { "moon" },
                    Cmd::Theme,
                    i,
                    cx,
                )
                .w(width),
            ))
            .when(!self.sticky, |buttons| {
                buttons.child(control(
                    self.command_button("settings", "settings", Cmd::Settings, i, cx)
                        .w(width),
                ))
            });
        chrome::title_bar(w, i, self.sticky, title, left, buttons)
    }

    fn modes(&self, width: f32, i: Ink, cx: &Cx) -> Div {
        Self::view_switch(None, self.view(), width, i, cx)
    }

    pub(in crate::ui) fn view_switch(
        default_for: Option<usize>,
        current: View,
        width: f32,
        i: Ink,
        cx: &Cx,
    ) -> Div {
        let views = View::ALL.map(|(v, text, glyph)| (v, tr(text), glyph));
        let captions: f32 = views.iter().map(|(_, text, _)| caption_width(text)).sum();
        // Reserve the track, gaps and room for pixel rounding.
        // Keep at least 4 px per side and 12 px text before
        // falling back to icons with localized tooltips.
        let available = width - 2. * (SEGMENT_INSET + SEGMENT_GAP) - 6.;
        let size = (14. * (available - 6. * 4.) / captions)
            .floor()
            .clamp(12., 14.);
        let inset = ((available - captions * size / 14.) / 6.).floor().min(12.);
        let mut modes = segments(("view-mode", default_for.map_or(0, |n| n + 1)), i);
        for (v, text, glyph) in views {
            let on = current == v;
            let id =
                default_for.map_or_else(|| format!("mode-{v:?}"), |n| format!("initial-{n}-{v:?}"));
            let mode = if inset < 4. {
                hit(id, i)
                    .size(px(30.))
                    .aria_label(text)
                    .menu_hint(move |w, cx| component::tooltip::Tooltip::new(text).build(w, cx))
                    .child(icon(glyph, 16., if on { i.inverse() } else { i.text }))
            } else {
                segment_label(id, text, i, on)
                    .px(px(inset))
                    .text_size(px(size))
            };
            modes = modes.item(
                on,
                mode.on_click(cx.listener(move |s, _, w, cx| {
                    if let Some(n) = default_for {
                        s.config(|cfg| cfg.profiles[n].view = v, cx)
                    } else {
                        s.set_view(v, w, cx)
                    }
                })),
            );
        }
        row().flex_shrink_0().child(modes)
    }

    pub(super) fn toolbar(&self, width: f32, i: Ink, cx: &Cx) -> Div {
        // Reserve the outer padding, three always-visible tools and the
        // spacer gap. Each additional tool or divider includes a 3 px gap.
        let mut mode_width = width - 24. - 3. * 33. - 3.;
        let mut tools = row()
            .flex_shrink_0()
            .h(px(52.))
            .border_b_1()
            .border_color(rgb(i.border))
            .px(px(12.))
            .gap(px(3.));
        // File actions remain icon-only, with the command name and key in the tooltip.
        if self.sticky {
            for (id, glyph, cmd) in [
                ("sticky-new", "file-plus", Cmd::New),
                ("sticky-open", "folder-open", Cmd::Open),
            ] {
                tools = tools.child(self.command_button(id, glyph, cmd, i, cx));
                mode_width -= 33.;
            }
            tools = tools.child(divider(i));
            mode_width -= 16.;
        }
        if width > (if self.sticky { 824. } else { 680. }) && self.view() != View::Preview {
            for (id, glyph, c) in [
                ("bold", "bold", Cmd::Bold),
                ("italic", "italic", Cmd::Italic),
                ("strike", "strikethrough", Cmd::Strike),
                ("code", "code", Cmd::Code),
                ("link", "link", Cmd::Link),
                ("insert-image", "image-plus", Cmd::InsertImage),
                ("task", "list-checks", Cmd::Task),
                ("quote", "quote", Cmd::Quote),
            ] {
                tools = tools.child(self.command_button(id, glyph, c, i, cx));
                mode_width -= 33.;
            }
            tools = tools.child(divider(i));
            mode_width -= 16.;
        }
        tools = tools
            .child(self.command_button("save", "save", Cmd::Save, i, cx))
            .child(self.command_button("find", "search", Cmd::Find, i, cx))
            .child(self.command_button("gallery", "images", Cmd::Gallery, i, cx));
        if !self.sticky && width > 480. {
            tools = tools.child(self.command_button("pop-out", "sticky-note", Cmd::Float, i, cx));
            mode_width -= 33.;
        }
        tools.child(grow()).child(self.modes(mode_width, i, cx))
    }
    pub(super) fn finder_view(&self, width: f32, i: Ink, cx: &Cx) -> Div {
        let status: SharedString = self.find_status.text().into();
        let invalid = matches!(
            self.find_status,
            find::Status::Invalid(_) | find::Status::Failed
        );
        let compact = width < 535.;
        let opts = self.find_controls.options;
        let expanded = self.find_controls.expanded;
        let current = self.doc();
        let partial =
            current.is_some_and(|n| n.read(cx).slice.as_ref().is_some_and(|sl| sl.partial()));
        let mut top = row()
            .h(px(39.))
            .gap(px(3.))
            .child(
                tool(
                    "replace-toggle",
                    if expanded {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    self.hint(Cmd::Replace, cx),
                    i,
                )
                .on_click(cx.listener(|s, _, _, cx| {
                    s.find_controls.expanded = !s.find_controls.expanded;
                    cx.notify()
                })),
            )
            .child(
                grow()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgb(if invalid { i.danger() } else { i.border }))
                    .child(
                        crate::ui::popup::field(self.finder.as_ref().unwrap())
                            .appearance(false)
                            .bordered(false),
                    ),
            );
        for (id, title, hint, selected) in [
            ("find-case", "Aa", tr("区分大小写"), opts.case),
            ("find-word", "W", tr("全词匹配"), opts.word),
            ("find-pattern", ".*", tr("正则表达式"), opts.regex),
        ] {
            top = top.child(
                hit(id, i)
                    .size(px(28.))
                    .aria_label(hint)
                    .bg(rgb(if selected { i.tint } else { i.paper }))
                    .hover(move |s| s.bg(rgb(i.hover())))
                    .child(strong(
                        title,
                        14.,
                        if selected { i.highlight() } else { i.sub },
                    ))
                    .menu_hint(move |w, cx| component::tooltip::Tooltip::new(hint).build(w, cx))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        let opts = &mut s.find_controls.options;
                        match id {
                            "find-case" => opts.case = !opts.case,
                            "find-word" => opts.word = !opts.word,
                            _ => opts.regex = !opts.regex,
                        }
                        s.preview_find(w, cx)
                    })),
            );
        }
        let info = || {
            label(
                status.clone(),
                13.,
                if invalid { i.danger() } else { i.sub },
            )
            .truncate()
            .id("find-status")
        };
        if !compact && !invalid {
            top = top.child(info().max_w(px(176.)));
        }
        top = top
            .child(self.command_button("find-prev", "chevron-up", Cmd::FindPrev, i, cx))
            .child(self.command_button("find-next", "chevron-down", Cmd::FindNext, i, cx))
            .child(
                tool("find-close", "x", tr("关闭查找"), i)
                    .on_click(cx.listener(|s, _, w, cx| s.close_find(w, cx))),
            );
        let mut bar = col()
            .flex_shrink_0()
            .w_full()
            .px(px(9.))
            .py(px(3.))
            .gap(px(3.))
            .border_b_1()
            .border_color(rgb(i.border))
            .child(top);
        if (compact || invalid) && !status.is_empty() {
            bar = bar.child(row().pl(px(34.)).child(info()));
        }
        if expanded {
            bar = bar.child(
                row()
                    .pl(px(33.))
                    .gap(px(6.))
                    .pb(px(3.))
                    .child(grow().child(crate::ui::popup::field(
                        self.find_controls.replacement.as_ref().unwrap(),
                    )))
                    .child(
                        button("replace-one", tr("替换"), "replace", i, false)
                            .on_click(cx.listener(|s, _, w, cx| s.replace_matches(false, w, cx))),
                    )
                    .child(
                        button(
                            "replace-all",
                            if partial {
                                tr("替换本段")
                            } else {
                                tr("全部替换")
                            },
                            "replace",
                            i,
                            true,
                        )
                        .on_click(cx.listener(|s, _, w, cx| s.replace_matches(true, w, cx))),
                    ),
            );
        }
        bar
    }
    pub(super) fn status_bar(&self, live: &Live, width: f32, i: Ink, cx: &Cx) -> Div {
        let n = live.doc.read(cx);
        let count = n.data.as_ref().map_or(0, |data| data.outline.count);
        let partial = n.slice.as_ref().is_some_and(|slice| slice.partial());
        let status = if n.saving {
            tr("保存中…")
        } else if n.dirty {
            tr("未保存")
        } else if n.error.is_some() {
            tr("需处理")
        } else if n.data.is_none() {
            tr("载入中…")
        } else {
            tr("已保存")
        };
        // A fixed row prevents the editor from moving during autosave.
        let count_label = if partial {
            tf("本段 {0} 字", &[&count])
        } else {
            tf("{0} 字", &[&count])
        };
        let compact = partial && width < 640.;
        let mut footer = row()
            .h(px(33.))
            .px(px(14.))
            .flex_shrink_0()
            .gap(px(if compact { 4. } else { 7. }))
            .border_t_1()
            .border_color(rgb(i.border))
            .child(
                div()
                    .size(px(6.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(rgb(if n.dirty { i.accent } else { i.border })),
            )
            .child(
                label(status, 13., i.sub)
                    .flex_shrink_0()
                    .control_id("save-state"),
            )
            .child(grow());
        if let Some(slice) = &n.slice
            && partial
        {
            if slice.start.byte > 0 {
                footer = footer.child(self.command_button(
                    "prev-page",
                    "chevron-left",
                    Cmd::PrevPage,
                    i,
                    cx,
                ));
            }
            footer = footer.child(
                label(
                    tf(
                        "第 {0} 段 · {1}%",
                        &[
                            &(n.trail.len() + 1),
                            &live.editor.read(cx).reading_percent(),
                        ],
                    ),
                    13.,
                    i.sub,
                )
                .min_w_0()
                .truncate()
                .control_id("page-position"),
            );
            if slice.has_next() {
                footer = footer.child(self.command_button(
                    "next-page",
                    "chevron-right",
                    Cmd::NextPage,
                    i,
                    cx,
                ));
            }
        }
        footer = footer.child(
            label(count_label, 13., i.sub)
                .flex_shrink_0()
                .control_id("word-count"),
        );
        // Leave room for page controls and the count before optional format information.
        if width >= if partial { 552. } else { 380. } {
            let format = if compact {
                "· Markdown · UTF-8"
            } else {
                "·   Markdown   ·   UTF-8"
            };
            footer = footer.child(
                label(format, 13., i.sub)
                    .flex_shrink_0()
                    .control_id("file-format"),
            );
        }
        footer
    }
}
