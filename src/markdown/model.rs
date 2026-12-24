//! Block indexing is intentionally separate from shaping. Only rows reached by
//! the viewport are parsed for emphasis, links and code tokens and then shaped.
use super::quotes::{self, Layers};
use crate::storage::file::{Start, update_fence};
use std::{ops::Range, sync::OnceLock};

const MAX_RUN_BYTES: usize = 1536;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Heading(u8),
    Quote,
    List,
    Task(bool),
    Rule,
    Callout,
    Code(usize),
    OpenFence(usize),
    CloseFence,
    Table { columns: usize, header: bool },
    Separator,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub range: Range<usize>,
    pub content: usize,
    pub kind: Kind,
    pub continuation: bool,
    pub quotes: Option<Layers>,
}
impl Row {
    fn new(range: Range<usize>, offset: usize, kind: Kind) -> Self {
        Self {
            content: range.start + offset,
            range,
            kind,
            continuation: false,
            quotes: None,
        }
    }
    pub fn raw<'a>(&self, src: &'a str) -> &'a str {
        &src[self.range.clone()]
    }
    pub fn prefix<'a>(&self, src: &'a str) -> &'a str {
        &src[self.range.start..self.content]
    }
    pub fn layers(&self) -> &[quotes::Layer] {
        self.quotes.as_deref().unwrap_or_default()
    }
    pub fn list_prefix<'a>(&self, src: &'a str) -> &'a str {
        let prefix = self.prefix(src);
        if self.quotes.is_some() {
            quotes::split(prefix).1
        } else {
            prefix
        }
    }
    pub fn task_at(&self, src: &str) -> Option<usize> {
        if self.continuation || !matches!(self.kind, Kind::Task(_)) {
            return None;
        }
        Some(self.range.start + self.prefix(src).find('[')? + 1)
    }
    /// Byte range of the identifier alone. Keep case, spaces and the
    /// optional folding sign in the Markdown source intact when editing.
    pub fn callout_key(&self, src: &str) -> Option<Range<usize>> {
        if self.kind != Kind::Callout {
            return None;
        }
        let prefix = self.prefix(src);
        let from = prefix.find("[!")? + 2;
        let end = from + prefix[from..].find(']')?;
        Some(self.range.start + from..self.range.start + end)
    }
    pub fn body<'a>(&self, src: &'a str) -> &'a str {
        &src[self.content..self.range.end]
    }
    pub fn code(&self) -> bool {
        matches!(
            self.kind,
            Kind::OpenFence(_) | Kind::CloseFence | Kind::Code(_)
        )
    }
    /// Only the first info word is a language. Keep indentation, marker
    /// length, whitespace and all trailing attributes verbatim.
    pub fn language_key(&self, src: &str) -> Option<Range<usize>> {
        if self.continuation || !matches!(self.kind, Kind::OpenFence(_)) {
            return None;
        }
        let line = self.raw(src);
        let marker = line.trim_start().chars().next()?;
        let tail = line.trim_start().trim_start_matches(marker).trim_start();
        let word = tail.split_whitespace().next().unwrap_or("");
        let start = self.range.end - tail.len();
        Some(start..start + word.len())
    }
}

#[derive(Debug)]
struct Block {
    first: usize,
    explicit: String,
    guess: OnceLock<&'static str>,
}
impl Block {
    fn new(first: usize, language: &str) -> Self {
        Self {
            first,
            explicit: super::language::canonical(language).to_owned(),
            guess: OnceLock::new(),
        }
    }
}

#[derive(Default, Debug)]
pub struct Outline {
    pub rows: Vec<Row>,
    pub count: usize,
    blocks: Vec<Block>,
}

fn list_offset(s: &str) -> Option<usize> {
    if matches!(s.as_bytes().first(), Some(b'-' | b'*' | b'+'))
        && s.as_bytes().get(1) == Some(&b' ')
    {
        return Some(2);
    }
    let n = s.bytes().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&n)
        && matches!(s.as_bytes().get(n), Some(b'.' | b')'))
        && s.as_bytes().get(n + 1) == Some(&b' ')
    {
        Some(n + 2)
    } else {
        None
    }
}

fn setext(line: &str) -> bool {
    let Some(&marker @ (b'-' | b'=')) = line.as_bytes().first() else {
        return false;
    };
    line.bytes().all(|b| b == marker)
}

