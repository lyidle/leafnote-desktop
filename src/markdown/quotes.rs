//! A quote row shares its active layers with its siblings. Only a depth
//! change, a new title or the end of the block requires a new stack.
use super::model::Kind;
use crate::domain::appearance::Callout;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    /// Local row containing the marker, or None if it was on a prior page.
    pub start: Option<usize>,
    pub key: Option<Arc<str>>,
    pub indent: usize,
}
pub type Layers = Arc<[Layer]>;

/// Only the final contiguous quote can continue onto the next page. For
/// ordinary pages this costs one backwards line scan and no allocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carry {
    pub layers: Layers,
    pub mid_line: bool,
}

pub fn carry(mut text: &str, prior: Option<&Carry>) -> Option<Carry> {
    if text.is_empty() {
        return prior.cloned();
    }
    if prior.is_some_and(|c| c.mid_line) {
        let Some((_, tail)) = text.split_once('\n') else {
            return prior.cloned();
        };
        text = tail;
    }
    let mut at = text.len();
    for line in text.split_inclusive('\n').rev() {
        if !line.trim_start_matches([' ', '\t']).starts_with('>') {
            break;
        }
        at -= line.len();
    }
    if at > 0 && at == text.len() {
        return None;
    }
    let mut layers = if at == 0 {
        prior.map(|c| c.layers.clone())
    } else {
        None
    };
    for line in text[at..].lines() {
        let (_, _, changed) = scan(line, None, layers.as_deref().unwrap_or_default());
        if changed.is_some() {
            layers = changed;
        }
    }
    Some(Carry {
        layers: layers?,
        mid_line: !text.is_empty() && !text.ends_with('\n'),
    })
}

pub fn columns(indent: &str) -> usize {
    indent
        .bytes()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .fold(0, |n, b| if b == b'\t' { n + 4 - n % 4 } else { n + 1 })
}

/// Consume the structural prefix iteratively. No recursion or maximum depth.
/// An optional blank follows each marker. Other blanks belong to a nested list.
pub fn split(mut line: &str) -> (usize, &str) {
    let mut depth = 0;
    while let Some(tail) = line.trim_start_matches([' ', '\t']).strip_prefix('>') {
        depth += 1;
        line = tail.strip_prefix([' ', '\t']).unwrap_or(tail);
    }
    (depth, line)
}

pub fn scan(line: &str, index: Option<usize>, prev: &[Layer]) -> (usize, Kind, Option<Layers>) {
    let (depth, rest) = split(line);
    if depth == 0 {
        return (0, Kind::Text, None);
    }
    let header = rest
        .strip_prefix("[!")
        .and_then(|s| s.split_once(']'))
        .filter(|(key, _)| key.is_empty() || Callout::valid_key(key));
    let indent = columns(line);
    let shared = if prev.first().is_some_and(|p| p.indent == indent) {
        prev.len().min(depth - usize::from(header.is_some()))
    } else {
        0
    };
    let layers = if shared == depth && prev.len() == depth {
        None
    } else {
        let mut layers = Vec::with_capacity(depth);
        layers.extend_from_slice(&prev[..shared]);
        for n in shared..depth {
            layers.push(Layer {
                start: index,
                key: if n + 1 == depth {
                    header.map(|(key, _)| Arc::from(key.to_ascii_lowercase()))
                } else {
                    None
                },
                indent,
            });
        }
        Some(layers.into())
    };
    let (offset, kind) = if let Some((_, title)) = header {
        let title = title
            .strip_prefix(['+', '-'])
            .unwrap_or(title)
            .trim_start_matches([' ', '\t']);
        (line.len() - title.len(), Kind::Callout)
    } else {
        let (off, child) = super::model::plain_kind(rest);
        match child {
            Kind::List | Kind::Task(_) => (line.len() - rest.len() + off, child),
            _ => (line.len() - rest.len(), Kind::Quote),
        }
    };
    (offset, kind, layers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::{
        buffer::{Buffer, Sel},
        model::{Outline, continue_prefix},
        typing,
    };
    #[test]
    fn nested_scopes_return_to_the_parent_and_restart_at_same_level() {
        let sample = "> [!NOTE] 父层\n>> [!TIP] 子层\n>>  - [ ] 项\n>>> [!WARNING]\n>>> 4. 甲\n>> 返回\n> 回到父层\n> [!DANGER]\n> 结束\n\n- 退出";
        let o = Outline::build(sample, None);
        let rows = &o.rows;
        let ids = |ix: usize| {
            rows[ix]
                .layers()
                .iter()
                .map(|s| s.start.unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(2), [0, 1]);
        assert_eq!(ids(4), [0, 1, 3]);
        assert_eq!(ids(5), [0, 1]);
        assert_eq!(ids(6), [0]);
        assert_eq!(ids(8), [7]);
        assert!(ids(10).is_empty());
        assert_eq!(rows[2].kind, Kind::Task(false));
        assert_eq!(rows[4].kind, Kind::List);
        assert_eq!(rows[2].body(sample), "项");
        assert_eq!(rows[4].body(sample), "甲");
        assert_eq!(rows[7].layers()[0].key.as_deref(), Some("danger"));
    }

    #[test]
    fn markers_are_not_capped_by_indent_or_shaping_chunk_size() {
        for depth in [1, 5, 17, 257, 2048] {
            let quote = ">".repeat(depth);
            let indent = "  ".repeat(depth);
            let body = format!(
                "{quote} [!tip]\n{quote} {indent}- [X] 甲\n{quote} {indent}1. 乙\n{quote} {indent}* 丙"
            );
            let mut buffer = Buffer::new(body.clone(), None);
            assert_eq!(buffer.outline.rows.len(), 4);
            let row = &buffer.outline.rows[1];
            assert_eq!(row.layers().len(), depth);
            assert_eq!(columns(row.list_prefix(&body)), depth * 2);
            let at = row.task_at(&body).unwrap();
            assert_eq!(body.as_bytes()[at], b'X');
            assert_eq!(
                continue_prefix(row.raw(&body)),
                Some(format!("{quote} {indent}- [ ] "))
            );
            assert_eq!(
                continue_prefix(buffer.outline.rows[2].raw(&body)),
                Some(format!("{quote} {indent}2. "))
            );
            for row in &buffer.outline.rows[2..] {
                assert_eq!(row.kind, Kind::List);
                assert_eq!(columns(row.list_prefix(&body)), depth * 2);
            }
            buffer.edit(at..at + 1, " ", Sel::point(at), Sel::point(at), false);
            assert_eq!(buffer.outline.rows[1].kind, Kind::Task(false));
            assert_eq!(buffer.outline.rows, Outline::build(&buffer.text, None).rows);
            buffer.undo(false);
            assert_eq!(buffer.text, body);
        }
    }

    #[test]
    fn tab_and_list_conversions_keep_the_quote_path() {
        let s = "  > >   - [x] 甲";
        let (_, indented, next) = typing::indent(s, Sel::point(s.len()), false, true);
        assert_eq!(indented, "  > >     - [x] 甲");
        assert_eq!(next.head, indented.len());
        assert_eq!(typing::indent(&indented, next, true, true).1, s);
        assert_eq!(
            typing::block(s, Sel::point(s.len()), "1. ").1,
            "  > >   1. 甲"
        );
        assert_eq!(continue_prefix("  >> 5. [X] 已办").unwrap(), "  >> 6. [ ] ");
    }
}
