//! Compact, disposable search accelerator. A Bloom filter rejects impossible
//! 1–3 character matches (including CJK); survivors are verified against the
//! original file. Unknown, stale and oversized files always fall back to I/O.
use super::{
    index::{Cancel, Entry, cancelled},
    watch::Snapshot,
};
use crate::i18n::Message;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};
use tempfile::NamedTempFile;
const MAGIC: &[u8] = b"LEAFIDX1";
const CAP: usize = 16 * 1024 * 1024;
const MAX_FILE: u64 = 1024 * 1024;
const RECORD: usize = 32 + 8 + 8 + 4;
pub const NAME: &str = "search.lni";

#[derive(Clone, Default)]
pub struct Index {
    maps: HashMap<[u8; 32], Item>,
    bytes: usize,
    snapshot: Option<Snapshot>,
}
#[derive(Clone)]
struct Item {
    time: u64,
    len: u64,
    bits: Arc<[u8]>,
}

fn id(p: &Path) -> [u8; 32] {
    Sha256::digest(p.as_os_str().as_encoded_bytes()).into()
}
fn time(e: &Entry) -> u64 {
    e.modified
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}
fn slots(s: &str, bytes: usize, mut check: impl FnMut(usize, u8) -> bool) -> bool {
    debug_assert!(bytes.is_power_of_two());
    let mask = bytes * 8 - 1;
    let mut prev = 0u32;
    let mut previous = 0u32;
    for (pos, c) in s.chars().enumerate() {
        let a = c as u32;
        let b = prev.wrapping_mul(1_000_003) ^ a;
        let d = previous.wrapping_mul(1_000_033) ^ b;
        for &h in &[a, b, d][..(pos + 1).min(3)] {
            let h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
            let h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
            let y = h ^ (h >> 16);
            for k in [y, y.rotate_left(13)] {
                let bit = k as usize & mask;
                if !check(bit / 8, 1 << (bit % 8)) {
                    return false;
                }
            }
        }
        previous = prev;
        prev = a;
    }
    true
}
impl Item {
    fn valid(&self, e: &Entry) -> bool {
        self.len == e.size && self.time == time(e)
    }
    fn fit(&self, max: usize) -> Self {
        if self.bits.len() <= max {
            return self.clone();
        }
        // The slot addressing modulus is a power of two. Folding a larger
        // existing map is equivalent to rebuilding a smaller map from text.
        let mut bits = vec![0u8; max];
        for chunk in self.bits.chunks_exact(max) {
            for (dst, src) in bits.iter_mut().zip(chunk) {
                *dst |= *src;
            }
        }
        Self {
            time: self.time,
            len: self.len,
            bits: bits.into(),
        }
    }
    fn build(e: &Entry, space: usize, per_file: usize) -> Option<Self> {
        if e.size > MAX_FILE || e.size == 0 {
            return None;
        }
        let bytes = (e.size as usize * 2)
            .next_power_of_two()
            .clamp(256, per_file);
        if bytes > space {
            return None;
        }
        let mut body = String::with_capacity(e.size as usize);
        File::open(&e.path)
            .ok()?
            .take(MAX_FILE + 1)
            .read_to_string(&mut body)
            .ok()?;
        if body.len() as u64 != e.size {
            return None;
        }
        let mut bits = vec![0u8; bytes];
        slots(&body.to_lowercase(), bytes, |n, v| {
            bits[n] |= v;
            true
        });
        // Repeated paragraphs contain far fewer distinct grams than their
        // file size suggests. Fold in place to the smallest map with an upper
        // bound of 25% occupied bits. OR never loses a candidate and the mask
        // keeps addressing identical to a direct small-map build.
        let used: usize = bits.iter().map(|b| b.count_ones() as usize).sum();
        let target = used.div_ceil(2).next_power_of_two().clamp(256, bytes);
        if target < bytes {
            let (head, rest) = bits.split_at_mut(target);
            for chunk in rest.chunks_exact(target) {
                for (dst, src) in head.iter_mut().zip(chunk) {
                    *dst |= *src;
                }
            }
            bits.truncate(target);
        }
        Some(Self {
            time: time(e),
            len: e.size,
            bits: bits.into(),
        })
    }
}
impl Index {
    pub fn count(&self) -> usize {
        self.maps.len()
    }
    pub fn candidate(&self, e: &Entry, lower: &str) -> bool {
        if self.maps.is_empty() {
            return true;
        }
        let Some(item) = self.maps.get(&id(&e.path)) else {
            return true;
        };
        if !item.valid(e) || slots(lower, item.bits.len(), |n, v| item.bits[n] & v != 0) {
            return true;
        }
        if self.snapshot.as_ref().is_some_and(Snapshot::current) {
            return false;
        }
        // A pending filesystem event or absent watcher invalidates the fast path.
        !fs::metadata(&e.path)
            .is_ok_and(|m| m.len() == e.size && m.modified().ok() == Some(e.modified))
    }
    #[cfg(test)]
    pub fn rebuild(old: &Self, entries: &[Entry], cancel: &Cancel) -> Self {
        Self::build_with_progress(old, entries, cancel, |_| {})
    }
    pub fn build_with_progress(
        old: &Self,
        entries: &[Entry],
        cancel: &Cancel,
        mut progress: impl FnMut(usize),
    ) -> Self {
        let mut out = Self::default();
        // Share the budget among the entire library so a few larger notes
        // can't evict thousands of small ones. The streaming fallback remains
        // available for files over MAX_FILE and libraries exceeding the cap.
        let files = entries
            .iter()
            .filter(|e| (1..=MAX_FILE).contains(&e.size))
            .count()
            .max(1);
        let per_file = 1usize
            << (CAP / files)
                .saturating_sub(RECORD)
                .clamp(256, 131072)
                .ilog2();
        let mut last = std::time::Instant::now();
        for (n, entry) in entries.iter().enumerate() {
            if last.elapsed() >= std::time::Duration::from_millis(100) {
                progress(n);
                last = std::time::Instant::now();
            }
            if cancelled(cancel) {
                break;
            }
            let key = id(&entry.path);
            let left = CAP.saturating_sub(out.bytes + RECORD);
            let item = old
                .maps
                .get(&key)
                .filter(|m| m.valid(entry))
                .map(|m| m.fit(per_file))
                .or_else(|| Item::build(entry, left, per_file));
            if let Some(item) = item
                && item.bits.len() <= left
            {
                out.bytes += item.bits.len() + RECORD;
                out.maps.insert(key, item);
            }
        }
        out
    }
    pub fn forget(&mut self, paths: &[PathBuf]) {
        for path in paths {
            if let Some(item) = self.maps.remove(&id(path)) {
                self.bytes -= item.bits.len() + RECORD;
            }
        }
    }
    pub fn track(&mut self, snapshot: Option<Snapshot>) {
        self.snapshot = snapshot;
    }
    pub fn matches(&self, other: &Self) -> bool {
        self.count() == other.count()
            && self.maps.iter().all(|(key, a)| {
                other
                    .maps
                    .get(key)
                    .is_some_and(|b| (a.time, a.len, a.bits.len()) == (b.time, b.len, b.bits.len()))
            })
    }
    /// The GUI publishes the completed file only if its generation still owns
    /// the index. Dropping a cancelled build discards this temporary file.
    pub fn stage(&self, path: &Path) -> Result<NamedTempFile> {
        let mut temp = NamedTempFile::new_in(
            path.parent()
                .with_context(|| Message::new("缺少索引目录"))?,
        )?;
        let mut writer = BufWriter::with_capacity(65536, &mut temp);
        let mut hash = Sha256::new();
        {
            let mut put = |raw: &[u8]| {
                hash.update(raw);
                writer.write_all(raw)
            };
            put(MAGIC)?;
            for (key, item) in &self.maps {
                put(key)?;
                put(&item.time.to_le_bytes())?;
                put(&item.len.to_le_bytes())?;
                put(&(item.bits.len() as u32).to_le_bytes())?;
                put(&item.bits)?;
            }
        }
        writer.write_all(&hash.finalize())?;
        writer.flush()?;
        drop(writer);
        temp.as_file().sync_all()?;
        Ok(temp)
    }
    #[cfg(test)]
    pub fn save(&self, path: &Path) -> Result<()> {
        self.stage(path)?.persist(path)?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let length = usize::try_from(file.metadata()?.len())?;
        ensure!(
            (40..=CAP + 40).contains(&length),
            Message::new("索引格式错误")
        );
        let mut reader = BufReader::with_capacity(65536, file);
        let mut hash = Sha256::new();
        let mut raw = [0u8; RECORD];
        reader.read_exact(&mut raw[..8])?;
        ensure!(&raw[..8] == MAGIC, Message::new("索引格式错误"));
        hash.update(MAGIC);
        let mut result = Self::default();
        let mut left = length - 40;
        while left != 0 {
            ensure!(left >= RECORD, Message::new("索引记录损坏"));
            reader.read_exact(&mut raw)?;
            hash.update(raw);
            let key: [u8; 32] = raw[..32].try_into()?;
            let time = u64::from_le_bytes(raw[32..40].try_into()?);
            let len = u64::from_le_bytes(raw[40..48].try_into()?);
            let n = u32::from_le_bytes(raw[48..52].try_into()?) as usize;
            ensure!(
                n.is_power_of_two() && (256..=131072).contains(&n) && left >= RECORD + n,
                Message::new("索引长度无效")
            );
            let mut bits = vec![0u8; n];
            reader.read_exact(&mut bits)?;
            hash.update(&bits);
            ensure!(
                result
                    .maps
                    .insert(
                        key,
                        Item {
                            time,
                            len,
                            bits: bits.into()
                        }
                    )
                    .is_none(),
                Message::new("索引记录重复")
            );
            left -= RECORD + n;
            result.bytes += RECORD + n;
        }
        reader.read_exact(&mut raw[..32])?;
        ensure!(
            hash.finalize().as_slice() == &raw[..32] && reader.read(&mut raw)? == 0,
            Message::new("索引校验失败")
        );
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folding_preserves_every_match() -> Result<()> {
        let t = tempfile::tempdir()?;
        let path = t.path().join("sample.md");
        let source = "鼓浪屿的灯塔 Sea & Sky".repeat(320);
        fs::write(&path, &source)?;
        let e = Entry::read(path, t.path())?;
        let original = Item::build(&e, CAP, 131072).unwrap();
        assert_eq!(original.bits.len(), 256);
        for budget in [256, 512, 1024, 2048] {
            let compact = original.fit(budget);
            assert_eq!(compact.bits, Item::build(&e, CAP, budget).unwrap().bits);
            assert!(slots(
                &source.to_lowercase(),
                compact.bits.len(),
                |n, mask| compact.bits[n] & mask != 0
            ));
        }
        Ok(())
    }
    #[test]
    fn dense_and_sparse_maps_keep_the_same_substrings_after_folding() -> Result<()> {
        let t = tempfile::tempdir()?;
        let path = t.path().join("dense.md");
        let text = (0x4e00..0x6800)
            .filter_map(char::from_u32)
            .collect::<String>();
        fs::write(&path, &text)?;
        let entry = Entry::read(path, t.path())?;
        let source = Item::build(&entry, CAP, 131072).unwrap();
        assert!(source.bits.len() > 2048);
        for n in [256, 512, 1024, 2048] {
            let smaller = source.fit(n);
            assert_eq!(smaller.bits, Item::build(&entry, CAP, n).unwrap().bits);
            for (offset, _) in text.char_indices().step_by(11) {
                let substring = &text[offset..(offset + 15).min(text.len())];
                assert!(slots(substring, n, |at, mask| smaller.bits[at] & mask != 0));
            }
        }
        Ok(())
    }
    #[test]
    fn substring_no_false_negative_rebuild_and_clear() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("one.md");
        let data = "明天 12:00 的中文预览，Code block 🪶";
        fs::write(&path, data)?;
        let e = Entry::read(path.clone(), root.path())?;
        let idx = Index::rebuild(
            &Index::default(),
            std::slice::from_ref(&e),
            &Cancel::default(),
        );
        let p = root.path().join(NAME);
        idx.save(&p)?;
        let mut idx = Index::load(&p)?;
        for (start, _) in data.char_indices() {
            for (end, _) in data.char_indices().filter(|(n, _)| *n > start) {
                assert!(idx.candidate(&e, &data[start..end].to_lowercase()));
            }
        }
        assert!(!idx.candidate(&e, "绝不会出现的文本"));
        fs::write(&path, "外部编辑")?;
        assert!(idx.candidate(&e, "外部编辑"));
        idx.forget(&[path]);
        assert_eq!(idx.count(), 0);
        fs::write(&p, b"bad index")?;
        assert!(Index::load(&p).is_err());
        Ok(())
    }
}
