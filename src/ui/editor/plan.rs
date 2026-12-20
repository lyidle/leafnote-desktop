//! Convert just one visible logical row to decorated fragments. The plan owns
//! no source text outside that row, and does not depend on a window.
use super::*;
use crate::domain::appearance::{Code, Padding, Paint, Typography, blend};
use crate::markdown::inline::{self, Piece, Token};

pub struct Theme<'a> {
    pub ink: Ink,
    pub profile: &'a Profile,
    pub dark: bool,
}
#[derive(Clone, Copy)]
pub(super) struct Band {
    pub insets: [f32; 4],
    pub paint: Paint,
    pub join: bool,
}
pub struct Plan {
    pub source: Range<usize>,
    pub cells: Vec<Vec<Piece>>,
    pub size: f32,
    pub row_height: f32,
    pub insets: [f32; 4],
    pub page: [f32; 4],
    pub block_top: f32,
    pub outer_bottom: f32,
    pub inline: Padding,
    pub ink: Ink,
    pub fg: u32,
    pub code: Code,
    pub inline_colors: Paint,
    pub block_bg: Option<u32>,
    pub(super) bands: Vec<Band>,
    pub mark: u32,
    pub join_previous: bool,
    pub bold: bool,
    pub rule: bool,
    pub hidden: bool,
    pub table: bool,
    pub checkbox: Option<bool>,
    pub task_at: usize,
}
fn inset(t: &Typography, first: bool, last: bool, wrap: bool) -> [f32; 4] {
    let [top, right, bottom, left] = t.page.sides.map(f32::from);
    [
        if first {
            top
        } else if wrap {
            0.
        } else {
            t.gap as f32
        },
        right,
        if last { bottom } else { 0. },
        left,
    ]
}

