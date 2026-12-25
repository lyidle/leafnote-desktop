//! Directory browsing and changes inside the library. Deletion is previewed,
//! reviewed, revalidated and only then applied.
//! Never follow a link and never treat arbitrary Markdown links as owned files.
use super::{index, normal_path};
use crate::i18n::Message;
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use walkdir::WalkDir;

mod images;
mod rename;
mod transfer;
pub use rename::Rename;
pub use transfer::{Transfer, incoming};

pub(crate) const COPY_PREFIX: &str = ".leafnote-copy-";

fn visible(name: &std::ffi::OsStr, dir: bool) -> bool {
    name != ".git" && !(dir && name.as_encoded_bytes().starts_with(COPY_PREFIX.as_bytes()))
}

pub fn relocate(path: &mut PathBuf, old: &Path, new: &Path) -> bool {
    let Ok(rest) = path.strip_prefix(old) else {
        return false;
    };
    *path = if rest.as_os_str().is_empty() {
        new.to_owned()
    } else {
        new.join(rest)
    };
    true
}

/// Single directory, one metadata read per child and no body, thumbnail or recursion.
pub fn children(root: &Path, dir: &Path, token: &index::Cancel) -> Result<Vec<index::Entry>> {
    let root = normal_path(root)?;
    let actual = normal_path(dir)?;
    ensure!(
        actual == dir && actual.starts_with(&root),
        Message::new("目录已超出当前笔记库")
    );
    let mut nodes = vec![];
    for result in fs::read_dir(dir)? {
        if index::cancelled(token) {
            break;
        }
        let Ok(entry) = result else { continue };
        let path = entry.path();
        if let Ok(kind) = entry.file_type()
            && (kind.is_dir() || index::markdown(&path))
            && let Ok(info) = entry.metadata()
            && plain(&info)
            && visible(&entry.file_name(), info.is_dir())
            && let Ok(node) = index::Entry::with_info(path, &root, info)
        {
            nodes.push(node);
        }
    }
    Ok(nodes)
}

pub fn create_folder(root: &Path, parent: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        normal_path(parent)? == parent && parent.starts_with(root),
        Message::new("文件夹已更改")
    );
    let name = name.trim();
    ensure!(
        index::valid_leaf(name),
        Message::new("请输入有效的文件夹名称")
    );
    let path = parent.join(name);
    fs::create_dir(&path).with_context(|| Message::new("无法新建文件夹，名称可能已存在"))?;
    Ok(path)
}

