//! Text, byte selections and a bounded edit log. All three views share this
//! model; windows keep independent selection, scroll and composition state.
use super::model::{Kind, Outline, continue_prefix};
use crate::storage::file::Start;
use std::{
    collections::VecDeque,
    ops::Range,
    time::{Duration, Instant},
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sel {
    pub anchor: usize,
    pub head: usize,
}
impl Sel {
    pub fn point(at: usize) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.head)..self.head.max(self.anchor)
    }
    pub fn clamp(&mut self, text: &str) {
        self.anchor = text.floor_char_boundary(self.anchor);
        self.head = text.floor_char_boundary(self.head);
    }
    pub fn shift(&mut self, old: Range<usize>, inserted: usize) {
        let map = |i| {
            if i <= old.start {
                i
            } else if i < old.end {
                old.start + inserted
            } else {
                i - old.len() + inserted
            }
        };
        self.anchor = map(self.anchor);
        self.head = map(self.head);
    }
}
pub fn previous(text: &str, at: usize) -> usize {
    text[..at]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(i, _)| i)
}
pub fn next(text: &str, at: usize) -> usize {
    at + text[at..].graphemes(true).next().map_or(0, str::len)
}
pub fn utf16_to_byte(text: &str, units: usize) -> usize {
    let mut used = 0;
    for (i, ch) in text.char_indices() {
        if used >= units {
            return i;
        }
        used += ch.len_utf16();
    }
    text.len()
}
pub fn utf16_range(text: &str, range: Range<usize>) -> Range<usize> {
    utf16_to_byte(text, range.start)..utf16_to_byte(text, range.end.max(range.start))
}
pub fn byte_range(text: &str, range: Range<usize>) -> Range<usize> {
    let start = text[..range.start].encode_utf16().count();
    start..start + text[range].encode_utf16().count()
}

#[derive(Debug)]
struct Delta {
    at: usize,
    old: String,
    new: String,
    before: Sel,
    after: Sel,
    when: Instant,
    groupable: bool,
}
impl Delta {
    fn cost(&self) -> usize {
        self.old.len() + self.new.len()
    }
}
const MAX_UNDO: usize = 2 * 1024 * 1024;
const MAX_EDITS: usize = 400;

