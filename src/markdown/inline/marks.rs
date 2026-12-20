//! Highlight only literal text delimiters. Code, escapes, URLs and
//! unmatched signs remain untouched, including in Markdown source mode.
use super::{Piece, Token, View};

pub(super) fn apply(src: &str, pieces: Vec<Piece>, view: View, caret: Option<usize>) -> Vec<Piece> {
    let mut open = None;
    let mut markers = Vec::new();
    for piece in &pieces {
        if piece.face.token != Token::Plain || piece.text != src[piece.range.clone()] {
            continue;
        }
        for (offset, _) in piece.text.match_indices("==") {
            let pos = piece.range.start + offset;
            let left = &src[..pos];
            let right = &src[pos + 2..];
            if left.ends_with('=')
                || right.starts_with('=')
                || left.bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1
            {
                continue;
            }
            if let Some(start) = open
                && !left.ends_with(char::is_whitespace)
            {
                let reveal = view == View::Edit
                    || view == View::Live && caret.is_some_and(|c| start <= c && c <= pos + 2);
                markers.push((start, reveal));
                markers.push((pos, reveal));
                open = None;
            } else if !right.starts_with(char::is_whitespace) {
                open = Some(pos);
            }
        }
    }
    if markers.is_empty() {
        return pieces;
    }
    let mut out = Vec::with_capacity(pieces.len() + markers.len());
    let mut markers = markers.into_iter().peekable();
    let mut inside = false;
    for mut piece in pieces {
        let mut from = piece.range.start;
        while let Some(&(at, visible)) = markers.peek()
            && at < piece.range.end
        {
            if at > from {
                let mut part = Piece::literal(src, from..at, Token::Plain);
                part.face = piece.face.clone();
                part.face.mark = inside;
                out.push(part);
            }
            if visible {
                out.push(Piece::literal(src, at..at + 2, Token::Marker));
            }
            markers.next();
            inside = !inside;
            from = at + 2;
        }
        if from < piece.range.end {
            if from != piece.range.start {
                piece.range.start = from;
                piece.text = src[piece.range.clone()].to_owned();
            }
            piece.face.mark = inside;
            out.push(piece);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::runs;
    use super::*;
    #[test]
    fn adjacent_and_nested_formatting_preserves_source_ranges() {
        let src = "**甲** 与 ==高亮==、==**加粗**== 和 `a==b==c`";
        let text = |v: Vec<Piece>| v.into_iter().map(|p| p.text).collect::<String>();
        let p = runs(src, 0..src.len(), View::Preview, None);
        assert!(p.iter().any(|p| p.text == "高亮" && p.face.mark));
        assert!(
            p.iter()
                .any(|p| p.text == "加粗" && p.face.mark && p.face.bold)
        );
        assert_eq!(text(p), "甲 与 高亮、加粗 和 a==b==c");
        assert_eq!(text(runs(src, 0..src.len(), View::Edit, None)), src);
        assert_eq!(
            text(runs(src, 0..src.len(), View::Live, src.find('亮'))),
            "甲 与 ==高亮==、加粗 和 a==b==c"
        );
        for src in [
            "a == b == c",
            "===空===",
            "==未结束",
            r"\==转义==",
            "[链接](https://example.org/?x==a==)",
        ] {
            assert!(
                runs(src, 0..src.len(), View::Preview, None)
                    .iter()
                    .all(|p| !p.face.mark)
            );
        }
    }
}
