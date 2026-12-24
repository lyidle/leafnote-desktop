//! Geometry for text, picking, cursor, selection and native IME candidate UI.
//! All of these share the exact same shaped glyph advances.
use super::{plan::Plan, *};
use crate::markdown::inline::{Piece, Token};
use std::cell::RefCell;

pub type Map = Rc<RefCell<std::collections::BTreeMap<usize, Painted>>>;
pub struct Painted {
    pub bounds: Bounds<Pixels>,
    pub layout: Rc<Layout>,
    blocks: Vec<Block>,
}

#[cfg(test)]
impl Editor {
    pub(in crate::ui) fn visible_tasks(&self) -> Vec<(usize, Bounds<Pixels>)> {
        let viewport = self.list.viewport_bounds();
        self.map
            .borrow()
            .values()
            .filter_map(|item| {
                let (mut area, at) = item.layout.task?;
                area.origin += item.bounds.origin;
                viewport.contains(&area.center()).then_some((at, area))
            })
            .collect()
    }
    pub(in crate::ui) fn painted_colors(&self, index: usize) -> Option<(u32, u32)> {
        let block = *self.map.borrow().get(&index)?.blocks.last()?;
        Some((block.color, block.edge?))
    }
}

#[derive(Clone, Copy)]
struct Block {
    bounds: Bounds<Pixels>,
    color: u32,
    edge: Option<u32>,
    join: bool,
}

impl Block {
    fn layers(plan: &Plan, bounds: Bounds<Pixels>, pictures: Pixels) -> Vec<Self> {
        let make = |[top, right, bottom, left]: [f32; 4], color, edge, join| {
            let mut b = bounds;
            let width = f32::from(b.size.width);
            let inset = px(plan::horizontal(left, width));
            b.origin.x += inset;
            b.size.width -= inset + px(plan::horizontal(right, width));
            b.origin.y += px(top);
            b.size.height += pictures - px(top + bottom);
            Self {
                bounds: b,
                color,
                edge,
                join,
            }
        };
        if let Some(color) = plan.block_bg {
            let [_, r, _, l] = plan.page;
            return vec![make(
                [plan.block_top, r, plan.outer_bottom, l],
                color,
                None,
                plan.join_previous,
            )];
        }
        let mut layers: Vec<Self> = Vec::new();
        for band in &plan.bands {
            let layer = make(band.insets, band.paint.bg, Some(band.paint.fg), band.join);
            // Once adjacent stripes share a physical column, draw the
            // innermost one. All levels remain present in the document.
            if let Some(last) = layers.last_mut()
                && (layer.bounds.left() - last.bounds.left()) < px(0.75)
            {
                *last = layer;
            } else {
                layers.push(layer);
            }
        }
        layers
    }
    fn shadow(self, nested: bool, w: &mut Window) {
        if let Some(color) = self.edge {
            // Tint the complete outline once, including nested callouts.
            // Derive it from the stripe so custom and dark styles stay in sync.
            let halo = BoxShadow::new(px(0.), px(1.), rgba((color << 8) | 0x30).into())
                // Keep a nested halo inside its parent's padding so it
                // cannot recolour the parent's stripe at fractional DPI.
                .blur_radius(px(if nested { 2.0 } else { 5.0 }))
                .spread_radius(px(0.5));
            w.paint_drop_shadows(self.bounds, Default::default(), &[halo]);
        }
    }
    fn paint(self, w: &mut Window) {
        let mut b = self.bounds;
        w.paint_quad(fill(b, rgb(self.color)));
        if let Some(color) = self.edge {
            b.size.width = px(3.).min(b.size.width);
            w.paint_quad(fill(b, rgb(color)));
        }
    }
}

