//! Native X11 operations. On Wayland do not guess a surface ID or a global pointer.
pub(crate) mod desktop_entry;
use anyhow::{Context, Result};
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::{connection::Connection, protocol::xproto::*, rust_connection::RustConnection};

pub(crate) fn with_window<T>(
    w: &Window,
    f: impl FnOnce(&RustConnection, u32) -> Result<T>,
) -> Result<T> {
    let id = match HasWindowHandle::window_handle(w)?.as_raw() {
        RawWindowHandle::Xcb(v) => v.window.get(),
        RawWindowHandle::Xlib(v) => v.window.try_into()?,
        _ => anyhow::bail!("This window operation requires X11"),
    };
    thread_local! {
        static DISPLAY: std::cell::RefCell<Option<RustConnection>> = const { std::cell::RefCell::new(None) };
    }
    DISPLAY.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(x11rb::connect(None)?.0);
        }
        let c = slot.as_ref().context("X11 display")?;
        f(c, id)
    })
}

pub(crate) fn use_app_title(w: &Window, resizable: bool) {
    // Without a compositor GPUI falls back to a server frame. Request only
    // the resize border there, otherwise both title bars are visible.
    if !matches!(w.window_decorations(), gpui_kit::Decorations::Server) {
        return;
    }
    let _ = with_window(w, |c, id| {
        use x11rb::wrapper::ConnectionExt as _;
        let motif = c.intern_atom(false, b"_MOTIF_WM_HINTS")?.reply()?.atom;
        const DECORATIONS: u32 = 1 << 1;
        const BORDER: u32 = 1 << 1;
        let mask = if resizable { BORDER } else { 0 };
        c.change_property32(
            PropMode::REPLACE,
            id,
            motif,
            motif,
            &[DECORATIONS, 0, mask, 0, 0],
        )?
        .check()?;
        Ok(())
    });
}

pub(crate) fn map(w: &Window, show: bool) -> Result<()> {
    with_window(w, |c, id| {
        if show {
            c.map_window(id)?.check()?;
        } else {
            c.unmap_window(id)?.check()?;
        }
        c.flush()?;
        Ok(())
    })
}

pub(crate) fn mapped(w: &Window) -> bool {
    with_window(w, |c, id| {
        Ok(c.get_window_attributes(id)?.reply()?.map_state == MapState::VIEWABLE)
    })
    .unwrap_or_else(|_| w.is_visible())
}

pub(crate) fn above(w: &Window, on: bool) -> Result<()> {
    with_window(w, |c, id| {
        let root = c.get_geometry(id)?.reply()?.root;
        let state = c.intern_atom(false, b"_NET_WM_STATE")?.reply()?.atom;
        let above = c.intern_atom(false, b"_NET_WM_STATE_ABOVE")?.reply()?.atom;
        let msg = ClientMessageEvent::new(32, id, state, [on as u32, above, 0, 1, 0]);
        c.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            msg,
        )?
        .check()?;
        c.flush()?;
        Ok(())
    })
}
