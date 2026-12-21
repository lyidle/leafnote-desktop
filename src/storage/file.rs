//! Bounded, UTF-8 aware reads and streaming replacement of the active slice.
//! Offsets refer to original on-disk bytes, including any BOM and CRLF pairs.
use super::endings::Endings;
use crate::i18n::Message;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, Metadata},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    time::SystemTime,
};
use tempfile::NamedTempFile;

#[cfg(windows)]
mod replace;
mod seek;
pub use seek::PageMap;

pub const PAGE_BYTES: usize = 96 * 1024;
const BOM: &[u8] = b"\xef\xbb\xbf";
const CHANGED: &str = "磁盘上的笔记已经更改，已保留你的编辑。请另存副本或重新载入。";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub len: u64,
    modified: SystemTime,
}

impl Stamp {
    pub fn modified_ms(self) -> u64 {
        self.modified
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }
    fn of(metadata: Metadata) -> Result<Self> {
        ensure!(metadata.is_file(), Message::new("请选择普通文本文件"));
        Ok(Self {
            len: metadata.len(),
            modified: metadata.modified()?,
        })
    }
    pub fn read(path: &Path) -> Result<Self> {
        Self::of(
            fs::symlink_metadata(path)
                .with_context(|| Message::value("无法读取 {0}", path.display()))?,
        )
    }
}

/// The opening marker of a fenced code block extending across a page break.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence {
    pub marker: char,
    pub count: usize,
    pub language: String,
}

