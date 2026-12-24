//! GPUI delegates resize to the compositor when it can. For uncomposited
//! X11, request the native resize gesture from a small client hit area.
use gpui_kit::*;

#[cfg(not(target_os = "linux"))]
pub(crate) fn grips(_: &Window) -> Option<Div> {
    None
}

#[cfg(target_os = "linux")]
pub(crate) fn grips(w: &Window) -> Option<Div> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if !matches!(w.window_decorations(), Decorations::Server)
        || !w.is_resizable()
        || w.is_maximized()
        || w.is_fullscreen()
        || !matches!(
            HasWindowHandle::window_handle(w).ok()?.as_raw(),
            RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_)
        )
    {
        return None;
    }
    let handle = |edge: ResizeEdge| {
        let cursor = match edge {
            ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
            ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
            ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
            ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
        };
        div().absolute().occlude().cursor(cursor).on_mouse_down(
            MouseButton::Left,
            move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            },
        )
    };
    let thin = px(4.);
    let corner = px(8.);
    Some(
        div()
            .absolute()
            .inset_0()
            .child(handle(ResizeEdge::Top).top_0().w_full().h(thin))
            .child(handle(ResizeEdge::Bottom).bottom_0().w_full().h(thin))
            .child(handle(ResizeEdge::Left).left_0().h_full().w(thin))
            .child(handle(ResizeEdge::Right).right_0().h_full().w(thin))
            .child(handle(ResizeEdge::TopLeft).top_0().left_0().size(corner))
            .child(handle(ResizeEdge::TopRight).top_0().right_0().size(corner))
            .child(
                handle(ResizeEdge::BottomLeft)
                    .bottom_0()
                    .left_0()
                    .size(corner),
            )
            .child(
                handle(ResizeEdge::BottomRight)
                    .bottom_0()
                    .right_0()
                    .size(corner),
            ),
    )
}
