//! The editor uses LF offsets. Files keep their original separators. Only
//! a page with mixed line endings needs to remember individual line styles.
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(super) enum Endings {
    Lf,
    CrLf,
    Mixed(Arc<[bool]>),
}

impl Endings {
    pub fn detect(raw: &str) -> Self {
        let bytes = raw.as_bytes();
        if !bytes.contains(&b'\r') {
            return Self::Lf;
        }
        let styles = || memchr::memchr_iter(b'\n', bytes).map(|i| i != 0 && bytes[i - 1] == b'\r');
        let mut it = styles();
        let first = it.next().unwrap_or(false);
        if it.any(|cr| cr != first) {
            Self::Mixed(styles().collect())
        } else if first {
            Self::CrLf
        } else {
            Self::Lf
        }
    }
    fn cr(&self, line: usize) -> bool {
        match self {
            Self::Lf => false,
            Self::CrLf => true,
            Self::Mixed(styles) => styles.get(line).copied().unwrap_or(styles[0]),
        }
    }
    pub fn original_offset(&self, text: &str, at: usize) -> usize {
        if matches!(self, Self::Lf) {
            return at;
        }
        let line = memchr::memchr_iter(b'\n', &text.as_bytes()[..at]).count();
        let added = match self {
            Self::Mixed(styles) => styles.iter().take(line).filter(|&&v| v).count(),
            _ => line,
        };
        at + added
    }
    pub fn editor_offset(&self, text: &str, bytes: usize) -> usize {
        if matches!(self, Self::Lf) {
            return text.floor_char_boundary(bytes);
        }
        let mut consumed = 0;
        let mut line = 0;
        let n = text
            .bytes()
            .take_while(|&b| {
                consumed += 1;
                if b == b'\n' {
                    consumed += usize::from(self.cr(line));
                    line += 1;
                }
                consumed <= bytes
            })
            .count();
        text.floor_char_boundary(n)
    }
    pub fn encode(&self, text: &str, old: Option<&str>, out: &mut Vec<u8>) -> Self {
        match self {
            Self::Lf => out.extend_from_slice(text.as_bytes()),
            Self::CrLf => {
                for part in text.split_inclusive('\n') {
                    if let Some(s) = part.strip_suffix('\n') {
                        out.extend_from_slice(s.as_bytes());
                        out.extend_from_slice(b"\r\n");
                    } else {
                        out.extend_from_slice(part.as_bytes());
                    }
                }
            }
            Self::Mixed(styles) => {
                let lines = memchr::memchr_iter(b'\n', text.as_bytes()).count();
                // Preserve matching suffixes after an insertion or deletion.
                // Use the previous separator for wholly new lines.
                let suffix = if lines != styles.len()
                    && let Some(before) = old
                {
                    let same_breaks = |(a, b): &(u8, u8)| a == b;
                    let prefix = before
                        .bytes()
                        .zip(text.bytes())
                        .take_while(same_breaks)
                        .filter(|&(a, _)| a == b'\n')
                        .count();
                    let suffix = before
                        .bytes()
                        .rev()
                        .zip(text.bytes().rev())
                        .take_while(|(a, b)| a == b)
                        .filter(|&(a, _)| a == b'\n')
                        .count();
                    suffix.min(lines.min(styles.len()).saturating_sub(prefix))
                } else {
                    0
                };
                let begin = out.len();
                let mut from = 0;
                for (line, to) in memchr::memchr_iter(b'\n', text.as_bytes()).enumerate() {
                    out.extend_from_slice(&text.as_bytes()[from..to]);
                    let index = if line >= lines - suffix {
                        styles.len() - (lines - line)
                    } else {
                        line.min((styles.len() - suffix).saturating_sub(1))
                    };
                    if self.cr(index) {
                        out.push(b'\r');
                    }
                    out.push(b'\n');
                    from = to + 1;
                }
                out.extend_from_slice(&text.as_bytes()[from..]);
                return Self::detect(
                    std::str::from_utf8(&out[begin..])
                        .expect("UTF-8 source with ASCII line breaks"),
                );
            }
        }
        self.clone()
    }
}
