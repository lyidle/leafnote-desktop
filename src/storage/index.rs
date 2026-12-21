//! The notebook is a directory. No body text or thumbnails live in the index.
use crate::i18n::{Message, tf};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::SystemTime,
};
use walkdir::WalkDir;
pub const EXTENSIONS: &[&str] = &["md", "markdown", "mdown", "mkd", "txt"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Modified,
    Kind,
    Size,
    Name,
    Manual,
}
impl Sort {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Modified, "修改时间"),
        (Self::Kind, "文件类型"),
        (Self::Size, "文件大小"),
        (Self::Name, "名称"),
        (Self::Manual, "自定义"),
    ];
    pub fn label(self) -> &'static str {
        Self::ALL.iter().find(|(s, _)| *s == self).unwrap().1
    }
}

/// Directory views and recursive search share the same Markdown filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Folder,
    Note,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u64,
    pub modified: SystemTime,
    key: Box<str>,
}
fn extension(path: &Path) -> Option<&'static str> {
    let s = path.extension()?.to_str()?;
    EXTENSIONS
        .iter()
        .copied()
        .find(|ext| ext.eq_ignore_ascii_case(s))
}
pub fn supported(path: &Path) -> bool {
    extension(path).is_some()
}
/// Plain text is still a supported explicit open/association target.
pub fn markdown(path: &Path) -> bool {
    extension(path).is_some_and(|ext| ext != "txt")
}
impl Entry {
    pub fn read(path: PathBuf, root: &Path) -> Result<Self> {
        let info = fs::symlink_metadata(&path)?;
        ensure!(
            info.is_file() && markdown(&path),
            Message::new("不是笔记文件")
        );
        Self::with_info(path, root, info)
    }
    pub(super) fn with_info(path: PathBuf, root: &Path, info: fs::Metadata) -> Result<Self> {
        let kind = if info.is_dir() {
            Kind::Folder
        } else {
            ensure!(
                info.is_file() && markdown(&path),
                Message::new("不是笔记文件")
            );
            Kind::Note
        };
        // The path already owns the title and original case. Only keep one
        // normalized key for search and ordering, even for large libraries.
        let key = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .to_lowercase()
            .into_boxed_str();
        Ok(Self {
            path,
            kind,
            size: if info.is_dir() { 0 } else { info.len() },
            modified: info.modified()?,
            key,
        })
    }
    pub fn name(&self) -> std::borrow::Cow<'_, str> {
        self.path.file_name().unwrap_or_default().to_string_lossy()
    }
    pub fn matches(&self, query: &str) -> bool {
        self.key.contains(query)
    }
}

pub type Cancel = Arc<AtomicBool>;
pub fn cancel(handle: &Cancel) {
    handle.store(true, Ordering::Relaxed)
}
pub fn cancelled(handle: &Cancel) -> bool {
    handle.load(Ordering::Relaxed)
}

pub fn scan(root: &Path, token: &Cancel) -> Result<Vec<Entry>> {
    ensure!(
        root.is_dir(),
        Message::new("笔记目录不可用，请重新选择文件夹")
    );
    let mut out = vec![];
    let entries = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            e.depth() == 0
                || !e.file_type().is_dir()
                || !e
                    .file_name()
                    .as_encoded_bytes()
                    .starts_with(super::manage::COPY_PREFIX.as_bytes())
                    && !matches!(
                        e.file_name().to_str(),
                        Some(".git" | "node_modules" | "target" | ".leafnote-trash" | ".svn")
                    )
        });
    for e in entries {
        if cancelled(token) {
            break;
        }
        let Ok(e) = e else { continue };
        if e.file_type().is_file()
            && markdown(e.path())
            // On Windows the directory enumeration already has all metadata.
            && let Ok(info) = e.metadata()
            && let Ok(entry) = Entry::with_info(e.into_path(), root, info)
        {
            out.push(entry);
        }
    }
    Ok(out)
}

pub fn sort(entries: &mut [Entry], sort: Sort, descending: bool, custom: &[PathBuf]) {
    let manual = if sort == Sort::Manual { custom } else { &[] };
    let positions: HashMap<_, _> = manual
        .iter()
        .enumerate()
        .map(|(index, p)| (p, index))
        .collect();
    entries.sort_unstable_by(|a, b| {
        // Only manual order can interleave folders and notes.
        if sort != Sort::Manual && a.kind != b.kind {
            return a.kind.cmp(&b.kind);
        }
        let ord = match sort {
            Sort::Modified => a.modified.cmp(&b.modified),
            Sort::Kind => Path::new(a.key.as_ref())
                .extension()
                .cmp(&Path::new(b.key.as_ref()).extension()),
            Sort::Size => a.size.cmp(&b.size),
            Sort::Name => a.name().cmp(&b.name()),
            Sort::Manual => positions
                .get(&a.path)
                .unwrap_or(&usize::MAX)
                .cmp(positions.get(&b.path).unwrap_or(&usize::MAX)),
        };
        let ord = if descending && sort != Sort::Manual {
            ord.reverse()
        } else {
            ord
        };
        ord.then_with(|| a.key.cmp(&b.key))
            .then_with(|| a.path.cmp(&b.path))
    })
}