/// The list prepaints its visible items before painting any of them. Draw
/// one continuous fill and stripe per block, so row boundaries do not
/// introduce anti-aliased seams at fractional DPI or while scrolling.
pub(super) fn paint_blocks(map: &Map, w: &mut Window) {
    let items = map.borrow();
    let depth = items.values().map(|p| p.blocks.len()).max().unwrap_or(0);
    // Paint shallower layers first so nested quotes never split the outer
    // stripe. Only rows already laid out for this frame are visited.
    let mut blocks = Vec::new();
    for layer in 0..depth {
        blocks.clear();
        let mut current: Option<Block> = None;
        for item in items.values() {
            let next = item.blocks.get(layer).copied();
            if let (Some(open), Some(row)) = (&mut current, next)
                && row.join
                && open.color == row.color
                && open.edge == row.edge
                && open.bounds.left() == row.bounds.left()
                && open.bounds.right() == row.bounds.right()
            {
                open.bounds.size.height = row.bounds.bottom() - open.bounds.top();
                continue;
            }
            if let Some(block) = current {
                blocks.push(block);
            }
            current = next;
        }
        blocks.extend(current);
        // Siblings share one elevation. Never paint one shadow over another fill.
        for block in &blocks {
            block.shadow(layer != 0, w)
        }
        for block in &blocks {
            block.paint(w)
        }
    }
}
struct Fragment {
    line: ShapedLine,
    start: usize,
    end: usize,
    offset: Point<Pixels>,
    height: Pixels,
    direct: bool,
    link: Option<String>,
}
impl Fragment {
    fn x(&self, i: usize) -> Pixels {
        self.offset.x
            + if i <= self.start {
                px(0.)
            } else if i >= self.end || !self.direct {
                self.line.width()
            } else {
                self.line.x_for_index(i - self.start)
            }
    }
    fn index(&self, x: Pixels) -> usize {
        if self.direct {
            let index = self.line.closest_index_for_x(x - self.offset.x);
            self.start + self.line.text.floor_char_boundary(index)
        } else if x > self.offset.x + self.line.width() / 2. {
            self.end
        } else {
            self.start
        }
    }
}
struct BoxPaint {
    rect: Bounds<Pixels>,
    color: u32,
    radius: f32,
}
pub struct Layout {
    pub source: Range<usize>,
    rows: Vec<Fragment>,
    background: Vec<BoxPaint>,
    start_pos: Point<Pixels>,
    pub height: Pixels,
    line: Pixels,
    pub task: Option<(Bounds<Pixels>, usize)>,
}
fn rect(x: f32, y: f32, wd: f32, h: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(wd.max(0.)), px(h.max(0.))))
}
fn flags(piece: &Piece, plan: &Plan, family: &'static str) -> TextRun {
    let f = &piece.face;
    let mut face = gpui_kit::font(family);
    if f.bold || plan.bold {
        face.weight = FontWeight::BOLD;
    }
    if f.italic {
        face.style = FontStyle::Italic;
    }
    let color = match f.token {
        Token::Plain if f.link.is_some() => plan.ink.highlight(),
        Token::Plain => plan.fg,
        Token::Marker => plan.ink.sub,
        Token::Inline => plan.inline_colors.fg,
        Token::Keyword => plan.code.keyword,
        Token::Number => plan.code.number,
        Token::String => plan.code.string,
        Token::Comment => plan.code.comment,
    };
    TextRun {
        len: piece.text.len(),
        font: face,
        color: rgb(color).into(),
        background_color: None,
        underline: f.link.as_ref().map(|_| UnderlineStyle {
            thickness: px(1.),
            ..Default::default()
        }),
        strikethrough: f.strike.then(|| StrikethroughStyle {
            thickness: px(1.),
            ..Default::default()
        }),
    }
}

