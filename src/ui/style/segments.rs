//! A single moving selection under transparent options, measured after layout
//! so icon-only, translated and unequal-width choices share the same track.
use super::*;
use crate::domain::tones::{contrast, on_color};
use std::{cell::Cell, rc::Rc, time::Instant};

const PADDING: f32 = 4.;
pub(crate) const SEGMENT_INSET: f32 = PADDING + 1.; // includes the border
pub(crate) const SEGMENT_GAP: f32 = 2.;
const RADIUS: f32 = 6.;

const HOVER: u32 = 10;
const PRESS: u32 = 17;

#[derive(Clone, Copy)]
pub(crate) struct Feedback {
    pub(crate) text: u32,
    tint: u32,
}

impl Feedback {
    pub(super) fn new(accent: u32, text: u32, paper: u32) -> Self {
        let tint = blend(accent, text, 35);
        if contrast(tint, blend(paper, tint, PRESS)) >= 4.5 {
            return Self { text: tint, tint };
        }
        // The custom accent can match the paper. On mid-tone surfaces,
        // tint away from the foreground if tinting toward it loses contrast.
        let text = on_color(paper);
        let mut tint = blend(accent, text, 65);
        if contrast(text, blend(paper, tint, PRESS)) < 4.5 {
            tint = if text == 0xffffff { 0 } else { 0xffffff };
        }
        Self { text, tint }
    }

    fn apply(self, style: StyleRefinement, strength: u32) -> StyleRefinement {
        style
            .text_color(rgb(self.text))
            .bg(rgb(self.tint).alpha(strength as f32 / 100.))
    }
}

type Selection = (usize, Bounds<Pixels>);

#[derive(Default)]
struct Slide {
    last: Option<usize>,
    from: Bounds<Pixels>,
    shown: Bounds<Pixels>,
    start: Option<Instant>,
}

impl Slide {
    fn position(
        &mut self,
        (index, target): Selection,
        now: Instant,
        animate: bool,
    ) -> Bounds<Pixels> {
        if !animate {
            self.start = None;
        } else if self.last.is_some_and(|last| last != index) {
            self.from = self.shown;
            self.start = Some(now);
        }
        self.last = Some(index);
        self.shown = target;
        if let Some(start) = self.start {
            let p = now.saturating_duration_since(start).as_secs_f32() / 0.16;
            if p < 1. {
                let t = (1. - p).powi(3);
                self.shown.origin.x += (self.from.left() - target.left()) * t;
                self.shown.size.width += (self.from.size.width - target.size.width) * t;
            } else {
                self.start = None;
            }
        }
        self.shown
    }
}

pub(crate) struct Segments {
    track: Stateful<Div>,
    target: Rc<Cell<Option<Selection>>>,
    feedback: Feedback,
    count: usize,
}

pub(crate) fn segments(id: impl Into<ElementId>, i: Ink) -> Segments {
    let target = Rc::new(Cell::new(None::<Selection>));
    let selected = target.clone();
    let track = row()
        .id(id)
        .role(Role::RadioGroup)
        .relative()
        .flex_shrink_0()
        .gap(px(SEGMENT_GAP))
        .rounded(px(RADIUS + SEGMENT_INSET))
        .p(px(PADDING))
        .border_1()
        .border_color(rgba((i.sub << 8) | 0x3d))
        .child(
            canvas(
                |_, w, cx| w.use_keyed_state("segment-position", cx, |_, _| Slide::default()),
                move |bounds, state, w, cx| {
                    let Some((index, mut rect)) = selected.get() else {
                        return;
                    };
                    // Work in local coordinates, so scrolling never moves the thumb.
                    rect.origin -= bounds.origin;
                    let animate = !cfg!(test) && w.is_visible() && !cx.reduce_motion();
                    let (mut shown, running) = state.update(cx, |slide, _| {
                        let shown = slide.position((index, rect), Instant::now(), animate);
                        (shown, slide.start.is_some())
                    });
                    shown.origin += bounds.origin;
                    w.paint_quad(fill(shown, rgb(i.accent)).corner_radii(px(RADIUS)));
                    if running {
                        w.request_animation_frame();
                    }
                },
            )
            .absolute()
            .inset_0(),
        );
    Segments {
        track,
        target,
        feedback: segment_feedback(i),
        count: 0,
    }
}

