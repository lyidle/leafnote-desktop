//! Rank names independently from streaming body matches. Excerpts and disk
//! offsets belong to this query only and are never saved in the search cache.
use super::*;
use regex::{Regex, RegexBuilder};
use std::ops::Range;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    #[default]
    Paths,
    All,
    Text,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Search {
    pub scope: Scope,
    pub folder: bool,
}
#[derive(Debug, Clone)]
pub struct Excerpt {
    pub text: String,
    pub highlight: Range<usize>,
    pub bytes: Range<u64>,
}
impl Excerpt {
    fn from_hit(text: &str, hit: Range<usize>, offset: u64) -> Self {
        let start = text[..hit.start]
            .char_indices()
            .rev()
            .nth(17)
            .map_or(0, |(i, _)| i);
        let end = text[hit.end..]
            .char_indices()
            .nth(45)
            .map_or(text.len(), |(i, _)| i + hit.end);
        let compact = |s: &str| s.replace(['\n', '\r', '\t', '\u{feff}'], " ");
        let mut snippet = compact(&text[start..hit.start]).trim_start().to_owned();
        let begin = snippet.len();
        snippet.push_str(&compact(&text[hit.clone()]));
        let highlight = begin..snippet.len();
        snippet.push_str(&compact(&text[hit.end..end]));
        Self {
            text: snippet,
            highlight,
            bytes: offset + hit.start as u64..offset + hit.end as u64,
        }
    }
}
pub fn names(
    entries: &[Entry],
    query: &str,
    scope: Scope,
    folder: Option<&Path>,
    token: &Cancel,
) -> Vec<usize> {
    if scope == Scope::Text || query.trim().is_empty() {
        return Vec::new();
    }
    let q = query.trim().to_lowercase();
    let mut ranks: [Vec<usize>; 4] = Default::default();
    for (i, e) in entries.iter().enumerate() {
        if cancelled(token) {
            break;
        }
        if folder.is_some_and(|p| !e.path.starts_with(p)) || !e.matches(&q) {
            continue;
        }
        let file = e.key.rsplit(['\\', '/']).next().unwrap_or_default();
        let title = file.rsplit_once('.').map_or(file, |v| v.0);
        let rank = if title == q || file == q {
            0
        } else if title.starts_with(&q) {
            1
        } else if file.contains(&q) {
            2
        } else if scope == Scope::Paths {
            3
        } else {
            continue;
        };
        ranks[rank].push(i);
    }
    ranks.into_iter().flatten().collect()
}

#[derive(Default)]
struct Scratch {
    buf: Vec<u8>,
    carry: String,
}
fn excerpt(
    path: &Path,
    re: &Regex,
    keep: usize,
    token: &Cancel,
    scratch: &mut Scratch,
) -> Result<Option<Excerpt>> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Ok(None);
    }
    let mut file = File::open(path)?;
    let Scratch { buf, carry } = scratch;
    buf.resize(32 * 1024, 0);
    carry.clear();
    let mut pending = 0;
    let mut offset = 0u64;
    while !cancelled(token) {
        let n = file.read(&mut buf[pending..])?;
        if n == 0 {
            break;
        }
        let total = pending + n;
        let valid = match std::str::from_utf8(&buf[..total]) {
            Ok(s) => s,
            Err(e) if e.error_len().is_none() => std::str::from_utf8(&buf[..e.valid_up_to()])?,
            Err(_) => return Ok(None),
        };
        let size = valid.len();
        carry.push_str(valid);
        if let Some(hit) = re.find(carry) {
            return Ok(Some(Excerpt::from_hit(carry, hit.range(), offset)));
        }
        let at = carry.floor_char_boundary(carry.len().saturating_sub(keep));
        carry.drain(..at);
        offset += at as u64;
        buf.copy_within(size..total, 0);
        pending = total - size;
    }
    Ok(None)
}

pub fn bodies(
    entries: &[Entry],
    query: &str,
    folder: Option<&Path>,
    token: &Cancel,
    hints: &super::super::search::Index,
    mut send: impl FnMut(usize, Excerpt) -> bool,
) {
    let q = query.trim();
    if q.is_empty() || q.len() > 8192 {
        return;
    }
    let Ok(re) = RegexBuilder::new(&regex::escape(q))
        .case_insensitive(true)
        .build()
    else {
        return;
    };
    let lower = q.to_lowercase();
    let mut scratch = Scratch::default();
    for (i, e) in entries.iter().enumerate() {
        if cancelled(token) {
            return;
        }
        if folder.is_some_and(|p| !e.path.starts_with(p)) || !hints.candidate(e, &lower) {
            continue;
        }
        if let Ok(Some(x)) = excerpt(&e.path, &re, 4 * q.len() + 80, token, &mut scratch)
            && !send(i, x)
        {
            return;
        }
    }
}

#[cfg(any(test, all(feature = "qa", debug_assertions)))]
pub fn search(
    entries: &[Entry],
    query: &str,
    body: bool,
    token: &Cancel,
    hints: &super::super::search::Index,
) -> Vec<usize> {
    let mut result = names(entries, query, Scope::Paths, None, token);
    if body {
        let named = result
            .iter()
            .copied()
            .collect::<std::collections::HashSet<_>>();
        bodies(entries, query, None, token, hints, |i, _| {
            if !named.contains(&i) {
                result.push(i)
            }
            true
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_rank_exact_titles_and_excerpts_keep_original_utf8_positions() -> Result<()> {
        let root = tempfile::tempdir()?;
        let group = root.path().join("晨雾");
        fs::create_dir(&group)?;
        let text = format!("\u{feff}{}\r\n枫叶最后一行", "x".repeat(32762));
        fs::write(group.join("草稿.md"), &text)?;
        fs::write(root.path().join("枫叶.md"), "诗")?;
        fs::write(root.path().join("红枫叶.md"), "短篇")?;
        let token = Cancel::default();
        let entries = scan(root.path(), &token)?;
        let ids = names(&entries, "枫叶", Scope::All, None, &token);
        assert_eq!(entries[ids[0]].name(), "枫叶.md");
        assert!(names(&entries, "晨雾", Scope::All, None, &token).is_empty());
        assert_eq!(names(&entries, "晨雾", Scope::Paths, None, &token).len(), 1);
        for q in ["枫", "枫叶", "枫叶最"] {
            let mut count = 0;
            bodies(
                &entries,
                q,
                Some(&group),
                &token,
                &Default::default(),
                |_, x| {
                    assert_eq!(&x.text[x.highlight], q);
                    assert_eq!(&text[x.bytes.start as usize..x.bytes.end as usize], q);
                    count += 1;
                    true
                },
            );
            assert_eq!(count, 1);
        }
        Ok(())
    }
}