impl Plan {
    pub fn new(
        buffer: &Buffer,
        index: usize,
        view: View,
        caret: Option<usize>,
        theme: &Theme<'_>,
    ) -> Self {
        let s = &buffer.text;
        let r = &buffer.outline.rows[index];
        let active =
            caret.is_some_and(|i| r.range.contains(&i) || r.range.end == i) && view == View::Live;
        let i = theme.ink;
        let t = &theme.profile.typography;
        let syntax = &theme.profile.syntax[theme.dark as usize];
        let base = t.size as f32;
        let margin = inset(
            t,
            index == 0,
            index + 1 == buffer.outline.rows.len(),
            r.continuation,
        );
        let mut p = Self {
            source: r.range.clone(),
            cells: vec![vec![]],
            size: base,
            row_height: t.line_height(),
            insets: margin,
            block_top: margin[0],
            outer_bottom: margin[2],
            page: t.page.sides.map(f32::from),
            inline: t.inline,
            ink: i,
            fg: i.text,
            code: syntax.code(i),
            inline_colors: syntax.inline(i),
            block_bg: None,
            bands: Vec::new(),
            mark: blend(i.paper, 0xfdbd38, if theme.dark { 31 } else { 43 }),
            join_previous: false,
            bold: false,
            rule: false,
            hidden: false,
            table: false,
            checkbox: None,
            task_at: r.content,
        };
        if view != View::Edit && !r.layers().is_empty() {
            p.quotation(buffer, index, theme);
        }
        let parts = &mut p.cells[0];
        let mut at = r.content;
        let raw = r.raw(s);
        if view == View::Edit {
            if r.content > r.range.start {
                parts.push(Piece::literal(s, r.range.start..r.content, Token::Marker));
            }
            if let Kind::Code(language) = &r.kind {
                p.block_bg = Some(p.code.area.bg);
                p.fg = p.code.area.fg;
                parts.extend(inline::highlight(s, r.range.clone(), language));
            } else if matches!(
                r.kind,
                Kind::OpenFence | Kind::CloseFence | Kind::Rule | Kind::Separator
            ) {
                parts.push(Piece::literal(s, r.range.clone(), Token::Marker));
            } else {
                p.bold = matches!(r.kind, Kind::Heading(_));
                parts.extend(inline::runs(s, at..r.range.end, view, caret));
            }
            return p;
        }
        match &r.kind {
            Kind::Text => {}
            Kind::Heading(n) => {
                p.bold = true;
                p.size = (base * [1.85, 1.55, 1.34, 1.18, 1.10, 1.][*n as usize - 1]).round();
                p.row_height = p.size + t.leading as f32 + 3.;
                if index > 0 {
                    p.insets[0] += 6.;
                }
                if active && caret.is_some_and(|c| c < at) {
                    parts.push(Piece::literal(s, r.range.start..at, Token::Marker));
                }
            }
            Kind::List | Kind::Task(_) => {
                let prefix = r.list_prefix(s);
                let ind = crate::markdown::quotes::columns(prefix);
                p.insets[3] += ind as f32 * base * 0.45;
                if let Kind::Task(done) = r.kind {
                    // Keep the target in place even when a file opens with
                    // the caret on the first character of the first task.
                    if let Some(pos) = r.task_at(s) {
                        p.checkbox = Some(done);
                        p.task_at = pos;
                    } else {
                        p.insets[3] += base + 9.;
                    }
                    if done {
                        p.fg = i.sub;
                    }
                } else if active && caret.is_some_and(|c| c < at) {
                    parts.push(Piece::literal(s, r.range.start..at, Token::Marker));
                } else {
                    let marker = if prefix
                        .trim_start()
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_digit)
                    {
                        prefix.trim_start()
                    } else {
                        "•  "
                    };
                    parts.push(Piece::label(marker, r.range.start..at, Token::Marker));
                }
            }
            Kind::Rule | Kind::Separator => {
                if active {
                    parts.push(Piece::literal(s, r.range.clone(), Token::Marker));
                } else {
                    p.rule = matches!(r.kind, Kind::Rule);
                    p.hidden = !p.rule;
                }
                return p;
            }
            Kind::Quote => {
                if active && caret.is_some_and(|c| c < at) {
                    parts.push(Piece::literal(s, r.range.start..at, Token::Marker));
                }
            }
            Kind::Callout => {
                let key = r
                    .layers()
                    .last()
                    .and_then(|l| l.key.as_deref())
                    .unwrap_or("");
                let name = theme
                    .profile
                    .callouts
                    .iter()
                    .find(|c| c.key.eq_ignore_ascii_case(key))
                    .map_or(if key.is_empty() { tr("类型") } else { key }, |c| {
                        c.display_label()
                    });
                if view == View::Live
                    && let Some(range) = r.callout_key(s)
                {
                    let marker = range.start - 2;
                    if active && caret.is_some_and(|c| c < marker) {
                        parts.push(Piece::literal(s, r.range.start..marker, Token::Marker));
                    }
                    parts.push(Piece::literal(s, marker..at, Token::Plain));
                    if r.body(s).is_empty() {
                        parts.push(Piece::label(format!(" {name}"), at..at, Token::Plain));
                    }
                } else {
                    let caption = if r.body(s).is_empty() {
                        format!("◆ {name}")
                    } else {
                        "◆ ".into()
                    };
                    parts.push(Piece::label(caption, r.range.start..at, Token::Plain));
                }
            }
            Kind::Code(language) => {
                p.join_previous = true;
                p.block_bg = Some(p.code.area.bg);
                p.fg = p.code.area.fg;
                p.insets[3] += 14.;
                p.insets[1] += 14.;
                if index > 0 {
                    p.insets[0] = 0.;
                    p.block_top = 0.;
                }
                parts.extend(inline::highlight(s, r.range.clone(), language));
                return p;
            }
            Kind::OpenFence | Kind::CloseFence => {
                p.block_bg = Some(p.code.area.bg);
                p.fg = p.code.comment;
                p.insets[3] += 14.;
                if matches!(r.kind, Kind::CloseFence) {
                    p.join_previous = true;
                    p.insets[0] = 0.;
                    p.block_top = 0.;
                }
                if active {
                    parts.push(Piece::literal(s, r.range.clone(), Token::Marker));
                } else if matches!(r.kind, Kind::OpenFence) {
                    let name = raw.trim_start().trim_start_matches(['`', '~']).trim();
                    if !name.is_empty() {
                        p.size = base.min(14.);
                        p.row_height = 23.;
                        parts.push(Piece::label(name, r.range.clone(), Token::Comment));
                    } else {
                        p.row_height = 10.;
                    }
                } else {
                    p.insets[0] = 0.;
                    p.row_height = 10.;
                }
                return p;
            }
            Kind::Table { columns, header } if !active => {
                p.table = true;
                p.bold = *header;
                p.block_bg = Some(if *header { i.tint() } else { i.paper });
                p.insets[0] = if *header { p.insets[0] } else { 0. };
                p.block_top = p.insets[0];
                p.cells = vec![vec![]; *columns];
                let mut start = r.range.start;
                let mut col = 0;
                for (idx, ch) in raw.char_indices().chain(std::iter::once((raw.len(), '|'))) {
                    if ch != '|' || idx > 0 && raw.as_bytes()[idx - 1] == b'\\' {
                        continue;
                    }
                    let end = r.range.start + idx;
                    if (idx != 0 || !raw.starts_with('|')) && col < *columns {
                        p.cells[col] = inline::runs(s, start..end, view, caret);
                        col += 1;
                    }
                    start = end + 1;
                }
                return p;
            }
            Kind::Table { .. } => {
                at = r.range.start;
            }
        }
        let mut spans = inline::runs(s, at..r.range.end, view, caret);
        if matches!(r.kind, Kind::Task(true)) {
            for piece in &mut spans {
                piece.face.strike = true;
            }
        }
        parts.extend(spans);
        p
    }
}

