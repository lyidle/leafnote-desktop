//! Media references are cheap. Full-document enumeration happens only when a
//! gallery opens, stitching in the unsaved page without loading all file bytes.
use crate::{
    i18n::{Message, tr},
    storage::{
        file::{self, Fence, Slice, Start},
        index::{Cancel, cancelled},
    },
};
use anyhow::{Context, Result, ensure};
use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, Parser, Tag};
use std::path::{Path, PathBuf};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Local(PathBuf),
    Remote(String),
    Unavailable,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Media {
    pub src: String,
    pub label: String,
    pub at: u64,
}
pub const IMAGE_TYPES: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp", "gif", "svg"];

pub fn supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|v| v.to_str())
        .is_some_and(|s| IMAGE_TYPES.iter().any(|ext| ext.eq_ignore_ascii_case(s)))
}

/// A chosen file remains where the user put it. Relative references make a
/// notebook movable. Clipboard bytes are handled separately by persist_image.
pub fn reference(note: &Path, image: &Path) -> Result<String> {
    // Keep CJK text readable in Markdown, escaping only path punctuation.
    use percent_encoding::percent_encode_byte;
    ensure!(
        image.is_absolute() && supported_image(image),
        Message::new("请选择支持的图片文件")
    );
    let folder = note
        .parent()
        .context(Message::new("无法确定笔记所在目录"))?;
    let target = if let Ok(path) = image.strip_prefix(folder) {
        let mut parts = Vec::new();
        for item in path.iter() {
            let part = item
                .to_str()
                .context(Message::new("图片名称不是有效的 UTF-8"))?;
            let mut escaped = String::with_capacity(part.len());
            for ch in part.chars() {
                if ch.is_ascii_control() || " %#?()<>&\\:".contains(ch) {
                    escaped.push_str(percent_encode_byte(ch as u8));
                } else {
                    escaped.push(ch);
                }
            }
            parts.push(escaped);
        }
        parts.join("/")
    } else {
        Url::from_file_path(image)
            .map_err(|_| Message::new("图片路径无效"))?
            .to_string()
            .replace('(', "%28")
            .replace(')', "%29")
    };
    ensure!(
        resolve(folder, &target) == Source::Local(image.into()),
        Message::new("请使用本地图片路径")
    );
    let label = image
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or_else(|| tr("图片"))
        .replace(['[', ']', '\\', '\r', '\n'], " ");
    Ok(format!("![{label}]({target})"))
}