impl Segments {
    pub(crate) fn item(mut self, active: bool, mut option: Stateful<Div>) -> Self {
        let index = self.count;
        self.count += 1;
        option = option.rounded(px(RADIUS));
        // Explicitly disabled options keep the default cursor and no feedback.
        if option.style().mouse_cursor != Some(CursorStyle::Arrow) {
            option = option.cursor_pointer();
            if !active {
                let feedback = self.feedback;
                option = option
                    .hover(move |s| feedback.apply(s, HOVER))
                    .active(move |s| feedback.apply(s, PRESS));
            }
        }
        if active {
            let target = self.target.clone();
            option = option.relative().child(
                canvas(
                    move |bounds, _, _| target.set(Some((index, bounds))),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        }
        self.track = self
            .track
            .child(option.role(Role::RadioButton).aria_toggled(active.into()));
        self
    }
    pub(crate) fn aria_label(mut self, name: &'static str) -> Self {
        self.track = self.track.aria_label(name);
        self
    }

    pub(crate) fn into_control(self, enabled: bool) -> Stateful<Div> {
        if enabled {
            return self.track;
        }
        // Shield both the buttons and their grouped icons while an action
        // is pending, without intercepting scrolling on the surrounding page.
        self.track.child(
            div()
                .absolute()
                .inset_0()
                .cursor_default()
                .block_mouse_except_scroll(),
        )
    }
}

impl Styled for Segments {
    fn style(&mut self) -> &mut StyleRefinement {
        self.track.style()
    }
}
impl IntoElement for Segments {
    type Element = Stateful<Div>;
    fn into_element(self) -> Self::Element {
        self.into_control(true)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Bounds, Feedback, HOVER, Instant, PRESS, SEGMENT_GAP, SEGMENT_INSET, Slide, blend,
        contrast, point, px, size,
    };

    #[test]
    fn feedback_stays_visible_on_light_dark_and_custom_paper() {
        for (paper, text) in [
            (0xffffff, 0x192236),
            (0x171921, 0xe8eaf1),
            (0x50465e, 0xfce6f9),
            (0xbfa77e, 0x685233),
            (0x717276, 0xffffff),
        ] {
            for accent in [0x5264dc, 0x80aaff, 0xffee00, 0, 0xffffff, paper] {
                let feedback = Feedback::new(accent, text, paper);
                let hover = blend(paper, feedback.tint, HOVER);
                let pressed = blend(paper, feedback.tint, PRESS);
                assert_ne!(paper, hover);
                assert_ne!(hover, pressed);
                assert!(contrast(feedback.text, hover) >= 4.5);
                assert!(contrast(feedback.text, pressed) >= 4.5);
            }
        }
    }

    #[test]
    fn indicator_slides_resizes_reverses_and_obeys_motion_setting() {
        let mut slide = Slide::default();
        let time = Instant::now();
        let later = |ms| time + std::time::Duration::from_millis(ms);
        let inset = px(SEGMENT_INSET);
        let a = (0, Bounds::new(point(inset, inset), size(px(52.), px(30.))));
        let b = (
            1,
            Bounds::new(
                point(a.1.right() + px(SEGMENT_GAP), inset),
                size(px(92.), px(30.)),
            ),
        );
        assert_eq!(slide.position(a, time, true), a.1);
        assert_eq!(slide.position(b, time, true), a.1);
        let mid = slide.position(b, later(45), true);
        assert!(mid.left() > a.1.left() && mid.left() < b.1.left());
        assert!(mid.size.width > a.1.size.width && mid.size.width < b.1.size.width);
        assert_eq!(slide.position(a, later(45), true), mid);
        assert_eq!(slide.position(a, later(210), true), a.1);
        assert_eq!(slide.position(b, later(212), false), b.1);
        assert!(slide.start.is_none());
    }
}
