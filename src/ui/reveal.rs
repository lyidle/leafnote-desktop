//! A theme change reuses a single frame of this GPUI window. Neither the desktop
//! nor another window is captured. No frame is written to disk.
use super::*;
use image::Frame;
use std::sync::Arc;

const DURATION: Duration = Duration::from_millis(420);

pub(super) struct Reveal {
    origin: Point<Pixels>,
    viewport: Size<Pixels>,
    scale: f32,
    start: Instant,
    previous: Option<Arc<RenderImage>>,
}

fn snapshot(w: &Window) -> Option<Arc<RenderImage>> {
    let device = w.viewport_size().to_device_pixels(w.scale_factor());
    // Bound temporary image memory on very large displays. The wave itself
    // also works if the renderer is recovering or readback is unavailable.
    if i64::from(device.width.0) * i64::from(device.height.0) > 6_291_456 {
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
fn outside_circle(
    width: i32,
    height: i32,
    x: f32,
    y: f32,
    r: f32,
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
        if left > 0 {
            paint(0, start, left, row);
        }
        if right < width {
            paint(right, start, width, row);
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
        self.clear_reveal(w);
        // A change of preference need not change the pixels. Avoid capturing
        // a frame when the resolved colors stayed the same.
        if before == self.ink(w, cx).0
            || cx.reduce_motion()
            || self.dock.hidden()
            || !w.is_visible()
        {
            return;
        }
        let previous = snapshot(w);
        self.reveal = Some(Reveal {
            previous,
            origin,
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
        let t = self.reveal.as_ref()?;
        let elapsed = t.start.elapsed();
        if elapsed >= DURATION
            || t.viewport != w.viewport_size()
            || t.scale != w.scale_factor()
            || cx.reduce_motion()
        {
            self.clear_reveal(w);
            return None;
        }
        w.request_animation_frame();
        let progress = elapsed.as_secs_f32() / DURATION.as_secs_f32();
        let origin = t.origin;
        let r = (farthest(origin, t.viewport) + px(3.)) * (1. - (1. - progress).powf(2.3));
        let previous = t.previous.clone();
        let accent = self.ink(w, cx).0.accent;
        let scale = t.scale;
        Some(
            canvas(
                |_, _, _| {},
                move |bounds, _, w, _| {
                    let alpha = 1. - progress;
                    let ring = Bounds::new(origin - point(r, r), size(r * 2., r * 2.));
                    if let Some(frame) = previous {
                        let pixels = frame.size(0);
                        outside_circle(
                            pixels.width.0,
                            pixels.height.0,
                            f32::from(origin.x) * scale,
                            f32::from(origin.y) * scale,
                            f32::from(r) * scale,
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
                            fill(ring, rgba((accent << 8) | (alpha * 34.) as u32)).corner_radii(r),
                        );
                    }
                    w.paint_quad(
                        fill(ring, rgba(0))
                            .corner_radii(r)
                            .border_widths(px(2.).min(r))
                            .border_color(rgba((accent << 8) | (alpha * 125.) as u32)),
                    );
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{farthest, outside_circle, point, px, size};
    #[test]
    fn old_frame_is_clipped_exactly_outside_the_expanding_circle() {
        for (x, y) in [(0., 0.), (77.2, 1.8), (29.4, 36.), (41., 24.5)] {
            for r in [0., 0.1, 10.2, 22.72, 60.0, 105.] {
                let mut frame = [[0u8; 80]; 48];
                outside_circle(80, 48, x, y, r, |a, b, c, d| {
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
                            assert_eq!(count, u8::from(distance > r), "at {row},{col} r={r}");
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
