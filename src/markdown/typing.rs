//! Markdown input operations are expressed as one source replacement plus
//! the resulting selection. The shared editor handles history and IME.
use super::buffer::Sel;
use std::ops::Range;

pub type Edit = (Range<usize>, String, Sel);

fn pair(ch: char) -> Option<char> {
    Some(match ch {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '（' => '）',
        '【' => '】',
        '《' => '》',
        '“' => '”',
        '‘' => '’',
        '「' => '」',
        '『' => '』',
        '〈' => '〉',
        _ => return None,
    })
}

pub fn paired(text: &str, sel: Sel, input: &str) -> Option<Edit> {
    let mut chars = input.chars();
    let left = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let range = sel.range();
    let start = range.start;
    if range.is_empty() && text[start..].starts_with(left) && ")]}）】》”’」』〉".contains(left)
    {
        return Some((range, String::new(), Sel::point(start + input.len())));
    }
    let right =
        pair(left).or_else(|| (!range.is_empty() && "*`_~\"".contains(left)).then_some(left))?;
    if text[..start].ends_with('\\')
        || (range.is_empty() && text[start..].starts_with(char::is_alphanumeric))
    {
        return None;
    }
    let body = &text[range.clone()];
    let after = Sel {
        anchor: sel.anchor + left.len_utf8(),
        head: sel.head + left.len_utf8(),
    };
    Some((range, format!("{left}{body}{right}"), after))
}

pub fn adjacent_pair(text: &str, at: usize) -> Option<Range<usize>> {
    let (left, ch) = text[..at].char_indices().next_back()?;
    let right = pair(ch)?;
    text[at..]
        .starts_with(right)
        .then_some(left..at + right.len_utf8())
}

fn marker(line: &str, requested: &str) -> (usize, bool) {
    if requested == "> " {
        return if line.starts_with("> ") {
            (2, true)
        } else {
            (0, false)
        };
    }
    if requested.starts_with('#') {
        let level = line.bytes().take_while(|&b| b == b'#').count();
        return if (1..=6).contains(&level) && line.as_bytes().get(level) == Some(&b' ') {
            (level + 1, level + 1 == requested.len())
        } else {
            (0, false)
        };
    }
    let digits = line.bytes().take_while(|c| c.is_ascii_digit()).count();
    let ordered = (1..=9).contains(&digits)
        && (line[digits..].starts_with(". ") || line[digits..].starts_with(") "));
    let base = if ordered {
        digits + 2
    } else if ["- ", "* ", "+ "].iter().any(|p| line.starts_with(p)) {
        2
    } else {
        return (0, false);
    };
    let task = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .any(|p| line[base..].starts_with(p));
    (
        base + if task { 4 } else { 0 },
        if task {
            requested == "- [ ] "
        } else if ordered {
            requested == "1. "
        } else {
            requested == "- "
        },
    )
}

fn line_span(text: &str, sel: Sel) -> Range<usize> {
    let selected = sel.range();
    let start = text[..selected.start].rfind('\n').map_or(0, |i| i + 1);
    let last = if !selected.is_empty() && text[..selected.end].ends_with('\n') {
        selected.end - 1
    } else {
        selected.end
    };
    let end = text[last..].find('\n').map_or(text.len(), |n| last + n);
    start..end
}

/// A block Tab never replaces the selection. Move both endpoints with
/// the text and use the same step for indent and outdent.
pub fn indent(text: &str, sel: Sel, outdent: bool, list: bool) -> Edit {
    let span = line_span(text, sel);
    let selected = sel.range();
    let spaces = if list { "  " } else { "    " };
    let mut output = String::with_capacity(span.len() + spaces.len());
    let mut next = sel;
    let mut from = span.start;
    for line in text[span.clone()].split('\n') {
        if from > span.start {
            output.push('\n');
        }
        let start = span.start + output.len();
        let content = if list {
            super::quotes::split(line).1
        } else {
            line
        };
        let keep = line.len() - content.len();
        let remove = if !outdent {
            0
        } else if content.starts_with('\t') {
            1
        } else {
            content
                .bytes()
                .take(spaces.len())
                .take_while(|&b| b == b' ')
                .count()
        };
        let prefix = if outdent || (!selected.is_empty() && line.is_empty()) {
            ""
        } else {
            spaces
        };
        output.push_str(&line[..keep]);
        output.push_str(prefix);
        output.push_str(&content[remove..]);
        let map = |at: usize, mapped: &mut usize| {
            if at >= from && at <= from + line.len() && (selected.is_empty() || at != span.start) {
                *mapped = if at < from + keep {
                    start + at - from
                } else {
                    start + keep + prefix.len() + at.saturating_sub(from + keep + remove)
                };
            } else if at > span.end {
                *mapped = span.start + output.len() + (at - span.end);
            }
        };
        map(sel.anchor, &mut next.anchor);
        map(sel.head, &mut next.head);
        from += line.len() + 1;
    }
    (span, output, next)
}

