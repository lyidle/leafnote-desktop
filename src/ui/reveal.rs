//! A theme change reuses a single frame of this GPUI window. Neither the desktop
//! nor another window is captured. No frame is written to disk.
use super::*;
use image::Frame;
use std::sync::Arc;

#[cfg(all(debug_assertions, feature = "qa"))]
pub(super) mod samples;
fn shown(w: &Window) -> bool {
    #[cfg(all(debug_assertions, feature = "qa"))]
    if samples::TIME.get().is_some() {
        return true;
    }
    w.is_visible()
}

const DURATION: Duration = Duration::from_millis(380);
const INTERRUPT: Duration = Duration::from_millis(250);
const CROSSFADE: Duration = Duration::from_millis(175);

pub(super) struct Reveal {
    origin: Point<Pixels>,
    viewport: Size<Pixels>,
    scale: f32,
    start: Instant,
    previous: Option<Arc<RenderImage>>,
    duration: Duration,
    source: Option<Ink>,
    inward: bool,
    from: Pixels,
    radius: Pixels,
}

fn snapshot(w: &Window) -> Option<Arc<RenderImage>> {
    let device = w.viewport_size().to_device_pixels(w.scale_factor());
    // Bound temporary image memory on very large displays. The wave itself
    // also works if the renderer is recovering or readback is unavailable.
    if i64::from(device.width.0) * i64::from(device.height.0) > 16_777_216 {
        return None;
    }
    let mut frame = w.render_to_image().ok()?;
    if frame.width() as i32 != device.width.0 || frame.height() as i32 != device.height.0 {
        return None;
    }
    // The renderer exports RGBA and GPUI's image atlas expects BGRA.
    for pixel in frame.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([Frame::new(frame)])))
}

fn farthest(p: Point<Pixels>, viewport: Size<Pixels>) -> Pixels {
    let x = f32::from(p.x.max(viewport.width - p.x));
    let y = f32::from(p.y.max(viewport.height - p.y));
    px(x.hypot(y))
}

// GPUI has rectangular content masks. Clip the old texture to the outside of
// the moving circle in device pixels, merging equal adjacent spans. This keeps
// the new UI interactive and avoids a second view tree or per-frame copies.
fn circle_parts(
    width: i32,
    height: i32,
    x: f32,
    y: f32,
    r: f32,
    inside: bool,
    mut paint: impl FnMut(i32, i32, i32, i32),
) {
    let gap = |row: i32| {
        let dy = row as f32 + 0.5 - y;
        if dy.abs() >= r {
            return (0, 0);
        }
        let dx = (r * r - dy * dy).sqrt();
        let clip = |v: f32| (v.round() as i32).clamp(0, width);
        (clip(x - dx), clip(x + dx))
    };
    let (mut left, mut right) = gap(0);
    let mut start = 0;
    for row in 1..=height {
        let next = gap(row);
        if next == (left, right) && row < height {
            continue;
        }
        if inside {
            if left < right {
                paint(left, start, right, row);
            }
        } else {
            if left > 0 {
                paint(0, start, left, row);
            }
            if right < width {
                paint(right, start, width, row);
            }
        }
        start = row;
        (left, right) = next;
    }
}

impl Room {
    pub(super) fn set_mode(
        &mut self,
        target: usize,
        mode: crate::domain::appearance::Mode,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let before = self.ink(w, cx).0;
        self.config(|cfg| cfg.set_mode(target, mode), cx);
        self.transition_from(before, w, cx);
    }

    // The initiating window gets the circular transition. Consume its theme
    // change now so the session notification will not start another animation.
    pub(super) fn transition_from(&mut self, before: Ink, w: &mut Window, cx: &mut Cx) {
        self.theme = Some(self.saved_ink(w, cx));
        self.update_theme(w, cx);
        if before != self.ink(w, cx).0 {
            self.begin_reveal(before, w.mouse_position(), w, cx);
        }
    }

