//! A sticky waits for the end of a move, then for an actual mouse exit.
//! A sleeping edge has no periodic task, editor tree or background mouse hook.
mod grip;
pub(super) use grip::edge_strip;

use super::*;
use crate::domain::settings::GripSize;
use crate::i18n::tr;
use platform::dock::{self, Anchor, Fold, Grip};
use std::rc::{Rc, Weak};

// Weak slots are released with their windows even on a forced native close.
#[derive(Default)]
struct Occupied(Vec<Weak<Grip>>);
impl Global for Occupied {}

fn free_grip(
    now: dock::Sample,
    anchor: Anchor,
    size: GripSize,
    current: Option<&Rc<Grip>>,
    cx: &mut App,
) -> Option<Rc<Grip>> {
    let occupied = &mut cx.default_global::<Occupied>().0;
    occupied.retain(|item| item.strong_count() != 0);
    let live = occupied
        .iter()
        .filter_map(Weak::upgrade)
        .filter(|slot| !current.is_some_and(|own| Rc::ptr_eq(own, slot)))
        .map(|slot| *slot);
    let grip = now.grip(anchor, size).free_slot(anchor.frame, live)?;
    let slot = Rc::new(grip);
    occupied.push(Rc::downgrade(&slot));
    Some(slot)
}

const SETTLE: Duration = Duration::from_millis(160);
const LEAVE: Duration = Duration::from_millis(520);
const TYPING: Duration = Duration::from_millis(1800);

struct Motion {
    start: Instant,
    from: f32,
    closing: bool,
}
impl Motion {
    fn progress(&self, elapsed: Duration) -> f32 {
        let (target, seconds) = if self.closing { (1., 0.18) } else { (0., 0.20) };
        let distance = target - self.from;
        let time = seconds * distance.abs().max(0.2);
        let t = (elapsed.as_secs_f32() / time).clamp(0., 1.);
        if t >= 1. {
            return target;
        }
        self.from + distance * (t * t * (3. - 2. * t))
    }
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn reversing_in_flight_picks_up_at_the_current_size() {
    let start = Instant::now();
    let close = Motion {
        start,
        from: 0.,
        closing: true,
    };
    let half = close.progress(Duration::from_millis(90));
    assert!((half - 0.5).abs() < 0.001);
    let open = Motion {
        start,
        from: half,
        closing: false,
    };
    assert_eq!(open.progress(Duration::ZERO), half);
    assert!(open.progress(Duration::from_millis(50)) < half);
    assert_eq!(open.progress(Duration::from_millis(110)), 0.);
    assert_eq!(close.progress(Duration::from_millis(180)), 1.);
}

#[derive(Default)]
pub(super) struct Dock {
    anchor: Option<Anchor>,
    folded: Option<(Fold, Rc<Grip>)>,
    size: GripSize,
    motion: Option<Motion>,
    progress: f32,
    scheduled: bool,
    waiting: Option<Task<()>>,
    hovered: bool,
    busy: bool,
    last_key: Option<Instant>,
}
impl Dock {
    pub fn hidden(&self) -> bool {
        self.folded.is_some()
    }
}

impl Room {
    pub(super) fn watch_dock(&mut self, w: &mut Window, cx: &mut Cx) {
        if cx.is_test() {
            return;
        }
        cx.observe_window_bounds(w, |s, w, cx| {
            if s.dock.hidden() {
                // A display rearrangement or a Windows move command may move
                // a clipped window without the pointer ever touching the grip.
                #[cfg(windows)]
                if let (Some(anchor), Some(now)) = (s.dock.anchor, dock::sample(w, cx))
                    && anchor.frame != now.frame
                {
                    s.finish_unfold(w, cx);
                }
            } else {
                s.queue_dock(SETTLE, false, w, cx);
            }
        })
        .detach();
        cx.observe_window_display(w, |s, w, cx| {
            s.finish_unfold(w, cx);
            s.queue_dock(SETTLE, false, w, cx);
        })
        .detach();
        cx.observe_window_activation(w, |s, w, cx| {
            if w.is_window_active() {
                s.unfold(w, cx);
            } else if s.dock.anchor.is_some() {
                s.queue_dock(LEAVE, true, w, cx);
            }
        })
        .detach();
        cx.observe_window_visibility(w, |s, _, w, cx| {
            if !w.is_visible() {
                if s.dock.motion.is_some() {
                    s.finish_unfold(w, cx);
                }
                s.dock.waiting = None;
                s.clear_reveal(w);
            } else if !s.dock.hidden() {
                s.queue_dock(SETTLE, false, w, cx);
            }
        })
        .detach();
    }