fn separator(line: &str) -> Option<usize> {
    if !line.contains('|') {
        return None;
    }
    let line = line.trim().trim_matches('|');
    let mut n = 0;
    for field in line.split('|') {
        let dash = field.trim().trim_matches(':');
        if dash.is_empty() || !dash.bytes().all(|v| v == b'-') {
            return None;
        }
        n += 1;
    }
    (n > 0 && n <= 32).then_some(n)
}

pub(super) fn plain_kind(line: &str) -> (usize, Kind) {
    let s = line.trim_start_matches([' ', '\t']);
    let indent = line.len() - s.len();
    if let Some(b @ (b'-' | b'*' | b'_')) = s.bytes().next()
        && s.bytes().all(|c| c == b || c == b' ')
        && s.bytes().filter(|&c| c == b).count() >= 3
    {
        return (0, Kind::Rule);
    }
    let h = s.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&h) && s.as_bytes().get(h) == Some(&b' ') {
        return (indent + h + 1, Kind::Heading(h as u8));
    }
    if let Some(offset) = list_offset(s) {
        let rest = &s[offset..];
        if let [b'[', state @ (b' ' | b'x' | b'X'), b']', tail @ ..] = rest.as_bytes()
            && (tail.is_empty() || matches!(tail[0], b' ' | b'\t'))
        {
            return (
                indent + offset + 3 + usize::from(!tail.is_empty()),
                Kind::Task(*state != b' '),
            );
        }
        return (indent + offset, Kind::List);
    }
    (0, Kind::Text)
}

impl Outline {
    pub fn build(src: &str, seed: Option<&Start>) -> Self {
        let mut rows = Vec::<Row>::new();
        let mut start = 0;
        let mut fence = seed.and_then(|s| s.fence.clone());
        let mut blocks = Vec::new();
        if let Some(f) = &fence {
            blocks.push(Block::new(0, &f.language));
        }
        let carry = seed.and_then(|s| s.quotes.as_ref());
        let mut quote: Option<Layers> = carry.map(|c| c.layers.clone());
        let mut table = None;
        for line in src.split('\n') {
            let range = start..start + line.len();
            let mut offset = 0;
            let mut quoted = false;
            let mut next_table = None;
            let in_code = fence.is_some();
            let mid_quote = start == 0 && carry.is_some_and(|c| c.mid_line);
            if !mid_quote {
                update_fence(&mut fence, line);
            }
            let trim = line.trim_start();
            let kind = if mid_quote {
                quoted = true;
                Kind::Quote
            } else if in_code {
                if fence.is_none() {
                    Kind::CloseFence
                } else {
                    Kind::Code(blocks.len() - 1)
                }
            } else if let Some(f) = &fence {
                let id = blocks.len();
                blocks.push(Block::new(rows.len() + 1, &f.language));
                Kind::OpenFence(id)
            } else if trim.starts_with('>') {
                let (at, kind, changed) =
                    quotes::scan(line, Some(rows.len()), quote.as_deref().unwrap_or_default());
                offset = at;
                quoted = kind != Kind::Text;
                if changed.is_some() {
                    quote = changed;
                }
                kind
            } else if let Some(columns) = separator(line)
                && let Some(prev) = rows.last_mut()
                && prev.kind == Kind::Text
                && prev.raw(src).contains('|')
            {
                prev.kind = Kind::Table {
                    columns,
                    header: true,
                };
                next_table = Some(columns);
                Kind::Separator
            } else if let Some(columns) = table
                && line.contains('|')
            {
                next_table = table;
                Kind::Table {
                    columns,
                    header: false,
                }
            } else if setext(line)
                && let Some(prev) = rows.last_mut()
                && prev.kind == Kind::Text
                && !prev.raw(src).trim().is_empty()
            {
                prev.kind = Kind::Heading(if line.starts_with('=') { 1 } else { 2 });
                Kind::Separator
            } else {
                let (n, kind) = plain_kind(line);
                offset = n;
                kind
            };
            if !quoted {
                quote = None;
            }
            table = next_table;
            // Even a minified or pasted line must never be shaped as a huge glyph run.
            let mut row = Row::new(range, offset, kind);
            row.quotes = quote.clone();
            // A structural prefix belongs to the first row, including when
            // the nesting depth alone exceeds a normal shaping run.
            while row.range.end - row.content > MAX_RUN_BYTES {
                let split = src.floor_char_boundary(row.content + MAX_RUN_BYTES);
                let mut next = row.clone();
                next.range.start = split;
                next.content = split;
                next.continuation = true;
                row.range.end = split;
                if next.kind == Kind::Callout {
                    next.kind = Kind::Quote;
                }
                rows.push(row);
                row = next;
            }
            rows.push(row);
            start += line.len() + 1;
        }
        let count = src.chars().filter(|c| !c.is_whitespace()).count();
        Self {
            rows,
            count,
            blocks,
        }
    }