/// Apply the prefix to whole logical lines (never to virtual wrapped rows).
/// A second invocation removes a common prefix. Keep indentation and blank
/// lines and coalesce the operation into a single undo step.
pub fn block(text: &str, sel: Sel, prefix: &str) -> Edit {
    let selected = sel.range();
    let Range { start, end } = line_span(text, sel);
    let lines = &text[start..end];
    let all_empty = lines.trim().is_empty();
    let inside = |s: &'_ str| {
        let body = if matches!(prefix, "- " | "- [ ] " | "1. ") {
            super::quotes::split(s).1
        } else {
            s
        };
        s.len() - body.trim_start_matches([' ', '\t']).len()
    };
    let remove = lines.split('\n').all(|s| {
        let s = &s[inside(s)..];
        (!selected.is_empty() && s.is_empty()) || marker(s, prefix).1
    }) && !all_empty;
    let mut output = String::with_capacity(lines.len() + prefix.len());
    let mut cursor = sel.head;
    let mut number = 0;
    for (n, line) in lines.split('\n').enumerate() {
        if n != 0 {
            output.push('\n');
        }
        let indent = inside(line);
        let body = &line[indent..];
        output.push_str(&line[..indent]);
        if !selected.is_empty() && body.is_empty() && !all_empty {
            continue;
        }
        number += 1;
        let (old, same) = marker(body, prefix);
        let before = output.len();
        if !remove {
            if prefix == "1. " {
                output.push_str(&format!("{number}. "));
            } else if same && prefix == "- [ ] " {
                output.push_str(&body[..old]);
            } else {
                output.push_str(prefix);
            }
        }
        if selected.is_empty() {
            cursor = start
                + indent
                + (output.len() - before)
                + sel.head.saturating_sub(start + indent + old);
        }
        output.push_str(&body[old..]);
    }
    let next = if selected.is_empty() {
        Sel::point(cursor)
    } else if sel.head < sel.anchor {
        Sel {
            head: start,
            anchor: start + output.len(),
        }
    } else {
        Sel {
            anchor: start,
            head: start + output.len(),
        }
    };
    (start..end, output, next)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indent_keeps_direction_and_does_not_touch_the_next_line() {
        let text = "首行\n- 甲\n- 乙🙂\n末行";
        let sel = Sel {
            anchor: text.find('末').unwrap(),
            head: text.find('-').unwrap(),
        };
        let (range, value, next) = indent(text, sel, false, true);
        assert_eq!(value, "  - 甲\n  - 乙🙂");
        let mut edited = text.to_owned();
        edited.replace_range(range, &value);
        assert_eq!(&edited[next.range()], "  - 甲\n  - 乙🙂\n");
        assert!(next.anchor > next.head);
        let (range, value, back) = indent(&edited, next, true, true);
        edited.replace_range(range, &value);
        assert_eq!(edited, text);
        assert_eq!(back, sel);
        let (_, value, sel) = indent("\t代码", Sel::point(4), true, false);
        assert_eq!(value, "代码");
        assert_eq!(sel.head, 3);
    }
    #[test]
    fn pairs_and_unicode_selection() {
        let s = "记录一下";
        let sel = Sel { anchor: 6, head: 0 };
        let (_, body, next) = paired(s, sel, "《").unwrap();
        assert_eq!(&body, "《记录》");
        assert_eq!(&body[next.range()], "记录");
        assert_eq!(adjacent_pair("《》", 3), Some(0..6));
        assert_eq!(paired("[]", Sel::point(1), "]").unwrap().2, Sel::point(2));
        assert!(paired("a", Sel::default(), "[").is_none());
        assert!(paired("", Sel::default(), "**").is_none());
    }
    #[test]
    fn block_markers_are_whole_line_and_reversible() {
        let text = "记事\n    次日\n\n第三日\n";
        let (r, b, sel) = block(
            text,
            Sel {
                anchor: 0,
                head: text.len(),
            },
            "1. ",
        );
        assert_eq!(r, 0..text.len() - 1);
        assert_eq!(b, "1. 记事\n    2. 次日\n\n3. 第三日");
        assert_eq!(block(&b, sel, "1. ").1, text.trim_end());
        let (_, b, sel) = block("### 清晨", Sel::point(7), "# ");
        assert_eq!(b, "# 清晨");
        assert_eq!(sel.head, 5);
        assert_eq!(block(&b, sel, "# ").1, "清晨");
    }
}