#[derive(Debug)]
pub struct Buffer {
    pub text: String,
    pub outline: Outline,
    pub rev: u64,
    // Keep the exact on-disk page only while edits diverge from it. A revision
    // identifies a layout, not a saved document (undo also advances rev).
    saved: Option<String>,
    images: std::cell::OnceCell<Vec<super::media::Media>>,
    seed: Option<Start>,
    undo: VecDeque<Delta>,
    redo: Vec<Delta>,
    budget: usize,
}
impl Buffer {
    pub fn new(text: String, seed: Option<Start>) -> Self {
        let outline = Outline::build(&text, seed.as_ref());
        Self {
            text,
            outline,
            rev: 0,
            saved: None,
            images: Default::default(),
            seed,
            undo: VecDeque::new(),
            redo: vec![],
            budget: 0,
        }
    }
    pub fn images_on(&self, range: Range<usize>) -> &[super::media::Media] {
        let raw = &self.text[range.clone()];
        if !raw.contains("![") && !raw.contains('<') {
            return &[];
        }
        let items = self.images.get_or_init(|| {
            super::media::collect(
                &self.text,
                self.seed.as_ref().and_then(|s| s.fence.as_ref()),
            )
        });
        let first = items.partition_point(|m| m.at < range.start as u64);
        let end = items.partition_point(|m| m.at < range.end as u64);
        &items[first..end]
    }
    pub fn boundary(&self, at: usize, right: bool, word: bool) -> usize {
        if !word {
            return if right {
                next(&self.text, at)
            } else {
                previous(&self.text, at)
            };
        }
        if right {
            self.text[at..]
                .split_word_bound_indices()
                .find(|(_, s)| !s.trim().is_empty())
                .map_or(self.text.len(), |(i, s)| at + i + s.len())
        } else {
            self.text[..at]
                .split_word_bound_indices()
                .rev()
                .find(|(_, s)| !s.trim().is_empty())
                .map_or(0, |(i, _)| i)
        }
    }
    pub fn modified(&self) -> bool {
        self.saved.is_some()
    }
    pub fn snapshot_for_save(&mut self) -> String {
        // Subsequent typing must not merge across a manual or automatic save.
        if let Some(last) = self.undo.back_mut() {
            last.groupable = false;
        }
        self.text.clone()
    }
    pub fn saved(&mut self, written: String) {
        self.saved = (self.text != written).then_some(written);
    }
    fn replace_inner(&mut self, range: Range<usize>, value: &str) {
        if self.saved.is_none() {
            self.saved = Some(self.text.clone());
        }
        let updated = self.outline.edit_row(&self.text, &range, value);
        self.images.take();
        self.text.replace_range(range, value);
        if self.saved.as_ref() == Some(&self.text) {
            self.saved = None;
        }
        if !updated {
            self.outline = Outline::build(&self.text, self.seed.as_ref());
        }
        self.rev += 1;
    }
    pub fn edit(&mut self, range: Range<usize>, text: &str, before: Sel, after: Sel, typing: bool) {
        if &self.text[range.clone()] == text {
            return;
        }
        let old = self.text[range.clone()].to_owned();
        let groupable = typing && range.is_empty() && !text.contains('\n');
        self.redo.clear();
        self.budget += old.len() + text.len();
        if groupable
            && let Some(last) = self.undo.back_mut()
            && last.groupable
            && last.after == before
            && last.at + last.new.len() == range.start
            && last.when.elapsed() < Duration::from_millis(700)
        {
            last.after = after;
            last.when = Instant::now();
            last.new.push_str(text);
        } else {
            self.undo.push_back(Delta {
                at: range.start,
                old,
                new: text.into(),
                before,
                after,
                when: Instant::now(),
                groupable,
            });
        }
        while self.undo.len() > MAX_EDITS || (self.budget > MAX_UNDO && self.undo.len() > 1) {
            self.budget -= self.undo.pop_front().unwrap().cost();
        }
        self.replace_inner(range, text);
    }
    pub fn merge_preedit(&mut self) {
        if self.undo.len() < 2 {
            return;
        }
        let now = self.undo.pop_back().unwrap();
        let prev = self.undo.back_mut().unwrap();
        if prev.at == now.at && prev.new == now.old {
            self.budget -= prev.new.len() + now.old.len();
            prev.new = now.new;
            prev.after = now.after;
            prev.groupable = false;
            if prev.old == prev.new {
                self.budget -= prev.cost();
                self.undo.pop_back();
            }
        } else {
            self.undo.push_back(now);
        }
    }
    pub fn undo(&mut self, redo: bool) -> Option<Sel> {
        let mut e = if redo {
            self.redo.pop()?
        } else {
            self.undo.pop_back()?
        };
        e.groupable = false;
        if redo {
            self.replace_inner(e.at..e.at + e.old.len(), &e.new);
            let sel = e.after;
            self.budget += e.cost();
            self.undo.push_back(e);
            Some(sel)
        } else {
            self.replace_inner(e.at..e.at + e.new.len(), &e.old);
            let sel = e.before;
            self.budget -= e.cost();
            self.redo.push(e);
            Some(sel)
        }
    }
    /// Offer a single undoable Markdown insertion only at a paragraph
    /// boundary. A paste into a code block already has its own language.
    pub fn code_paste(&self, selection: Sel, input: &str) -> Option<(String, Sel)> {
        let range = selection.range();
        if !(range.start == 0 || self.text[..range.start].ends_with('\n'))
            || !(range.end == self.text.len() || self.text[range.end..].starts_with('\n'))
            || self.outline.at(range.start).code()
            || self.outline.at(range.end).code()
            || !super::language::standalone_code(input)
        {
            return None;
        }
        let body = input.strip_suffix('\n').unwrap_or(input);
        let cursor = Sel::point(range.start + 4 + body.len());
        Some((format!("```\n{body}\n```"), cursor))
    }

    /// Select the visible body of a single fenced block before expanding
    /// to the whole buffer. Delimiters and their newlines stay in place
    /// when the selection is replaced. Never escape the loaded page.
    pub fn select_all(&self, current: Sel) -> Sel {
        let selected = current.range();
        let rows = &self.outline.rows;
        let at = self.outline.index(selected.start);
        let is_code = |i: usize| matches!(rows[i].kind, Kind::Code(_));
        if is_code(at) {
            let mut first = at;
            let mut last = at;
            while first > 0 && is_code(first - 1) {
                first -= 1;
            }
            while last + 1 < rows.len() && is_code(last + 1) {
                last += 1;
            }
            let body = rows[first].range.start..rows[last].range.end;
            if !body.is_empty() && selected.end <= body.end && selected != body {
                return Sel {
                    anchor: body.start,
                    head: body.end,
                };
            }
        }
        Sel {
            anchor: 0,
            head: self.text.len(),
        }
    }