pub(crate) fn update_fence(fence: &mut Option<Fence>, line: &str) {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return;
    }
    let Some(marker @ ('~' | '`')) = trimmed.chars().next() else {
        return;
    };
    let count = trimmed.chars().take_while(|&ch| ch == marker).count();
    if count < 3 {
        return;
    }
    let tail = trimmed[count..].trim();
    match fence {
        Some(f) if marker == f.marker && count >= f.count && tail.is_empty() => *fence = None,
        None if marker != '`' || !tail.contains(marker) => {
            *fence = Some(Fence {
                marker,
                count,
                language: tail
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(64)
                    .collect(),
            })
        }
        _ => {}
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Start {
    pub byte: u64,
    pub fence: Option<Fence>,
    pub quotes: Option<crate::markdown::quotes::Carry>,
}

#[derive(Clone, Debug)]
pub struct Slice {
    pub start: Start,
    pub next: Start,
    pub stamp: Stamp,
    pub bom: bool,
    endings: Endings,
    checksum: [u8; 32],
}

#[derive(Debug)]
pub struct Page {
    pub slice: Slice,
    pub text: String,
}

impl Slice {
    pub fn has_next(&self) -> bool {
        self.next.byte < self.stamp.len
    }
    pub fn partial(&self) -> bool {
        self.start.byte > 0 || self.has_next()
    }
    fn body_start(&self) -> u64 {
        self.start.byte + if self.bom { 3 } else { 0 }
    }
    pub(crate) fn editor_at(&self, text: &str, raw: u64) -> usize {
        self.endings.editor_offset(
            text,
            usize::try_from(raw.saturating_sub(self.body_start())).unwrap_or(usize::MAX),
        )
    }
    pub fn raw_at(&self, text: &str, at: usize) -> u64 {
        self.body_start() + self.endings.original_offset(text, at) as u64
    }
    fn size(&self) -> u64 {
        self.next.byte - self.start.byte
    }
}

fn chunk_end(bytes: &[u8]) -> usize {
    // Prefer a blank line. Keep a hard bound even for a single enormous line.
    let mut limit = PAGE_BYTES;
    while bytes[limit] & 0xc0 == 0x80 && limit > PAGE_BYTES - 4 {
        limit -= 1;
    }
    if bytes[limit - 1] == b'\r' {
        limit -= 1;
    }
    let region = &bytes[..limit];
    let mut line = None;
    let from = PAGE_BYTES / 2;
    for n in memchr::memchr_iter(b'\n', &region[from..])
        .rev()
        .map(|n| n + from)
    {
        line.get_or_insert(n + 1);
        if region[n - 1] == b'\n' || region[n - 2..n] == *b"\n\r" {
            return n + 1;
        }
    }
    line.unwrap_or(limit)
}

/// An explicit end is used for returning to a previously visited (and possibly
/// edited) page. Recomputing a different break there could skip or repeat text.
pub fn read(path: &Path, start: Start, end: Option<u64>, expected: Option<Stamp>) -> Result<Page> {
    read_inner(path, start, end, expected, "")
}
/// Give a single-line find match straddling a hard page break one complete
/// home. Regular reads retain their usual page size and do no extra work.
pub(super) fn for_query(path: &Path, start: Start, stamp: Stamp, query: &str) -> Result<Page> {
    ensure!(
        query.len() <= 8192 && !query.contains(['\n', '\r']) && !query.is_empty(),
        Message::new("请输入 8 KiB 以内的单行关键词")
    );
    read_inner(path, start, None, Some(stamp), query)
}
fn read_inner(
    path: &Path,
    start: Start,
    end: Option<u64>,
    expected: Option<Stamp>,
    query: &str,
) -> Result<Page> {
    let stamp = Stamp::read(path)?;
    ensure!(expected.is_none_or(|v| v == stamp), Message::new(CHANGED));
    let stop = end.unwrap_or(stamp.len);
    ensure!(
        start.byte <= stop && stop <= stamp.len,
        Message::new(CHANGED)
    );
    let mut file = File::open(path)?;
    ensure!(Stamp::of(file.metadata()?)? == stamp, Message::new(CHANGED));
    file.seek(SeekFrom::Start(start.byte))?;
    let bytes_to_read = if end.is_some() {
        stop - start.byte
    } else {
        (stop - start.byte).min((PAGE_BYTES + query.len().max(1)) as u64)
    };
    let mut raw = vec![0; usize::try_from(bytes_to_read)?];
    file.read_exact(&mut raw)?;
    if end.is_none() && raw.len() > PAGE_BYTES {
        let mut n = chunk_end(&raw);
        if !query.is_empty() && raw[n - 1] != b'\n' {
            let valid = match std::str::from_utf8(&raw) {
                Ok(v) => v,
                Err(e) if e.error_len().is_none() => std::str::from_utf8(&raw[..e.valid_up_to()])?,
                Err(e) => return Err(e.into()),
            };
            if let Some((at, _)) = valid
                .match_indices(query)
                .find(|(at, _)| at + query.len() > n)
                && at < n
            {
                n = at + query.len();
            }
        }
        raw.truncate(n);
    }
    ensure!(Stamp::read(path)? == stamp, Message::new(CHANGED));
    let bom = start.byte == 0 && raw.starts_with(BOM);
    let contents = if bom { &raw[3..] } else { &raw[..] };
    let source = std::str::from_utf8(contents)
        .with_context(|| Message::new("仅支持 UTF-8 文本，请先转换文件编码"))?;
    ensure!(
        !source.contains('\0'),
        Message::new("文件包含二进制数据，已停止载入")
    );
    let endings = Endings::detect(source);
    let text = if matches!(endings, Endings::Lf) {
        source.to_owned()
    } else {
        source.replace("\r\n", "\n")
    };
    let next = next_start(&start, &text, raw.len());
    Ok(Page {
        slice: Slice {
            start,
            next,
            stamp,
            bom,
            endings,
            checksum: Sha256::digest(&raw).into(),
        },
        text,
    })
}

fn next_start(start: &Start, text: &str, len: usize) -> Start {
    let mut fence = start.fence.clone();
    // Inline code is common. Only a run of at least three markers can
    // open or close a block, so skip the per-line walk on ordinary pages.
    if memchr::memmem::find(text.as_bytes(), b"```").is_some()
        || memchr::memmem::find(text.as_bytes(), b"~~~").is_some()
    {
        for line in text.lines() {
            update_fence(&mut fence, line);
        }
    }
    Start {
        byte: start.byte + len as u64,
        quotes: if fence.is_none() {
            crate::markdown::quotes::carry(text, start.quotes.as_ref())
        } else {
            None
        },
        fence,
    }
}

fn in_folder(path: &Path) -> Result<NamedTempFile> {
    Ok(NamedTempFile::new_in(
        path.parent()
            .with_context(|| Message::new("找不到文件目录"))?,
    )?)
}

/// User-selected save-as targets are created without replacing existing files.
pub fn new_file(path: &Path, body: &[u8]) -> Result<()> {
    let mut temp = in_folder(path)?;
    temp.write_all(body)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)
        .with_context(|| Message::value("无法新建 {0}，请检查文件是否已存在", path.display()))?;
    Ok(())
}