fn quote_padding(t: &Typography, alert: bool) -> [f32; 4] {
    if alert {
        let [top, r, b, l] = t.callout.sides.map(f32::from);
        [top, r, b, l + 3.]
    } else {
        [2., 0., 2., 15.]
    }
}
pub(super) fn image_insets(row: &crate::markdown::model::Row, t: &Typography) -> (f32, f32) {
    let mut left = t.page.sides[3] as f32;
    let mut right = t.page.sides[1] as f32;
    if let Some(first) = row.layers().first() {
        left += first.indent as f32 * t.size as f32 * 0.45;
    }
    for q in row.layers() {
        let [_, r, _, l] = quote_padding(t, q.key.is_some());
        left += l;
        right += r;
    }
    (left, right)
}
impl Plan {
    /// The outer layer spans its children. Only a layer's own opening and
    /// closing rows add vertical padding, even if it ends inside a child.
    fn quotation(&mut self, b: &Buffer, index: usize, theme: &Theme<'_>) {
        let row = &b.outline.rows[index];
        let after = b
            .outline
            .rows
            .get(index + 1)
            .map(|r| r.layers())
            .unwrap_or_default();
        let t = &theme.profile.typography;
        let i = theme.ink;
        let root = &row.layers()[0];
        if root.start != Some(index) {
            self.insets[0] = 0.;
        }
        self.insets[3] += root.indent as f32 * self.size * 0.45;
        for (depth, level) in row.layers().iter().enumerate() {
            let start = level.start == Some(index);
            let end = after
                .get(depth)
                .is_none_or(|next| next.start != level.start);
            // Several ancestors may open or end on this same row. Leave
            // space once at the transition rather than once per marker.
            let entering = start && (depth == 0 || row.layers()[depth - 1].start != Some(index));
            let leaving = end
                && (depth == 0
                    || after
                        .get(depth - 1)
                        .is_some_and(|next| next.start == row.layers()[depth - 1].start));
            let gap = if depth == 0 {
                0.
            } else {
                (t.gap as f32).min(6.)
            };
            if entering {
                self.insets[0] += gap;
            }
            if leaving {
                self.insets[2] += gap;
            }
            let paint = if let Some(key) = &level.key {
                theme
                    .profile
                    .callouts
                    .iter()
                    .find(|c| c.key.eq_ignore_ascii_case(key))
                    .map_or(
                        Paint {
                            fg: i.highlight(),
                            bg: i.tint(),
                        },
                        |c| c.colors[theme.dark as usize],
                    )
            } else {
                Paint {
                    fg: i.accent,
                    bg: blend(i.paper, i.accent, 5),
                }
            };
            self.bands.push(Band {
                insets: self.insets,
                paint,
                join: !start,
            });
            let [top, r, bottom, l] = quote_padding(t, level.key.is_some());
            if start && (level.key.is_some() || entering) {
                self.insets[0] += top;
            }
            if end && (level.key.is_some() || leaving) {
                self.insets[2] += bottom;
            }
            self.insets[1] += r;
            self.insets[3] += l;
            if level.key.is_none() {
                self.fg = i.sub;
            } else if level.start == Some(index) && row.kind == Kind::Callout {
                self.bold = true;
                self.fg = paint.fg;
            } else {
                self.fg = i.text;
            }
        }
    }
}

