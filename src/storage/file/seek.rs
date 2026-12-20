//! Seek from the scrollbar without constructing buffers for intervening pages.
//! Retain the same UTF-8, paragraph and code fence boundaries as wheel paging.
use super::*;

/// Created on the first cross-page drag, released when text changes. A mark
/// holds just an offset and any open fence or quote, never a second copy of the text.
pub struct PageMap {
    stamp: Stamp,
    points: Vec<Start>,
}

impl PageMap {
    pub fn new(current: &Slice, trail: &[Start]) -> Self {
        let mut points = Vec::with_capacity(trail.len() + 2);
        points.extend_from_slice(trail);
        // Empty edited pages must not add a duplicate offset.
        if current.start.byte < current.next.byte {
            points.push(current.start.clone());
        }
        points.push(current.next.clone());
        Self {
            stamp: current.stamp,
            points,
        }
    }

    pub fn read_near(
        &mut self,
        path: &Path,
        mut latest: impl FnMut() -> Option<u64>,
    ) -> Result<(Page, Vec<Start>)> {
        let stamp = self.stamp;
        let mut file = None;
        let mut scratch = Vec::new();
        loop {
            // Recheck the requested position between chunks so reversing
            // direction does not have to wait for a scan to reach the end.
            let target = latest()
                .with_context(|| Message::new("已取消定位"))?
                .min(stamp.len.saturating_sub(1));
            let start = self
                .points
                .last()
                .with_context(|| Message::new("缺少分段起点"))?;
            if target < start.byte {
                // Reuse both ends of visited pages. A boundary can reflect
                // an earlier edit or a search crossing a hard line break.
                let k = self
                    .points
                    .partition_point(|p| p.byte <= target)
                    .saturating_sub(1);
                let page = read(
                    path,
                    self.points[k].clone(),
                    Some(self.points[k + 1].byte),
                    Some(stamp),
                )?;
                return Ok((page, self.points[..k].to_vec()));
            }
            if stamp.len - start.byte <= PAGE_BYTES as u64
                || target - start.byte < (PAGE_BYTES / 2) as u64
            {
                break;
            }
            if file.is_none() {
                ensure!(Stamp::read(path)? == stamp, Message::new(CHANGED));
                let f = File::open(path)?;
                ensure!(Stamp::of(f.metadata()?)? == stamp, Message::new(CHANGED));
                file = Some(f);
                scratch.resize(PAGE_BYTES + 1, 0);
            }
            let f = file.as_mut().unwrap();
            f.seek(SeekFrom::Start(start.byte))?;
            f.read_exact(&mut scratch)?;
            let len = chunk_end(&scratch);
            if target < start.byte + len as u64 {
                break;
            }
            let text = std::str::from_utf8(&scratch[..len])
                .with_context(|| Message::new("仅支持 UTF-8 文本，请先转换文件编码"))?;
            ensure!(
                !text.contains('\0'),
                Message::new("文件包含二进制数据，已停止载入")
            );
            self.points.push(next_start(start, text, len));
        }
        let k = self.points.len() - 1;
        let page = read(path, self.points[k].clone(), None, Some(stamp))?;
        if page.slice.next.byte > page.slice.start.byte {
            self.points.push(page.slice.next.clone());
        }
        Ok((page, self.points[..k].to_vec()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_and_edit_a_task_in_a_callout_which_spans_many_pages() -> Result<()> {
        use crate::markdown::{
            buffer::{Buffer, Sel},
            model::Kind,
        };
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("跨段清单.md");
        let mut text = String::from("\u{feff}> [!NOTE] 出发\r\n>> [!TIP] 包内\r\n");
        text.push_str(&">> 1. [ ] 雨衣和备件\r\n".repeat(26000));
        text.push_str("> 返回第一层\r\n\r\n结束");
        fs::write(&path, &text)?;
        let first = read(&path, Start::default(), None, None)?;
        let mut map = PageMap::new(&first.slice, &[]);
        let (page, trail) = map.read_near(&path, || Some(4 * PAGE_BYTES as u64))?;
        assert!(trail.len() >= 3);
        let mut b = Buffer::new(page.text, Some(page.slice.start.clone()));
        let row = &b.outline.rows[0];
        assert_eq!(row.kind, Kind::Task(false));
        let stack = row.layers();
        assert_eq!(stack[0].key.as_deref(), Some("note"));
        assert_eq!(stack[1].key.as_deref(), Some("tip"));
        assert!(stack.iter().all(|layer| layer.start.is_none()));
        let at = row.task_at(&b.text).unwrap();
        let raw = page.slice.raw_at(&b.text, at) as usize;
        b.edit(at..at + 1, "x", Sel::point(at), Sel::point(at), false);
        let saved = write(&path, &path, &page.slice, &b.text)?;
        text.replace_range(raw..raw + 1, "x");
        assert_eq!(fs::read_to_string(&path)?, text);
        let mut map = PageMap::new(&saved, &trail);
        let (last, _) = map.read_near(&path, || Some(u64::MAX))?;
        let b = Buffer::new(last.text, Some(last.slice.start));
        let back = b.outline.at(b.text.find("返回").unwrap());
        assert_eq!(back.layers().len(), 1);
        assert_eq!(back.layers()[0].key.as_deref(), Some("note"));
        assert!(
            b.outline
                .at(b.text.find("结束").unwrap())
                .layers()
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn a_hard_break_inside_one_long_quote_keeps_the_original_scope() -> Result<()> {
        use crate::markdown::{buffer::Buffer, model::Kind};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("巨型长行.md");
        let body = format!(
            "> [!WARNING] 标题\n> {}\n> 末尾\n结束",
            "文".repeat(PAGE_BYTES)
        );
        fs::write(&path, body)?;
        let first = read(&path, Start::default(), None, None)?;
        let mut map = PageMap::new(&first.slice, &[]);
        let (last, _) = map.read_near(&path, || Some(u64::MAX))?;
        let b = Buffer::new(last.text, Some(last.slice.start));
        assert_eq!(b.outline.rows[0].kind, Kind::Quote);
        assert_eq!(
            b.outline.at(b.text.find("末尾").unwrap()).layers()[0]
                .key
                .as_deref(),
            Some("warning")
        );
        assert!(
            b.outline
                .at(b.text.find("结束").unwrap())
                .layers()
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn seek_agrees_with_sequential_pages_utf8_bom_crlf_and_fences() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("分段.md");
        let source = format!(
            "\u{feff}~~~rust\r\n{}~~~\r\n\r\n{}\r\n结束",
            "长行🍁\r\n".repeat(29000),
            "图🌿".repeat(35000)
        );
        fs::write(&path, source.as_bytes())?;
        let first = read(&path, Start::default(), None, None)?;
        let mut pages = vec![first.slice.clone()];
        while pages.last().unwrap().has_next() {
            let next = pages.last().unwrap().next.clone();
            pages.push(read(&path, next, None, None)?.slice);
        }
        assert!(pages.len() > 4);
        let mut map = PageMap::new(&first.slice, &[]);
        for target in [
            u64::MAX,
            0,
            pages[2].start.byte + 1,
            pages[3].start.byte,
            pages[1].start.byte - 1,
            source.len() as u64 - 2,
            pages[1].start.byte,
        ] {
            let (p, visited) = map.read_near(&path, || Some(target))?;
            let k = pages.partition_point(|s| s.start.byte <= target) - 1;
            assert_eq!(
                visited,
                pages[..k]
                    .iter()
                    .map(|s| s.start.clone())
                    .collect::<Vec<_>>()
            );
            assert_eq!(p.slice.start, pages[k].start);
            assert_eq!(p.slice.next, pages[k].next);
            assert_eq!(p.slice.checksum, pages[k].checksum);
            assert_eq!(map.points.len(), pages.len() + 1);
        }
        fs::write(&path, "外部修改")?;
        assert!(map.read_near(&path, || Some(0)).is_err());
        Ok(())
    }

    #[test]
    fn a_reversed_drag_stops_the_scan_and_reuses_the_known_boundaries() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("快拖.md");
        fs::write(&path, "x".repeat(PAGE_BYTES * 20))?;
        let initial = read(&path, Start::default(), None, None)?;
        let mut map = PageMap::new(&initial.slice, &[]);
        let mut calls = 0;
        let (p, trail) = map.read_near(&path, || {
            calls += 1;
            Some(if calls < 4 { u64::MAX } else { 1 })
        })?;
        assert!(trail.is_empty());
        assert_eq!(p.slice.start.byte, 0);
        assert_eq!(map.points.len(), 5);
        assert!(map.read_near(&path, || None).is_err());
        let (p, trail) = map.read_near(&path, || Some(2 * PAGE_BYTES as u64))?;
        assert_eq!(p.slice.start.byte, 2 * PAGE_BYTES as u64);
        assert_eq!(trail.len(), 2);
        assert_eq!(map.points.len(), 5);
        Ok(())
    }

    #[test]
    fn seek_reuses_a_modified_page_boundary() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("改动.md");
        fs::write(&path, "初稿\n".repeat(60000))?;
        let first = read(&path, Start::default(), None, None)?;
        let edited = write(&path, &path, &first.slice, "开头\n")?;
        let mut map = PageMap::new(&edited, &[]);
        map.read_near(&path, || Some(u64::MAX))?;
        let (back, trail) = map.read_near(&path, || Some(0))?;
        assert!(trail.is_empty());
        assert_eq!(back.text, "开头\n");
        assert_eq!(back.slice.next, edited.next);
        Ok(())
    }
}
