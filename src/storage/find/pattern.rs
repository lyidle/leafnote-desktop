//! The same matcher drives navigation, highlights and replacement. Literal
//! replacement leaves dollar signs alone. Regex replacements expand captures.
use super::{Cancel, cancelled};
use regex::{Regex, RegexBuilder};
use std::ops::Range;

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub struct Options {
    pub case: bool,
    pub word: bool,
    pub regex: bool,
}

#[derive(Debug, Clone)]
pub struct Query {
    pub text: String,
    pub options: Options,
    pub(in crate::storage) matcher: Regex,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Syntax,
    Empty,
    Long,
    Limit,
    Cancelled,
}

impl Query {
    pub fn new(text: &str, options: Options) -> Result<Self, Invalid> {
        if text.is_empty() || text.len() > 8192 || text.contains(['\r', '\n']) {
            return Err(Invalid::Long);
        }
        let mut source = if options.regex {
            text.to_owned()
        } else {
            regex::escape(text)
        };
        if options.word {
            source = format!(r"\b(?:{source})\b")
        }
        let matcher = RegexBuilder::new(&source)
            .case_insensitive(!options.case)
            .multi_line(true)
            .size_limit(2 * 1024 * 1024)
            .dfa_size_limit(1024 * 1024)
            .build()
            .map_err(|_| Invalid::Syntax)?;
        if matcher.is_match("")
            || (options.regex && matcher.find_iter("中文 abc 123").any(|hit| hit.is_empty()))
        {
            return Err(Invalid::Empty);
        }
        Ok(Self {
            text: text.into(),
            options,
            matcher,
        })
    }
    pub fn hits(&self, text: &str, token: &Cancel) -> Result<Vec<Range<usize>>, Invalid> {
        let mut ranges = Vec::new();
        for m in self.matcher.find_iter(text) {
            if cancelled(token) {
                return Err(Invalid::Cancelled);
            }
            if m.is_empty() {
                return Err(Invalid::Empty);
            }
            if ranges.len() >= 262_144 {
                return Err(Invalid::Limit);
            }
            ranges.push(m.range())
        }
        Ok(ranges)
    }
    pub fn replace(
        &self,
        text: &str,
        replacement: &str,
        selection: Option<Range<usize>>,
        token: &Cancel,
    ) -> Result<Option<Edit>, Invalid> {
        const MAX: usize = 2 * 1024 * 1024;
        if replacement.len() > 8192 {
            return Err(Invalid::Limit);
        }
        let mut count = 0;
        let mut output = String::new();
        let mut last = 0;
        let mut first = 0;
        let mut caret = 0;
        for cap in self.matcher.captures_iter(text) {
            if cancelled(token) {
                return Err(Invalid::Cancelled);
            }
            let m = cap.get(0).unwrap();
            if m.is_empty() {
                return Err(Invalid::Empty);
            }
            if let Some(r) = &selection
                && &m.range() != r
            {
                continue;
            }
            if count == 0 {
                first = m.start()
            } else {
                output.push_str(&text[last..m.start()]);
            }
            if self.options.regex {
                // Bound the expansion of repeated references even for huge captures.
                if replacement.matches('$').count().saturating_mul(m.len()) > MAX {
                    return Err(Invalid::Limit);
                }
                cap.expand(replacement, &mut output);
            } else {
                output.push_str(replacement);
            }
            if output.len() > MAX {
                return Err(Invalid::Limit);
            }
            count += 1;
            if count == 1 {
                caret = first + output.len();
            }
            last = m.end();
            if selection.is_some() {
                break;
            }
        }
        Ok((count != 0).then_some(Edit {
            range: first..last,
            text: output,
            caret,
            count,
        }))
    }
}
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
    pub caret: usize,
    pub count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_word_case_and_substitutions_use_one_matcher() {
        let token = Cancel::default();
        let input = "Rust rusting RUST 中文 笔记";
        let mut opts = Options {
            word: true,
            ..Default::default()
        };
        let q = Query::new("rust", opts).unwrap();
        assert_eq!(q.hits(input, &token).unwrap(), [0..4, 13..17]);
        let edit = q.replace(input, "$1", None, &token).unwrap().unwrap();
        assert_eq!(edit.text, "$1 rusting $1");
        opts.case = true;
        assert!(
            Query::new("rust", opts)
                .unwrap()
                .hits(input, &token)
                .unwrap()
                .is_empty()
        );
        opts.regex = true;
        let q = Query::new(r"(中文)\s+(笔记)", opts).unwrap();
        assert!(
            q.replace(input, "$2$1", Some(0..4), &token)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            q.replace(input, "$2$1", None, &token)
                .unwrap()
                .unwrap()
                .text,
            "笔记中文"
        );
        assert_eq!(Query::new("[", opts).unwrap_err(), Invalid::Syntax);
        assert_eq!(Query::new("a*", opts).unwrap_err(), Invalid::Empty);
    }
}
