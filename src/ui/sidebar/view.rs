use super::*;
use crate::ui::popup::MenuHint as _;

impl Room {
    pub(in crate::ui) fn sidebar_view(
        &self,
        width: f32,
        i: Ink,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let sticky = self.sticky;
        let actual = if sticky {
            width
        } else {
            self.sidebar
                .width
                .min((width / self.sidebar.fraction().max(0.001)).max(200.))
        };
        // At minimum height the sort picker shares the folder row instead of
        // the search row so the full set of seven choices fits below it.
        let raised = sticky && w.viewport_size().height < px(335.);
        let narrow = sticky && actual < 480.;
        let compact = !sticky && actual < COMPACT_WIDTH;
        let inset = px(if compact { 6. } else { 12. });
        let gap = px(if compact { 2. } else { 4. });
        let action_size = px(if compact { 24. } else { 30. });
        let search_input = self.sidebar.search.as_ref().expect("visible search input");
        let search_label = tr("搜索整个笔记库");
        let placeholder = if (narrow && !raised) || compact {
            tr("搜索笔记")
        } else {
            search_label
        };
        // Preserve the query, selection and focus when language or width changes.
        if search_input.read(cx).presentation().placeholder().as_str() != placeholder {
            search_input.update(cx, |v, cx| v.set_placeholder(placeholder, w, cx));
        }
        let b = self.book.read(cx);
        let cwd = self.sidebar_folder(cx);
        let nested = cwd != b.folder;
        let name = if cwd == b.store.notes {
            tr("我的笔记").to_owned()
        } else {
            cwd.file_name()
                .unwrap_or(cwd.as_os_str())
                .to_string_lossy()
                .into_owned()
        };
        let sort = b.config.sort;
        let count = self.sidebar.count();
        let mut bar = col()
            .h_full()
            .flex_shrink_0()
            .w(px(width))
            .overflow_hidden()
            .bg(rgb(if self.sticky { i.paper } else { i.bg }))
            .relative();
        let weak = cx.weak_entity();
        let path = cwd.clone();
        let mut location = hit("change-folder", i)
            .flex_1()
            .min_w_0()
            .justify_start()
            .gap(px(if compact { 3. } else { 6. }))
            .h(px(34.))
            .child(icon(
                if nested { "arrow-up" } else { "folder-open" },
                18.,
                i.highlight(),
            ))
            .child(
                strong(name, if compact { 14. } else { 16. }, i.text)
                    .min_w_0()
                    .truncate(),
            );
        if nested {
            let parent = cwd.parent().expect("child of library").to_owned();
            location = self
                .parent_drop(location, parent, i, cx)
                .on_click(cx.listener(|s, _, w, cx| s.parent_folder(w, cx)));
        } else if !self.sticky {
            location = location
                .child(icon("chevron-down", 13., i.sub))
                .on_click(cx.listener(|s, _, w, cx| s.command(Cmd::Folder, w, cx)));
        } else {
            location = location.on_click(cx.listener(|s, _, _, cx| {
                let folder = s.sidebar_folder(cx);
                s.result(platform::reveal(&folder, true), "", cx);
            }));
        }
        let details = if nested {
            tf("返回上级目录 · 拖到这里移到上一级\n{0}", &[&cwd.display()])
        } else {
            cwd.display().to_string()
        };
        let location = location
            .menu_hint(move |w, cx| component::tooltip::Tooltip::new(details.clone()).build(w, cx))
            .on_mouse_down(MouseButton::Right, move |e, w, cx| {
                cx.stop_propagation();
                let open = weak.clone();
                let home = weak.clone();
                let p = path.clone();
                let mut rows = vec![popup::Item::new(
                    "reveal-folder",
                    "folder-open",
                    tr("在系统中打开此文件夹"),
                    move |_, cx| {
                        let _ =
                            open.update(cx, |s, cx| s.result(platform::reveal(&p, true), "", cx));
                    },
                )];
                if nested {
                    rows.push(popup::Item::new(
                        "top-folder",
                        "arrow-up",
                        tr("返回笔记库根目录"),
                        move |w, cx| {
                            let _ = home.update(cx, |s, cx| {
                                s.enter_folder(s.book.read(cx).folder.clone(), w, cx)
                            });
                        },
                    ));
                } else if !sticky {
                    rows.push(popup::Item::new(
                        "home-folder",
                        "book-open",
                        tr("返回默认笔记库"),
                        move |w, cx| {
                            let _ = home.update(cx, |s, cx| {
                                s.switch_folder(s.book.read(cx).store.notes.clone(), w, cx)
                            });
                        },
                    ));
                }
                popup::open(e.position, rows, i.menu(), w, cx)
            });
        let mut title = row()
            .h(px(if sticky { 44. } else { 54. }))
            .flex_shrink_0()
            .gap(gap)
            .px(inset);
        if sticky {
            let back = tr("返回便签");
            title = title
                .child(
                    hit("picker-close", i)
                        .aria_label(back)
                        .gap(px(6.))
                        .h(px(30.))
                        .px(px(6.))
                        .child(icon("arrow-left", 16., i.sub))
                        .child(label(
                            if narrow && raised { tr("返回") } else { back },
                            14.,
                            i.text,
                        ))
                        .on_click(cx.listener(|s, _, w, cx| s.toggle_sidebar(w, cx))),
                )
                .child(div().w(px(1.)).h(px(16.)).mx(px(8.)).bg(rgb(i.border)));
        }
        title = title.child(location).child(
            self.command_button("side-folder", "folder-plus", Cmd::NewFolder, i, cx)
                .size(action_size),
        );
        if compact {
            title = title.child(
                self.command_button("side-refresh", "refresh-cw", Cmd::Refresh, i, cx)
                    .size(action_size),
            );
        }
        if !sticky {
            title = title.child(
                self.command_button("side-new", "square-pen", Cmd::New, i, cx)
                    .size(action_size),
            );
        }
        let mut search_mode = tool(
            "search-body",
            "scan-search",
            if self.sidebar.body {
                tr("正在搜索文件名和正文，点击只查文件名")
            } else {
                tr("同时搜索正文")
            },
            i,
        )
        .on_click(cx.listener(|s, _, w, cx| {
            s.sidebar.body = !s.sidebar.body;
            let id = cx.entity_id();
            s.book
                .update(cx, |b, cx| b.use_sidebar(id, s.sidebar.body, cx));
            s.update_search(w, cx);
            cx.notify();
        }));
        if self.sidebar.body {
            search_mode = search_mode.bg(rgb(i.tint()));
        }
        let search = row()
            .mx(if sticky { px(0.) } else { inset })
            .h(px(if sticky { 34. } else { 38. }))
            .flex_shrink_0()
            .gap(px(6.))
            .px(px(6.))
            .rounded(px(8.))
            .bg(rgb(if sticky { i.bg } else { i.paper }))
            .border_1()
            .border_color(rgb(i.border))
            .child(icon("search", 16., i.sub))
            .child(
                grow().child(
                    crate::ui::popup::field(search_input)
                        .aria_label(search_label)
                        .appearance(false)
                        .cleanable(true)
                        .px(px(1.))
                        .text_size(px(15.)),
                ),
            )
            .child(search_mode);
        let layout = self.sidebar.arrange(b.config.browser.view, actual, sticky);
        if raised {
            title = title.child(self.sort_picker(i, true, cx));
        }
        let sorting = self.sorting(i, actual, raised, cx);
        let filters = if sticky {
            row()
                .h(px(46.))
                .pb(px(6.))
                .px(px(14.))
                .flex_shrink_0()
                .gap(px(10.))
                .child(grow().child(search.w_full()))
                .child(sorting)
        } else {
            col().flex_shrink_0().child(search).child(sorting)
        };
        let body = if count == 0 {
            let status = if self.sidebar.searching {
                tr("正在搜索…")
            } else if self.sidebar.dir.pending {
                tr("正在读取目录…")
            } else if self.sidebar.result.is_some() {
                tr("未找到匹配的笔记")
            } else {
                tr("空文件夹")
            };
            col()
                .flex_1()
                .items_center()
                .pt(px(if sticky { 8. } else { 55. }))
                .gap(px(12.))
                .child(icon("files", 28., i.sub))
                .child(label(status, 14., i.sub))
                .into_any_element()
        } else {
            let view = cx.entity();
            let list = uniform_list(
                "files",
                count.div_ceil(layout.columns),
                move |range, w, cx| {
                    view.update(cx, |s, cx| {
                        range
                            .map(|line| s.sidebar_row(line, layout, i, w, cx))
                            .collect::<Vec<_>>()
                    })
                },
            )
            .track_scroll(&self.sidebar.scroll)
            .size_full();
            with_bar(
                self.directory_drop(
                    grow()
                        .relative()
                        .overflow_hidden()
                        .mr(px(5.))
                        .pr(px(RAIL))
                        .child(list),
                    cx,
                ),
                "sidebar-scroll",
                &self.sidebar.scroll,
                i,
            )
            .into_any_element()
        };
        let status = if b.indexing {
            tr("正在构建索引").into()
        } else if self.sidebar.result.is_some() {
            tf("找到 {0} 篇笔记", &[&count])
        } else if sort == Sort::Manual && b.config.browser.manual_drag {
            tr("拖动调整顺序").into()
        } else {
            tf("{0} 个项目", &[&count])
        };
        let mut foot = row()
            .px(inset)
            .h(px(if sticky { 38. } else { 46. }))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(i.border))
            .gap(gap)
            .child(label(status, 13., i.sub).flex_1().min_w_0().truncate());
        foot = if sticky {
            foot.child(
                hit("picker-external", i)
                    .gap(px(6.))
                    .px(px(7.))
                    .h(px(29.))
                    .child(icon("folder-open", 15., i.sub))
                    .child(label(tr("其他位置…"), 14., i.text))
                    .on_click(cx.listener(|s, _, w, cx| s.pick_external(w, cx))),
            )
        } else {
            foot.child(self.command_button("sidebar-sticky", "sticky-note", Cmd::NewSticky, i, cx))
                .child(self.command_button("sidebar-settings", "settings", Cmd::Settings, i, cx))
        };
        let interior = col()
            .control_id("library-pane")
            .h_full()
            .track_focus(self.sidebar.focus.as_ref().expect("open list"))
            .w(px(actual))
            .flex_shrink_0()
            .child(title)
            .child(filters)
            .child(body)
            .child(foot);
        if sticky {
            return bar.child(interior);
        }
        let drag = div()
            .control_id("sidebar-grip")
            .absolute()
            .right_0()
            .top_0()
            .bottom_0()
            .w(px(5.))
            .cursor(CursorStyle::ResizeLeftRight)
            .border_r_1()
            .border_color(rgb(i.border))
            .hover(move |v| v.bg(rgb(i.accent)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    if e.click_count == 2 {
                        s.sidebar.width = 264.;
                        s.config(|cfg| cfg.sidebar_width = 264., cx);
                    } else {
                        s.sidebar.resizing = true;
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        bar = bar.child(interior).child(drag);
        bar
    }
}