/// Give the first levels their exact configured padding. Past the available
/// space compress indentation progressively, keeping the containing stripes
/// aligned between consecutive rows and room to hit a deeply nested task.
pub(super) fn horizontal(value: f32, width: f32) -> f32 {
    let full = width * 0.22;
    if value <= full {
        return value;
    }
    let tail = width * 0.075;
    full + tail * (value - full) / (tail + value - full)
}

#[cfg(test)]
mod tests {
    use super::{Buffer, Code, Paint, Plan, Profile, Theme, View};

    #[test]
    fn seed_drives_body_and_syntax_in_each_view_without_changing_text() {
        let source = "正文 `abc`\n```rust\nlet n = 1;\n```\n> [!TIP] 提示";
        let buffer = Buffer::new(source.into(), None);
        let mut profile = Profile::default();
        profile.colors.select("莫奈·睡莲").unwrap();
        let custom = Paint {
            fg: 0xddddff,
            bg: 0x182537,
        };
        profile.syntax[1].inline = Some(custom);
        profile.syntax[1].code = Some(Code::preset(2, true));
        for dark in [false, true] {
            let ink = profile.colors.ink(dark);
            let theme = Theme {
                profile: &profile,
                dark,
                ink,
            };
            let code = if dark {
                Code::preset(2, true)
            } else {
                ink.code
            };
            let inline = if dark {
                custom
            } else {
                Paint {
                    fg: ink.highlight(),
                    bg: ink.tint(),
                }
            };
            for view in [View::Edit, View::Live, View::Preview] {
                let body = Plan::new(&buffer, 0, view, None, &theme);
                assert_eq!(body.fg, ink.text);
                assert_eq!(body.ink.paper, ink.paper);
                assert_eq!(body.inline_colors, inline);
                let fence = Plan::new(&buffer, 2, view, None, &theme);
                assert_eq!(fence.code, code);
                assert_eq!(fence.block_bg, Some(code.area.bg));
                assert_eq!(fence.fg, code.area.fg);
                if view != View::Edit {
                    let alert = Plan::new(&buffer, 4, view, None, &theme);
                    let tip = profile.callouts.iter().find(|c| c.key == "tip").unwrap();
                    assert_eq!(alert.bands[0].paint, tip.colors[dark as usize]);
                    assert_eq!(alert.fg, alert.bands[0].paint.fg);
                }
            }
        }
        assert_eq!(buffer.text, source);
    }
}