fn plain(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    !m.is_symlink() && (m.is_file() || m.is_dir())
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileInfo {
    path: PathBuf,
    len: u64,
    modified: SystemTime,
    dir: bool,
}
fn info(path: &Path) -> Result<FileInfo> {
    let m = fs::symlink_metadata(path)?;
    ensure!(plain(&m), Message::new("请先移除目录中的链接或特殊文件"));
    Ok(FileInfo {
        path: path.to_owned(),
        len: if m.is_file() { m.len() } else { 0 },
        modified: m.modified()?,
        dir: m.is_dir(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deletion {
    pub root: PathBuf,
    targets: Vec<PathBuf>,
    pub protected: PathBuf,
    items: Vec<FileInfo>,
    images: Vec<FileInfo>,
    pub remove_images: bool,
    pub image_check_failed: bool,
}
impl Deletion {
    pub fn inspect(root: &Path, target: &Path, protected: &Path) -> Result<Self> {
        Self::inspect_with(root, target, protected, true)
    }
    /// A multi-selection only ever contains sibling Markdown files. Do not
    /// infer ownership of attachments across multiple notes. Inspect the
    /// entire selection again before deleting even the first file.
    pub fn inspect_selection(root: &Path, targets: &[PathBuf], protected: &Path) -> Result<Self> {
        let Some((first, rest)) = targets.split_first() else {
            anyhow::bail!(Message::new("请选择笔记"));
        };
        if rest.is_empty() {
            return Self::inspect(root, first, protected);
        }
        let mut seen = std::collections::HashSet::new();
        ensure!(
            targets.iter().all(|p| p.parent() == first.parent()
                && seen.insert(p)
                && index::markdown(p)
                && p.is_file()),
            Message::new("目录已更改或有笔记正在编辑，请刷新后重试")
        );
        let mut plan = Self::inspect_with(root, first, protected, false)?;
        ensure!(!plan.folder(), Message::new("文件路径已重定向"));
        for path in rest {
            let item = Self::inspect_with(root, path, protected, false)?;
            ensure!(!item.folder(), Message::new("文件路径已重定向"));
            plan.items.extend(item.items);
            plan.targets.extend(item.targets);
        }
        Ok(plan)
    }
    pub fn targets(&self) -> &[PathBuf] {
        &self.targets
    }
    fn inspect_with(
        root: &Path,
        target: &Path,
        protected: &Path,
        find_images: bool,
    ) -> Result<Self> {
        let root = normal_path(root)?;
        let protected = normal_path(protected)?;
        ensure!(
            root.is_dir() && target.is_absolute() && target != root && target.starts_with(&root),
            Message::new("不能删除笔记库根目录或库外路径")
        );
        let real = normal_path(target)?;
        ensure!(
            target == real && real.starts_with(&root) && real != root,
            Message::new("文件路径已重定向")
        );
        ensure!(
            !protected.starts_with(&real)
                && (!real.starts_with(&protected) || real.starts_with(protected.join("Notes"))),
            Message::new("不能删除应用数据目录")
        );
        ensure!(
            !normal_path(&std::env::current_exe()?)?.starts_with(&real),
            Message::new("不能删除正在运行的程序")
        );
        let mut items = vec![];
        for entry in WalkDir::new(&real)
            .follow_links(false)
            .contents_first(true)
            .sort_by_file_name()
        {
            let e = entry?;
            let p = e.path();
            ensure!(
                p.starts_with(&real) && normal_path(p)? == p,
                Message::new("目录含有重定向路径")
            );
            items.push(info(p)?);
        }
        let images = if find_images && real.is_file() {
            images::exclusive(&root, &real, &protected)
        } else {
            Ok(Vec::new())
        };
        let image_check_failed = images.is_err();
        let images = images.unwrap_or_default();
        Ok(Self {
            root,
            targets: vec![real],
            protected,
            items,
            remove_images: !images.is_empty(),
            images,
            image_check_failed,
        })
    }
    pub fn folder(&self) -> bool {
        self.items.last().is_some_and(|item| item.dir)
    }
    pub fn attachments(&self) -> usize {
        self.images.len()
    }
    pub fn image_names(&self) -> impl Iterator<Item = &Path> {
        self.images
            .iter()
            .filter_map(|item| item.path.strip_prefix(&self.root).ok())
    }
    pub fn preserve_references(&mut self, note: &Path, text: &str) {
        images::protect_open(&mut self.images, note, text)
    }
    fn selected(&self) -> impl Iterator<Item = &FileInfo> {
        self.items
            .iter()
            .chain(self.images.iter().filter(|_| self.remove_images))
    }
    pub fn paths(&self) -> Vec<PathBuf> {
        self.selected().map(|it| it.path.clone()).collect()
    }
    pub fn count(&self) -> usize {
        self.selected().filter(|e| !e.dir).count()
    }
    pub fn bytes(&self) -> u64 {
        self.selected().map(|e| e.len).sum()
    }
    #[cfg(test)]
    fn apply(&self) -> Result<()> {
        self.apply_checked(&Default::default())
    }
    pub fn apply_checked(&self, cancel: &index::Cancel) -> Result<()> {
        let check = self.remove_images && !self.images.is_empty();
        let batch = self.targets.len() > 1;
        let current = if batch {
            Self::inspect_selection(&self.root, &self.targets, &self.protected)?
        } else {
            Self::inspect_with(&self.root, &self.targets[0], &self.protected, check)?
        };
        ensure!(
            current.items == self.items
                && (!check
                    || (!index::cancelled(cancel)
                        && self.images.iter().all(|img| current
                            .images
                            .binary_search_by(|it| it.path.cmp(&img.path))
                            .is_ok_and(|n| current.images[n] == *img)))),
            Message::new("确认后目录内容发生变化，已取消，请刷新后重试")
        );
        for item in self.selected() {
            if (check || batch) && index::cancelled(cancel) {
                anyhow::bail!(Message::new("文件已更改，清理中止"));
            }
            ensure!(
                normal_path(&item.path)? == item.path
                    && item.path.starts_with(&self.root)
                    && item.path != self.root,
                Message::new("路径已改变")
            );
            if item.dir {
                fs::remove_dir(&item.path)?;
            } else {
                ensure!(
                    info(&item.path)? == *item,
                    Message::new("文件已更改，清理中止")
                );
                fs::remove_file(&item.path)?;
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::media::persist_image;
    #[test]
    fn deletion_guard_and_exclusive_attachments() -> Result<()> {
        let t = tempfile::tempdir()?;
        let root = normal_path(t.path())?;
        let data = create_folder(&root, &root, "data")?;
        let notes = create_folder(&root, &root, "books")?;
        let a = notes.join("a.md");
        let b = notes.join("b.md");
        let media = persist_image(&a, b"test", "png")?;
        fs::write(&a, &media)?;
        fs::write(&b, &media)?;
        assert!(Deletion::inspect(&root, &root, &data).is_err());
        assert!(Deletion::inspect(&root, &data, &data).is_err());
        let del = Deletion::inspect(&root, &a, &data)?;
        assert_eq!(del.attachments(), 0);
        del.apply()?;
        let other = Deletion::inspect(&root, &b, &data)?;
        assert_eq!(other.attachments(), 1);
        other.apply()?;
        assert_eq!(fs::read_dir(notes.join("assets"))?.count(), 0);
        let f = notes.join("extra.bin");
        fs::write(&f, "old")?;
        let folder = Deletion::inspect(&root, &notes, &data)?;
        fs::write(&f, "changed")?;
        assert!(folder.apply().is_err());
        let folder = Deletion::inspect(&root, &notes, &data)?;
        folder.apply()?;
        assert!(!notes.exists() && data.exists());
        Ok(())
    }
}