    /// Resolve a visible block once. A page may start inside a fence.
    /// Never scan more than the first 64 runs or 4 KiB of this block.
    pub fn language(&self, id: usize, src: &str) -> &str {
        let block = &self.blocks[id];
        if !block.explicit.is_empty() {
            return &block.explicit;
        }
        block.guess.get_or_init(|| {
            let mut body = self.rows[block.first..]
                .iter()
                .skip_while(|r| matches!(r.kind, Kind::OpenFence(i) if i == id))
                .take(64)
                .take_while(|r| r.kind == Kind::Code(id));
            let Some(first) = body.next() else { return "" };
            let start = first.range.start;
            let end = body.last().unwrap_or(first).range.end.min(start + 4096);
            super::language::detect(&src[start..src.floor_char_boundary(end)])
        })
    }
    /// Most typing, including IME replacement, leaves block structure intact.
    /// Update just the changed row and byte offsets. Ambiguous boundaries go
    /// through the same parser as the initial read.
    pub fn edit_row(&mut self, source: &str, range: &Range<usize>, value: &str) -> bool {
        let at = self.index(range.start);
        let row = &self.rows[at];
        if range.len() == 1
            && matches!(value, "x" | "X" | " ")
            && row.task_at(source) == Some(range.start)
        {
            let done = value != " ";
            let was_done = source.as_bytes()[range.start] != b' ';
            self.count = self.count - usize::from(was_done) + usize::from(done);
            self.rows[at].kind = Kind::Task(done);
            for part in self.rows[at + 1..]
                .iter_mut()
                .take_while(|r| r.continuation)
            {
                part.kind = Kind::Task(done);
            }
            return true;
        }
        if row.continuation
            || range.end > row.range.end
            || value.contains('\n')
            || (value.contains('|') && matches!(row.kind, Kind::Task(_) | Kind::Heading(_)))
            || self.rows.get(at + 1).is_some_and(|r| {
                r.continuation || matches!(r.kind, Kind::Separator) || setext(r.raw(source))
            })
            || row.range.len() - range.len() + value.len() > MAX_RUN_BYTES
        {
            return false;
        }
        let old = row.raw(source);
        let offset = range.start - row.range.start;
        let end = range.end - row.range.start;
        let change_allowed = match row.kind {
            Kind::Text => {
                // An opening fence, a setext heading, quote, table delimiter,
                // list prefix or rule can affect neighboring lines.
                if old.contains('|') || value.contains('|') {
                    return false;
                }
                let mut line = String::with_capacity(old.len() + value.len());
                line.push_str(&old[..offset]);
                line.push_str(value);
                line.push_str(&old[end..]);
                let trimmed = line.trim_start();
                !trimmed.starts_with(['>', '~', '`', '='])
                    && (trimmed.is_empty() || !trimmed.bytes().all(|b| b == b'-'))
                    && plain_kind(&line).1 == Kind::Text
            }
            Kind::Heading(_) => row.content > row.range.start && range.start >= row.content,
            Kind::Task(_) => {
                range.start >= row.content && row.prefix(source).ends_with([' ', '\t'])
            }
            Kind::Code(_) => {
                offset > 0
                    && !old.trim_start().starts_with(['`', '~'])
                    && !old[..offset].trim().is_empty()
            }
            _ => false,
        };
        if !change_allowed {
            return false;
        }
        if let Kind::Code(id) = row.kind {
            self.blocks[id].guess.take();
        }
        let count = |s: &str| s.chars().filter(|c| !c.is_whitespace()).count();
        self.count = self.count - count(&source[range.clone()]) + count(value);
        let delta = value.len() as isize - range.len() as isize;
        if delta != 0 {
            self.rows[at].range.end = self.rows[at].range.end.wrapping_add_signed(delta);
            for row in &mut self.rows[at + 1..] {
                row.range.start = row.range.start.wrapping_add_signed(delta);
                row.range.end = row.range.end.wrapping_add_signed(delta);
                row.content = row.content.wrapping_add_signed(delta);
            }
        }
        true
    }
    pub fn index(&self, byte: usize) -> usize {
        self.rows
            .partition_point(|row| row.range.start <= byte)
            .saturating_sub(1)
    }
    pub fn at(&self, byte: usize) -> &Row {
        &self.rows[self.index(byte)]
    }
}

