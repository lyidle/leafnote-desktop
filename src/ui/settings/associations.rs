use super::*;
use crate::platform::associations::{self as links, Changes, Status};
use gpui_kit::component::checkbox::Checkbox;

#[derive(Default)]
pub(super) struct FileLinks {
    rows: Option<Vec<Status>>,
    edits: HashMap<&'static str, bool>,
    error: Option<String>,
    read: Option<Task<()>>,
}

enum Change {
    Request(Changes),
    #[cfg(windows)]
    Forget(&'static str),
}

impl FileLinks {
    fn checked(&self, row: &Status) -> bool {
        self.edits
            .get(row.extensions[0])
            .copied()
            .unwrap_or(row.ours)
    }
    fn set(&mut self, key: &'static str, on: bool) {
        if let Some(row) = self
            .rows
            .as_ref()
            .and_then(|rows| rows.iter().find(|r| r.extensions[0] == key))
        {
            if row.ours == on {
                self.edits.remove(key);
            } else {
                self.edits.insert(key, on);
            }
        }
    }
    fn select_markdown(&mut self) {
        for key in links::markdown() {
            self.set(key, true);
        }
    }
    fn receive(&mut self, rows: Vec<Status>) {
        self.edits.retain(|key, on| {
            rows.iter()
                .any(|r| r.extensions[0] == *key && r.ours != *on)
        });
        self.rows = Some(rows);
        self.error = None;
    }
    pub(super) fn stage(&mut self, selected: &[String]) {
        self.edits.clear();
        for row in self.rows.iter().flatten() {
            let on = row
                .extensions
                .iter()
                .any(|e| selected.iter().any(|v| v == e));
            if row.ours != on {
                self.edits.insert(row.extensions[0], on);
            }
        }
    }
    pub(super) fn selected(&self) -> Option<Vec<String>> {
        Some(
            self.rows
                .as_ref()?
                .iter()
                .filter(|r| self.checked(r))
                .flat_map(|r| r.extensions.iter().map(|s| s.to_string()))
                .collect(),
        )
    }
    fn changes(&self) -> Changes {
        let mut changes = Changes::default();
        for row in self.rows.iter().flatten() {
            match self.edits.get(row.extensions[0]) {
                Some(true) => changes.bind.extend_from_slice(&row.extensions),
                Some(false) => changes.release.extend_from_slice(&row.extensions),
                _ => {}
            }
        }
        changes
    }
}

impl Room {
    fn edit_links(&mut self, edit: impl FnOnce(&mut FileLinks), cx: &mut Cx) {
        if let Some(p) = self
            .preferences
            .as_mut()
            .filter(|p| p.page == Page::Associations)
        {
            edit(&mut p.links);
            cx.notify();
        }
    }
    #[cfg(test)]
    pub(in crate::ui) fn link_edits(&self) -> Changes {
        self.preferences.as_ref().unwrap().links.changes()
    }
    pub(in crate::ui) fn refresh_links(&mut self, cx: &mut Cx) {
        let Some(p) = self
            .preferences
            .as_mut()
            .filter(|p| p.page == Page::Associations)
        else {
            return;
        };
        if self.activity.is_some() {
            return;
        }
        p.links.error = None;
        // Replacing the read cancels delivery of an outdated result. Leaving
        // Preferences also drops the read, including its weak window handle.
        p.links.read = Some(cx.spawn(async move |this, cx| {
            let result = links::inspect(cx.background_executor()).await;
            let _ = this.update(cx, |s, cx| {
                if let Some(p) = s
                    .preferences
                    .as_mut()
                    .filter(|p| p.page == Page::Associations)
                {
                    match result {
                        Ok(rows) => {
                            p.links.receive(rows);
                            if let Some(wanted) = p.pending_links.take() {
                                p.links.stage(&wanted);
                            }
                        }
                        Err(e) => {
                            let message = tf("读取失败 · {0}", &[&crate::i18n::user_error(&e)]);
                            p.links.error = Some(message.clone());
                            s.failure(message, cx);
                        }
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn request_links(&mut self, changes: Changes, _w: &mut Window, cx: &mut Cx) {
        #[cfg(target_os = "macos")]
        if let Some(row) = self
            .preferences
            .as_ref()
            .and_then(|p| p.links.rows.as_ref())
            .and_then(|rows| {
                rows.iter().find(|r| {
                    r.ours
                        && r.extensions.iter().any(|e| changes.release.contains(e))
                        && !changes.replacements.iter().any(|(k, _)| *k == r.extensions)
                })
            })
        {
            let group = row.extensions.clone();
            picker::Picker::open(
                tf("为 {0} 选择其他默认应用", &[&links::label(&group)]),
                &["app"],
            )
            .at("/Applications")
            .pick(_w, cx, move |s, path, w, cx| {
                let mut next = changes;
                next.replacements.push((group, path));
                s.request_links(next, w, cx);
            });
            return;
        }
        self.change_links(Change::Request(changes), cx)
    }

    fn change_links(&mut self, change: Change, cx: &mut Cx) {
        if self.activity.is_some() || cx.is_test() {
            return;
        }
        if matches!(change, Change::Request(_)) {
            self.edit_links(
                |state| {
                    state.edits.clear();
                    state.read = None;
                    state.rows = None;
                },
                cx,
            );
        }
        self.activity = Some(tr("正在请求系统更新打开方式…").into());
        cx.spawn(async move |this, cx| {
            let result = match change {
                Change::Request(exts) => match std::env::current_exe() {
                    Ok(exe) => links::request(exe, exts, cx.background_executor()).await,
                    Err(e) => Err(e.into()),
                },
                #[cfg(windows)]
                Change::Forget(ext) => links::forget(ext, cx.background_executor()).await,
            };
            let _ = this.update(cx, |s, cx| {
                s.activity = None;
                match result {
                    Ok(done) => s.success(done, cx),
                    Err(e) => s.failure(crate::i18n::user_error(&e), cx),
                }
                s.refresh_links(cx);
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn file_links(&self, state: &FileLinks, i: Ink, cx: &Cx) -> Div {
        let note = if cfg!(target_os = "linux") {
            tr("Linux 按文件类型关联。取消时恢复先前的默认应用。")
        } else if cfg!(windows) {
            tr("勾选要用墨页打开的格式，保存后自动检测。仍需确认时会打开 Windows 默认应用设置。")
        } else {
            tr("同一行的后缀共享文稿类型。保存时按 macOS 提示确认，取消勾选时选择其他应用。")
        };
        let changed = state.changes();
        let mut header = row()
            .gap(px(7.))
            .flex_wrap()
            .child(strong(tr("双击时用墨页打开"), 17., i.text))
            .child(grow());
        if state.rows.is_some() && state.error.is_none() {
            header = header.child(
                action(
                    "bind-markdown",
                    tr("全选 Markdown"),
                    "list-checks",
                    i.text,
                    i.highlight(),
                )
                .on_click(cx.listener(|s, _, _, cx| s.edit_links(FileLinks::select_markdown, cx))),
            );
            let mut save = button("save-links", tr("保存"), "save", i, true);
            if changed.is_empty() {
                save = save.opacity(0.45).cursor_default();
            } else {
                save = save.on_click(
                    cx.listener(move |s, _, w, cx| s.request_links(changed.clone(), w, cx)),
                );
            }
            header = header.child(save);
        }
        header = header.child(
            tool(
                "links-refresh",
                "refresh-cw",
                tr("重新检测并放弃未保存的更改"),
                i,
            )
            .on_click(cx.listener(|s, _, _, cx| {
                s.edit_links(|l| l.edits.clear(), cx);
                s.refresh_links(cx);
            })),
        );
        let mut panel = panel(i)
            .child(header)
            .child(label(note, 14., i.sub).line_height(px(22.)));
        if let Some(error) = &state.error {
            panel = panel.child(label(error.clone(), 14., i.danger()));
        } else if let Some(rows) = &state.rows {
            for status in rows {
                let ext = status.extensions[0];
                let active = state.checked(status);
                let current = if status.ours {
                    tr(NAME)
                } else {
                    status.current.as_deref().unwrap_or(tr("未设置"))
                };
                let checkbox = Checkbox::new(SharedString::from(format!("file-handler-{ext}")))
                    .checked(active)
                    .label(links::label(&status.extensions))
                    .on_change(cx.listener(move |s, on: &bool, _, cx| {
                        s.edit_links(|l| l.set(ext, *on), cx)
                    }));
                let mut item = row()
                    .min_h(px(36.))
                    .gap(px(12.))
                    .flex_wrap()
                    .child(row().control_id(format!("associate-{ext}")).child(checkbox))
                    .child(grow())
                    .child(
                        label(tf("当前 · {0}", &[&current]), 14., i.sub)
                            .max_w(px(265.))
                            .truncate(),
                    );
                if active != status.ours {
                    item = item.child(label(
                        if active {
                            tr("待关联")
                        } else {
                            tr("待更改")
                        },
                        14.,
                        i.highlight(),
                    ));
                }
                #[cfg(windows)]
                if status.registered && !status.ours && !active {
                    item = item.child(
                        action(
                            format!("unbind-{ext}"),
                            tr("移出打开方式"),
                            "unlink",
                            i.danger(),
                            i.danger(),
                        )
                        .on_click(
                            cx.listener(move |s, _, _, cx| s.change_links(Change::Forget(ext), cx)),
                        ),
                    );
                }
                panel = panel.child(rule(i)).child(item);
            }
        } else {
            panel = panel.child(label(tr("正在读取系统的打开方式…"), 15., i.sub));
        }
        col().gap(px(14.)).child(panel).child(
            label(
                tr("“全选 Markdown”不包含 .txt。移动便携版前，请先更换默认应用，迁移后再重新关联。"),
                14.,
                i.sub,
            )
            .line_height(px(22.)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{FileLinks, Status, links};

    fn snapshot(ours: bool) -> Vec<Status> {
        [links::markdown(), vec!["txt"]]
            .into_iter()
            .map(|extensions| Status {
                ours: ours && extensions[0] == "md",
                extensions,
                current: None,
                #[cfg(windows)]
                registered: true,
            })
            .collect()
    }

    #[test]
    fn system_check_is_distinct_from_pending_edits_and_open_with() {
        let mut state = FileLinks::default();
        state.receive(snapshot(false));
        assert!(!state.checked(&state.rows.as_ref().unwrap()[0]));
        state.select_markdown();
        assert_eq!(state.changes().bind, links::markdown());
        assert!(state.changes().release.is_empty());
        state.receive(snapshot(true));
        assert!(state.changes().is_empty());
        state.set("md", false);
        state.set("txt", true);
        assert_eq!(state.changes().release, links::markdown());
        assert_eq!(state.changes().bind, vec!["txt"]);
        state.edits.clear();
        state.receive(snapshot(true));
        assert!(state.checked(&state.rows.as_ref().unwrap()[0]));
        assert!(!state.checked(&state.rows.as_ref().unwrap()[1]));
    }
}
