//! The edge is a small piece of the same paper as the note. Use the
//! title-bar icon color for the handle and the toolbar rule for the outline.
use super::*;
use crate::domain::appearance::blend;
use dock::Edge;

#[derive(Debug, PartialEq, Eq)]
struct Colors {
    paper: u32,
    rule: u32,
    handle: u32,
}

impl From<Ink> for Colors {
    fn from(i: Ink) -> Self {
        Self {
            paper: i.paper,
            rule: i.border,
            handle: blend(i.paper, i.sub, 64),
        }
    }
}

fn handle_size(top: bool, bounds: Size<Pixels>) -> Size<Pixels> {
    let (span, depth) = if top {
        (bounds.width, bounds.height)
    } else {
        (bounds.height, bounds.width)
    };
    let length = (span * 0.36).min(px(28.)).min((span - px(4.)).max(px(0.)));
    let thickness = px(2.).min(depth * 0.25);
    if top {
        size(length, thickness)
    } else {
        size(thickness, length)
    }
}

/// Used by the actual note, the transition and the Settings preview.
pub(in crate::ui) fn edge_strip(ink: Ink, edge: Edge, bounds: Size<Pixels>, radius: Pixels) -> Div {
    let colors = Colors::from(ink);
    let grip = row()
        .flex_shrink_0()
        .justify_center()
        .w(bounds.width)
        .h(bounds.height)
        .bg(rgb(colors.paper))
        .border_1()
        .border_color(rgb(colors.rule));
    let grip = match edge {
        Edge::Left => grip.rounded_r(radius),
        Edge::Right => grip.rounded_l(radius),
        Edge::Top => grip.rounded_b(radius),
    };
    let mark = handle_size(edge == Edge::Top, bounds);
    grip.child(
        div()
            .flex_shrink_0()
            .w(mark.width)
            .h(mark.height)
            .rounded_full()
            .bg(rgb(colors.handle)),
    )
}

impl Room {
    pub(in crate::ui) fn dock_transition(
        &self,
        i: Ink,
        w: &Window,
        cx: &Cx,
    ) -> Option<Stateful<Div>> {
        self.dock.motion.as_ref()?;
        self.dock_surface(i, w, cx)
    }

    pub(super) fn dock_surface(&self, i: Ink, w: &Window, cx: &Cx) -> Option<Stateful<Div>> {
        let anchor = self.dock.anchor?;
        let (_, slot) = self.dock.folded.as_ref()?;
        let parked = self.dock.motion.is_none();
        let progress = if parked { 1. } else { self.dock.progress };
        let mut surface = div()
            .id("sticky-edge")
            .size_full()
            .occlude()
            .bg(rgb(i.paper).opacity(progress * progress))
            .cursor_pointer()
            .on_mouse_move(cx.listener(|s, _, w, cx| s.unfold(w, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    cx.stop_propagation();
                    w.prevent_default();
                    s.unfold(w, cx);
                }),
            );
        surface = if parked {
            surface.relative().track_focus(&self.focus)
        } else {
            surface.absolute().inset_0()
        };
        // Reveal just the outline and handle at the end of the same animation.
        // A reversal uses the existing progress and never flashes the accent.
        let fade = ((progress - 0.75) * 4.).clamp(0., 1.);
        if fade > 0. {
            let rect = slot.at_progress(anchor.frame, progress).client_bounds(
                anchor.frame,
                w.scale_factor(),
                parked,
            );
            let radius = px(self.dock.size.thickness as f32 / 2.);
            let strip = edge_strip(i, anchor.edge, rect.size, radius)
                .absolute()
                .left(rect.left())
                .top(rect.top())
                .opacity(fade);
            surface = surface.child(strip);
        }
        Some(surface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::presets::PRESETS;

    #[::core::prelude::v1::test]
    fn accent_never_replaces_the_notes_background() {
        for preset in PRESETS {
            for dark in [false, true] {
                let mut ink = Ink::from(preset, dark);
                let colors = Colors::from(ink);
                assert_eq!(colors.paper, ink.paper);
                assert_eq!(colors.rule, ink.border);
                assert_eq!(colors.handle, blend(ink.paper, ink.sub, 64));
                ink.accent ^= 0xffffff;
                assert_eq!(Colors::from(ink), colors);
                ink.paper = 0x273536;
                ink.sub = 0xbcd123;
                assert_eq!(Colors::from(ink).paper, 0x273536);
                assert_eq!(Colors::from(ink).handle, blend(ink.paper, ink.sub, 64));
            }
        }
    }

    #[::core::prelude::v1::test]
    fn centered_handle_fits_short_slots_and_all_configured_sizes() {
        for width in [8., 14., 24.] {
            for length in [16., 40., 68., 200.] {
                let top = handle_size(true, size(px(length), px(width)));
                let side = handle_size(false, size(px(width), px(length)));
                assert_eq!(top.width, side.height);
                assert_eq!(top.height, side.width);
                assert!(top.width > px(2.) && top.width <= px(28.) && top.width < px(length - 4.));
                assert_eq!(top.height, px(2.));
            }
        }
    }
}
