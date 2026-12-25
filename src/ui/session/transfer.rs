//! Moves rebase open buffers and tabs together. Copies publish only saved
//! bytes from disk, with all tree enumeration and file I/O on a worker.
use super::*;
use crate::storage::manage::{Transfer, relocate};
use anyhow::ensure;

impl Session {
    fn ready_to_transfer(&self) -> Result<()> {
        ensure!(
            self.deleting.is_none() && !self.copying,
            Message::new("文件操作尚未完成，请稍后重试")
        );
        Ok(())
    }
    pub(in crate::ui) fn move_to(
        &mut self,
        path: &Path,
        parent: &Path,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.ready_to_transfer()?;
        let plan = Transfer::inspect(&self.folder, path, parent, &self.store.root, false)?;
        self.move_prepared(&plan, cx)
    }
    pub(in crate::ui) fn move_prepared(
        &mut self,
        plan: &Transfer,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.relocate_open(
            plan.source(),
            plan.destination().to_owned(),
            maintenance::Event::Moved,
            cx,
            |root, _| plan.apply_move(root),
        )
    }
    pub(in crate::ui) fn copy_to(
        &mut self,
        source: PathBuf,
        parent: PathBuf,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<PathBuf>>> {
        self.ready_to_transfer()?;
        ensure!(
            !self.protected(&source, cx),
            Message::new("请先保存要复制的笔记，等待读写完成后重试")
        );
        self.store.protect_anchor(&source)?;
        if parent != self.store.notes {
            self.store.protect_anchor(&parent)?;
        }
        let root = self.folder.clone();
        let data = self.store.root.clone();
        self.copying = true;
        cx.notify();
        Ok(cx.spawn(async move |book, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let plan = Transfer::inspect(&root, &source, &parent, &data, true)?;
                    plan.apply_copy(&root)?;
                    Ok::<_, anyhow::Error>(plan.destination().to_owned())
                })
                .await;
            let _ = book.update(cx, |b, cx| {
                b.copying = false;
                if result.is_ok() {
                    maintenance::record(&b.store.root, maintenance::Event::Copied);
                    b.refresh_if_listed(cx);
                }
                cx.notify();
            });
            result
        }))
    }

    pub(super) fn relocate_open(
        &mut self,
        old: &Path,
        new: PathBuf,
        log: maintenance::Event,
        cx: &mut Context<Self>,
        perform: impl FnOnce(&Path, &Path) -> Result<()>,
    ) -> Result<()> {
        self.ready_to_transfer()?;
        if old == new {
            return Ok(());
        }
        self.store.protect_anchor(old)?;
        self.store.protect_anchor(&new)?;
        let mut moved = Vec::new();
        for (path, weak) in &self.registry {
            let Some(doc) = weak.upgrade() else { continue };
            ensure!(
                !path.starts_with(&new),
                Message::new("目标名称仍有打开的笔记")
            );
            if !path.starts_with(old) {
                continue;
            }
            let n = doc.read(cx);
            ensure!(
                !n.busy() && n.composing.is_none(),
                Message::new("正在读写笔记或组字，请稍后重试")
            );
            ensure!(
                n.slice
                    .as_ref()
                    .is_some_and(|s| file::Stamp::read(path).ok() == Some(s.stamp)),
                Message::new("原文件已改变，请先重新载入")
            );
            moved.push((path.clone(), doc));
        }
        // Keep the final stamp check, exclusive rename and registry update
        // in one UI turn. A scheduled autosave then uses the new path.
        perform(&self.folder, &new)?;
        for (path, doc) in moved {
            self.registry.remove(&path);
            let next = doc.update(cx, |note, cx| {
                relocate(&mut note.path, old, &new);
                cx.emit(Change::State);
                note.path.clone()
            });
            self.registry.insert(next, doc.downgrade());
        }
        self.config.renamed(old, &new);
        self.settings_dirty = true;
        self.persist(cx);
        maintenance::record(&self.store.root, log);
        cx.emit(Renamed {
            old: old.to_owned(),
            new,
        });
        self.refresh_if_listed(cx);
        Ok(())
    }
}
