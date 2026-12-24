use super::*;
use crate::domain::settings::IndexMode;
use crate::ui::capacity::capacity;
use crate::ui::popup::MenuHint as _;
use anyhow::Context as _;
use gpui_kit::base::A11yDisabledExt;
use path_field::Location;
use storage::maintenance;

#[derive(Clone, Copy)]
pub(super) struct Usage {
    key: (u64, bool),
    bytes: Option<[u64; 3]>,
}

impl Room {
    fn check_database(&mut self, cx: &mut Cx) {
        let Some(p) = &mut self.preferences else {
            return;
        };
        if p.checking_db {
            return;
        }
        p.checking_db = true;
        let root = self.book.read(cx).store.root.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let target = root.clone();
            let result = cx
                .background_executor()
                .spawn(async move { storage::database::check(&target) })
                .await;
            let _ = this.update(cx, |s, cx| {
                if let Some(p) = &mut s.preferences {
                    p.checking_db = false;
                }
                if s.book.read(cx).store.root != root {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(true) => s.success(tr("数据库检查通过"), cx),
                    Ok(false) => s.msg(tr("数据库尚未创建"), cx),
                    Err(_) => s.failure(tr("数据库检查失败，请先备份应用数据。").into(), cx),
                }
            });
        })
        .detach();
    }
    fn space_overview(
        &self,
        p: &mut Preferences,
        key: (u64, bool),
        i: Ink,
        cx: &mut Cx,
    ) -> (Div, [u64; 3]) {
        if p.disk_usage.is_none_or(|u| u.key != key) {
            let root = self.book.read(cx).store.root.clone();
            p.disk_usage = Some(Usage { key, bytes: None });
            p.disk_task = Some(cx.spawn(async move |this, cx| {
                let bytes = cx
                    .background_executor()
                    .spawn(async move {
                        let db = std::fs::symlink_metadata(root.join(storage::database::NAME))
                            .ok()
                            .filter(|m| m.is_file())
                            .map_or(0, |m| m.len());
                        [
                            db,
                            maintenance::usage(&root, false),
                            maintenance::usage(&root, true),
                        ]
                    })
                    .await;
                let _ = this.update(cx, |s, cx| {
                    if let Some(usage) = s.preferences.as_mut().and_then(|p| p.disk_usage.as_mut())
                        && usage.key == key
                    {
                        usage.bytes = Some(bytes);
                        cx.notify();
                    }
                });
            }));
        }
        let bytes = p.disk_usage.and_then(|u| u.bytes);
        let used = bytes.unwrap_or_default();
        let mut header = row()
            .gap(px(10.))
            .child(strong(tr("应用占用"), 17., i.text));
        if bytes.is_some() {
            header = header
                .child(strong(
                    index::size_label(used.iter().sum()),
                    18.,
                    i.highlight(),
                ))
                .child(grow())
                .child(label(
                    tf("可清理 {0}", &[&index::size_label(used[1])]),
                    14.,
                    i.sub,
                ));
        } else {
            header = header
                .child(label(tr("正在读取空间占用…"), 14., i.sub))
                .child(grow());
        }
        let refresh = button("space-refresh", tr("刷新"), "refresh-cw", i, false).on_click(
            cx.listener(|s, _, _, cx| {
                if let Some(p) = &mut s.preferences {
                    p.disk_usage = None;
                    cx.notify();
                }
            }),
        );
        let card = panel(i).child(header.child(refresh)).child(capacity(
            i,
            [tr("用户数据"), tr("可重建缓存"), tr("运行日志")],
            used,
            index::size_label,
        ));
        (card, used)
    }
}

pub(super) struct Draft {
    current: PathBuf,
    input: Entity<InputState>,
}

impl Draft {
    fn new(kind: Location, current: PathBuf, w: &mut Window, cx: &mut Cx) -> Self {
        let input = path_field::new(&current, w, cx);
        cx.subscribe_in(&input, w, move |room, field, event, w, cx| {
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. })
                && !field.read(cx).is_composing()
                && let Ok(path) =
                    kind.target(&field.read(cx).value(), &room.book.read(cx).store.root)
            {
                path_field::set(field, &path, w, cx);
            }
            cx.notify();
        })
        .detach();
        Self { current, input }
    }
}

