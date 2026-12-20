use super::*;
use crate::i18n::tr;
use crate::storage::manage::Deletion;
use std::rc::Rc;

type ItemAction = dyn Fn(&mut Room, PathBuf, &mut Window, &mut Cx);

impl Room {
    pub(super) fn browse(&mut self, path: PathBuf, w: &mut Window, cx: &mut Cx) {
        if self.dialog.is_some() || self.activity.is_some() {
            return;
        }
        if path.is_dir() {
            self.enter_folder(path, w, cx);
        } else if index::supported(&path) {
            if self.sticky && self.sidebar.open {
                self.toggle_sidebar(w, cx);
            }
            self.open(path, w, cx);
        } else {
            // Never execute an arbitrary file just because it is in a notebook.
            self.result(platform::reveal(&path, false), "", cx);
        }
    }

    pub(super) fn pick_external(&mut self, w: &mut Window, cx: &mut Cx) {
        let dialog = rfd::FileDialog::new()
            .set_title(tr("打开笔记"))
            .set_directory(self.sidebar_folder(cx))
            .add_filter(tr("Markdown · 纯文本"), index::EXTENSIONS);
        if self.sticky {
            if let Some(path) = dialog.pick_file() {
                self.browse(path, w, cx);
            }
        } else if let Some(paths) = dialog.pick_files() {
            self.open_many(paths, w, cx);
        }
    }

    pub(super) fn path_menu(
        mut menu: PopupMenu,
        view: WeakEntity<Self>,
        path: PathBuf,
        tab: Option<usize>,
        can_reorder: bool,
    ) -> PopupMenu {
        let item = |name: &'static str, action: Rc<ItemAction>| {
            let path = path.clone();
            let handle = view.clone();
            PopupMenuItem::new(name).on_click(move |_, w, cx| {
                let _ = handle.update(cx, |s, cx| action(s, path.clone(), w, cx));
            })
        };
        let folder = path.is_dir();
        let note = !folder && index::supported(&path);
        if tab.is_none() && (folder || note) {
            menu = menu.item(item(tr("打开"), Rc::new(|s, p, w, cx| s.browse(p, w, cx))));
        }
        if note {
            menu = menu.item(item(
                tr("用新便签打开"),
                Rc::new(|s, p, _, cx| launch(s.book.clone(), true, vec![p], None, cx)),
            ));
        }
        if folder {
            menu = menu
                .item(item(
                    tr("在此新建笔记"),
                    Rc::new(|s, p, w, cx| s.create(Some(p), w, cx)),
                ))
                .item(item(
                    tr("新建子文件夹"),
                    Rc::new(|s, p, w, cx| s.new_folder(p, w, cx)),
                ));
        }
        menu = menu
            .separator()
            .item(item(
                tr("重命名…"),
                Rc::new(|s, p, w, cx| s.rename(p, w, cx)),
            ))
            .item(item(
                Cmd::Reveal.label(),
                Rc::new(|s, p, _, cx| s.result(platform::reveal(&p, false), "", cx)),
            ))
            .item(item(
                tr("复制路径"),
                Rc::new(|s, p, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(p.display().to_string()));
                    s.msg(tr("已复制路径"), cx);
                }),
            ));
        if let Some(k) = tab {
            menu = menu.separator().item(item(
                tr("关闭页签"),
                Rc::new(move |s, _, w, cx| s.close_tab(k, w, cx)),
            ));
        } else if can_reorder {
            for (text, up) in [
                (tr("自定义顺序 · 上移"), true),
                (tr("自定义顺序 · 下移"), false),
            ] {
                menu = menu.item(item(
                    text,
                    Rc::new(move |s, p, _, cx| s.move_item(&p, up, cx)),
                ));
            }
        }
        menu.separator().item(
            item(
                tr("永久删除…"),
                Rc::new(|s, p, w, cx| s.request_removal(p, w, cx)),
            )
            .danger(),
        )
    }
    pub(super) fn request_removal(&mut self, path: PathBuf, w: &mut Window, cx: &mut Cx) {
        let book = self.book.read(cx);
        if let Err(e) = book.store.protect_anchor(&path) {
            self.msg(crate::i18n::user_error(&e), cx);
            return;
        }
        if book.protected(&path, cx) {
            self.msg(tr("请先保存或关闭正在编辑的笔记"), cx);
            return;
        }
        if !path.starts_with(&book.folder) {
            self.msg(tr("请先将文件所在目录打开为笔记库"), cx);
            return;
        }
        let root = book.folder.clone();
        let protected = book.store.root.clone();
        self.activity = Some(tr("正在核对文件及附件…").into());
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { Deletion::inspect(&root, &path, &protected) })
                .await;
            let _ = this.update_in(cx, |s, w, cx| {
                s.activity = None;
                match r {
                    Ok(mut plan) => {
                        s.book.read(cx).preserve_open_media(&mut plan, cx);
                        s.dialog = Some(Dialog::Delete(plan));
                        s.focus.focus(w, cx);
                    }
                    Err(e) => s.msg(crate::i18n::user_error(&e), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn remove_files(&mut self, mut plan: Deletion, w: &mut Window, cx: &mut Cx) {
        let b = self.book.read(cx);
        if b.folder != plan.root
            || b.store.root != plan.protected
            || b.store.protect_anchor(&plan.target).is_err()
            || b.protected(&plan.target, cx)
            || b.deleting.is_some()
            || b.copying
        {
            self.msg(tr("目录已更改或有笔记正在编辑，请刷新后重试"), cx);
            return;
        }
        b.preserve_open_media(&mut plan, cx);
        self.book.update(cx, |s, cx| {
            s.deleting = Some(plan.target.clone());
            cx.notify();
        });
        self.activity = Some(tr("正在清理…").into());
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let (gone, r) = cx
                .background_executor()
                .spawn(async move {
                    let r = plan.apply();
                    let mut gone = plan.paths();
                    if r.is_err() {
                        gone.retain(|p| p.try_exists().is_ok_and(|exists| !exists));
                    }
                    (gone, r)
                })
                .await;
            let _ = this.update_in(cx, |s, _, cx| {
                s.activity = None;
                s.book.update(cx, |book, cx| {
                    book.deleting = None;
                    if !gone.is_empty() {
                        book.removed(gone, cx);
                    } else {
                        book.refresh_if_listed(cx);
                    }
                });
                s.result(r, tr("已永久删除并清理关联数据"), cx);
                cx.notify();
            });
        })
        .detach();
    }
}
