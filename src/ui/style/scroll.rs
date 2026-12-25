//! Keep the rail attached to the visible pane, independently of the content width.
use super::*;

const TRACK: f32 = 13.;
pub(crate) const SCROLL_EDGE: f32 = 5.;
pub(crate) const RAIL: f32 = TRACK + SCROLL_EDGE;
pub const MIN_THUMB: f32 = 34.;

/// The kit hides this rail when all items fit. Leave a wider hit target than
/// the resting thumb, and use the palette of this particular window.
pub fn with_bar<E: InteractiveElement + ParentElement>(
    parent: E,
    id: &'static str,
    handle: &(impl component::scroll::ScrollbarHandle + Clone),
    i: Ink,
) -> E {
    use component::scroll::{Scrollbar, ScrollbarAxis, ScrollbarMode};
    let bar = Scrollbar::vertical(handle)
        .id("vertical")
        .mode(ScrollbarMode::Always)
        .viewport_from_layout()
        .max_fps(60)
        .styles(|styles| {
            styles
                .track(|s| {
                    s.width(px(TRACK))
                        .bg(transparent_black())
                        .border_color(transparent_black())
                })
                .track_hover(|s| {
                    s.width(px(TRACK))
                        .bg(rgb(i.sub).opacity(0.08).into())
                        .border_color(transparent_black())
                })
                .track_active(|s| {
                    s.width(px(TRACK))
                        .bg(rgb(i.accent).opacity(0.09).into())
                        .border_color(transparent_black())
                })
                .thumb(|s| {
                    s.width(px(7.))
                        .inset(px(2.))
                        .radius(px(4.))
                        .min_length(px(MIN_THUMB))
                        .bg(rgb(blend(i.paper, i.sub, 55)))
                })
                .thumb_hover(|s| s.width(px(9.)).inset(px(2.)).radius(px(5.)).bg(rgb(i.sub)))
                .thumb_active(|s| {
                    s.width(px(9.))
                        .inset(px(2.))
                        .radius(px(5.))
                        .bg(rgb(i.accent))
                })
        });
    Scrollbar::bind_scroll_parent(
        parent,
        std::rc::Rc::new(handle.clone()),
        ScrollbarAxis::Vertical,
    )
    .child(
        div()
            .control_id(id)
            .absolute()
            .inset_0()
            .right(px(SCROLL_EDGE))
            .child(bar),
    )
}

/// A self-contained scroller for sidebars, previews and bounded panels.
/// Keep the thumb in the viewport, outside the element that moves.
#[derive(IntoElement)]
pub(crate) struct ScrollPane {
    id: &'static str,
    frame: Div,
    content: Stateful<Div>,
    ink: Ink,
}

pub(crate) fn scroll_pane(id: &'static str, ink: Ink, content: Stateful<Div>) -> ScrollPane {
    ScrollPane {
        id,
        frame: col().relative().min_h_0().min_w_0().overflow_hidden(),
        content,
        ink,
    }
}

impl Styled for ScrollPane {
    fn style(&mut self) -> &mut StyleRefinement {
        self.frame.style()
    }
}

impl RenderOnce for ScrollPane {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let position = Element::id(&self.content).unwrap_or_else(|| self.id.into());
        let handle = w
            .use_keyed_state((position, "pane-position"), cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let scroller = self
            .content
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&handle);
        with_bar(self.frame.child(scroller), self.id, &handle, self.ink)
    }
}
