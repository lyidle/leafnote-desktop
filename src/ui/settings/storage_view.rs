use super::*;
use anyhow::Context as _;
use path_field::Location;
use storage::maintenance;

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
            .h(px(30.))
            .gap(px(6.))
            .child(label("*", 15., i.danger()))
            .child(strong(title, 16., i.text))
            .child(grow());
        if dirty {
            let path = current.clone();
            let reset = field.clone();
            heading = heading.child(
                path_field::keyboard(tool(format!("reset-{id}"), "rotate-ccw", tr("撤销"), i), i)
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
        let mut apply = button(format!("apply-{id}"), tr("应用"), "", i, enabled);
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
            .gap(px(8.))
            .child(path_field::input(
                input_id,
                field,
                title,
                path_field::Mode::edit(problem.is_none()),
                i,
                cx,
            ))
            .child(choose)
            .child(apply);
        col()
            .gap(px(4.))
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
        let action = |action: &str, glyph: &str, hint: &'static str| {
            let id_text = format!("{action}-{id}");
            if matches!(id, "home" | "prefs") {
                let hint = format!("{hint} · {}", path.display());
                path_field::keyboard(tool(id_text, glyph, hint, i), i)
            } else {
                tool(id_text, glyph, hint, i)
            }
        };
        row()
            .gap(px(4.))
            .child(action("copy", "copy", tr("复制路径")).on_click(cx.listener(
                move |s, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.display().to_string()));
                    s.success(tr("已复制路径"), cx);
                },
            )))
            .child(
                action("open", "folder-open", tr("打开文件夹")).on_click(cx.listener(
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
                .child(
                    row()
                        .child(strong(tr("文件位置"), 18., i.text))
                        .child(grow())
                        .child(self.transfer_actions(Part::Locations, 0, i, cx)),
                )
                .child(self.location_setting(p, Location::Library, i, w, cx))
                .child(self.location_setting(p, Location::Data, i, w, cx));
            let session = self.book.read(cx);
            if session.store.notes != session.folder {
                let notes = &session.store.notes;
                folders =
                    folders.child(
                        line(tr("默认笔记"), notes.display().to_string(), i)
                            .child(self.path_actions("notes", notes.clone(), i, cx)),
                    );
            }
            return col().gap(px(16.)).child(folders).child(label(
                tr("手动迁移前，请先保存笔记并退出所有窗口。外部笔记库需要单独复制。"),
                14.,
                i.sub,
            ));
        }
        let session = self.book.read(cx);
        let root = &session.store.root;
        let cache = maintenance::cache(root);
        let logs = maintenance::logs(root);
        let status = if !session.indexed {
            tr("按需加载 · 开启正文搜索时读取索引").to_owned()
        } else if session.indexing {
            tr("正在后台索引").to_owned()
        } else {
            tf(
                "已索引 {0} / {1} 份文件",
                &[&session.hints.count(), &session.entries.len()],
            )
        };
        let mut rebuild = button("rebuild", tr("重建索引"), "refresh-cw", i, false);
        if session.scanning || session.indexing {
            rebuild = rebuild.opacity(0.6);
        } else {
            rebuild = rebuild.on_click(cx.listener(|s, _, _, cx| {
                s.book.update(cx, |b, cx| b.rebuild(true, cx));
            }));
        }
        let mut body = panel(i)
            .child(line(tr("全文搜索"), status, i).child(rebuild))
            .child(label(
                tr("索引只保存检索特征。未索引、超大或有改动的文件直接查找原文。"),
                14.,
                i.sub,
            ));
        // Page entry and changes to the library/index refresh disk metadata.
        // Hover and transition frames reuse the same snapshot.
        let pending = session.scanning || session.indexing;
        let usage = match p.disk_usage {
            Some((serial, busy, usage)) if serial == session.serial && busy == pending => usage,
            _ => {
                let usage = [
                    maintenance::usage(root, false),
                    maintenance::usage(root, true),
                ];
                p.disk_usage = Some((session.serial, pending, usage));
                usage
            }
        };
        for (is_log, id, name, dir) in [
            (false, "cache", tr("缓存"), cache),
            (true, "logs", tr("运行日志"), logs),
        ] {
            let used = index::size_label(usage[usize::from(is_log)]);
            let detail = if is_log {
                tf("磁盘 {0}  ·  最近 40 条事件", &[&used])
            } else {
                tf(
                    "索引 {0}  ·  本窗口图片 {1}",
                    &[&used, &index::size_label(self.images.read(cx).usage())],
                )
            };
            let mut controls = row().gap(px(6.)).child(self.path_actions(id, dir, i, cx));
            if is_log {
                controls = controls.child(
                    tool("export-app-log", "download", tr("导出运行日志"), i).on_click(
                        cx.listener(|_, _, w, cx| {
                            picker::Picker::save(tr("导出运行日志"), "LeafNote.log").pick(
                                w,
                                cx,
                                |s, dest, _, cx| {
                                    let root = s.book.read(cx).store.root.clone();
                                    let result = maintenance::export(&root, &dest);
                                    s.result(result, tr("运行日志已导出"), cx);
                                },
                            );
                        }),
                    ),
                );
                controls = controls.child(
                    tool(
                        "show-log",
                        if p.logs.is_some() { "eye-off" } else { "eye" },
                        if p.logs.is_some() {
                            tr("收起")
                        } else {
                            tr("查看")
                        },
                        i,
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
            } else {
                controls = controls.child(
                    tool(
                        "show-cache",
                        if p.show_cache { "eye-off" } else { "eye" },
                        if p.show_cache {
                            tr("收起")
                        } else {
                            tr("查看")
                        },
                        i,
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
                tool(format!("purge-{id}"), "trash", tr("清除"), i).on_click(cx.listener(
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
        body
    }
}