impl Layout {
    fn new(p: &Plan, width: Pixels, w: &mut Window, family: &'static str) -> Self {
        let width = f32::from(width).max(1.);
        let [top, right, bottom, left] = p.insets;
        let mut left = plan::horizontal(left, width);
        if let Some(last) = p.bands.last() {
            left = left.max(plan::horizontal(last.insets[3], width) + 3.);
            if p.checkbox.is_some() {
                left = left.max(plan::horizontal(last.insets[3], width) + 7.);
            }
        }
        let right = plan::horizontal(right, width);
        let height = p.row_height;
        let x0 = left
            + if p.checkbox.is_some() {
                p.size + 9.
            } else {
                0.
            };
        let y0 = top + if p.table { 5. } else { 0. };
        let mut result = Self {
            source: p.source.clone(),
            rows: vec![],
            background: vec![],
            start_pos: point(px(x0), px(y0)),
            height: px(0.),
            line: px(height),
            task: None,
        };
        if p.hidden {
            result.height = px(1.);
            return result;
        }
        let cell_width = (width - right - x0).max(10.) / p.cells.len() as f32;
        let mut end = y0 + height;
        for (idx, cell) in p.cells.iter().enumerate() {
            let start = x0 + cell_width * idx as f32 + if p.table { 7. } else { 0. };
            let limit = x0 + cell_width * (idx + 1) as f32 - if p.table { 7. } else { 0. };
            let mut x = start;
            let mut y = y0;
            let mut row_start = result.rows.len();
            let (mut before, mut after) = (0., 0.);

            for piece in cell {
                if piece.text.is_empty() {
                    continue;
                }
                let inline = piece.face.token == Token::Inline;
                let [pad_t, pad_r, pad_b, pad_l] = if inline {
                    p.inline.sides.map(f32::from)
                } else {
                    [0.; 4]
                };
                let line = w.text_system().shape_line(
                    piece.text.clone().into(),
                    px(p.size),
                    &[flags(piece, p, family)],
                    None,
                );
                let direct = piece.text.len() == piece.range.len();
                let mut cursor = line.cursor();
                let mut cur = 0;
                loop {
                    let remaining = f32::from(line.width() - cursor.x_offset());
                    let extra = pad_l + pad_r;
                    if x > start
                        && (limit - x < extra + p.size * 0.7
                            || (inline
                                && remaining + extra > limit - x
                                && remaining + extra < limit - start))
                    {
                        y += height + before + after;
                        x = start;
                        row_start = result.rows.len();
                        before = 0.;
                        after = 0.;
                    }
                    let room = (limit - x - extra).max(1.);
                    let mut until = piece.text.len();
                    if remaining > room + 0.1 {
                        let cut = line
                            .index_for_x(cursor.x_offset() + px(room))
                            .unwrap_or(until);
                        until = piece.text.floor_char_boundary(cut);
                        if until <= cur {
                            until = crate::markdown::buffer::next(&piece.text, cur);
                        }
                        // Keep short Latin words together when wrapping CJK/Latin text.
                        if until < piece.text.len()
                            && piece.text.as_bytes()[until].is_ascii_alphanumeric()
                        {
                            let word = piece.text[cur..until]
                                .bytes()
                                .rev()
                                .take_while(u8::is_ascii_alphanumeric)
                                .count();
                            if word > 0 && word < until - cur && word <= 20 {
                                until -= word;
                            }
                        }
                    }
                    let shaped = cursor.take_until(until);
                    let width = f32::from(shaped.width());
                    // All pieces in a visual line share one baseline, even when
                    // the first padded code span follows ordinary text.
                    if pad_t > before {
                        for f in &mut result.rows[row_start..] {
                            f.offset.y += px(pad_t - before);
                        }
                        before = pad_t;
                    }
                    after = f32::max(after, pad_b);
                    let inner_y = y + before;
                    let x_text = x + pad_l;
                    let (a, b) = if direct {
                        (piece.range.start + cur, piece.range.start + until)
                    } else {
                        (piece.range.start, piece.range.end)
                    };
                    let fragment = Fragment {
                        line: shaped,
                        offset: point(px(x_text), px(inner_y)),
                        start: a,
                        end: b,
                        height: px(height),
                        direct,
                        link: piece.face.link.clone(),
                    };
                    if piece.face.mark && !inline {
                        result.background.push(BoxPaint {
                            rect: rect(x, inner_y + 2., width, height - 4.),
                            color: p.mark,
                            radius: 2.,
                        });
                    }
                    if inline {
                        result.background.push(BoxPaint {
                            rect: rect(x, y, width + extra, height + pad_t + pad_b),
                            color: p.inline_colors.bg,
                            radius: 4.,
                        });
                    }
                    result.rows.push(fragment);
                    x += width + extra;
                    cur = until;
                    end = end.max(y + height + before + after);
                    if cur >= piece.text.len() {
                        break;
                    }
                    y += height + before + after;
                    x = start;
                    row_start = result.rows.len();
                    before = 0.;
                    after = 0.;
                }
            }
        }
        if p.table {
            end += 5.;
        }
        result.height = px((end + bottom).ceil());
        let [_, pr, _, pl] = p.page;
        let pl = plan::horizontal(pl, width);
        let pr = plan::horizontal(pr, width);
        let block_width = width - pl - pr;
        if let Some(done) = p.checkbox {
            let n = (p.size - 2.).max(11.);
            let baseline = result.rows.first().map_or(top, |f| f32::from(f.offset.y));
            let r = rect(left, baseline + (height - n) / 2., n, n);
            let target = (n + 8.).min(height);
            result.task = Some((
                rect(left - 4., baseline + (height - target) / 2., n + 8., target),
                p.task_at,
            ));
            result.background.push(BoxPaint {
                rect: r,
                color: if done { p.ink.accent } else { p.ink.sub },
                radius: 4.,
            });
            if done {
                let glyph = w.text_system().shape_line(
                    "✓".into(),
                    px(n * 0.9),
                    &[TextRun {
                        len: "✓".len(),
                        color: rgb(p.ink.inverse()).into(),
                        font: gpui_kit::font(family),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }],
                    None,
                );
                let x = r.left() + (px(n) - glyph.width()) / 2.;
                result.rows.insert(
                    0,
                    Fragment {
                        line: glyph,
                        start: p.task_at,
                        end: p.task_at + 1,
                        offset: point(x, r.top()),
                        height: px(n),
                        direct: false,
                        link: None,
                    },
                );
            } else {
                result.background.push(BoxPaint {
                    rect: rect(
                        left + 1.5,
                        baseline + (height - n) / 2. + 1.5,
                        n - 3.,
                        n - 3.,
                    ),
                    color: p.ink.paper,
                    radius: 3.,
                });
            }
        }
        if p.table {
            for k in 0..=p.cells.len() {
                result.background.push(BoxPaint {
                    rect: rect(x0 + cell_width * k as f32, top, 1., end - top),
                    color: p.ink.border,
                    radius: 0.,
                });
            }
            result.background.push(BoxPaint {
                rect: rect(pl, end - 1., block_width, 1.),
                color: p.ink.border,
                radius: 0.,
            });
        }
        if p.rule {
            result.background.push(BoxPaint {
                rect: rect(pl, top + height / 2., block_width, 1.),
                color: p.ink.border,
                radius: 0.,
            });
        }
        result
    }

