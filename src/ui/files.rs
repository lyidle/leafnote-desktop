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
        let picker = picker::Picker::open(
            format!("{}  ·  {}", tr("打开笔记"), tr("Markdown · 纯文本")),
            index::EXTENSIONS,
        )
        .at(self.sidebar_folder(cx));
        if self.sticky {
            picker.pick(w, cx, |s, path, w, cx| s.browse(path, w, cx));
        } else {
            picker.many(w, cx, |s, paths, w, cx| s.open_many(paths, w, cx));
        }
    }

    pub(super) fn path_menu(
        view: WeakEntity<Self>,
        path: PathBuf,
        tab: Option<usize>,
        can_reorder: bool,
        pinned: Option<bool>,
    ) -> Vec<popup::Item> {
        let item =
            |id: &'static str, icon: &'static str, name: &'static str, action: Rc<ItemAction>| {
                let path = path.clone();
                let handle = view.clone();
                popup::Item::new(id, icon, name, move |w, cx| {
                    let _ = handle.update(cx, |s, cx| action(s, path.clone(), w, cx));
                })
            };
        let mut rows = vec![];
        let folder = path.is_dir();
        let note = !folder && index::supported(&path);
        if tab.is_none() && (folder || note) {
            rows.push(item(
                "path-open",
                if folder { "folder-open" } else { "file-text" },
                tr("打开"),
                Rc::new(|s, p, w, cx| s.browse(p, w, cx)),
            ));
        }
        if note {
            if let Some(pinned) = pinned.filter(|_| index::markdown(&path)) {
                rows.push(item(
                    "path-pin",
                    "pin",
                    if pinned {
                        tr("取消笔记置顶")
                    } else {
                        tr("置顶笔记")
                    },
                    Rc::new(move |s, p, _, cx| s.set_note_pin(&p, !pinned, cx)),
                ));
            }
            rows.push(item(
                "path-sticky",
                "sticky-note",
                tr("用新便签打开"),
                Rc::new(|s, p, _, cx| launch(s.book.clone(), true, vec![p], None, cx)),
            ));
        }
        if folder {
            rows.push(item(
                "path-note",
                "file-plus",
                tr("在此新建笔记"),
                Rc::new(|s, p, w, cx| s.create(Some(p), w, cx)),
            ));
            rows.push(item(
                "path-folder",
                "folder-plus",
                tr("新建子文件夹"),
                Rc::new(|s, p, w, cx| s.new_folder(p, w, cx)),
            ));
        }
        let rename = item(
            "path-name",
            "pencil",
            tr("重命名…"),
            Rc::new(|s, p, w, cx| s.rename(p, w, cx)),
        );
        rows.push(if rows.is_empty() {
            rename
        } else {
            rename.separate()
        });
        rows.push(item(
            "path-reveal",
            "external-link",
            Cmd::Reveal.label(),
            Rc::new(|s, p, _, cx| s.result(platform::reveal(&p, false), "", cx)),
        ));
        rows.push(item(
            "path-copy",
            "copy",
            tr("复制路径"),
            Rc::new(|s, p, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(p.display().to_string()));
                s.success(tr("已复制路径"), cx);
            }),
        ));
        if let Some(k) = tab {
            rows.push(
                item(
                    "path-close",
                    "x",
                    tr("关闭页签"),
                    Rc::new(move |s, p, w, cx| {
                        if s.tabs.get(k).is_some_and(|t| t.path == p) {
                            s.close_tab(k, w, cx);
                        }
                    }),
                )
                .separate(),
            );
        } else if can_reorder {
            for (id, icon, label, up) in [
                ("path-up", "arrow-up", tr("自定义顺序 · 上移"), true),
                ("path-down", "arrow-down", tr("自定义顺序 · 下移"), false),
            ] {
                rows.push(item(
                    id,
                    icon,
                    label,
                    Rc::new(move |s, p, _, cx| s.move_item(&p, up, cx)),
                ));
            }
        }
        rows.push(
            item(
                "path-delete",
                "trash",
                tr("永久删除…"),
                Rc::new(|s, p, w, cx| s.request_removal(p, w, cx)),
            )
            .danger()
            .separate(),
        );
        rows
    }
    pub(super) fn request_removal(&mut self, path: PathBuf, w: &mut Window, cx: &mut Cx) {
        self.request_removals(vec![path], w, cx);
    }
    pub(super) fn request_removals(&mut self, paths: Vec<PathBuf>, w: &mut Window, cx: &mut Cx) {
        if paths.is_empty() || self.activity.is_some() || self.dialog.is_some() {
            return;
        }
        let book = self.book.read(cx);
        for path in &paths {
            if let Err(e) = book.store.protect_anchor(path) {
                self.failure(crate::i18n::user_error(&e), cx);
                return;
            }
            if book.protected(path, cx) {
                self.msg(tr("请先保存或关闭正在编辑的笔记"), cx);
                return;
            }
            if !path.starts_with(&book.folder) {
                self.msg(tr("请先将文件所在目录打开为笔记库"), cx);
                return;
            }
        }
        let root = book.folder.clone();
        let protected = book.store.root.clone();
        self.activity = Some(tr("正在核对文件及附件…").into());
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { Deletion::inspect_selection(&root, &paths, &protected) })
                .await;
            let _ = this.update_in(cx, |s, w, cx| {
                s.activity = None;
                match r {
                    Ok(mut plan) => {
                        s.book.read(cx).preserve_open_media(&mut plan, cx);
                        s.dialog = Some(Dialog::Delete(plan));
                        s.focus.focus(w, cx);
                    }
                    Err(e) => s.failure(crate::i18n::user_error(&e), cx),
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
            || plan
                .targets()
                .iter()
                .any(|p| b.store.protect_anchor(p).is_err() || b.protected(p, cx))
            || b.deleting.is_some()
            || b.copying
        {
            self.msg(tr("目录已更改或有笔记正在编辑，请刷新后重试"), cx);
            return;
        }
        b.preserve_open_media(&mut plan, cx);
        let cancel = index::Cancel::default();
        self.book.update(cx, |s, cx| {
            s.deleting = Some((plan.targets().to_vec(), cancel.clone()));
            cx.notify();
        });
        self.activity = Some(tr("正在清理…").into());
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let (gone, r) = cx
                .background_executor()
                .spawn(async move {
                    let r = plan.apply_checked(&cancel);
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
                if r.is_ok() {
                    s.sidebar.end_batch();
                }
                s.result(r, tr("已永久删除并清理关联数据"), cx);
                cx.notify();
            });
        })
        .detach();
    }
}