pub fn resolve(parent: &Path, s: &str) -> Source {
    let s = s.trim();
    if s.is_empty()
        || s.starts_with("//")
        || s.starts_with(r"\\")
        || s.chars().any(char::is_control)
    {
        return Source::Unavailable;
    }
    if Path::new(s).is_absolute() {
        return Source::Local(s.into());
    }
    if let Ok(url) = Url::parse(s) {
        return match url.scheme() {
            "http" | "https" if url.username().is_empty() && url.password().is_none() => {
                Source::Remote(url.into())
            }
            "file" if url.host_str().is_none() => url
                .to_file_path()
                .map_or(Source::Unavailable, Source::Local),
            _ => Source::Unavailable,
        };
    }
    let path = percent_decode_str(s.split(['#', '?']).next().unwrap_or("")).decode_utf8_lossy();
    if path.starts_with(r"\\") || path.starts_with("//") || path.is_empty() {
        return Source::Unavailable;
    }
    Source::Local(parent.join(path.as_ref()))
}
fn attribute(text: &str, name: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let index = lower
        .match_indices(name)
        .find(|(i, _)| *i > 0 && lower.as_bytes()[i - 1].is_ascii_whitespace())?
        .0;
    let value = text[index + name.len()..]
        .trim_start()
        .strip_prefix('=')?
        .trim_start();
    let quote = value.chars().next()?;
    let value = if matches!(quote, '\'' | '"') {
        value[1..].split_once(quote)?.0
    } else {
        value.split([' ', '>', '\n', '\t']).next()?
    };
    Some(value.replace("&amp;", "&"))
}
fn html_items(s: &str, base: u64, items: &mut Vec<Media>) {
    for (idx, _) in s.match_indices('<') {
        let html = &s[idx..];
        let Some(end) = html.find('>') else { break };
        let tag = &html[..end];
        let name = tag
            .split_ascii_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if name == "<img"
            && let Some(src) = attribute(tag, "src")
        {
            items.push(Media {
                label: attribute(tag, "alt").unwrap_or_default(),
                src,
                at: base + idx as u64,
            });
        }
    }
}
#[derive(Default)]
struct Catalog {
    items: Vec<Media>,
    definitions: std::collections::HashMap<String, String>,
    pending: Vec<(usize, String)>,
}
impl Catalog {
    fn push(&mut self, src: &str, fence: Option<&Fence>, base: u64) {
        if !src.contains("![") && !src.contains('<') && !src.contains("]:") {
            return;
        }
        let prefix = fence
            .map(|f| format!("{}\n", f.marker.to_string().repeat(f.count)))
            .unwrap_or_default();
        let joined;
        let text = if prefix.is_empty() {
            src
        } else {
            joined = format!("{prefix}{src}");
            &joined
        };
        let callback = |broken: pulldown_cmark::BrokenLink<'_>| {
            Some((
                pulldown_cmark::CowStr::from(broken.reference.to_lowercase()),
                "".into(),
            ))
        };
        let parser = Parser::new_with_broken_link_callback(
            text,
            pulldown_cmark::Options::empty(),
            Some(callback),
        );
        for (key, def) in parser.reference_definitions().iter() {
            self.definitions
                .entry(key.to_lowercase())
                .or_insert_with(|| def.dest.to_string());
        }
        for (ev, r) in parser.into_offset_iter() {
            use pulldown_cmark::LinkType;
            let at = base + r.start.saturating_sub(prefix.len()) as u64;
            match ev {
                Event::Start(Tag::Image {
                    dest_url,
                    link_type,
                    ..
                }) => {
                    let label = text[r]
                        .trim_start_matches('!')
                        .strip_prefix('[')
                        .and_then(|x| x.split_once(']'))
                        .map_or("", |(s, _)| s)
                        .to_string();
                    let src = if matches!(
                        link_type,
                        LinkType::ReferenceUnknown
                            | LinkType::CollapsedUnknown
                            | LinkType::ShortcutUnknown
                    ) {
                        self.pending
                            .push((self.items.len(), dest_url.into_string()));
                        String::new()
                    } else {
                        dest_url.into_string()
                    };
                    self.items.push(Media { src, label, at });
                }
                Event::InlineHtml(value) | Event::Html(value) => {
                    html_items(&value, at, &mut self.items)
                }
                _ => {}
            }
        }
    }
    fn finish(mut self) -> Vec<Media> {
        for (at, key) in self.pending {
            if let Some(src) = self.definitions.get(&key) {
                self.items[at].src = src.clone();
            }
        }
        self.items.retain(|m| !m.src.is_empty());
        self.items
    }
}
/// Include ordinary links and definitions when deciding whether a file can
/// be removed. Only image nodes in the deleted note can propose a deletion.
pub(crate) fn references(text: &str, mut visit: impl FnMut(&str)) {
    if !text.contains('[') && !text.contains('<') {
        return;
    }
    let parser = Parser::new(text);
    for (_, def) in parser.reference_definitions().iter() {
        visit(&def.dest);
    }
    for event in parser {
        match event {
            Event::Start(Tag::Image { dest_url, .. } | Tag::Link { dest_url, .. }) => {
                visit(&dest_url)
            }
            Event::InlineHtml(html) | Event::Html(html) => {
                for tag in html.split('<').skip(1) {
                    let tag = tag.split('>').next().unwrap_or_default();
                    for name in ["src", "href"] {
                        if let Some(path) = attribute(tag, name) {
                            visit(&path);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    for wiki in text.split("[[").skip(1) {
        if let Some((dest, _)) = wiki.split_once("]]") {
            visit(dest.split('|').next().unwrap_or_default());
        }
    }
}

pub fn collect(src: &str, fence: Option<&Fence>) -> Vec<Media> {
    let mut catalog = Catalog::default();
    catalog.push(src, fence, 0);
    catalog.finish()
}
pub fn all(path: &Path, slice: &Slice, text: &str, token: &Cancel) -> Result<Vec<Media>> {
    let mut out = Catalog::default();
    let mut start = Start::default();
    while start.byte < slice.start.byte && !cancelled(token) {
        let end =
            (slice.start.byte - start.byte <= file::PAGE_BYTES as u64).then_some(slice.start.byte);
        let page = file::read(path, start.clone(), end, Some(slice.stamp))?;
        if page.slice.next.byte > slice.start.byte {
            break;
        }
        out.push(&page.text, start.fence.as_ref(), start.byte);
        start = page.slice.next;
    }
    out.push(text, slice.start.fence.as_ref(), slice.start.byte);
    let mut fence = slice.start.fence.clone();
    for line in text.lines() {
        file::update_fence(&mut fence, line);
    }
    start = Start {
        byte: slice.next.byte,
        quotes: None,
        fence,
    };
    while start.byte < slice.stamp.len && !cancelled(token) {
        let page = file::read(path, start.clone(), None, Some(slice.stamp))?;
        out.push(&page.text, start.fence.as_ref(), start.byte);
        start = page.slice.next;
    }
    ensure!(!cancelled(token), Message::new("已取消"));
    Ok(out.finish())
}

pub fn persist_image(note: &Path, bytes: &[u8], extension: &str) -> Result<String> {
    use sha2::{Digest, Sha256};
    ensure!(
        bytes.len() <= 32 * 1024 * 1024,
        Message::new("图片超过 32 MiB")
    );
    let parent = note.parent().context(Message::new("未知文档目录"))?;
    let folder = parent.join("assets");
    ensure!(
        IMAGE_TYPES.contains(&extension),
        Message::new("不支持的图片格式")
    );
    std::fs::create_dir_all(&folder).context(Message::new("无法创建附件目录"))?;
    ensure!(
        !folder.is_symlink()
            && crate::storage::normal_path(&folder).context(Message::new("无法保存图片附件"))?
                == crate::storage::normal_path(parent)
                    .context(Message::new("无法保存图片附件"))?
                    .join("assets"),
        Message::new("附件目录为链接，已取消保存")
    );
    let name = format!("img-{:x}.{extension}", Sha256::digest(bytes));
    let path = folder.join(&name);
    if path.exists() {
        ensure!(
            std::fs::symlink_metadata(&path)
                .context(Message::new("无法读取图片"))?
                .is_file()
                && path.metadata().context(Message::new("无法读取图片"))?.len()
                    == bytes.len() as u64
                && std::fs::read(&path).context(Message::new("无法读取图片"))? == bytes,
            Message::new("附件名称冲突")
        );
    } else {
        file::new_file(&path, bytes).context(Message::new("无法保存图片附件"))?
    }
    Ok(format!("![{}](assets/{name})", tr("图片")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_offsets_past_four_gib_on_every_architecture() {
        let mut catalog = Catalog::default();
        let base = u64::from(u32::MAX) + 21;
        catalog.push("![云](one.png)\n\n<img src=\"two.png\">", None, base);
        let pictures = catalog.finish();
        assert_eq!(pictures.len(), 2);
        assert_eq!(pictures[0].at, base);
        assert!(pictures[1].at > base);
    }
    #[test]
    fn local_links_survive_markdown_parsing_and_folder_moves() -> Result<()> {
        let root = tempfile::tempdir()?;
        let base = root.path().join("笔记库");
        let note = base.join("日记.md");
        for path in [
            base.join("图 片").join("夏天 (2) [副本]#100%.PNG"),
            root.path().join("库外 图片 (5) & 10.jpg"),
        ] {
            let markup = reference(&note, &path)?;
            let found = collect(&markup, None);
            assert_eq!(found.len(), 1);
            assert_eq!(resolve(&base, &found[0].src), Source::Local(path.clone()));
            if let Ok(rel) = path.strip_prefix(&base) {
                let other = root.path().join("迁移后");
                assert_eq!(
                    resolve(&other, &found[0].src),
                    Source::Local(other.join(rel))
                );
            }
        }
        assert!(reference(&note, &base.join("other.mp4")).is_err());
        Ok(())
    }
    #[test]
    fn gallery_respects_syntax_and_uri_rules() {
        let s = "![甲](a%20b.png) ![乙][a]\n\n[a]: two.jpg\n\n```\n![不加载](fake)\n```\n[电影](m.mp4)\n\n<video src='a.mov'></video>\n\n<img src=\"ok.jpeg\" alt=\"图片\" />";
        let a = collect(s, None);
        assert_eq!(
            a.iter().map(|x| x.src.as_str()).collect::<Vec<_>>(),
            ["a%20b.png", "two.jpg", "ok.jpeg"]
        );
        assert_eq!(
            resolve(Path::new("root"), &a[0].src),
            Source::Local(Path::new("root").join("a b.png"))
        );
        for bad in [
            "javascript:alert(1)",
            "data:text/html,xxx",
            "//example.org/x",
            "https://u:p@example.org/",
        ] {
            assert_eq!(resolve(Path::new("root"), bad), Source::Unavailable);
        }
    }
    #[test]
    fn references_resolve_after_crossing_page_boundaries() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("ref.md");
        let text = format!(
            "![封面][Cover]\n\n{}\n\n[cover]: photo.png\n",
            "正文\n\n".repeat(17000)
        );
        std::fs::write(&file, text)?;
        let page = file::read(&file, Start::default(), None, None)?;
        assert!(page.slice.has_next());
        let photos = all(&file, &page.slice, &page.text, &Default::default())?;
        assert_eq!(photos.len(), 1);
        assert_eq!(photos[0].src, "photo.png");
        Ok(())
    }
    #[test]
    fn gallery_includes_other_pages_and_pending_edits() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let p = tmp.path().join("a.md");
        let body = format!("![a](a.png)\n\n{}![b](b.png)", "文\n\n".repeat(60000));
        std::fs::write(&p, body)?;
        let first = file::read(&p, Start::default(), None, None)?;
        let second = file::read(&p, first.slice.next, None, None)?;
        let list = all(&p, &second.slice, "![unsaved](u.png)", &Default::default())?;
        assert_eq!(
            list.iter().map(|m| m.src.as_str()).collect::<Vec<_>>(),
            ["a.png", "u.png", "b.png"]
        );
        let paste = persist_image(&p, b"sample", "png")?;
        assert_eq!(persist_image(&p, b"sample", "png")?, paste);
        assert_eq!(std::fs::read_dir(tmp.path().join("assets"))?.count(), 1);
        Ok(())
    }
}