    pub fn cursor(&self, at: usize) -> (Point<Pixels>, Pixels) {
        if let Some(f) = self.rows.iter().rev().find(|f| f.start <= at) {
            (point(f.x(at), f.offset.y), f.height)
        } else if let Some(f) = self.rows.first() {
            (f.offset, f.height)
        } else {
            (self.start_pos, self.line)
        }
    }
    pub fn hit(&self, pos: Point<Pixels>) -> usize {
        self.fragments_near(pos)
            .map_or(self.source.end, |f| f.index(pos.x))
    }
    pub fn link(&self, pos: Point<Pixels>) -> Option<String> {
        let f = self.fragments_near(pos)?;
        (pos.x >= f.offset.x && pos.x <= f.offset.x + f.line.width())
            .then(|| f.link.clone())
            .flatten()
    }
    fn fragments_near(&self, pos: Point<Pixels>) -> Option<&Fragment> {
        self.rows.iter().min_by(|a, b| {
            let dist = |f: &Fragment| {
                let dy = (f.offset.y - pos.y)
                    .max(pos.y - f.offset.y - f.height)
                    .max(px(0.));
                let dx = (f.offset.x - pos.x)
                    .max(pos.x - f.offset.x - f.line.width())
                    .max(px(0.));
                f32::from(dy) * 5000. + f32::from(dx)
            };
            dist(a).total_cmp(&dist(b))
        })
    }
    fn paint(&self, origin: Point<Pixels>, el: &LineElement, w: &mut Window, cx: &mut App) {
        for bg in &self.background {
            let mut b = bg.rect;
            b.origin += origin;
            w.paint_quad(fill(b, rgb(bg.color)).corner_radii(px(bg.radius)));
        }
        if let Some(r) = &el.selection
            && r.start <= self.source.end
            && r.end > self.source.end
        {
            // Show a selected line break even on an empty code line.
            let (pos, h) = self.cursor(self.source.end);
            let mark = Bounds::new(origin + pos, size(px(4.), h));
            w.paint_quad(fill(mark, rgba((el.plan.ink.accent << 8) | 0x55)));
        }
        for f in &self.rows {
            let first = el.hits.partition_point(|r| r.end <= f.start);
            for r in el.hits[first..].iter().take_while(|r| r.start < f.end) {
                let x = f.x(r.start);
                let width = (f.x(r.end) - x).max(px(1.));
                let rect = Bounds::new(origin + point(x, f.offset.y), size(width, f.height));
                let current = el.selection.as_ref() == Some(r);
                w.paint_quad(
                    fill(
                        rect,
                        rgba((el.plan.ink.accent << 8) | if current { 0x6a } else { 0x33 }),
                    )
                    .corner_radii(px(2.)),
                );
            }
            if let Some(r) = &el.selection
                && r.start < f.end
                && r.end > f.start
            {
                let x = f.x(r.start);
                let wd = f.x(r.end) - x;
                let bounds = Bounds::new(origin + point(x, f.offset.y), size(wd, f.height));
                w.paint_quad(fill(bounds, rgba((el.plan.ink.accent << 8) | 0x55)));
            }
            let _ = f
                .line
                .paint(origin + f.offset, f.height, TextAlign::Left, None, w, cx);
            if let Some(r) = &el.marked
                && r.start < f.end
                && r.end > f.start
            {
                let x = f.x(r.start);
                let wd = f.x(r.end) - x;
                w.paint_quad(fill(
                    Bounds::new(
                        origin + point(x, f.offset.y + f.height - px(2.)),
                        size(wd, px(1.)),
                    ),
                    rgb(el.plan.ink.accent),
                ));
            }
        }
        if let Some(cursor) = el.caret {
            let (pos, h) = self.cursor(cursor.at);
            cursor.paint(
                Bounds::new(
                    origin + pos + point(px(0.), px(2.)),
                    size(px(1.6), (h - px(4.)).max(px(4.))),
                ),
                el.plan.ink.highlight(),
                w,
                cx,
            );
        }
    }
}