impl Room {
    fn apply_location(
        &mut self,
        kind: Location,
        field: &Entity<InputState>,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Result<()> {
        if self.dialog.is_some() || field.read(cx).is_composing() {
            return Ok(());
        }
        let session = self.book.read(cx);
        let path = kind.target(&field.read(cx).value(), &session.store.root)?;
        let existing = |dir: &Path| {
            storage::normal_path(dir)
                .ok()
                .filter(|p| p.is_dir())
                .context(tr("文件夹无法访问"))
        };
        if kind == Location::Library {
            let target = existing(&path)?;
            if path_field::set(field, &target, w, cx) {
                self.msg(tr("路径已更新，请确认后再点「应用」。"), cx);
            } else if target != self.book.read(cx).folder {
                self.switch_folder(target, w, cx);
            }
        } else if path != session.store.root {
            // Store::change_data takes the parent. Show the dedicated directory
            // in both the draft and the existing migration confirmation.
            let parent = existing(path.parent().context(tr("缺少父目录"))?)?;
            let target = parent.join(storage::location::FOLDER);
            path_field::set(field, &target, w, cx);
            if target != self.book.read(cx).store.root {
                self.dialog = Some(Dialog::ChangeData(parent));
                self.preferences.as_ref().unwrap().data_confirm.focus(w, cx);
            }
        }
        cx.notify();
        Ok(())
    }

    pub(super) fn location_setting(
        &self,
        p: &mut Preferences,
        kind: Location,
        i: Ink,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let session = self.book.read(cx);
        let (slot, id, input_id, choose_id, current) = match kind {
            Location::Library => (
                0,
                "home",
                "path-home",
                "change-home",
                session.folder.clone(),
            ),
            Location::Data => (
                1,
                "prefs",
                "path-prefs",
                "change-prefs",
                session.store.root.clone(),
            ),
            #[cfg(not(target_os = "linux"))]
            Location::Program => unreachable!(),
        };
        // A successful change (including one made in another window) refreshes
        // just that field. Repaints and tab changes preserve both drafts.
        let slot = &mut p.locations[slot];
        if slot.as_ref().is_some_and(|d| d.current != current) {
            *slot = None;
        }
        let draft = slot.get_or_insert_with(|| Draft::new(kind, current.clone(), w, cx));
        let field = &draft.input;
        let dirty = field.read(cx).value().as_ref() != current.to_string_lossy();
        let problem = kind
            .target(&field.read(cx).value(), &self.book.read(cx).store.root)
            .err();
        let title = kind.title();
        let mut heading = row()
            .h(px(32.))
            .gap(px(8.))
            .child(icon(
                if kind == Location::Library {
                    "book-open"
                } else {
                    "hard-drive"
                },
                17.,
                i.highlight(),
            ))
            .child(strong(title, 16., i.text))
            .child(label("*", 15., i.danger()))
            .child(grow());
        if dirty {
            let path = current.clone();
            let reset = field.clone();
            heading = heading.child(
                path_field::keyboard(
                    tool(format!("reset-{id}"), "rotate-ccw", tr("撤销"), i).size(px(32.)),
                    i,
                )
                .on_click(cx.listener(move |_, _, w, cx| {
                    path_field::set(&reset, &path, w, cx);
                    cx.notify();
                })),
            );
        }
        heading = heading.child(self.path_actions(id, current, i, cx));
        let browse = field.clone();
        let choose = path_field::folder_button(choose_id, tr("选择文件夹"), i).on_click(
            cx.listener(move |_, _, w, cx| {
                let text = browse.read(cx).value();
                let field = browse.clone();
                kind.picker(Path::new(text.as_ref()))
                    .pick(w, cx, move |s, path, w, cx| {
                        match kind.picked(path, &s.book.read(cx).store.root) {
                            Ok(target) => {
                                path_field::set(&field, &target, w, cx);
                                cx.notify();
                            }
                            Err(e) => s.failure(crate::i18n::user_error(&e), cx),
                        }
                    })
            }),
        );
        let enabled = dirty && problem.is_none();
        let mut apply = button(format!("apply-{id}"), tr("应用"), "check", i, enabled).h(px(35.));
        if enabled {
            let field = field.clone();
            apply = path_field::keyboard(apply, i).on_click(cx.listener(move |s, _, w, cx| {
                if let Err(error) = s.apply_location(kind, &field, w, cx) {
                    s.failure(crate::i18n::user_error(&error), cx);
                }
            }));
        } else {
            apply = apply.opacity(0.55).cursor_default();
        }
        let edit = row()
            .w_full()
            .gap(px(9.))
            .child(path_field::input(
                input_id,
                field,
                title,
                path_field::Mode::edit(problem.is_none()),
                i,
                cx,
            ))
            .child(choose)
            .child(apply.a11y_disabled(!enabled));
        col()
            .gap(px(10.))
            .flex_shrink_0()
            .child(heading)
            .child(edit)
            .when_some(problem, |v, e| {
                v.child(
                    label(crate::i18n::user_error(&e), 12., i.danger())
                        .control_id(format!("error-{id}")),
                )
            })
    }

    fn path_actions(&self, id: &str, path: PathBuf, i: Ink, cx: &Cx) -> Div {
        let copy = path.clone();
        let managed = match id {
            "cache" => Some(false),
            "logs" => Some(true),
            _ => None,
        };
        let path_action = |kind: &str, glyph, hint: &'static str| {
            let description = format!("{hint} · {}", path.display());
            let control = tool(format!("{kind}-{id}"), glyph, description, i).size(px(32.));
            path_field::keyboard(control, i)
        };
        row()
            .gap(px(8.))
            .flex_shrink_0()
            .child(
                path_action("copy", "copy", tr("复制路径")).on_click(cx.listener(
                    move |s, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            copy.display().to_string(),
                        ));
                        s.success(tr("已复制路径"), cx);
                    },
                )),
            )
            .child(
                path_action("open", "folder-open", tr("打开文件夹")).on_click(cx.listener(
                    move |s, _, _, cx| {
                        let result = match managed {
                            Some(log) => maintenance::directory(&s.book.read(cx).store.root, log)
                                .and_then(|dir| platform::reveal(&dir, true)),
                            None => platform::reveal(&path, true),
                        };
                        s.result(result, "", cx);
                    },
                )),
            )
    }
    pub(super) fn stage_locations(
        &self,
        p: &mut Preferences,
        locations: &Locations,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let book = self.book.read(cx);
        let current = [book.folder.clone(), book.store.root.clone()];
        for (n, (kind, wanted)) in [
            (Location::Library, &locations.folder),
            (Location::Data, &locations.root),
        ]
        .into_iter()
        .enumerate()
        {
            let draft = Draft::new(kind, current[n].clone(), w, cx);
            path_field::set(&draft.input, wanted, w, cx);
            p.locations[n] = Some(draft);
        }
    }
    pub(super) fn data_settings(
        &self,
        p: &mut Preferences,
        i: Ink,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        if p.storage_tab == 0 {
            return self.transfer_panel(p, i, cx);
        }
        if p.storage_tab == 1 {
            let mut folders = panel(i)
                .p(px(18.))
                .gap(px(12.))
                .child(
                    row()
                        .child(strong(tr("文件位置"), 18., i.text))
                        .child(grow())
                        .child(self.transfer_actions(Part::Locations, 0, i, cx)),
                )
                .child(rule(i))
                .child(self.location_setting(p, Location::Library, i, w, cx))
                .child(rule(i))
                .child(self.location_setting(p, Location::Data, i, w, cx));
            let session = self.book.read(cx);
            let folder = |id: &str, glyph: &str, name, path: PathBuf| {
                let value = path.display().to_string();
                row()
                    .gap(px(8.))
                    .min_h(px(48.))
                    .w_full()
                    .flex_shrink_0()
                    .child(icon(glyph, 17., i.highlight()))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(strong(name, 14., i.text))
                            .child(
                                label(value.clone(), 13., i.sub)
                                    .truncate()
                                    .id(format!("path-{id}"))
                                    .menu_hint(move |w, cx| {
                                        component::tooltip::Tooltip::new(value.clone()).build(w, cx)
                                    }),
                            ),
                    )
                    .child(self.path_actions(id, path, i, cx))
            };
            for (id, glyph, name, path) in [
                (
                    "cache",
                    "database",
                    tr("缓存位置"),
                    maintenance::cache(&session.store.root),
                ),
                (
                    "logs",
                    "file-clock",
                    tr("运行日志位置"),
                    maintenance::logs(&session.store.root),
                ),
            ] {
                folders = folders.child(rule(i)).child(folder(id, glyph, name, path));
            }
            if session.store.notes != session.folder {
                folders = folders.child(rule(i)).child(folder(
                    "notes",
                    "folder",
                    tr("默认笔记"),
                    session.store.notes.clone(),
                ));
            }
            return col().gap(px(16.)).child(folders).child(label(
                tr("手动迁移前，请先保存笔记并退出所有窗口。外部笔记库需要单独复制。"),
                14.,
                i.sub,
            ));
        }
        let session = self.book.read(cx);
        let mode = session.config.index_mode;
        let status = if mode == IndexMode::Off {
            tr("索引已关闭，将直接查找原文。").to_owned()
        } else if !session.indexed {
            tr("按需加载 · 开启正文搜索时读取索引").to_owned()
        } else if session.indexing {
            if session.scanning {
                tr("正在后台索引").to_owned()
            } else {
                tf(
                    "正在索引 {0} / {1}",
                    &[&session.indexed_files, &session.entries.len()],
                )
            }
        } else {
            tf(
                "已索引 {0} / {1} 份文件",
                &[&session.hints.count(), &session.entries.len()],
            )
        };
        let mut rebuild = button("rebuild", tr("重建索引"), "refresh-cw", i, false);
        if session.indexing {
            rebuild = button("stop-index", tr("取消构建"), "x", i, false).on_click(cx.listener(
                |s, _, _, cx| {
                    s.book.update(cx, |b, cx| {
                        b.release_index();
                        cx.notify();
                    });
                },
            ));
        } else if session.scanning || mode == IndexMode::Off {
            rebuild = rebuild.opacity(0.6);
        } else {
            rebuild = rebuild.on_click(cx.listener(|s, _, _, cx| {
                s.book.update(cx, |b, cx| b.rebuild(true, cx));
            }));
        }
        let mut choices = segments("index-mode", i);
        for (id, name, option) in [
            ("index-off", tr("关闭"), IndexMode::Off),
            ("index-demand", tr("按需"), IndexMode::Demand),
            ("index-auto", tr("自动"), IndexMode::Auto),
        ] {
            choices = choices.item(
                mode == option,
                segment_label(id, name, i, mode == option).on_click(cx.listener(
                    move |s, _, _, cx| {
                        s.book.update(cx, |b, cx| {
                            b.update_config(|cfg| cfg.index_mode = option, cx);
                            b.apply_index_mode(cx);
                        });
                    },
                )),
            );
        }
        let mut body = panel(i)
            .child(
                row()
                    .child(strong(tr("索引方式"), 16., i.text))
                    .child(grow())
                    .child(choices),
            )
            .child(line(tr("全文搜索"), status, i).child(rebuild))
            .child(label(
                tr("索引只保存检索特征。未索引、超大或有改动的文件直接查找原文。"),
                14.,
                i.sub,
            ));
        let (overview, usage) = self.space_overview(
            p,
            (session.serial, session.scanning || session.indexing),
            i,
            cx,
        );
        let session = self.book.read(cx);
        for (is_log, id, name) in [(false, "cache", tr("缓存")), (true, "logs", tr("运行日志"))]
        {
            let used = index::size_label(usage[1 + usize::from(is_log)]);
            let detail = if is_log {
                tf("磁盘 {0}  ·  最近 40 条事件", &[&used])
            } else {
                used.clone()
            };
            let mut controls = row().gap(px(6.));
            if is_log {
                controls = controls.child(
                    button(
                        "show-log",
                        if p.logs.is_some() {
                            tr("收起")
                        } else {
                            tr("查看")
                        },
                        if p.logs.is_some() { "eye-off" } else { "eye" },
                        i,
                        false,
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        if let Some(p) = &mut s.preferences {
                            p.logs = if p.logs.is_some() {
                                None
                            } else {
                                Some(maintenance::recent(&s.book.read(cx).store.root))
                            };
                            cx.notify();
                        }
                    })),
                );
                controls = controls.child(
                    button("export-app-log", tr("导出"), "download", i, false)
                        .aria_label(tr("导出运行日志"))
                        .on_click(cx.listener(|_, _, w, cx| {
                            picker::Picker::save(tr("导出运行日志"), "LeafNote.log").pick(
                                w,
                                cx,
                                |s, dest, _, cx| {
                                    let root = s.book.read(cx).store.root.clone();
                                    let result = maintenance::export(&root, &dest);
                                    s.result(result, tr("运行日志已导出"), cx);
                                },
                            );
                        })),
                );
            } else {
                controls = controls.child(
                    button(
                        "show-cache",
                        if p.show_cache {
                            tr("收起")
                        } else {
                            tr("查看")
                        },
                        if p.show_cache { "eye-off" } else { "eye" },
                        i,
                        false,
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        if let Some(p) = &mut s.preferences {
                            p.show_cache = !p.show_cache;
                            cx.notify();
                        }
                    })),
                );
            }
            controls = controls.child(
                danger_button(format!("purge-{id}"), tr("清除"), "trash", i).on_click(cx.listener(
                    move |s, _, w, cx| {
                        s.dialog = Some(Dialog::Clear(is_log));
                        s.focus.focus(w, cx);
                        cx.notify();
                    },
                )),
            );
            body = body
                .child(rule(i))
                .child(line(name, detail, i).child(controls));
            if !is_log && p.show_cache {
                let mut lines = vec![tf(
                    "{0}  ·  {1}  ·  {2} 份检索特征",
                    &[&storage::search::NAME, &used, &session.hints.count()],
                )];
                lines.extend(self.images.read(cx).inventory());
                body = body.child(
                    label(lines.join("\n"), 14., i.sub)
                        .p(px(12.))
                        .bg(rgb(i.bg))
                        .rounded(px(8.))
                        .line_height(px(23.)),
                );
            }
        }
        if let Some(log) = &p.logs {
            body = body.child(
                label(
                    if log.is_empty() {
                        tr("暂无记录").into()
                    } else {
                        log.iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join("\n")
                    },
                    14.,
                    i.sub,
                )
                .p(px(12.))
                .bg(rgb(i.bg))
                .rounded(px(8.))
                .line_height(px(23.)),
            );
        }
        let release = button("clear-memory", tr("释放内存"), "eraser", i, false).on_click(
            cx.listener(|s, _, _, cx| {
                s.book.update(cx, |book, cx| {
                    book.cache_generation += 1;
                    cx.notify();
                });
                s.success(tr("已释放图片缓存"), cx);
            }),
        );
        let check = button(
            "check-database",
            if p.checking_db {
                tr("正在检查数据库…")
            } else {
                tr("检查完整性")
            },
            "hard-drive",
            i,
            false,
        )
        .on_click(cx.listener(|s, _, _, cx| s.check_database(cx)));
        body = body
            .child(rule(i))
            .child(
                line(
                    tr("图片缓存（内存）"),
                    index::size_label(self.images.read(cx).usage()),
                    i,
                )
                .child(release),
            )
            .child(rule(i))
            .child(
                line(
                    tr("本地数据库"),
                    format!(
                        "{}  ·  {}",
                        storage::database::NAME,
                        index::size_label(usage[0])
                    ),
                    i,
                )
                .child(check),
            );
        col().gap(px(16.)).child(overview).child(body)
    }
}
