//! Directory browsing and changes inside the library. Deletion is previewed,
//! reviewed, revalidated and only then applied.
//! Never follow a link and never treat arbitrary Markdown links as owned files.
use super::{index, normal_path};
use crate::i18n::Message;
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};
use walkdir::WalkDir;

mod rename;
mod transfer;
pub use rename::Rename;
pub use transfer::Transfer;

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
        if let Ok(info) = entry.metadata()
            && plain(&info)
            && visible(&entry.file_name(), info.is_dir())
            && let Ok(node) = index::Entry::with_info(entry.path(), &root, info)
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
    pub target: PathBuf,
    pub protected: PathBuf,
    items: Vec<FileInfo>,
    attachments: usize,
    retained: HashSet<PathBuf>,
}
fn collect_digests(bytes: &[u8], out: &mut HashSet<String>) {
    for i in memchr::memchr2_iter(b'i', b'I', bytes) {
        if let Some(word) = bytes.get(i..i + 68)
            && word[..4].eq_ignore_ascii_case(b"img-")
            && word[4..].iter().all(u8::is_ascii_hexdigit)
            && let Ok(s) = std::str::from_utf8(word)
        {
            out.insert(s.to_ascii_lowercase());
        }
    }
}
fn owned_media(path: &Path) -> bool {
    path.extension()
        .and_then(|x| x.to_str())
        .is_some_and(|ext| matches!(ext, "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif" | "svg"))
        && path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == "assets")
        && path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix("img-"))
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
/// Find the app's own content-addressed paste files. Only remove verified
/// attachments mentioned by the selected note and not by any surviving note.
fn attachments(root: &Path, target: &Path) -> Result<Vec<FileInfo>> {
    use sha2::{Digest, Sha256};
    let Some(parent) = target.parent() else {
        return Ok(vec![]);
    };
    let assets = parent.join("assets");
    if !assets.is_dir() || !plain(&fs::symlink_metadata(&assets)?) || !index::supported(target) {
        return Ok(vec![]);
    }
    let mut possible = vec![];
    for entry in fs::read_dir(assets)? {
        let path = entry?.path();
        if !owned_media(&path) {
            continue;
        }
        let file = info(&path)?;
        if file.dir {
            continue;
        }
        possible.push(file);
    }
    if possible.is_empty() {
        return Ok(possible);
    }
    // Require an actual local image in the Markdown being removed. A filename
    // in a code example or normal text is not proof of attachment ownership.
    let mentioned = (|| -> Result<HashSet<PathBuf>> {
        use crate::markdown::media::{self, Source};
        let page = super::file::read(target, Default::default(), None, None)?;
        let gallery = media::all(target, &page.slice, &page.text, &index::Cancel::default())?;
        Ok(gallery
            .iter()
            .filter_map(|m| match media::resolve(parent, &m.src) {
                Source::Local(p) => Some(p),
                _ => None,
            })
            .collect())
    })()
    .unwrap_or_default();
    possible.retain(|file| mentioned.contains(&file.path));
    if possible.is_empty() {
        return Ok(possible);
    }
    let mut carry = vec![0; 32768 + 100];
    for entry in WalkDir::new(root).follow_links(false) {
        let e = entry?;
        if !e.file_type().is_file() || e.path() == target || !index::supported(e.path()) {
            continue;
        }
        let mut input = fs::File::open(e.path())?;
        let mut seen = HashSet::new();
        let mut n = 0;
        loop {
            let bytes = input.read(&mut carry[n..])?;
            if bytes == 0 {
                break;
            }
            let stop = n + bytes;
            collect_digests(&carry[..stop], &mut seen);
            if !seen.is_empty() {
                possible.retain(|item| {
                    item.path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| !seen.contains(s))
                });
                if possible.is_empty() {
                    return Ok(possible);
                }
                seen.clear();
            }
            n = stop.min(100);
            carry.copy_within(stop - n..stop, 0);
        }
    }
    possible.retain(|item| {
        let mut hash = Sha256::new();
        let Ok(mut input) = fs::File::open(&item.path) else {
            return false;
        };
        if std::io::copy(&mut input, &mut hash).is_err() {
            return false;
        }
        item.path.file_stem().unwrap().to_string_lossy() == format!("img-{:x}", hash.finalize())
    });
    Ok(possible)
}
impl Deletion {
    pub fn inspect(root: &Path, target: &Path, protected: &Path) -> Result<Self> {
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
        let extras = if real.is_file() {
            attachments(&root, &real)?
        } else {
            vec![]
        };
        let count = extras.len();
        items.extend(extras);
        Ok(Self {
            root,
            target: real,
            protected,
            items,
            attachments: count,
            retained: Default::default(),
        })
    }
    pub fn attachments(&self) -> usize {
        self.attachments - self.retained.len()
    }
    pub fn preserve_references(&mut self, text: &str) {
        if self.attachments() == 0 {
            return;
        }
        let mut seen = HashSet::new();
        collect_digests(text.as_bytes(), &mut seen);
        for item in &self.items[self.items.len() - self.attachments..] {
            if item
                .path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| seen.contains(s))
            {
                self.retained.insert(item.path.clone());
            }
        }
    }
    fn selected(&self) -> impl Iterator<Item = &FileInfo> {
        self.items
            .iter()
            .filter(|it| !self.retained.contains(&it.path))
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
    pub fn apply(&self) -> Result<()> {
        let current = Self::inspect(&self.root, &self.target, &self.protected)?;
        ensure!(
            current.items == self.items && current.attachments == self.attachments,
            Message::new("确认后目录内容发生变化，已取消，请刷新后重试")
        );
        for item in self.selected() {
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
