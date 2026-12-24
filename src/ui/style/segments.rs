//! A single moving selection under transparent options, measured after layout
//! so icon-only, translated and unequal-width choices share the same track.
use super::*;
use std::{cell::Cell, rc::Rc, time::Instant};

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
        .gap(px(1.))
        .rounded(px(9.))
        .p(px(2.))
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
                    w.paint_quad(fill(shown, rgb(i.accent)).corner_radii(px(6.)));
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
        count: 0,
    }
}

impl Segments {
    pub(crate) fn item(mut self, active: bool, mut option: Stateful<Div>) -> Self {
        let index = self.count;
        self.count += 1;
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
}

impl Styled for Segments {
    fn style(&mut self) -> &mut StyleRefinement {
        self.track.style()
    }
}
impl IntoElement for Segments {
    type Element = Stateful<Div>;
    fn into_element(self) -> Self::Element {
        self.track
    }
}

#[cfg(test)]
mod tests {
    use super::{Bounds, Instant, Slide, point, px, size};
    #[test]
    fn indicator_slides_resizes_reverses_and_obeys_motion_setting() {
        let mut slide = Slide::default();
        let time = Instant::now();
        let later = |ms| time + std::time::Duration::from_millis(ms);
        let a = (
            0,
            Bounds::new(point(px(3.), px(3.)), size(px(52.), px(30.))),
        );
        let b = (
            1,
            Bounds::new(point(px(56.), px(3.)), size(px(92.), px(30.))),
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
