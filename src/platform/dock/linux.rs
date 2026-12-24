//! On X11 Shape clips the real client and its input region together. A native
//! Wayland surface has no global coordinates, so sample() declines docking.
use super::{Anchor, Edge, Grip, Rect, Sample};
use crate::linux::with_window;
use anyhow::{Result, ensure};
use gpui_kit::Window;
use x11rb::{
    connection::Connection,
    protocol::{
        shape::{ConnectionExt as _, SK, SO},
        xproto::*,
    },
    rust_connection::RustConnection,
};

fn frame(c: &RustConnection, id: u32) -> Result<Rect> {
    let g = c.get_geometry(id)?.reply()?;
    let p = c.translate_coordinates(id, g.root, 0, 0)?.reply()?;
    let left = i32::from(p.dst_x);
    let top = i32::from(p.dst_y);
    Ok(Rect {
        left,
        top,
        right: left + i32::from(g.width),
        bottom: top + i32::from(g.height),
    })
}

pub fn sample(w: &Window, cx: &gpui_kit::App) -> Option<Sample> {
    if w.is_maximized() || w.is_fullscreen() || !w.is_visible() {
        return None;
    }
    let area = w.display(cx)?.visible_bounds();
    let scale = w.scale_factor();
    let units = |n: gpui_kit::Pixels| (f32::from(n) * scale).round() as i32;
    let work = Rect {
        left: units(area.left()),
        top: units(area.top()),
        right: units(area.right()),
        bottom: units(area.bottom()),
    };
    with_window(w, |c, id| {
        let query = c.query_pointer(id)?;
        let frame = frame(c, id)?;
        let p = query.reply()?;
        Ok(Sample {
            frame,
            work,
            scale,
            pressed: p.mask.intersects(KeyButMask::BUTTON1 | KeyButMask::BUTTON3),
            inside: p.same_screen && frame.contains(p.root_x.into(), p.root_y.into()),
        })
    })
    .ok()
}

pub fn snap(w: &Window, _: Sample, anchor: Anchor) -> Result<()> {
    with_window(w, |c, id| {
        c.configure_window(
            id,
            &ConfigureWindowAux::new()
                .x(anchor.frame.left)
                .y(anchor.frame.top),
        )?
        .check()?;
        Ok(())
    })
}

pub struct Fold(Rect);
pub fn prepare(w: &Window) -> Result<Fold> {
    with_window(w, |c, id| {
        c.shape_query_version()?.reply()?;
        Ok(Fold(frame(c, id)?))
    })
}

// A single long rectangle plus small end caps. The two corners facing the
// display edge stay square. Cost depends on radius, never the document size.
fn shape(frame: Rect, grip: Grip) -> Result<Vec<Rectangle>> {
    let r = grip.rect;
    ensure!(r.fits(frame), "invalid X11 grip");
    let radius = grip.radius.min(r.width() / 2).min(r.height() / 2).max(0);
    let mut spans = Vec::with_capacity((radius * 2 + 1) as usize);
    let mut push = |y: i32, h: i32, left: i32, right: i32| -> Result<()> {
        if h > 0 && left + right < r.width() {
            spans.push(Rectangle {
                x: (r.left - frame.left + left).try_into()?,
                y: (r.top - frame.top + y).try_into()?,
                width: (r.width() - left - right).try_into()?,
                height: h.try_into()?,
            });
        }
        Ok(())
    };
    let top = if grip.edge == Edge::Top { 0 } else { radius };
    push(top, r.height() - radius - top, 0, 0)?;
    for y in 0..radius {
        let dy = radius as f32 - y as f32 - 0.5;
        let dx = radius - ((radius * radius) as f32 - dy * dy).sqrt().round() as i32;
        let left = if grip.edge == Edge::Left { 0 } else { dx };
        let right = if grip.edge == Edge::Right { 0 } else { dx };
        if top > 0 {
            push(y, 1, left, right)?;
        }
        push(r.height() - 1 - y, 1, left, right)?;
    }
    Ok(spans)
}

pub fn clip(w: &Window, saved: &Fold, grip: Grip, _: bool) -> Result<()> {
    let spans = shape(saved.0, grip)?;
    with_window(w, |c, id| {
        c.shape_rectangles(
            SO::SET,
            SK::BOUNDING,
            ClipOrdering::UNSORTED,
            id,
            0,
            0,
            &spans,
        )?
        .check()?;
        c.flush()?;
        Ok(())
    })
}
pub fn expand(w: &Window, _: &Fold) -> Result<()> {
    with_window(w, |c, id| {
        c.shape_mask(SO::SET, SK::BOUNDING, id, 0, 0, x11rb::NONE)?
            .check()?;
        c.flush()?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negative_monitor_coordinates_are_relative_to_the_client() {
        let f = Rect {
            left: -800,
            top: 10,
            right: -240,
            bottom: 460,
        };
        let g = Grip {
            edge: Edge::Left,
            rect: Rect {
                left: -800,
                top: 110,
                right: -786,
                bottom: 178,
            },
            radius: 6,
        };
        let spans = shape(f, g).unwrap();
        assert!(
            spans
                .iter()
                .all(|r| r.x == 0 && r.width <= 14 && r.y >= 100)
        );
        assert_eq!(spans.iter().map(|r| r.height).sum::<u16>(), 68);
    }
}
