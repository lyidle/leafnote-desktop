//! User-selected copies and library switching have separate entry points.
//! An import guard spans preview, copy and validation. Other windows can
//! continue editing while the worker checks and publishes the new folder.
use super::*;
use crate::ui::popup::MenuHint as _;

fn destination_line(
    id: &'static str,
    caption: &'static str,
    path: &std::path::Path,
    i: Ink,
) -> Stateful<Div> {
    let full = path.display().to_string();
    let short = if full.chars().count() > 52 {
        let at = full.char_indices().rev().nth(46).unwrap().0;
        format!("…{}", &full[at..])
    } else {
        full.clone()
    };
    label(tf(caption, &[&short]), 13., i.sub)
        .truncate()
        .id(id)
        .menu_hint(move |w, cx| component::tooltip::Tooltip::new(full.clone()).build(w, cx))
}
use crate::{
    domain::settings::IndexMode,
    i18n::{tf, tr},
    storage::manage::incoming::{Plan, SourceSet},
};
use std::{collections::HashSet, sync::Arc};

pub(super) struct Review {
    plan: Arc<Plan>,
    name: Entity<InputState>,
    search: Entity<InputState>,
    chosen: HashSet<usize>,
    matches: Vec<usize>,
    scroll: UniformListScrollHandle,
    build: bool,
}
impl Review {
    fn count(&self) -> usize {
        self.chosen.iter().map(|&n| self.plan.groups[n].notes).sum()
    }
}
impl Room {
    pub(super) fn library_chooser(&self, location: Stateful<Div>, i: Ink, cx: &Cx) -> Div {
        let session = self.book.read(cx);
        let weak = cx.weak_entity();
        let mut choices = vec![session.folder.clone()];
        if session.folder != session.store.notes {
            choices.push(session.store.notes.clone());
        }
        choices.extend(
            session
                .config
                .orders
                .iter()
                .filter_map(|o| o.folder.as_ref())
                .filter(|p| **p != session.store.notes && **p != session.folder)
                .cloned(),
        );
        let home = session.store.notes.clone();
        popup::trigger(false, |anchor| {
            location.on_click(move |_, w, cx| {
                let mut rows = vec![];
                for (id, glyph, cmd) in [
                    ("open-library", "folder-open", Cmd::Folder),
                    ("import-notes", "file-text", Cmd::ImportNotes),
                    ("import-folder", "folder", Cmd::ImportFolder),
                    ("find-library", "search", Cmd::FullSearch),
                ] {
                    let target = weak.clone();
                    rows.push(popup::Item::new(id, glyph, cmd.label(), move |w, cx| {
                        let _ = target.update(cx, |s, cx| s.command(cmd, w, cx));
                    }));
                }
                for (ix, p) in choices.iter().enumerate() {
                    let label = if p == &home {
                        tr("我的笔记").to_owned()
                    } else {
                        let name = p
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        if choices
                            .iter()
                            .any(|other| other != p && other.file_name() == p.file_name())
                        {
                            format!(
                                "{} · {}",
                                name,
                                p.parent()
                                    .unwrap_or(p)
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                            )
                        } else {
                            name
                        }
                    };
                    let path = p.clone();
                    let target = weak.clone();
                    let item = popup::Item::new(
                        format!("notebook-{ix}"),
                        "book-open",
                        label,
                        move |w, cx| {
                            let _ = target.update(cx, |s, cx| s.switch_folder(path.clone(), w, cx));
                        },
                    )
                    .checked(ix == 0);
                    rows.push(if ix == 0 { item.separate() } else { item });
                }
                popup::open(anchor(), rows, i.menu(), w, cx)
            })
        })
    }
    pub(super) fn pick_import(&mut self, folder: bool, w: &mut Window, cx: &mut Cx) {
        if self.sticky || self.dialog.is_some() || self.activity.is_some() {
            return;
        }
        if folder {
            picker::Picker::folder(tr("导入整个文件夹")).pick(w, cx, |s, path, w, cx| {
                s.preview_import(SourceSet::Directory(path), w, cx)
            });
        } else {
            picker::Picker::open(tr("导入笔记文件"), &["md", "markdown", "mdown", "mkd"]).many(
                w,
                cx,
                |s, paths, w, cx| s.preview_import(SourceSet::Files(paths), w, cx),
            );
        }
    }
    pub(super) fn preview_import(&mut self, set: SourceSet, w: &mut Window, cx: &mut Cx) {
        if self.activity.is_some() || self.dialog.is_some() {
            return;
        }
        let session = self.book.read(cx);
        if session.deleting.is_some() || session.copying {
            self.msg(tr("文件操作尚未完成，请稍后重试"), cx);
            return;
        }
        let target = self.sidebar_folder(cx);
        let root = session.folder.clone();
        let data = session.store.root.clone();
        let token = index::Cancel::default();
        self.import_job = Some(token.clone());
        self.activity = Some(tr("正在读取导入内容…").into());
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let base = root.clone();
            let cancel = token.clone();
            let result = cx
                .background_executor()
                .spawn(async move { Plan::inspect(set, target, &base, &data, &cancel) })
                .await;
            let _ = this.update_in(cx, |s, w, cx| {
                s.activity = None;
                s.import_job = None;
                cx.notify();
                if index::cancelled(&token) {
                    return;
                }
                if s.book.read(cx).folder != root {
                    s.msg(tr("笔记库已更改，请重新导入"), cx);
                    return;
                }
                match result {
                    Err(e) => s.failure(i18n::user_error(&e), cx),
                    Ok(plan) => {
                        let search =
                            cx.new(|cx| InputState::new(w, cx).placeholder(tr("搜索文件或文件夹")));
                        let name =
                            cx.new(|cx| InputState::new(w, cx).default_value(plan.name.clone()));
                        cx.subscribe_in(&search, w, |s, field, ev, _, cx| {
                            if matches!(ev, InputEvent::Change)
                                && let Some(Dialog::Import(review)) = &mut s.dialog
                            {
                                let q = field.read(cx).value().trim().to_lowercase();
                                review.matches = (0..review.plan.groups.len())
                                    .filter(|&n| review.plan.groups[n].matches(&q))
                                    .collect();
                                review.scroll.scroll_to_item(0, ScrollStrategy::Top);
                                cx.notify()
                            }
                        })
                        .detach();
                        cx.subscribe_in(&name, w, |s, _, ev, _, cx| {
                            if matches!(ev, InputEvent::Change) {
                                s.field_error = None;
                                cx.notify()
                            }
                        })
                        .detach();
                        let n = plan.groups.len();
                        s.field_error = None;
                        s.focus.focus(w, cx);
                        s.dialog = Some(Dialog::Import(Box::new(Review {
                            plan: Arc::new(plan),
                            search,
                            name,
                            chosen: (0..n).collect(),
                            matches: (0..n).collect(),
                            scroll: Default::default(),
                            build: s.book.read(cx).config.index_mode != IndexMode::Off,
                        })));
                    }
                }
            });
        })
        .detach();
    }
    pub(super) fn start_import(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.import_job.is_some() {
            return;
        }
        let Some(Dialog::Import(review)) = &self.dialog else {
            return;
        };
        let name = review.name.read(cx).value().trim().to_owned();
        let book = self.book.read(cx);
        let count = review.count();
        let error = if !review.plan.valid(&name) {
            Some(tr("文件名无效"))
        } else if count == 0 {
            Some(tr("请选择笔记文件"))
        } else if book.deleting.is_some() || book.copying {
            Some(tr("文件操作尚未完成，请稍后重试"))
        } else if !review.plan.target.starts_with(&book.folder) {
            Some(tr("笔记库已更改，请重新导入"))
        } else {
            None
        };
        if let Some(error) = error {
            self.field_error = Some(error.into());
            cx.notify();
            return;
        }
        let plan = review.plan.clone();
        let chosen = review.chosen.clone();
        let build = review.build;
        let token = index::Cancel::default();
        self.import_job = Some(token.clone());
        self.activity = Some(tr("正在导入笔记…").into());
        let session = self.book.clone();
        self.book.update(cx, |b, cx| {
            b.copying = true;
            cx.notify()
        });
        self.field_error = None;
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let cancel = token.clone();
            let outcome = cx
                .background_executor()
                .spawn(async move { plan.publish(&name, &chosen, &cancel) })
                .await;
            // Releasing the writing room must not lock out other windows.
            let _ = cx.update(|_, cx| {
                session.update(cx, |book, cx| {
                    book.copying = false;
                    cx.notify()
                })
            });
            let _ = this.update_in(cx, |s, w, cx| {
                s.activity = None;
                s.import_job = None;
                match outcome {
                    Ok(dest) => {
                        s.dismiss(w, cx);
                        s.book.update(cx, |b, cx| {
                            if build && b.config.index_mode != IndexMode::Off {
                                b.rebuild(false, cx)
                            } else {
                                b.refresh_if_listed(cx)
                            }
                        });
                        s.success(tf("已导入 {0} 篇笔记", &[&count]), cx);
                        if s.sidebar.open && dest.is_dir() {
                            s.enter_folder(dest, w, cx)
                        } else if dest.is_file() {
                            s.open(dest, w, cx)
                        }
                    }
                    Err(e) => {
                        if !index::cancelled(&token) {
                            s.field_error = Some(i18n::user_error(&e))
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn import_dialog(&self, r: &Review, i: Ink, cx: &Cx) -> Div {
        let view = cx.entity();
        let selected = r.count();
        let list = uniform_list("import-items", r.matches.len(), move |range, _, cx| {
            view.update(cx, |s, cx| {
                let Some(Dialog::Import(r)) = &s.dialog else {
                    return Vec::new();
                };
                range
                    .filter_map(|ix| {
                        let n = *r.matches.get(ix)?;
                        let g = &r.plan.groups[n];
                        let on = r.chosen.contains(&n);
                        let detail = if g.notes == 0 {
                            tf("{0} 个附件", &[&g.count])
                        } else {
                            tf("{0} 篇笔记", &[&g.notes])
                        };
                        Some(
                            hit(format!("import-choice-{n}"), i)
                                .w_full()
                                .h(px(36.))
                                .px(px(8.))
                                .gap(px(9.))
                                .hover(move |d| d.bg(rgb(i.hover())))
                                .child(
                                    row()
                                        .size(px(18.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(rgb(if on { i.accent } else { i.border }))
                                        .justify_center()
                                        .children(on.then(|| icon("check", 15., i.highlight()))),
                                )
                                .child(
                                    label(g.title.clone(), 14., i.text)
                                        .truncate()
                                        .min_w_0()
                                        .flex_1(),
                                )
                                .child(label(detail, 13., i.sub))
                                .child(
                                    label(index::size_label(g.bytes), 13., i.sub)
                                        .w(px(85.))
                                        .text_right(),
                                )
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    if let Some(Dialog::Import(r)) = &mut s.dialog {
                                        if !r.chosen.remove(&n) {
                                            r.chosen.insert(n);
                                        }
                                        s.field_error = None;
                                        cx.notify();
                                    }
                                })),
                        )
                    })
                    .collect()
            })
        })
        .track_scroll(&r.scroll)
        .size_full();
        let mut card = panel(i)
            .w(px(620.))
            .max_w(relative(0.94))
            .h(px(575.))
            .max_h(relative(0.92))
            .p(px(18.))
            .gap(px(10.))
            .shadow_lg()
            .child(
                row()
                    .child(strong(tr("导入笔记"), 19., i.text))
                    .child(grow())
                    .child(
                        tool("import-close", "x", tr("取消"), i)
                            .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
                    ),
            )
            .child(destination_line(
                "import-source",
                "来源 · {0}",
                &r.plan.source,
                i,
            ))
            .child(destination_line(
                "import-target",
                "复制到 · {0}",
                &r.plan.target,
                i,
            ))
            .child(
                row()
                    .gap(px(6.))
                    .child(label("*", 15., i.danger()))
                    .child(label(tr("目标名称"), 14., i.text))
                    .child(grow().child(popup::field(&r.name))),
            );
        if let Some(e) = &self.field_error {
            card = card.child(label(e.clone(), 14., i.danger()).truncate())
        } else if r.plan.renamed {
            card = card.child(label(tr("已有同名项目，已为副本选择新名称。"), 13., i.sub))
        }
        card = card
            .child(
                row()
                    .gap(px(8.))
                    .child(grow().child(popup::field(&r.search).cleanable(true)))
                    .child(
                        pill("import-select", tr("全选"), i, false).on_click(cx.listener(
                            |s, _, _, cx| {
                                if let Some(Dialog::Import(r)) = &mut s.dialog {
                                    r.chosen.extend(r.matches.iter().copied());
                                    s.field_error = None;
                                    cx.notify()
                                }
                            },
                        )),
                    )
                    .child(
                        pill("import-none", tr("取消选择"), i, false).on_click(cx.listener(
                            |s, _, _, cx| {
                                if let Some(Dialog::Import(r)) = &mut s.dialog {
                                    for idx in &r.matches {
                                        r.chosen.remove(idx);
                                    }
                                    cx.notify()
                                }
                            },
                        )),
                    ),
            )
            .child(with_bar(
                div().relative().flex_1().min_h_0().pr(px(RAIL)).child(list),
                "import-scroll",
                &r.scroll,
                i,
            ));
        if self.book.read(cx).config.index_mode != IndexMode::Off {
            card = card.child(
                hit("import-index", i)
                    .justify_start()
                    .gap(px(8.))
                    .h(px(29.))
                    .child(switch(r.build, i))
                    .child(label(tr("导入后建立正文索引"), 14., i.text))
                    .on_click(cx.listener(|s, _, _, cx| {
                        if let Some(Dialog::Import(r)) = &mut s.dialog {
                            r.build = !r.build;
                            cx.notify()
                        }
                    })),
            );
        }
        card = card.child(
            row()
                .gap(px(8.))
                .flex_wrap()
                .justify_end()
                .child(label(tf("已选择 {0} 篇笔记", &[&selected]), 14., i.sub))
                .child(grow())
                .child(
                    button("cancel", tr("取消"), "x", i, false)
                        .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
                )
                .child(
                    button("confirm", tr("开始导入"), "upload", i, true)
                        .on_click(cx.listener(|s, _, w, cx| s.start_import(w, cx))),
                ),
        );
        row()
            .absolute()
            .inset_0()
            .justify_center()
            .bg(rgba(0x141b3240))
            .occlude()
            .child(card)
    }
}
