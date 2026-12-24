use super::cell;
use std::fmt::Write;

struct Block<'a> {
    kind: &'static str,
    text: &'a str,
    language: &'a str,
    at: usize,
    level: usize,
    checked: bool,
}

fn scan(raw: &str, mut emit: impl FnMut(Block<'_>)) {
    let mut offset = 0;
    let mut fence: Option<(&str, &str, usize, usize)> = None;
    for raw_line in raw.split_inclusive('\n') {
        let begin = offset;
        offset += raw_line.len();
        let line = raw_line.trim_end_matches(['\r', '\n']).trim_start();
        if let Some((delimiter, lang, open, start)) = fence {
            if line.starts_with(delimiter)
                && line
                    .trim_end_matches(char::is_whitespace)
                    .bytes()
                    .all(|b| b == delimiter.as_bytes()[0])
            {
                emit(Block {
                    kind: "code",
                    text: raw[start..begin].trim_end_matches('\n'),
                    language: lang,
                    at: open,
                    level: 0,
                    checked: false,
                });
                fence = None;
            }
            continue;
        }
        if line.is_empty() {
            continue;
        }
        let at = begin + raw_line.len() - raw_line.trim_start().len();
        if line.starts_with("~~~") || line.as_bytes().starts_with(&[96; 3]) {
            let width = line
                .bytes()
                .take_while(|b| *b == line.as_bytes()[0])
                .count();
            fence = Some((&line[..width], line[width..].trim(), at, offset));
            continue;
        }
        let mut item = Block {
            kind: "text",
            text: line,
            language: "",
            at,
            level: 0,
            checked: false,
        };
        let level = line.bytes().take_while(|b| *b == b'#').count();
        if (1..=6).contains(&level) && line[level..].starts_with([' ', '\t']) {
            item.kind = "heading";
            item.level = level;
            item.text = line[level..].trim_start();
        } else if matches!(line.trim_end(), "---" | "***" | "___") {
            item.kind = "rule";
            item.text = "";
        } else if let Some(quote) = line.strip_prefix('>') {
            item.kind = "quote";
            item.text = quote.trim_start();
        } else if line.starts_with(['-', '*', '+']) && line[1..].starts_with(' ') {
            let rest = line[1..].trim_start();
            if rest.starts_with("[ ] ") || rest.starts_with("[x] ") || rest.starts_with("[X] ") {
                item.kind = "task";
                item.checked = rest.as_bytes()[1] != b' ';
                item.at = at + line.len() - rest.len() + 1;
                item.text = rest[4..].trim_start();
            } else {
                item.kind = "list";
                item.text = rest;
            }
        }
        emit(item);
    }
    if let Some((_, lang, open, start)) = fence {
        emit(Block {
            kind: "code",
            text: &raw[start..],
            language: lang,
            at: open,
            level: 0,
            checked: false,
        });
    }
}

pub fn blocks(body: &str) -> String {
    let mut result = String::new();
    scan(body, |block| {
        let _ = writeln!(
            result,
            "{}\t{}\t{}\t{}\t{}\t{}",
            block.kind,
            block.at,
            block.level,
            u8::from(block.checked),
            cell(block.text),
            cell(block.language)
        );
    });
    result.pop();
    result
}

pub fn toggle(body: &str, index: i64) -> String {
    let mut result = body.to_owned();
    scan(body, |block| {
        if block.kind == "task" && block.at as i64 == index {
            result.replace_range(
                block.at..block.at + 1,
                if block.checked { " " } else { "x" },
            );
        }
    });
    result
}

#[test]
fn checkbox_addresses_are_opaque_and_cannot_edit_code() {
    let body = "🌻\n- [ ] 香蕉\n~~~rust\n- [ ] code\n~~~";
    let inline = body.find("[ ]").unwrap() as i64 + 1;
    assert_eq!(toggle(body, inline), body.replacen("[ ]", "[x]", 1));
    assert_eq!(toggle(body, body.rfind("[ ]").unwrap() as i64 + 1), body);
    assert_eq!(blocks(body).lines().count(), 3);
}
