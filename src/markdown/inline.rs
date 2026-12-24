//! Map rendered fragments to source bytes. Hidden Markdown delimiters never
//! disappear from the file or from the undo stack.
use crate::{domain::appearance::View, i18n::tr};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Token {
    #[default]
    Plain,
    Marker,
    Inline,
    Keyword,
    String,
    Number,
    Comment,
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Face {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub mark: bool,
    pub link: Option<String>,
    pub token: Token,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub range: Range<usize>,
    pub text: String,
    pub face: Face,
}
impl Piece {
    pub fn literal(src: &str, range: Range<usize>, token: Token) -> Self {
        Self {
            text: src[range.clone()].to_owned(),
            range,
            face: Face {
                token,
                ..Face::default()
            },
        }
    }
    pub fn label(text: impl Into<String>, range: Range<usize>, token: Token) -> Self {
        Self {
            text: text.into(),
            range,
            face: Face {
                token,
                ..Face::default()
            },
        }
    }
}

#[derive(Default)]
struct Span {
    pieces: Vec<Piece>,
    cursor: usize,
    show: Vec<Range<usize>>,
}
impl Span {
    fn gap(&mut self, src: &str, end: usize, view: View) {
        if end > self.cursor
            && (view == View::Edit
                || self
                    .show
                    .iter()
                    .any(|r| r.start < end && r.end > self.cursor))
        {
            self.pieces
                .push(Piece::literal(src, self.cursor..end, Token::Marker));
        }
        self.cursor = self.cursor.max(end);
    }
    fn put(&mut self, src: &str, range: Range<usize>, text: &str, face: Face, view: View) {
        self.gap(src, range.start, view);
        if range.end <= self.cursor {
            return;
        }
        let text = if view == View::Edit {
            &src[range.clone()]
        } else {
            text
        };
        self.cursor = range.end;
        self.pieces.push(Piece {
            range,
            text: text.into(),
            face,
        });
    }
}

pub fn runs(src: &str, range: Range<usize>, view: View, caret: Option<usize>) -> Vec<Piece> {
    let body = &src[range.clone()];
    if !body.bytes().any(|b| {
        matches!(
            b,
            b'*' | b'_' | b'~' | b'=' | b'`' | b'[' | b'<' | b'\\' | b'&'
        )
    }) {
        return vec![Piece::literal(src, range, Token::Plain)];
    }
    let active = |span: &Range<usize>| {
        view == View::Edit
            || view == View::Live && caret.is_some_and(|c| span.start <= c && c <= span.end)
    };
    // Prevent a leading Markdown block marker from being parsed a second time.
    let prefixed = format!("x {body} x");
    let mut result = Span {
        cursor: range.start,
        ..Default::default()
    };
    let mut face = Face::default();
    let mut stack = vec![];
    let mut hidden_image = None;
    for (event, offset) in
        Parser::new_ext(&prefixed, Options::ENABLE_STRIKETHROUGH).into_offset_iter()
    {
        if offset.end <= 2 || offset.start >= body.len() + 2 {
            continue;
        }
        let at = |n: usize| range.start + n.saturating_sub(2).min(body.len());
        let span = at(offset.start)..at(offset.end);
        if let Some(end) = hidden_image {
            if matches!(event, Event::End(TagEnd::Image)) && span.end == end {
                hidden_image = None;
            }
            continue;
        }
        let literal = &src[span.clone()];
        match event {
            Event::Start(Tag::Image { dest_url, .. }) => {
                hidden_image = Some(span.end);
                if active(&span) {
                    result.put(
                        src,
                        span,
                        literal,
                        Face {
                            token: Token::Marker,
                            ..face.clone()
                        },
                        view,
                    );
                } else {
                    let label = literal
                        .strip_prefix("![")
                        .and_then(|s| s.split_once(']'))
                        .map(|(s, _)| s)
                        .unwrap_or("");
                    let title = if label.is_empty() {
                        tr("图片")
                    } else {
                        label
                    };
                    result.put(
                        src,
                        span,
                        title,
                        Face {
                            link: Some(dest_url.to_string()),
                            ..face.clone()
                        },
                        view,
                    );
                }
            }
            Event::Start(
                tag @ (Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Link { .. }),
            ) => {
                if active(&span) {
                    result.show.push(span);
                }
                stack.push(face.clone());
                match tag {
                    Tag::Strong => face.bold = true,
                    Tag::Emphasis => face.italic = true,
                    Tag::Strikethrough => face.strike = true,
                    Tag::Link { dest_url, .. } => face.link = Some(dest_url.to_string()),
                    _ => {}
                }
            }
            Event::End(
                TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link,
            ) => {
                face = stack.pop().unwrap_or_default();
            }
            Event::Code(text) => {
                let ticks = literal.bytes().take_while(|&b| b == b'`').count();
                if ticks > 0 && ticks * 2 <= literal.len() {
                    if active(&span) {
                        result.show.push(span.clone());
                    }
                    let code = span.start + ticks..span.end - ticks;
                    result.put(
                        src,
                        code,
                        &text,
                        Face {
                            token: Token::Inline,
                            ..face.clone()
                        },
                        view,
                    );
                } else {
                    result.put(src, span, literal, face.clone(), view);
                }
            }
            Event::Text(s) | Event::InlineHtml(s) | Event::Html(s) => {
                let display = if offset.start < 2 || offset.end > body.len() + 2 || active(&span) {
                    literal
                } else {
                    &s
                };
                result.put(src, span, display, face.clone(), view)
            }
            _ => {}
        }
    }
    result.gap(src, range.end, view);
    if result.pieces.is_empty() && !range.is_empty() {
        result.pieces.push(Piece::literal(src, range, Token::Plain));
    }
    if body.contains("==") {
        marks::apply(src, result.pieces, view, caret)
    } else {
        result.pieces
    }
}

mod marks;

/// A small allocation-bounded lexer for common fenced languages, with no
/// language server, grammar binary or worker process.
pub fn highlight(src: &str, range: Range<usize>, language: &str) -> Vec<Piece> {
    if language.is_empty() || language == "text" {
        return vec![Piece::literal(src, range, Token::Plain)];
    }
    let markup = matches!(language, "html" | "xml" | "vue" | "handlebars");
    let mut tag = false;
    let hash = matches!(
        language,
        "python"
            | "yaml"
            | "bash"
            | "toml"
            | "ruby"
            | "powershell"
            | "r"
            | "perl"
            | "dockerfile"
            | "graphql"
            | "nginx"
            | "htaccess"
            | "ini"
    );
    let sql = matches!(language, "sql" | "hive");
    let css = matches!(language, "css" | "scss" | "less");
    let mut out: Vec<Piece> = vec![];
    let mut pos = range.start;
    while pos < range.end {
        let tail = &src[pos..range.end];
        let c = tail.chars().next().unwrap();
        let mut n = c.len_utf8();
        let token = if markup && tail.starts_with("<!--") {
            n = tail.find("-->").map_or(tail.len(), |end| end + 3);
            Token::Comment
        } else if markup && c == '<' {
            tag = true;
            n += tail[1..]
                .bytes()
                .take_while(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'/' | b'!' | b'?' | b'-' | b':')
                })
                .count();
            Token::Keyword
        } else if markup && tag && (c == '>' || tail.starts_with("/>")) {
            tag = false;
            n = if c == '>' { 1 } else { 2 };
            Token::Keyword
        } else if markup && !tag {
            n = tail.find('<').unwrap_or(tail.len());
            Token::Plain
        } else if !markup
            && (c == '#' && hash
                || tail.starts_with("//") && !hash && !sql && language != "css"
                || tail.starts_with("--") && (sql || matches!(language, "lua" | "haskell"))
                || language == "ini" && c == ';')
        {
            n = tail.len();
            Token::Comment
        } else if !markup && !hash && tail.starts_with("/*") {
            n = tail[2..].find("*/").map_or(tail.len(), |end| end + 4);
            Token::Comment
        } else if matches!(c, '"' | '\'' | '`') {
            let mut escape = false;
            for ch in tail[n..].chars() {
                n += ch.len_utf8();
                if !escape && ch == c {
                    break;
                }
                escape = !escape && ch == '\\';
            }
            if language == "json" && tail[n..].trim_start().starts_with(':') {
                Token::Keyword
            } else {
                Token::String
            }
        } else if c.is_ascii_digit() {
            n = tail
                .bytes()
                .take_while(|b| b.is_ascii_hexdigit() || matches!(b, b'.' | b'x' | b'_'))
                .count();
            Token::Number
        } else if c.is_ascii_alphabetic() || c == '_' {
            n = tail
                .bytes()
                .take_while(|b| {
                    b.is_ascii_alphanumeric()
                        || *b == b'_'
                        || ((tag || css || language == "yaml") && *b == b'-')
                })
                .count();
            match tail[..n].to_ascii_lowercase().as_str() {
                _ if tag => Token::Number,
                _ if (css || language == "yaml") && tail[n..].trim_start().starts_with(':') => {
                    Token::Keyword
                }
                _ if language == "ini" && tail[n..].trim_start().starts_with('=') => Token::Keyword,
                "left" | "right" | "outer" | "inner" | "on" | "group" | "having" | "limit"
                | "distinct" | "asc" | "desc" | "table" | "create" | "drop" | "delete" | "set"
                | "values" | "union" | "like" | "is" | "between" | "with"
                    if sql =>
                {
                    Token::Keyword
                }
                "elif" | "except" | "raise" | "pass" | "lambda" | "yield" | "with" | "is"
                | "not"
                    if language == "python" =>
                {
                    Token::Keyword
                }
                "func" | "package" | "chan" | "defer" | "range" | "go" if language == "go" => {
                    Token::Keyword
                }
                "then" | "esac" | "done" | "do" | "fi" | "echo" | "local" if language == "bash" => {
                    Token::Keyword
                }
                "extends" | "implements" | "interface" | "finally" | "default" | "protected"
                | "package" | "final" | "this" | "super" | "namespace" | "using" | "val"
                | "fun" | "undefined" | "require" => Token::Keyword,
                "fn" | "let" | "mut" | "for" | "while" | "loop" | "match" | "as" | "use"
                | "pub" | "mod" | "impl" | "return" | "struct" | "const" | "trait" | "enum"
                | "type" | "async" | "await" | "var" | "function" | "def" | "class" | "new"
                | "if" | "else" | "true" | "false" | "null" | "none" | "import" | "from" | "in"
                | "export" | "private" | "public" | "static" | "void" | "int" | "string"
                | "bool" | "switch" | "case" | "try" | "catch" | "throw" | "break" | "continue"
                | "select" | "update" | "where" | "and" | "or" | "insert" | "into" | "join"
                | "order" | "by" => Token::Keyword,
                _ => Token::Plain,
            }
        } else {
            Token::Plain
        };
        if let Some(last) = out.last_mut()
            && last.face.token == token
        {
            last.range.end = pos + n;
            last.text.push_str(&tail[..n]);
        } else {
            out.push(Piece::literal(src, pos..pos + n, token));
        }
        pos += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn visible(s: &str, v: View, c: Option<usize>) -> String {
        runs(s, 0..s.len(), v, c)
            .into_iter()
            .map(|p| p.text)
            .collect()
    }
    #[test]
    fn live_marks_only_under_caret() {
        let s = "甲 **bold** and `code` 与 [站点](https://example.org) ~~删除~~。";
        assert_eq!(visible(s, View::Edit, None), s);
        assert_eq!(
            visible(s, View::Preview, None),
            "甲 bold and code 与 站点 删除。"
        );
        assert_eq!(
            visible(s, View::Live, Some(7)),
            "甲 **bold** and code 与 站点 删除。"
        );
        assert_eq!(
            visible(s, View::Live, Some(s.find("code").unwrap())),
            "甲 bold and `code` 与 站点 删除。"
        );
    }
    #[test]
    fn nested_styles_and_markdown_tokens() {
        let s = "**粗 *斜* 体**";
        assert!(
            runs(s, 0..s.len(), View::Preview, None)
                .iter()
                .any(|r| r.face.italic && r.face.bold)
        );
        let code = "let a = \"你好\"; // test";
        let tokens = highlight(code, 0..code.len(), "rust");
        assert_eq!(tokens.first().unwrap().face.token, Token::Keyword);
        assert_eq!(tokens.last().unwrap().face.token, Token::Comment);
        assert_eq!(
            tokens.iter().map(|p| p.text.as_str()).collect::<String>(),
            code
        );
    }
}