    pub(super) fn clear_reveal(&mut self, w: &mut Window) {
        self.fade = None;
        if let Some(frame) = self.reveal.take().and_then(|t| t.previous) {
            let _ = w.drop_image(frame);
        }
    }
    pub(super) fn begin_reveal(
        &mut self,
        before: Ink,
        origin: Point<Pixels>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if before == self.ink(w, cx).0 {
            return;
        }
        self.animate_frame(Some((origin, before)), w, cx);
    }

    pub(super) fn dissolve(&mut self, w: &mut Window, cx: &mut Cx) {
        self.animate_frame(None, w, cx);
    }

    fn animate_frame(&mut self, wave: Option<(Point<Pixels>, Ink)>, w: &mut Window, cx: &mut Cx) {
        if cx.reduce_motion() || !shown(w) || self.dock.hidden() {
            self.clear_reveal(w);
            return;
        }
        // Read the last *composited* scene before retiring its texture. On a
        // second click the partial wave is the starting surface, never the
        // previous target theme. There is only one owner and no finish timer.
        let interrupted = self.reveal.is_some();
        // Reversing a toggle peels back the *same* circular boundary. Start
        // at the radius actually drawn, not where a timer thinks it should be.
        // Only clip this way if the destination is the old source color.
        let target = self.ink(w, cx).0;
        let reversal = self.reveal.as_ref().and_then(|last| {
            (wave.is_some()
                && last.source == Some(target)
                && last.previous.is_some()
                && last.viewport == w.viewport_size()
                && last.scale == w.scale_factor())
            .then_some((last.origin, last.radius, !last.inward))
        });
        #[cfg(all(debug_assertions, feature = "qa"))]
        if samples::TIME.get().is_some() {
            samples::TIME.set(Some(Duration::ZERO));
        }
        if let Some((_, radius, true)) = reversal
            && radius <= px(0.)
        {
            // The first wave never reached the display. Drop it before
            // paying for a second readback of an unchanged frame.
            self.clear_reveal(w);
            cx.notify();
            return;
        }
        let previous = snapshot(w);
        self.clear_reveal(w);
        if wave.is_none() && previous.is_none() {
            return;
        }
        let (origin, from, inward) = reversal
            .filter(|_| previous.is_some())
            .unwrap_or_else(|| (wave.map(|(p, _)| p).unwrap_or_default(), px(0.), false));
        let duration = if wave.is_none() {
            CROSSFADE
        } else if reversal.is_some() {
            let full = farthest(origin, w.viewport_size()) + px(3.);
            let distance = if inward { from } else { full - from };
            INTERRUPT.mul_f32((distance / full).clamp(0.0, 1.0).sqrt().max(0.52))
        } else if interrupted {
            INTERRUPT
        } else {
            DURATION
        };
        self.reveal = Some(Reveal {
            previous,
            duration,
            source: wave.map(|(_, ink)| ink),
            origin,
            inward,
            from,
            radius: from,
            viewport: w.viewport_size(),
            scale: w.scale_factor(),
            start: Instant::now(),
        });
        cx.notify()
    }

    // A single translucent quad lets the other windows settle into the new
    // theme without reading a GPU frame for every open note.
    pub(super) fn fade_layer(&mut self, w: &mut Window, cx: &Cx) -> Option<Div> {
        let (start, paper) = self.fade?;
        let left = 1. - start.elapsed().as_secs_f32() / 0.16;
        if left <= 0. || !w.is_visible() || cx.reduce_motion() {
            self.fade = None;
            return None;
        }
        w.request_animation_frame();
        Some(
            div()
                .absolute()
                .inset_0()
                .bg(rgba((paper << 8) | (left * left * 164.) as u32)),
        )
    }