pub struct LineElement {
    pub plan: Rc<Plan>,
    pub index: usize,
    pub pictures: Pixels,
    pub task_enabled: bool,
    pub map: Map,
    pub caret: Option<caret::Cursor>,
    pub selection: Option<Range<usize>>,
    pub hits: Rc<[Range<usize>]>,
    pub marked: Option<Range<usize>>,
}
impl Element for LineElement {
    type RequestLayoutState = Rc<RefCell<Option<(Pixels, Rc<Layout>)>>>;
    type PrepaintState = (Rc<Layout>, Option<Hitbox>);
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        w: &mut Window,
        _: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let state = Self::RequestLayoutState::default();
        let output = state.clone();
        let plan = self.plan.clone();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let id = w.request_measured_layout(style, move |known, available, w, cx| {
            let width = known.width.unwrap_or_else(|| match available.width {
                AvailableSpace::Definite(n) => n,
                _ => w.viewport_size().width,
            });
            let mut cache = output.borrow_mut();
            if let Some((old, l)) = &*cache
                && *old == width
            {
                return size(width, l.height);
            }
            let layout = Rc::new(Layout::new(&plan, width, w, crate::ui::font::family(cx)));
            let measured = size(width, layout.height);
            *cache = Some((width, layout));
            measured
        });
        (id, state)
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        s: &mut Self::RequestLayoutState,
        w: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let layout = if let Some((old, l)) = s.borrow().as_ref()
            && (*old - bounds.size.width).abs() < px(1.)
        {
            l.clone()
        } else {
            Rc::new(Layout::new(
                &self.plan,
                bounds.size.width,
                w,
                crate::ui::font::family(cx),
            ))
        };
        self.map.borrow_mut().insert(
            self.index,
            Painted {
                bounds,
                layout: layout.clone(),
                blocks: Block::layers(&self.plan, bounds, self.pictures),
            },
        );
        let task = if self.task_enabled {
            layout.task.map(|(mut rect, _)| {
                rect.origin += bounds.origin;
                w.insert_hitbox(rect, HitboxBehavior::Normal)
            })
        } else {
            None
        };
        (layout, task)
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        layout: &mut Self::PrepaintState,
        w: &mut Window,
        cx: &mut App,
    ) {
        if let Some(hit) = &layout.1 {
            w.set_cursor_style(CursorStyle::PointingHand, hit);
        }
        layout.0.paint(bounds.origin, self, w, cx);
    }
}
