use super::*;
use crate::i18n::{tf, tr};
use storage::manage::{Deletion, Rename};
pub(super) enum Dialog {
    Import(Box<import::Review>),
    Rename(Rename, Entity<InputState>),
    Folder(PathBuf, Entity<InputState>),
    Reload(Entity<Note>),
    Delete(Deletion),
    CopyProfile(usize, bool),
    DeleteScheme(usize, String),
    Clear(bool),
    ChangeData(PathBuf),
    ResetKeys,
    ClearKeys,
}
impl Room {
    pub(super) fn dismiss(&mut self, w: &mut Window, cx: &mut Cx) {
        self.jump = None;
        self.dialog = None;
        self.field_error = None;
        if self.sticky && self.sidebar.open {
            self.focus_list(w, cx);
        } else if self.preferences.is_none() {
            self.focus_document(w, cx);
        } else {
            self.focus.focus(w, cx);
        }
        cx.notify();
    }
    fn input(&self, text: String, w: &mut Window, cx: &mut Cx) -> Entity<InputState> {
        let field = cx.new(|cx| InputState::new(w, cx).default_value(text));
        cx.subscribe_in(&field, w, |s, field, event, w, cx| {
            if matches!(event, InputEvent::Change) && s.field_error.take().is_some() {
                cx.notify();
            }
            if matches!(event, InputEvent::PressEnter { .. })
                && matches!(&s.dialog,Some(Dialog::Rename(_,n)|Dialog::Folder(_,n)) if field==n)
            {
                s.confirm(w, cx);
            }
        })
        .detach();
        field.update(cx, |v, cx| {
            v.focus(w, cx);
            v.select_all(w, cx);
        });
        field
    }
    pub(super) fn rename(&mut self, path: PathBuf, w: &mut Window, cx: &mut Cx) {
        let book = self.book.read(cx);
        let external = self.tabs.iter().any(|t| t.path == path);
        let plan = match Rename::inspect(&book.folder, &path, &book.store.root, external) {
            Ok(plan) => plan,
            Err(e) => {
                self.failure(crate::i18n::user_error(&e), cx);
                return;
            }
        };
        let title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.field_error = None;
        let input = self.input(title, w, cx);
        self.dialog = Some(Dialog::Rename(plan, input));
        cx.notify()
    }
    pub(super) fn new_folder(&mut self, parent: PathBuf, w: &mut Window, cx: &mut Cx) {
        self.field_error = None;
        let field = self.input(tr("新建文件夹").into(), w, cx);
        self.dialog = Some(Dialog::Folder(parent, field));
        cx.notify();
    }
    fn confirm(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(d) = self.dialog.take() else { return };
        match d {
            Dialog::Import(review) => {
                self.dialog = Some(Dialog::Import(review));
                self.start_import(w, cx);
            }
            Dialog::Rename(plan, field) => {
                let value = field.read(cx).value();
                let result = self
                    .book
                    .update(cx, |book, cx| book.rename(&plan, &value, cx));
                if let Err(error) = result {
                    self.field_error = Some(crate::i18n::user_error(&error));
                    self.dialog = Some(Dialog::Rename(plan, field));
                } else {
                    self.success(tr("已重命名"), cx);
                }
            }
            Dialog::Folder(path, field) => {
                let result = manage::create_folder(
                    &self.book.read(cx).folder,
                    &path,
                    &field.read(cx).value(),
                );
                if let Err(e) = result {
                    self.dialog = Some(Dialog::Folder(path, field));
                    self.field_error = Some(crate::i18n::user_error(&e));
                } else {
                    self.book
                        .update(cx, |_, cx| cx.emit(session::Listing::Reload));
                }
            }
            Dialog::Reload(doc) => doc.update(cx, |n, cx| n.load(Direction::Reload, cx)),
            Dialog::Delete(plan) => self.remove_files(plan, w, cx),
            Dialog::DeleteScheme(target, name) => self.delete_scheme(target, &name, cx),
            Dialog::CopyProfile(source, link) => {
                self.config(
                    |cfg| {
                        cfg.copy_from(source);
                        cfg.sync = link;
                    },
                    cx,
                );
                if let Some(p) = &mut self.preferences {
                    p.invalidate();
                }
                self.success(
                    if link {
                        tr("已启用样式联动")
                    } else {
                        tr("已复制窗口设置")
                    },
                    cx,
                );
            }
            Dialog::ResetKeys | Dialog::ClearKeys => {
                if let Err(e) = self.reset_keys(matches!(d, Dialog::ClearKeys), cx) {
                    self.failure(e.to_string(), cx);
                }
            }
            Dialog::ChangeData(parent) => {
                let result = self.book.update(cx, |b, cx| {
                    anyhow::ensure!(storage::normal_path(&parent)? == parent, tr("路径已改变"));
                    b.change_data(&parent, cx)
                });
                if result.is_ok()
                    && let Some(p) = &mut self.preferences
                {
                    p.invalidate();
                }
                self.result(result, tr("已更改应用数据位置"), cx);
            }
            Dialog::Clear(log) => {
                let r = self.book.update(cx, |b, cx| b.clean(log, cx));
                if let Some(p) = &mut self.preferences {
                    p.invalidate();
                }
                self.result(
                    r,
                    if log {
                        tr("已清除日志")
                    } else {
                        tr("已清除索引和图片缓存")
                    },
                    cx,
                );
            }
        }
        if self.dialog.is_none() {
            self.dismiss(w, cx);
        }
        cx.notify();
    }
    pub(super) fn modal(&self, d: &Dialog, i: Ink, cx: &Cx) -> Div {
        let (title, message, button_name, danger) = match d {
            Dialog::Import(review) => return self.import_dialog(review, i, cx),
            Dialog::Rename(plan, _) => (
                if plan.folder() {
                    tr("重命名文件夹")
                } else {
                    tr("重命名文件")
                },
                if plan.folder() || !index::supported(plan.source()) {
                    tr("改名后，其他笔记中引用旧路径的链接需手动更新。").into()
                } else {
                    String::new()
                },
                tr("保存"),
                false,
            ),
            Dialog::Folder(..) => (tr("新建文件夹"), "".into(), tr("创建"), false),
            Dialog::Reload(_) => (
                tr("重新载入？"),
                tr("从磁盘读取最新版本，会放弃此页尚未保存的更改。").into(),
                tr("放弃并载入"),
                true,
            ),
            Dialog::Delete(plan) if plan.targets().len() > 1 => {
                let preview = plan
                    .targets()
                    .iter()
                    .take(6)
                    .filter_map(|p| p.file_name())
                    .map(|n| n.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("\n");
                let more = if plan.targets().len() > 6 {
                    "\n…"
                } else {
                    ""
                };
                let warning = tf(
                    "将永久删除 {0} 篇笔记（{1}），保留图片。此操作无法撤销。",
                    &[&plan.count(), &index::size_label(plan.bytes())],
                );
                (
                    tr("永久删除？"),
                    format!("{warning}\n\n{preview}{more}"),
                    tr("永久删除"),
                    true,
                )
            }
            Dialog::Delete(plan) => {
                let kind = if plan.folder() {
                    tr("文件夹及全部内容")
                } else {
                    tr("文件")
                };
                (
                    tr("永久删除？"),
                    tf(
                        "将删除{0}「{1}」，共 {2} 个文件（{3}）。此操作无法撤销。",
                        &[
                            &kind,
                            &plan.targets()[0]
                                .strip_prefix(&plan.root)
                                .unwrap_or(&plan.targets()[0])
                                .display(),
                            &plan.count(),
                            &index::size_label(plan.bytes()),
                        ],
                    ),
                    tr("永久删除"),
                    true,
                )
            }
            Dialog::DeleteScheme(target, name) => (
                tr("删除配色"),
                if self.book.read(cx).config.profiles[*target]
                    .colors
                    .active_name()
                    == name
                {
                    tf("删除「{0}」并切换到默认配色？", &[name])
                } else {
                    tf("确认删除「{0}」？", &[name])
                },
                tr("删除"),
                true,
            ),
            Dialog::CopyProfile(source, link) => {
                let direction = if *source == 0 {
                    tr("主窗口 → 便签")
                } else {
                    tr("便签 → 主窗口")
                };
                let detail = if *link {
                    tr("之后编辑任意一方都会同时更新另一方。")
                } else {
                    tr("复制后仍然可以分别修改。")
                };
                (
                    tr("同步窗口样式？"),
                    tf(
                        "{0}。将复制配色、文字间距、提示块和代码样式。{1}打开模式保持独立，笔记内容不变。",
                        &[&direction, &detail],
                    ),
                    tr("确认同步"),
                    false,
                )
            }
            Dialog::ChangeData(parent) => (
                tr("更改应用数据位置？"),
                tf(
                    "设置将保存到 {0}。笔记库不变，缓存按需重建。请保留原目录中的定位文件。",
                    &[&parent.join(storage::location::FOLDER).display()],
                ),
                tr("更改"),
                false,
            ),
            Dialog::Clear(true) => (
                tr("清除运行日志？"),
                tr("只移除墨页生成的运行日志，保留笔记和设置。").into(),
                tr("清除"),
                true,
            ),
            Dialog::Clear(false) => (
                tr("清除缓存？"),
                tr("将释放图片缓存并移除可重建的全文索引。当前可见的图片会按需重新加载。").into(),
                tr("清除"),
                true,
            ),
            Dialog::ClearKeys => (
                tr("清空全部"),
                tr("将清空应用内和全局快捷键。可通过“恢复默认”重新启用。").into(),
                tr("清空全部"),
                true,
            ),
            Dialog::ResetKeys => (
                tr("恢复默认快捷键？"),
                tr("所有自定义快捷键将被重置。").into(),
                tr("恢复默认"),
                true,
            ),
        };
        let mut body = panel(i)
            .w(px(if self.sticky { 372. } else { 440. }))
            .max_w(relative(0.92))
            .max_h(relative(0.92))
            .p(px(if self.sticky { 16. } else { 22. }))
            .shadow_lg()
            .gap(px(if self.sticky { 12. } else { 17. }))
            .child(strong(title, 20., i.text).flex_shrink_0());
        if !message.is_empty() {
            // Keep the actions visible even for a long relative path.
            body = body.child(
                div()
                    .id("dialog-message")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(label(message, 15., i.sub).line_height(px(24.))),
            );
        }
        if let Dialog::Delete(plan) = d {
            if plan.image_check_failed {
                body = body.child(label(tr("未能核实所有图片引用，已保留图片。"), 14., i.sub));
            } else if plan.folder() {
                body = body.child(label(
                    tr("文件夹内未列出的图片等文件也会被删除。"),
                    14.,
                    i.danger(),
                ));
            } else if plan.attachments() != 0 {
                let caption = tf("同时删除 {0} 张独用图片", &[&plan.attachments()]);
                body = body.child(
                    hit("remove-images", i)
                        .w_full()
                        .flex_shrink_0()
                        .role(Role::Switch)
                        .aria_label(caption.clone())
                        .aria_toggled(plan.remove_images.into())
                        .child(label(caption, 14., i.text))
                        .child(grow())
                        .child(switch(plan.remove_images, i))
                        .on_click(cx.listener(|s, _, _, cx| {
                            if let Some(Dialog::Delete(p)) = &mut s.dialog {
                                p.remove_images = !p.remove_images;
                                cx.notify();
                            }
                        })),
                );
                if plan.remove_images {
                    body = body.child(
                        col()
                            .id("images-to-delete")
                            .min_h_0()
                            .max_h(px(134.))
                            .overflow_y_scroll()
                            .children(plan.image_names().map(|p| {
                                label(p.display().to_string(), 13., i.sub).flex_shrink_0()
                            })),
                    );
                }
            }
        }
        if let Dialog::Rename(_, field) | Dialog::Folder(_, field) = d {
            body = body.child(validated_field(field, self.field_error.as_deref(), i));
        }
        let footer = row().justify_end().flex_wrap().flex_shrink_0().gap(px(10.));
        let confirm = if danger {
            Ink {
                accent: i.danger(),
                ..i
            }
        } else {
            i
        };
        let data_focus = self
            .preferences
            .as_ref()
            .filter(|_| matches!(d, Dialog::ChangeData(_)))
            .map(|p| &p.data_confirm);
        let action = |control| {
            if data_focus.is_some() {
                path_field::keyboard(control, i)
            } else {
                control
            }
        };
        body = body.child(
            footer
                .child(
                    action(button("cancel", tr("取消"), "x", i, false))
                        .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
                )
                .child(
                    action(button(
                        "confirm",
                        button_name,
                        if danger { "trash" } else { "check" },
                        confirm,
                        true,
                    ))
                    .on_click(cx.listener(|s, _, w, cx| s.confirm(w, cx))),
                ),
        );
        let overlay = row()
            .absolute()
            .inset_0()
            .justify_center()
            .occlude()
            .bg(rgba(0x0b142944));
        if let Some(focus) = data_focus {
            use gpui_kit::base::FocusTrapElement;
            overlay.child(body.focus_trap("change-data", focus))
        } else {
            overlay.child(body)
        }
    }
}