    pub fn newline(&self, sel: Sel, soft: bool) -> (Range<usize>, String, Sel) {
        let range = sel.range();
        let at = range.start;
        let row = self.outline.at(at);
        let result = |r: Range<usize>, s: String, caret: usize| (r, s, Sel::point(caret));
        if soft && !row.code() {
            return result(range, "  \n".into(), at + 3);
        }
        if range.is_empty() && !row.continuation {
            let prefix = &self.text[row.range.start..at];
            if matches!(row.kind, Kind::OpenFence(_)) && at == row.range.end {
                let line = prefix.trim_start();
                let marker = line.chars().next().unwrap_or('`');
                let closing = line
                    .chars()
                    .take_while(|&c| c == marker)
                    .collect::<String>();
                if !self.outline.rows[self.outline.index(at) + 1..]
                    .iter()
                    .any(|r| r.kind == Kind::CloseFence)
                {
                    return result(range, format!("\n\n{closing}"), at + 1);
                }
            }
            if !row.code()
                && let Some(next) = continue_prefix(prefix)
            {
                if row.body(&self.text).trim().is_empty()
                    && at >= row.content
                    && row.kind != Kind::Callout
                {
                    return result(row.range.start..at, String::new(), row.range.start);
                }
                return result(range, format!("\n{next}"), at + 1 + next.len());
            }
            if matches!(row.kind, Kind::Code(_)) {
                let indent = &prefix[..prefix.len() - prefix.trim_start().len()];
                return result(range, format!("\n{indent}"), at + 1 + indent.len());
            }
        }
        result(range, "\n".into(), at + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_before_lists_are_local_but_setext_is_reparsed() {
        for line in ["- [ ] 追踪进度", "- 任务", "= 目标"] {
            let mut text = format!("序言\n{line}");
            let mut outline = Outline::build(&text, None);
            assert!(outline.edit_row(&text, &(0..0), "新"));
            text.insert(0, '新');
            let full = Outline::build(&text, None);
            assert_eq!(outline.rows, full.rows);
            assert_eq!(outline.count, full.count);
        }
        for line in ["=", "==", "-", "---"] {
            let text = format!("\n{line}");
            assert!(!Outline::build(&text, None).edit_row(&text, &(0..0), "标题"));
        }
    }
    #[test]
    fn incremental_outline_matches_full_parse_after_mixed_edits() {
        let mut text = Buffer::new(
            "# 天\n第一段\n- [ ] 完成\n书名\n---\n\n```ts\nlet text = 1\n```\n".into(),
            None,
        );
        let inserts = [
            "a", "📔", "中", "  ", "\n", "```", "[!TIP]", "- ", "[x] ", "|", "\n-", "~", "=", "#",
            "> ", "", "  # ", "\n> ", "\n|---|", "Ω",
        ];
        let mut state = 7u32;
        for _ in 0..2400 {
            let mut random = || {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                state as usize
            };
            let pos = text
                .text
                .floor_char_boundary(random() % (text.text.len() + 1));
            let end = text.text.floor_char_boundary(pos + random() % 10);
            let value = inserts[random() % inserts.len()];
            text.replace_inner(pos..end, value);
            let full = Outline::build(&text.text, None);
            assert_eq!(text.outline.rows, full.rows, "{:?}", text.text);
            assert_eq!(text.outline.count, full.count);
        }
    }
    #[test]
    fn composition_offsets_and_graphemes() {
        let s = "你好👩‍💻e\u{301}!";
        for (i, _) in s.char_indices() {
            let r = i..s.len();
            assert_eq!(utf16_range(s, byte_range(s, r.clone())), r);
        }
        assert_eq!(next(s, 6), 6 + "👩‍💻".len());
        assert_eq!(previous(s, s.len() - 1), s.find('e').unwrap());
    }
    #[test]
    fn save_points_follow_text_across_undo_redo_and_in_flight_saves() {
        let mut b = Buffer::new(String::new(), None);
        b.edit(0..0, "a", Sel::point(0), Sel::point(1), true);
        let writing = b.snapshot_for_save();
        b.edit(1..1, "b", Sel::point(1), Sel::point(2), true);
        b.saved(writing);
        assert!(b.modified());
        b.undo(false).unwrap();
        assert_eq!(b.text, "a");
        assert!(!b.modified());
        b.undo(false).unwrap();
        assert!(b.modified());
        b.undo(true).unwrap();
        assert!(!b.modified());
        b.edit(0..1, "字", Sel::point(1), Sel::point(3), false);
        let writing = b.snapshot_for_save();
        b.undo(false).unwrap();
        b.saved(writing);
        assert!(b.modified());
        b.edit(0..1, "字", Sel::point(1), Sel::point(3), false);
        assert!(!b.modified());
    }
    #[test]
    fn continuation_and_compact_undo() {
        for (s, add) in [
            ("```rust", "\n\n```"),
            ("- [x] item", "\n- [ ] "),
            ("2. text", "\n3. "),
            ("> note", "\n> "),
        ] {
            let b = Buffer::new(s.into(), None);
            assert_eq!(b.newline(Sel::point(s.len()), false).1, add);
        }
        let mut b = Buffer::new(String::new(), None);
        for s in ["选", "择", "🙂"] {
            let i = b.text.len();
            b.edit(i..i, s, Sel::point(i), Sel::point(i + s.len()), true)
        }
        assert_eq!(b.undo(false), Some(Sel::point(0)));
        assert_eq!(b.text, "");
        b.undo(true);
        assert_eq!(b.text, "选择🙂");
        let b = Buffer::new("- [ ] ".into(), None);
        assert_eq!(
            b.newline(Sel::point(6), false),
            (0..6, String::new(), Sel::point(0))
        );
    }
}