/// Stream in fixed-size windows; keep enough overlap for a match straddling a read.
#[derive(Default)]
struct Scratch {
    buf: Vec<u8>,
    carry: String,
}
fn contains(path: &Path, query: &str, token: &Cancel, scratch: &mut Scratch) -> Result<bool> {
    let mut file = File::open(path)?;
    let Scratch { buf, carry } = scratch;
    // Allocated once on the first candidate and reused across the query.
    buf.resize(32 * 1024, 0);
    carry.clear();
    let mut pending = 0;
    while !cancelled(token) {
        let n = file.read(&mut buf[pending..])?;
        if n == 0 {
            break;
        }
        let total = pending + n;
        let valid = match std::str::from_utf8(&buf[..total]) {
            Ok(s) => s,
            Err(err) if err.error_len().is_none() => {
                std::str::from_utf8(&buf[..err.valid_up_to()])?
            }
            Err(_) => return Ok(false),
        };
        let size = valid.len();
        carry.push_str(&valid.to_lowercase());
        if carry.contains(query) {
            return Ok(true);
        }
        let at = carry.floor_char_boundary(carry.len().saturating_sub(query.len()));
        carry.drain(..at);
        buf.copy_within(size..total, 0);
        pending = total - size;
    }
    Ok(false)
}
pub fn search(
    entries: &[Entry],
    query: &str,
    body: bool,
    token: &Cancel,
    hints: &super::search::Index,
) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let mut scratch = Scratch::default();
    entries
        .iter()
        .enumerate()
        .take_while(|_| !cancelled(token))
        .filter_map(|(i, e)| {
            (e.matches(&q)
                || (body
                    && hints.candidate(e, &q)
                    && contains(&e.path, &q, token, &mut scratch).unwrap_or(false)))
            .then_some(i)
        })
        .collect()
}

pub fn size_label(n: u64) -> String {
    if n < 1024 {
        tf("{0} B", &[&n])
    } else if n < 1024 * 1024 {
        tf("{0} KB", &[&format!("{:.1}", n as f64 / 1024.)])
    } else {
        tf("{0} MB", &[&format!("{:.1}", n as f64 / 1048576.)])
    }
}

/// Use names that can travel between the Windows and macOS portable builds.
pub fn valid_leaf(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.len() <= 230
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
        && !matches!(
            base.as_str(),
            "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].iter().any(|prefix| {
            base.strip_prefix(prefix)
                .is_some_and(|v| v.chars().count() == 1 && "0123456789¹²³".contains(v))
        })
}

pub fn safe_name(name: &str, source: &Path) -> Result<String> {
    let name = name.trim();
    ensure!(
        valid_leaf(name),
        Message::new("文件名为空、过长或包含不可用的字符或保留名称")
    );
    let result = if Path::new(name).extension().is_none() {
        Path::new(name)
            .with_extension(source.extension().unwrap_or_default())
            .to_string_lossy()
            .into_owned()
    } else {
        name.into()
    };
    ensure!(
        supported(Path::new(&result)),
        Message::new("请使用 Markdown 或 txt 扩展名")
    );
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn index_search_order_and_cancellation() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path();
        fs::create_dir(dir.join("子目录"))?;
        fs::write(dir.join("a.MD"), format!("{}交界词", "x".repeat(32767)))?;
        fs::write(dir.join("子目录/b.mdown"), "abc")?;
        fs::write(dir.join("other.txt"), "交界词")?;
        assert!(supported(&dir.join("other.txt")));
        fs::write(dir.join("c.markdown"), "12345")?;
        fs::write(dir.join("no.pdf"), "ignored")?;
        let token = Cancel::default();
        let mut files = scan(dir, &token)?;
        assert_eq!(files.len(), 3);
        sort(&mut files, Sort::Name, false, &[]);
        assert_eq!(files[0].name(), "a.MD");
        sort(&mut files, Sort::Kind, false, &[]);
        assert_eq!(files[0].name(), "c.markdown");
        sort(&mut files, Sort::Size, false, &[]);
        assert_eq!(files[0].name(), "b.mdown");
        sort(&mut files, Sort::Manual, true, &[dir.join("a.MD")]);
        assert_eq!(
            search(&files, "交界词", false, &token, &Default::default()),
            Vec::<usize>::new()
        );
        assert_eq!(
            search(&files, "交界词", true, &token, &Default::default()),
            vec![0]
        );
        assert_eq!(
            search(&files, "子目录", false, &token, &Default::default()).len(),
            1
        );
        cancel(&token);
        assert!(search(&files, "", true, &token, &Default::default()).is_empty());
        assert_eq!(safe_name("题目", Path::new("old.md"))?, "题目.md");
        assert!(safe_name("../outside", Path::new("old.md")).is_err());
        for leaf in [
            "con",
            "AuX.md",
            "NUL .txt",
            "com4.a.md",
            "lpt¹",
            "CONOUT$",
            "PRN",
        ] {
            assert!(!valid_leaf(leaf), "{leaf}");
        }
        assert!(valid_leaf("目录.2026") && valid_leaf("公司 COM1.md") && valid_leaf("com10"));
        Ok(())
    }
}