    pub(super) fn reveal_layer(
        &mut self,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<impl IntoElement + use<>> {
        let t = self.reveal.as_mut()?;
        let elapsed = t.start.elapsed();
        #[cfg(all(debug_assertions, feature = "qa"))]
        let elapsed = samples::TIME.get().unwrap_or(elapsed);
        if elapsed >= t.duration
            || !shown(w)
            || t.viewport != w.viewport_size()
            || t.scale != w.scale_factor()
            || cx.reduce_motion()
        {
            self.clear_reveal(w);
            return None;
        }
        w.request_animation_frame();
        let progress = elapsed.as_secs_f32() / t.duration.as_secs_f32();
        let dissolve = t.source.is_none();
        let opacity = if dissolve {
            (1. - progress).powi(2)
        } else {
            1.
        };
        let origin = t.origin;
        let inward = t.inward;
        let to = if inward {
            px(0.)
        } else {
            farthest(origin, t.viewport) + px(3.)
        };
        let r = t.from + (to - t.from) * (1. - (1. - progress).powf(2.3));
        t.radius = r;
        let previous = t.previous.clone();
        let scale = t.scale;
        let accent = self.ink(w, cx).0.accent;
        Some(
            // Canvas paints its Style directly. Its parent Div supplies
            // element opacity to image primitives during cross-fades.
            div().absolute().inset_0().opacity(opacity).child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, w, _| {
                        let alpha = 1. - progress;
                        let ring = Bounds::new(origin - point(r, r), size(r * 2., r * 2.));
                        if let Some(frame) = previous {
                            if dissolve {
                                let _ = w.paint_image(
                                    bounds,
                                    bounds,
                                    Corners::default(),
                                    frame,
                                    0,
                                    false,
                                );
                                return;
                            }
                            let pixels = frame.size(0);
                            circle_parts(
                                pixels.width.0,
                                pixels.height.0,
                                f32::from(origin.x) * scale,
                                f32::from(origin.y) * scale,
                                f32::from(r) * scale,
                                inward,
                                |x1, y1, x2, y2| {
                                    let pos = |x: i32, y: i32| {
                                        point(px(x as f32 / scale), px(y as f32 / scale))
                                    };
                                    let part = Bounds::from_corners(pos(x1, y1), pos(x2, y2));
                                    let _ = w.paint_image(
                                        part,
                                        bounds,
                                        Corners::default(),
                                        frame.clone(),
                                        0,
                                        false,
                                    );
                                },
                            );
                        } else {
                            w.paint_quad(
                                fill(ring, rgba((accent << 8) | (alpha * 34.) as u32))
                                    .corner_radii(r),
                            );
                            w.paint_quad(
                                fill(ring, rgba(0))
                                    .corner_radii(r)
                                    .border_widths(px(2.).min(r))
                                    .border_color(rgba((accent << 8) | (alpha * 125.) as u32)),
                            );
                        }
                    },
                )
                .size_full(),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{circle_parts, farthest, point, px, size};
    #[test]
    fn old_frame_is_clipped_exactly_outside_the_expanding_circle() {
        for (x, y) in [(0., 0.), (77.2, 1.8), (29.4, 36.), (41., 24.5)] {
            for r in [0., 0.1, 10.2, 22.72, 60.0, 105.] {
                for inside in [false, true] {
                    let mut frame = [[0u8; 80]; 48];
                    circle_parts(80, 48, x, y, r, inside, |a, b, c, d| {
                        assert!(a >= 0 && a < c && c <= 80 && b >= 0 && b < d && d <= 48);
                        for line in &mut frame[b as usize..d as usize] {
                            for count in &mut line[a as usize..c as usize] {
                                *count += 1;
                            }
                        }
                    });
                    for (row, line) in frame.iter().enumerate() {
                        for (col, &count) in line.iter().enumerate() {
                            let distance = (col as f32 + 0.5 - x).hypot(row as f32 + 0.5 - y);
                            if (distance - r).abs() > 0.0001 {
                                assert_eq!(
                                    count,
                                    u8::from((distance > r) != inside),
                                    "at {row},{col} r={r}"
                                );
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(
            farthest(point(px(0.), px(0.)), size(px(300.), px(400.))),
            px(500.)
        );
    }
}
