//! A per-query table of page offsets and counts. Even a search for a single
//! common character costs one small record per page, never one per match.
mod pattern;
use super::{
    file::{self, Page, Stamp, Start},
    index::{Cancel, cancelled},
};
use crate::i18n::Message;
use anyhow::{Context, Result, ensure};
pub use pattern::{Invalid, Options, Query};
use std::{
    ops::Range,
    path::{Path, PathBuf},
};

#[derive(Debug)]
struct Section {
    start: Start,
    count: usize,
    before: usize,
}
#[derive(Debug)]
pub struct Matches {
    pub path: PathBuf,
    pub stamp: Stamp,
    pub query: Query,
    pages: Vec<Section>,
    total: usize,
}
pub struct Hit {
    pub page: Page,
    pub trail: Vec<Start>,
    pub range: Range<usize>,
    pub ordinal: usize,
    pub total: usize,
}
#[derive(Clone, Copy)]
pub struct Cursor {
    pub page: u64,
    pub at: usize,
    pub raw: u64,
}
impl Matches {
    pub fn collect(path: &Path, stamp: Stamp, query: Query, token: &Cancel) -> Result<Self> {
        let mut start = Start::default();
        let mut pages = vec![];
        let mut total = 0;
        while start.byte < stamp.len {
            ensure!(!cancelled(token), Message::new("已取消"));
            let page = file::for_query(path, start.clone(), stamp, &query)?;
            let count = query.matcher.find_iter(&page.text).count();
            pages.push(Section {
                start,
                count,
                before: total,
            });
            total += count;
            start = page.slice.next;
        }
        Ok(Self {
            path: path.into(),
            stamp,
            query,
            pages,
            total,
        })
    }
    pub fn page_marks(&self, current: u64) -> Vec<f32> {
        self.pages
            .iter()
            .filter(|p| p.count != 0 && p.start.byte != current)
            .map(|p| p.start.byte as f32 / self.stamp.len.max(1) as f32)
            .collect()
    }
    fn read(&self, k: usize) -> Result<Page> {
        let start = self.pages[k].start.clone();
        let end = self
            .pages
            .get(k + 1)
            .map_or(self.stamp.len, |p| p.start.byte);
        file::read(&self.path, start, Some(end), Some(self.stamp))
    }
    fn hit(&self, k: usize, page: Page, n: usize, range: Range<usize>) -> Hit {
        Hit {
            page,
            trail: self.pages[..k].iter().map(|p| p.start.clone()).collect(),
            range,
            ordinal: self.pages[k].before + n + 1,
            total: self.total,
        }
    }
    /// Look within the current page, then jump directly to the nearest page
    /// containing a match, wrapping from the first to the last if requested.
    pub fn step(&self, cursor: Cursor, prev: bool) -> Result<Option<Hit>> {
        if self.total == 0 {
            return Ok(None);
        }
        let count = self.pages.len();
        let here = self
            .pages
            .partition_point(|p| p.start.byte <= cursor.raw)
            .saturating_sub(1);
        if self.pages[here].count != 0 {
            let page = self.read(here)?;
            let split = if page.slice.start.byte == cursor.page {
                cursor.at
            } else {
                // This occurs when a search expanded a page to keep a match whole.
                page.slice.editor_at(&page.text, cursor.raw)
            };
            let mut iter = self
                .query
                .matcher
                .find_iter(&page.text)
                .map(|m| m.range())
                .enumerate();
            let hit = if prev {
                iter.take_while(|(_, r)| r.start < split).last()
            } else {
                iter.find(|(_, r)| r.start >= split)
            };
            if let Some((n, at)) = hit {
                return Ok(Some(self.hit(here, page, n, at)));
            }
        }
        for d in 1..=count {
            let k = if prev {
                (here + count - d) % count
            } else {
                (here + d) % count
            };
            let hits = self.pages[k].count;
            if hits == 0 {
                continue;
            }
            let page = self.read(k)?;
            let n = if prev { hits - 1 } else { 0 };
            let at = self
                .query
                .matcher
                .find_iter(&page.text)
                .nth(n)
                .with_context(|| Message::new("笔记已更改，请重新查找"))?
                .range();
            return Ok(Some(self.hit(k, page, n, at)));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_across_hard_breaks_crlf_and_pages_in_both_directions() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("large.md");
        let mut source = "\u{feff}```md\r\n".to_owned();
        while source.len() < file::PAGE_BYTES - 3 {
            source.push('a');
        }
        source.push_str("枫叶");
        source.push_str(&"🍂".repeat(file::PAGE_BYTES / 2));
        source.push_str("\r\n枫叶\r\n```\r\n");
        std::fs::write(&path, &source)?;
        let data = Matches::collect(
            &path,
            Stamp::read(&path)?,
            Query::new("枫叶", Options::default()).unwrap(),
            &Cancel::default(),
        )?;
        assert_eq!(data.total, 2);
        let point = |hit: &Hit, at| Cursor {
            page: hit.page.slice.start.byte,
            at,
            raw: hit.page.slice.raw_at(&hit.page.text, at),
        };
        let first = data
            .step(
                Cursor {
                    page: 0,
                    at: 0,
                    raw: 0,
                },
                false,
            )?
            .unwrap();
        assert_eq!(&first.page.text[first.range.clone()], "枫叶");
        assert_eq!(first.ordinal, 1);
        let next = data.step(point(&first, first.range.end), false)?.unwrap();
        assert!(next.page.slice.start.fence.is_some());
        assert_eq!(next.ordinal, 2);
        assert_eq!(
            data.step(point(&next, next.range.start), true)?
                .unwrap()
                .ordinal,
            1
        );
        assert_eq!(
            data.step(point(&first, first.range.start), true)?
                .unwrap()
                .ordinal,
            2
        );
        assert_eq!(
            data.step(point(&next, next.range.end), false)?
                .unwrap()
                .ordinal,
            1
        );
        assert_eq!(std::fs::read_to_string(&path)?, source);
        Ok(())
    }
    #[test]
    fn frequent_matches_require_no_per_hit_storage() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("repeat.md");
        std::fs::write(&path, "a".repeat(file::PAGE_BYTES * 5))?;
        let matches = Matches::collect(
            &path,
            Stamp::read(&path)?,
            Query::new("a", Options::default()).unwrap(),
            &Cancel::default(),
        )?;
        assert_eq!(matches.total, file::PAGE_BYTES * 5);
        assert_eq!(matches.pages.len(), 5);
        Ok(())
    }
}
