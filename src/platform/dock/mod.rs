//! Work-area geometry shared by Win32 (physical pixels) and AppKit (points).
//! Each operation reads the current display. No global mouse hook or idle scan.
use crate::domain::settings::GripSize;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{Fold, clip, expand, prepare, sample, snap};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Fold, clip, expand, prepare, sample, snap};
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{Fold, clip, expand, prepare, sample, snap};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Left,
    Top,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
impl Rect {
    fn width(self) -> i32 {
        self.right - self.left
    }
    fn height(self) -> i32 {
        self.bottom - self.top
    }
    fn at(self, left: i32, top: i32) -> Self {
        Self {
            left,
            top,
            right: left + self.width(),
            bottom: top + self.height(),
        }
    }
    fn fits(self, work: Self) -> bool {
        self.width() > 0
            && self.height() > 0
            && self.width() <= work.width()
            && self.height() <= work.height()
    }
    fn clamp_to(self, work: Self) -> Self {
        self.at(
            self.left
                .clamp(work.left, (work.right - self.width()).max(work.left)),
            self.top
                .clamp(work.top, (work.bottom - self.height()).max(work.top)),
        )
    }
    fn contains(self, x: i32, y: i32) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub frame: Rect,
    work: Rect,
    scale: f32,
    pub pressed: bool,
    pub inside: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Anchor {
    pub edge: Edge,
    pub frame: Rect,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grip {
    edge: Edge,
    rect: Rect,
    radius: i32,
}

impl Grip {
    /// Position relative to the GPUI client. Win32 clips a full-size client
    /// in physical pixels. AppKit uses points and shrinks the parked window.
    pub fn client_bounds(
        self,
        frame: Rect,
        scale: f32,
        parked: bool,
    ) -> gpui_kit::Bounds<gpui_kit::Pixels> {
        use gpui_kit::{Bounds, point, px, size};
        let units = if cfg!(any(windows, target_os = "linux")) {
            scale
        } else {
            1.
        };
        let logical = |n: i32| px(n as f32 / units);
        let origin = if parked && cfg!(target_os = "macos") {
            point(px(0.), px(0.))
        } else {
            point(
                logical(self.rect.left - frame.left),
                logical(self.rect.top - frame.top),
            )
        };
        Bounds::new(
            origin,
            size(logical(self.rect.width()), logical(self.rect.height())),
        )
    }

    /// Interpolate the four boundaries, keeping the screen side flush even
    /// when the resting position is displaced by another sticky.
    pub fn at_progress(self, frame: Rect, progress: f32) -> Self {
        let t = progress.clamp(0., 1.);
        let lerp = |from: i32, to: i32| from + ((to - from) as f32 * t).round() as i32;
        let r = self.rect;
        Self {
            rect: Rect {
                left: lerp(frame.left, r.left),
                top: lerp(frame.top, r.top),
                right: lerp(frame.right, r.right),
                bottom: lerp(frame.bottom, r.bottom),
            },
            ..self
        }
    }

    // Keep each window's hit target on its own edge. Prefer the center,
    // then choose the closest free interval without moving the document.
    pub fn free_slot(mut self, frame: Rect, others: impl Iterator<Item = Self>) -> Option<Self> {
        let horizontal = self.edge == Edge::Top;
        let axis = |r: Rect| {
            if horizontal {
                (r.left, r.right, r.top, r.bottom)
            } else {
                (r.top, r.bottom, r.left, r.right)
            }
        };
        let (ideal, end, near, far) = axis(self.rect);
        let (start, limit, _, _) = axis(frame);
        let gap = self.radius;
        let mut used = others
            .filter_map(|other| {
                let (a, b, c, d) = axis(other.rect);
                (c < far && d > near && a < limit && b > start).then_some((a - gap, b + gap))
            })
            .collect::<Vec<_>>();
        if used.is_empty() {
            return Some(self);
        }
        used.sort_unstable();
        let mut start = start + gap;
        let mut best = None;
        for (a, b) in used.into_iter().chain([(limit - gap, limit)]) {
            let len = (end - ideal).min(a - start);
            if len >= (end - ideal).min(2 * (far - near)) {
                let pos = ideal.clamp(start, a - len);
                let score = (end - ideal - len, (pos - ideal).abs());
                if best.is_none_or(|(old, _, _)| score < old) {
                    best = Some((score, pos, len));
                }
            }
            start = start.max(b);
        }
        let (_, pos, len) = best?;
        if horizontal {
            self.rect.left = pos;
            self.rect.right = pos + len;
        } else {
            self.rect.top = pos;
            self.rect.bottom = pos + len;
        }
        Some(self)
    }
}

impl Sample {
    fn units(self, value: f32) -> i32 {
        (value * self.scale).round().max(1.) as i32
    }

    pub fn anchor(self, preferred: Option<Edge>) -> Option<Anchor> {
        use Edge::*;
        let f = self.frame;
        let work = self.work;
        // Leave windows spanning the full height/width to the system.
        if !f.fits(work) || f.height() == work.height() || f.width() == work.width() {
            return None;
        }
        let distance = self.units(14.);
        let (edge, _) = [
            (Left, f.left - work.left),
            (Top, f.top - work.top),
            (Right, work.right - f.right),
        ]
        .into_iter()
        .filter(|(_, gap)| *gap <= distance)
        .min_by_key(|(edge, gap)| (gap.abs(), Some(*edge) != preferred))?;
        let mut frame = f.clamp_to(work);
        frame = match edge {
            Left => frame.at(work.left, frame.top),
            Top => frame.at(frame.left, work.top),
            Right => frame.at(work.right - f.width(), frame.top),
        };
        Some(Anchor { edge, frame })
    }

    pub fn grip(self, anchor: Anchor, size: GripSize) -> Grip {
        let f = anchor.frame;
        let (span, inward) = match anchor.edge {
            Edge::Top => (f.width(), f.height()),
            _ => (f.height(), f.width()),
        };
        let depth = self.units(size.thickness as f32).min(inward);
        let length = self.units(size.length as f32).min(span);
        let x = f.left + (f.width() - length) / 2;
        let y = f.top + (f.height() - length) / 2;
        let rect = match anchor.edge {
            Edge::Left => Rect {
                left: f.left,
                right: f.left + depth,
                top: y,
                bottom: y + length,
            },
            Edge::Right => Rect {
                left: f.right - depth,
                right: f.right,
                top: y,
                bottom: y + length,
            },
            Edge::Top => Rect {
                left: x,
                right: x + length,
                top: f.top,
                bottom: f.top + depth,
            },
        };
        Grip {
            edge: anchor.edge,
            rect,
            radius: ((depth + 1) / 2).min(length / 2).max(1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn display(x: i32, y: i32) -> Sample {
        Sample {
            work: Rect {
                left: -1920,
                top: 30,
                right: 0,
                bottom: 1080,
            },
            frame: Rect {
                left: x,
                top: y,
                right: x + 600,
                bottom: y + 500,
            },
            scale: 1.,
            inside: false,
            pressed: false,
        }
    }
    #[test]
    fn client_positions_follow_native_clipping_and_displaced_slots() {
        use gpui_kit::px;
        for scale in [1., 1.25, 1.5, 2.] {
            let mut s = display(-1920, 30);
            s.scale = if cfg!(any(windows, target_os = "linux")) {
                scale
            } else {
                1.
            };
            for edge in [Edge::Left, Edge::Right, Edge::Top] {
                let anchor = Anchor {
                    edge,
                    frame: s.frame,
                };
                let g = s.grip(anchor, Default::default());
                let shifted = g.free_slot(s.frame, std::iter::once(g)).unwrap();
                for slot in [g, shifted] {
                    for t in [0., 0.5, 1.] {
                        let pos = slot.at_progress(s.frame, t);
                        let r = pos.client_bounds(s.frame, scale, t == 1.);
                        if t == 1. && cfg!(target_os = "macos") {
                            assert_eq!(r.origin, gpui_kit::point(px(0.), px(0.)));
                        } else {
                            assert_eq!(
                                r.left(),
                                px((pos.rect.left - s.frame.left) as f32 / s.scale)
                            );
                            assert_eq!(r.top(), px((pos.rect.top - s.frame.top) as f32 / s.scale));
                        }
                        assert_eq!(r.size.width, px(pos.rect.width() as f32 / s.scale));
                        assert_eq!(r.size.height, px(pos.rect.height() as f32 / s.scale));
                    }
                }
            }
        }
    }

    #[test]
    fn follows_work_area_including_negative_monitor_coordinates() {
        let left = display(-1930, 88).anchor(None).unwrap();
        assert_eq!(left.edge, Edge::Left);
        assert_eq!((left.frame.left, left.frame.top), (-1920, 88));
        let right = display(-614, 640).anchor(None).unwrap();
        assert_eq!(right.edge, Edge::Right);
        assert_eq!((right.frame.right, right.frame.bottom), (0, 1080));
        let top = display(-1200, 35).anchor(None).unwrap();
        assert_eq!(top.edge, Edge::Top);
        assert_eq!(top.frame.top, 30);
        assert!(display(-1200, 580).anchor(None).is_none());
        assert!(display(-615, 125).anchor(None).is_none());
        let mut tile = display(-1920, 30);
        tile.frame.bottom = 1080;
        assert!(tile.anchor(None).is_none());
    }
    #[test]
    fn closest_edge_wins_and_exact_corners_keep_existing_side() {
        assert_eq!(display(-1910, 32).anchor(None).unwrap().edge, Edge::Top);
        assert_eq!(
            display(-600, 30).anchor(Some(Edge::Right)).unwrap().edge,
            Edge::Right
        );
        assert_eq!(
            display(-1920, 30).anchor(Some(Edge::Top)).unwrap().edge,
            Edge::Top
        );
    }
    #[test]
    fn multiple_notes_can_fold_at_the_same_spot_without_hiding_each_other() {
        for s in [display(-1920, 120), display(-600, 120), display(-1200, 30)] {
            let anchor = s.anchor(None).unwrap();
            let center = s.grip(anchor, GripSize::default());
            let mut taken = Vec::new();
            for _ in 0..5 {
                let grip = center
                    .free_slot(anchor.frame, taken.iter().copied())
                    .expect("space for five grips");
                let r = grip.rect;
                assert!(anchor.frame.contains(r.left, r.top));
                assert!(anchor.frame.contains(r.right - 1, r.bottom - 1));
                assert!(taken.iter().all(|other| {
                    let t = other.rect;
                    t.right <= r.left || t.left >= r.right || t.bottom <= r.top || t.top >= r.bottom
                }));
                taken.push(grip);
            }
            taken.remove(0);
            assert_eq!(
                center
                    .free_slot(anchor.frame, taken.into_iter())
                    .unwrap()
                    .rect,
                center.rect
            );
        }
    }
    #[test]
    fn size_limits_and_animation_keep_the_screen_edge_fixed() {
        for s in [display(-1920, 120), display(-600, 120), display(-1100, 30)] {
            let a = s.anchor(None).unwrap();
            for (length, thickness) in [(40, 8), (40, 24), (68, 14), (200, 24)] {
                let ideal = s.grip(a, GripSize { length, thickness });
                let rect = ideal.rect;
                let size = if a.edge == Edge::Top {
                    (rect.width(), rect.height())
                } else {
                    (rect.height(), rect.width())
                };
                assert_eq!(size, (length, thickness));
                let another = ideal.free_slot(a.frame, [ideal].into_iter()).unwrap();
                assert_ne!(another.rect, rect);
                for target in [ideal, another] {
                    let mut last = a.frame;
                    assert_eq!(target.at_progress(a.frame, 0.).rect, a.frame);
                    for t in 1..=20 {
                        let b = target.at_progress(a.frame, t as f32 / 20.).rect;
                        assert!(
                            last.contains(b.left, b.top)
                                && last.contains(b.right - 1, b.bottom - 1)
                        );
                        match a.edge {
                            Edge::Top => assert_eq!(b.top, s.work.top),
                            Edge::Left => assert_eq!(b.left, s.work.left),
                            Edge::Right => assert_eq!(b.right, s.work.right),
                        }
                        last = b;
                    }
                    assert_eq!(last, target.rect);
                }
            }
        }
    }
    #[test]
    fn grip_is_centered_on_its_edge_and_scaled() {
        for mut s in [display(-1900, 120), display(-620, 120), display(-1200, 50)] {
            assert!(s.anchor(None).is_none());
            s.scale = 1.5;
            let anchor = s.anchor(None).unwrap();
            let grip = s.grip(anchor, GripSize::default());
            let r = grip.rect;
            let f = anchor.frame;
            assert_eq!(grip.radius, 11);
            assert!(f.contains(r.left, r.top) && f.contains(r.right - 1, r.bottom - 1));
            match grip.edge {
                Edge::Left => assert_eq!((r.left, r.width(), r.height()), (-1920, 21, 102)),
                Edge::Right => assert_eq!((r.right, r.width(), r.height()), (0, 21, 102)),
                Edge::Top => assert_eq!((r.top, r.height(), r.width()), (30, 21, 102)),
            }
        }
    }
}