pub fn atomic_write(path: &Path, body: &[u8]) -> Result<()> {
    let mut temp = in_folder(path)?;
    temp.write_all(body)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

fn copy_exact(input: &mut File, dest: &mut NamedTempFile, len: u64) -> Result<()> {
    ensure!(
        std::io::copy(&mut input.take(len), dest)? == len,
        Message::new(CHANGED)
    );
    Ok(())
}

/// Save-as includes every untouched byte. A changed source is never overwritten.
/// For a one-page note its complete in-memory content may still be recovered.
pub fn write(path: &Path, dest: &Path, slice: &Slice, text: &str) -> Result<Slice> {
    let copy = dest != path;
    let needs_original = !copy || slice.partial();
    let mut bytes = Vec::with_capacity(text.len() + 3);
    if slice.bom {
        bytes.extend(BOM);
    }
    let mut temp = in_folder(dest)?;
    let endings = if needs_original {
        ensure!(Stamp::read(path)? == slice.stamp, Message::new(CHANGED));
        let mut input = File::open(path)?;
        if !copy {
            let permissions = input.metadata()?.permissions();
            ensure!(
                !permissions.readonly(),
                Message::new("文件为只读，请另存副本")
            );
            temp.as_file().set_permissions(permissions)?;
        }
        copy_exact(&mut input, &mut temp, slice.start.byte)?;
        let prior = if matches!(slice.endings, Endings::Mixed(_)) {
            let mut raw = vec![0; usize::try_from(slice.size())?];
            input.read_exact(&mut raw)?;
            ensure!(
                <[u8; 32]>::from(Sha256::digest(&raw)) == slice.checksum,
                Message::new(CHANGED)
            );
            let body = if slice.bom { &raw[3..] } else { &raw[..] };
            Some(std::str::from_utf8(body)?.replace("\r\n", "\n"))
        } else {
            let mut hash = Sha256::new();
            std::io::copy(&mut (&mut input).take(slice.size()), &mut hash)?;
            ensure!(
                <[u8; 32]>::from(hash.finalize()) == slice.checksum,
                Message::new(CHANGED)
            );
            None
        };
        let endings = slice.endings.encode(text, prior.as_deref(), &mut bytes);
        temp.write_all(&bytes)?;
        copy_exact(&mut input, &mut temp, slice.stamp.len - slice.next.byte)?;
        endings
    } else {
        let endings = slice.endings.encode(text, None, &mut bytes);
        temp.write_all(&bytes)?;
        endings
    };
    temp.as_file().sync_all()?;
    if needs_original {
        ensure!(Stamp::read(path)? == slice.stamp, Message::new(CHANGED));
    }
    if copy {
        temp.persist_noclobber(dest)
            .with_context(|| Message::new("请另选一个未占用的文件名"))?;
    } else {
        #[cfg(windows)]
        replace::note(temp, dest, slice, std::thread::sleep)?;
        #[cfg(not(windows))]
        temp.persist(dest)
            .with_context(|| Message::new("无法替换原文件，请检查写入权限"))?;
    }
    Ok(Slice {
        next: next_start(&slice.start, text, bytes.len()),
        stamp: Stamp::read(dest)?,
        endings,
        checksum: Sha256::digest(&bytes).into(),
        ..slice.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lazy_pages_roundtrip_utf8_fences_and_crlf() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("长文.md");
        let body = format!(
            "\u{feff}```rust\r\n{}\r\n```\r\n后记\r\n",
            "甲你🙂".repeat(PAGE_BYTES)
        );
        fs::write(&path, &body)?;
        let first = read(&path, Start::default(), None, None)?;
        assert!(first.slice.next.byte <= PAGE_BYTES as u64);
        assert!(first.slice.bom);
        let mut slice = first.slice;
        let mut all = first.text;
        while slice.has_next() {
            let next = read(&path, slice.next, None, Some(slice.stamp))?;
            assert_eq!(next.slice.start.fence.as_ref().unwrap().language, "rust");
            all.push_str(&next.text);
            slice = next.slice;
        }
        assert_eq!(all, body[3..].replace("\r\n", "\n"));
        assert!(slice.next.fence.is_none());
        let page = read(&path, slice.start.clone(), None, None)?;
        let edit = page.text.replace("后记", "结尾测试");
        write(&path, &path, &slice, &edit)?;
        assert_eq!(fs::read_to_string(&path)?, body.replace("后记", "结尾测试"));
        Ok(())
    }
    #[test]
    fn mixed_endings_stay_byte_exact_across_edit_insert_and_remove() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("混合换行.md");
        let original = "\u{feff}一\r\n二\n三🙂\r\n末尾\n";
        fs::write(&file, original)?;
        let page = read(&file, Start::default(), None, None)?;
        assert_eq!(page.text, "一\n二\n三🙂\n末尾\n");
        for (at, ch) in page.text.char_indices() {
            let raw = page.slice.raw_at(&page.text, at);
            assert_eq!(page.slice.editor_at(&page.text, raw), at);
            if ch != '\n' {
                assert!(original[raw as usize..].starts_with(ch));
            }
        }
        let unchanged = write(&file, &file, &page.slice, &page.text)?;
        assert_eq!(fs::read_to_string(&file)?, original);
        let inserted = page.text.replace("二", "新行\n二");
        let saved = write(&file, &file, &unchanged, &inserted)?;
        assert_eq!(
            fs::read_to_string(&file)?,
            original.replace("二", "新行\r\n二")
        );
        write(&file, &file, &saved, &page.text)?;
        assert_eq!(fs::read_to_string(&file)?, original);
        Ok(())
    }
    #[test]
    fn changing_middle_page_preserves_both_sides() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let src = tmp.path().join("long.md");
        let copy = tmp.path().join("new.md");
        let text = "正文\n\n".repeat(PAGE_BYTES);
        fs::write(&src, &text)?;
        let first = read(&src, Start::default(), None, None)?;
        let middle = read(&src, first.slice.next.clone(), None, None)?;
        let saved = write(&src, &copy, &middle.slice, "📝\n")?;
        let mut wanted = text.clone();
        wanted.replace_range(
            middle.slice.start.byte as usize..middle.slice.next.byte as usize,
            "📝\n",
        );
        assert_eq!(fs::read_to_string(&copy)?, wanted);
        assert_eq!(fs::read_to_string(&src)?, text);
        assert_eq!(
            read(&copy, saved.start, Some(saved.next.byte), None)?.text,
            "📝\n"
        );
        assert!(write(&src, &copy, &middle.slice, "").is_err());
        Ok(())
    }
    #[test]
    fn rejects_binary_external_edits_and_bad_offsets() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("different.md");
        new_file(&file, b"before")?;
        let first = read(&file, Start::default(), None, None)?;
        fs::write(&file, b"other!")?;
        assert!(write(&file, &file, &first.slice, "mine").is_err());
        assert_eq!(fs::read(&file)?, b"other!");
        let recovered = tmp.path().join("recovered.md");
        write(&file, &recovered, &first.slice, "mine")?;
        assert_eq!(fs::read(&recovered)?, b"mine");
        assert!(read(&file, Start::default(), Some(u64::MAX), None).is_err());
        fs::write(&file, [0, 255])?;
        assert!(read(&file, Start::default(), None, None).is_err());
        Ok(())
    }
}