    pub(super) fn dock_preference(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.sticky {
            return;
        }
        let cfg = &self.book.read(cx).config;
        if !cfg.auto_hide {
            self.dock.waiting = None;
            self.unfold(w, cx);
            if !self.dock.hidden() {
                self.dock.anchor = None;
            }
            return;
        }
        let size = cfg.grip;
        if self.dock.size == size {
            return;
        }
        let (Some(anchor), Some((saved, slot))) = (self.dock.anchor, self.dock.folded.as_mut())
        else {
            return;
        };
        let Some(now) = dock::sample(w, cx) else {
            return;
        };
        let Some(next) = free_grip(now, anchor, size, Some(slot), cx) else {
            self.unfold(w, cx);
            return;
        };
        if self.dock.motion.is_none()
            && let Err(e) = dock::clip(w, saved, *next, true)
        {
            self.failure(e.to_string(), cx);
            return;
        }
        *slot = next;
        self.dock.size = size;
        cx.notify();
    }

    fn queue_dock(&mut self, wait: Duration, fold: bool, w: &mut Window, cx: &mut Cx) {
        if self.dock.hidden() || !self.book.read(cx).config.auto_hide || cx.is_test() {
            return;
        }
        // Dropping the previous task cancels its debounce.
        self.dock.waiting = Some(cx.spawn_in(w, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |s, w, cx| {
                s.dock.waiting = None;
                s.settle_dock(fold, w, cx);
            });
        }));
    }

    fn dock_busy(&self, cx: &App) -> bool {
        self.dialog.is_some()
            || self.pending_close.is_some()
            || self.activity.is_some()
            || self.gallery.is_some()
            || self.preferences.is_some()
            || self.sidebar.open
            || self.find_open
            || self
                .current()
                .is_some_and(|v| v.doc.read(cx).composing.is_some())
    }

    fn settle_dock(&mut self, fold: bool, w: &mut Window, cx: &mut Cx) {
        if self.dock.hidden() {
            return;
        }
        if !w.is_visible()
            || w.is_maximized()
            || w.is_fullscreen()
            || !self.book.read(cx).config.auto_hide
        {
            self.dock.anchor = None;
            return;
        }
        let Some(now) = dock::sample(w, cx) else {
            return;
        };
        if now.pressed {
            // A slow drag may pause while a button is down.
            self.queue_dock(SETTLE, false, w, cx);
            return;
        }
        let previous = self.dock.anchor;
        self.dock.anchor = now.anchor(previous.map(|a| a.edge));
        let Some(anchor) = self.dock.anchor else {
            return;
        };
        if anchor.frame != now.frame {
            if let Err(e) = dock::snap(w, now, anchor) {
                self.dock.anchor = None;
                self.failure(e.to_string(), cx);
                return;
            }
            self.queue_dock(LEAVE, true, w, cx);
            return;
        }
        self.dock.hovered = now.inside;
        self.dock.busy = self.dock_busy(cx);
        if now.inside || self.dock.busy {
            return;
        }
        if !fold || previous != Some(anchor) {
            self.queue_dock(LEAVE, true, w, cx);
            return;
        }
        if w.is_window_active()
            && let Some(last) = self.dock.last_key
            && let Some(remaining) = TYPING.checked_sub(last.elapsed())
        {
            self.queue_dock(remaining, true, w, cx);
            return;
        }
        let size = self.book.read(cx).config.grip;
        let Some(slot) = free_grip(now, anchor, size, None, cx) else {
            self.msg(tr("这里的便签较多，沿屏幕边缘挪动一点再试"), cx);
            return;
        };
        match dock::prepare(w) {
            Ok(saved) => {
                self.dock.size = size;
                self.dock.folded = Some((saved, slot));
                self.clear_reveal(w);
                self.start_motion(true, w, cx);
            }
            Err(e) => self.failure(e.to_string(), cx),
        }
    }

    #[cfg(all(windows, feature = "qa", debug_assertions))]
    pub(super) fn park_for_sample(&mut self, w: &mut Window, cx: &mut Cx) {
        assert!(self.sticky && !w.is_visible());
        let now = dock::Sample::offscreen(w);
        let anchor = Anchor {
            frame: now.frame,
            edge: dock::Edge::Top,
        };
        let size = self.book.read(cx).config.grip;
        let slot = free_grip(now, anchor, size, None, cx).unwrap();
        self.dock.anchor = Some(anchor);
        self.dock.size = size;
        self.dock.folded = Some((dock::prepare(w).unwrap(), slot));
        self.start_motion(true, w, cx);
        assert!(self.dock.hidden() && self.dock.motion.is_none());
    }

    pub(super) fn unfold(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.dock.hidden() && !self.dock.motion.as_ref().is_some_and(|m| !m.closing) {
            self.start_motion(false, w, cx);
        }
    }

    fn start_motion(&mut self, closing: bool, w: &mut Window, cx: &mut Cx) {
        self.dock.motion = Some(Motion {
            start: Instant::now(),
            from: self.dock.progress,
            closing,
        });
        self.tick_motion(w, cx);
    }

    fn tick_motion(&mut self, w: &mut Window, cx: &mut Cx) {
        let d = &mut self.dock;
        let (Some(m), Some(anchor), Some((saved, grip))) = (&d.motion, d.anchor, &d.folded) else {
            return;
        };
        let t = if cx.reduce_motion() || !w.is_visible() {
            if m.closing { 1. } else { 0. }
        } else {
            m.progress(m.start.elapsed())
        };
        if !m.closing && t <= 0. {
            self.finish_unfold(w, cx);
            return;
        }
        let parked = m.closing && t >= 1.;
        let shape = grip.at_progress(anchor.frame, t);
        if let Err(e) = dock::clip(w, saved, shape, parked) {
            self.finish_unfold(w, cx);
            self.failure(e.to_string(), cx);
            return;
        }
        d.progress = t;
        if parked {
            d.motion = None;
            self.images.update(cx, |images, cx| images.clear(cx));
        } else if !d.scheduled {
            d.scheduled = true;
            cx.on_next_frame(w, |s, w, cx| {
                s.dock.scheduled = false;
                s.tick_motion(w, cx);
            });
        }
        cx.notify();
    }

    fn finish_unfold(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some((saved, _)) = self.dock.folded.as_ref() else {
            return;
        };
        self.dock.motion = None;
        if let Err(e) = dock::expand(w, saved) {
            self.failure(e.to_string(), cx);
            return;
        }
        self.dock.folded = None;
        self.dock.progress = 0.;
        self.dock.hovered = true;
        if !self.book.read(cx).config.auto_hide {
            self.dock.anchor = None;
        }
        if w.is_visible() {
            if !self.dock_busy(cx) {
                self.focus_document(w, cx);
            }
            self.queue_dock(LEAVE, true, w, cx);
        }
        cx.notify();
    }

    pub(super) fn dock_key(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.dock.anchor.is_some() {
            self.dock.last_key = Some(Instant::now());
            self.unfold(w, cx);
        }
    }

    pub(super) fn dock_exit(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.dock.anchor.is_some() && !self.dock.hidden() {
            self.dock.hovered = false;
            self.queue_dock(LEAVE, true, w, cx);
        }
    }

    pub(super) fn dock_render(
        &mut self,
        i: Ink,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<Stateful<Div>> {
        self.dock.anchor?;
        if self.dock.motion.is_some() {
            return None;
        }
        if self.dock.hidden() {
            return self.dock_surface(i, w, cx);
        }
        let busy = self.dock_busy(cx);
        let finished = self.dock.busy && !busy;
        self.dock.busy = busy;
        // GPUI for Windows refreshes hover status on WM_MOUSELEAVE and
        // WM_NCMOUSELEAVE. AppKit dispatches a separate mouse exit event.
        #[cfg(windows)]
        if self.dock.hovered != w.is_window_hovered() {
            self.dock.hovered = w.is_window_hovered();
            if !self.dock.hovered {
                self.dock_exit(w, cx);
            }
        }
        if finished {
            self.queue_dock(LEAVE, true, w, cx);
        }
        None
    }
}
