//! Preflight every note before moving any. Never replace a destination.
//! The existing session move updates each open document and its tabs.
use super::*;
use crate::storage::manage::Transfer;

impl Room {
    pub(super) fn choose_destination(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(marked) = self.sidebar.dir.marked.as_ref().filter(|s| !s.is_empty()) else {
            self.msg(tr("请选择笔记"), cx);
            return;
        };
        let selected = marked.clone();
        picker::Picker::folder(tr("移动到文件夹"))
            .at(&self.book.read(cx).folder)
            .pick(w, cx, move |s, parent, _, cx| {
                if s.sidebar.dir.marked.as_ref() == Some(&selected) {
                    s.move_marked(parent, cx);
                }
            });
    }

    pub(in crate::ui) fn move_marked(&mut self, parent: PathBuf, cx: &mut Cx) {
        let Some(marked) = self.sidebar.dir.marked.as_ref().filter(|s| !s.is_empty()) else {
            return;
        };
        let book = self.book.read(cx);
        if self.activity.is_some()
            || self.dialog.is_some()
            || book.copying
            || book.deleting.is_some()
        {
            return;
        }
        if marked
            .iter()
            .any(|p| book.protected(p, cx) || book.store.protect_anchor(p).is_err())
        {
            self.msg(tr("请先保存或关闭正在编辑的笔记"), cx);
            return;
        }
        let selected = marked.clone();
        let root = book.folder.clone();
        let data = book.store.root.clone();
        self.activity = Some(tr("正在移动笔记…").into());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let paths = selected.clone();
            let plans = cx
                .background_executor()
                .spawn(async move {
                    paths
                        .iter()
                        .map(|path| {
                            anyhow::ensure!(
                                path.is_file() && index::markdown(path),
                                crate::i18n::Message::new("文件路径已重定向")
                            );
                            Transfer::inspect(&root, path, &parent, &data, false)
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.activity = None;
                let mut moved = 0usize;
                let result = plans.and_then(|plans| {
                    anyhow::ensure!(
                        s.sidebar.dir.marked.as_ref() == Some(&selected),
                        crate::i18n::Message::new("目录已更改或有笔记正在编辑，请刷新后重试")
                    );
                    s.book.update(cx, |book, cx| {
                        anyhow::ensure!(
                            !plans.iter().any(|p| book.protected(p.source(), cx)),
                            crate::i18n::Message::new("请先保存或关闭正在编辑的笔记")
                        );
                        for plan in plans {
                            book.move_prepared(&plan, cx)?;
                            moved += 1;
                        }
                        Ok(())
                    })
                });
                match result {
                    Ok(()) => {
                        s.sidebar.end_batch();
                        s.success(tf("已移动 {0} 篇笔记", &[&moved]), cx);
                    }
                    Err(e) => {
                        let why = crate::i18n::user_error(&e);
                        if moved == 0 {
                            s.failure(why, cx);
                        } else {
                            s.failure(tf("已移动 {0} 篇，其余未移动。{1}", &[&moved, &why]), cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
