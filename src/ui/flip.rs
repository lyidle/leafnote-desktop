//! FLIP offsets for a virtual list or grid. Hit targets stay on their original
//! slots. Only the children move, so crossing an animated row cannot keep
//! toggling the destination. Coordinates are relative to the scroll content.
use gpui_kit::{App, Pixels, Point, Window, point, px};
use std::{collections::HashMap, hash::Hash, time::Instant};

#[cfg(test)]
std::thread_local! {
    pub(super) static FRAME: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

#[derive(Clone, Copy)]
struct Shift {
    to: Point<Pixels>,
    invert: Point<Pixels>,
    since: Instant,
}
impl Shift {
    fn at(self, now: Instant) -> Point<Pixels> {
        let t = (now.saturating_duration_since(self.since).as_secs_f32() / 0.22).min(1.);
        self.to + self.invert * (1. - t).powi(3)
    }
}
pub(super) struct Flip<K> {
    // Source and final slot in the original list.
    slots: Option<(usize, usize)>,
    shifts: HashMap<K, Shift>,
}
impl<K> Default for Flip<K> {
    fn default() -> Self {
        Self {
            slots: None,
            shifts: HashMap::new(),
        }
    }
}
impl<K: Hash + Eq> Flip<K> {
    pub fn begin(&mut self, from: usize) {
        self.slots = Some((from, from));
    }
    pub fn target(&mut self, to: usize) {
        if let Some((_, dest)) = &mut self.slots {
            *dest = to;
        }
    }
    pub fn clear(&mut self) {
        self.slots = None;
    }
    pub fn slots(&self) -> Option<(usize, usize)> {
        self.slots
    }
    pub fn projected(&self, slot: usize) -> usize {
        let Some((from, to)) = self.slots else {
            return slot;
        };
        if slot == to {
            from
        } else if (from..to).contains(&slot) {
            slot + 1
        } else if slot > to && slot <= from {
            slot - 1
        } else {
            slot
        }
    }
    /// Capture the currently interpolated position before changing the end
    /// point. A rapid reversal never resets a sibling to its original slot.
    pub fn offset(
        &mut self,
        key: K,
        slot: usize,
        cols: usize,
        stride: Point<Pixels>,
        w: &mut Window,
        cx: &App,
    ) -> Point<Pixels> {
        if !cx.has_active_drag() {
            self.clear();
        }
        if self.slots.is_none() && self.shifts.is_empty() {
            return Point::default();
        }
        let pos = |n: usize| point(stride.x * (n % cols) as f32, stride.y * (n / cols) as f32);
        let id = self.projected(slot);
        let now = Instant::now();
        #[cfg(test)]
        let now = FRAME.get().unwrap_or(now);
        let end = pos(slot);
        if self.slots.is_some_and(|(_, to)| slot == to) || cx.reduce_motion() {
            self.shifts.remove(&key);
            return Point::default();
        }
        let old = self.shifts.get(&key).copied();
        let shift = if let Some(active) = old
            && active.to == end
        {
            active
        } else {
            Shift {
                to: end,
                invert: old.map_or_else(|| pos(id), |prior| prior.at(now)) - end,
                since: now,
            }
        };
        let delta = shift.at(now) - end;
        let moving = delta.x.abs() > px(0.1) || delta.y.abs() > px(0.1);
        if moving {
            w.request_animation_frame();
        }
        if moving || slot != id {
            self.shifts.insert(key, shift);
        } else {
            self.shifts.remove(&key);
        }
        if self.shifts.len() > 512 {
            self.shifts
                .retain(|_, v| now.saturating_duration_since(v.since).as_millis() < 380);
        }
        delta
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mapping_is_a_permutation_in_both_directions() {
        for from in 0..25 {
            for to in 0..25 {
                let mut f = Flip::<usize>::default();
                f.begin(from);
                f.target(to);
                let mut expected: Vec<_> = (0..25).collect();
                expected.remove(from);
                expected.insert(to, from);
                let actual: Vec<_> = (0..25).map(|k| f.projected(k)).collect();
                assert_eq!(actual, expected);
                f.clear();
                assert_eq!(f.projected(to), to);
            }
        }
    }
    #[test]
    fn interrupted_shift_resumes_without_jump() {
        let now = Instant::now();
        let first = Shift {
            to: point(px(0.), px(55.)),
            invert: point(px(0.), px(-55.)),
            since: now,
        };
        let half = now + std::time::Duration::from_millis(90);
        let second = Shift {
            to: Point::default(),
            invert: first.at(half),
            since: half,
        };
        assert_eq!(second.at(half), first.at(half));
        assert_eq!(
            second.at(half + std::time::Duration::from_millis(220)),
            Point::default()
        );
    }
}