pub fn continue_prefix(line: &str) -> Option<String> {
    let (depth, rest) = quotes::split(line);
    let s = rest.trim_start_matches([' ', '\t']);
    let indent = &line[..line.len() - s.len()];
    let Some(n) = list_offset(s) else {
        if depth > 0 {
            let marks = &line[..line.len() - rest.len()];
            let pad = if marks.ends_with('>') { " " } else { "" };
            return Some(format!("{marks}{pad}"));
        }
        return None;
    };
    let marker = if s.as_bytes()[0].is_ascii_digit() {
        let num = s[..n - 2].parse::<usize>().ok()?;
        format!("{}{}", num + 1, &s[n - 2..n])
    } else {
        s[..n].to_owned()
    };
    let task = if ["[ ] ", "[x] ", "[X] "]
        .iter()
        .any(|k| s[n..].starts_with(k))
    {
        "[ ] "
    } else {
        ""
    };
    Some(format!("{indent}{marker}{task}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_classes_and_source_positions() {
        let body = "# 你好\n> [!WARNING] 注意\n> 内容\n\n- [x] 一\n1. 二\n```rs\n**raw**\n```\n| A | B |\n|:-|--:|\n| 1 | 2 |\n";
        let outline = Outline::build(body, None);
        let r = &outline.rows;
        assert_eq!(r[0].kind, Kind::Heading(1));
        assert_eq!(r[0].body(body), "你好");
        assert_eq!(r[1].body(body), "注意");
        assert_eq!(r[1].kind, Kind::Callout);
        assert_eq!(r[2].kind, Kind::Quote);
        assert_eq!(r[1].layers()[0].key.as_deref(), Some("warning"));
        assert_eq!(r[2].layers(), r[1].layers());
        assert!(r[3].layers().is_empty());
        assert_eq!(r[4].kind, Kind::Task(true));
        assert_eq!(r[5].kind, Kind::List);
        assert_eq!(r[7].kind, Kind::Code(0));
        assert_eq!(outline.language(0, body), "rust");
        assert_eq!(
            r[9].kind,
            Kind::Table {
                columns: 2,
                header: true
            }
        );
        assert_eq!(
            r[11].kind,
            Kind::Table {
                columns: 2,
                header: false
            }
        );
        assert_eq!(outline.index(body.len()), 12);
        assert_eq!(continue_prefix("  - [x] 已完成").unwrap(), "  - [ ] ");
        assert_eq!(continue_prefix("9. 一").unwrap(), "10. ");
    }
    #[test]
    fn task_markers_keep_their_exact_source_position_on_long_and_numbered_lines() {
        let mut text = format!(
            "- [ ]\n  12. [X] {}\n+ [ ]\t明天\n- [x]plain",
            "蜿蜒".repeat(900)
        );
        let mut model = Outline::build(&text, None);
        let positions = model
            .rows
            .iter()
            .filter_map(|r| r.task_at(&text))
            .collect::<Vec<_>>();
        assert_eq!(positions.len(), 3);
        for (at, next) in positions.into_iter().zip(["x", " ", "X"]) {
            assert!(model.edit_row(&text, &(at..at + 1), next));
            text.replace_range(at..at + 1, next);
            let expected = Outline::build(&text, None);
            assert_eq!(model.rows, expected.rows);
            assert_eq!(model.count, expected.count);
        }
    }
    #[test]
    fn huge_line_is_virtualized_without_splitting_codepoints() {
        let text = "字🪶".repeat(9000);
        let model = Outline::build(&text, None);
        assert!(model.rows.len() > 40);
        assert_eq!(
            model.rows.iter().map(|r| r.raw(&text)).collect::<String>(),
            text
        );
    }
}
