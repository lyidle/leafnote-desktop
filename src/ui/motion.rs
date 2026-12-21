use gpui_kit::{App, Window};
use std::time::Instant;

/// Interruptions resume at the current interpolated value, including when
/// the direction changes twice between two renders.
#[derive(Default)]
pub(crate) struct Motion {
    from: f32,
    target: bool,
    start: Option<Instant>,
}
impl Motion {
    pub(crate) fn running(&self) -> bool {
        self.start.is_some()
    }
    pub(crate) fn target(&self) -> bool {
        self.target
    }
    fn sample(&self, now: Instant) -> f32 {
        let to = if self.target { 1. } else { 0. };
        let Some(start) = self.start else {
            return to;
        };
        let duration = if self.target { 0.18 } else { 0.13 };
        let p = (now.saturating_duration_since(start).as_secs_f32() / duration).min(1.);
        to + (self.from - to) * (1. - p).powi(3)
    }
    pub(crate) fn set(&mut self, on: bool) {
        if on == self.target {
            return;
        }
        let now = Instant::now();
        self.from = self.sample(now);
        self.start = Some(now);
        self.target = on;
    }
    pub(crate) fn frame(&mut self, w: &mut Window, cx: &App) -> f32 {
        let value = self.sample(Instant::now());
        if cfg!(test)
            || !w.is_visible()
            || cx.reduce_motion()
            || value <= 0.0001 && !self.target
            || value >= 0.9999 && self.target
        {
            self.start = None;
            return if self.target { 1. } else { 0. };
        }
        if self.running() {
            w.request_animation_frame();
        }
        value
    }
}
