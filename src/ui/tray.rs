//! One native notification icon per process. All window work stays on GPUI's
//! foreground executor, including callbacks from the OS's nested menu loop.
use super::lifecycle::{Action, menu, name};
use gpui_kit::{App, Global, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::Arc;
use tray_icon::{
    TrayIcon, TrayIconBuilder,
    menu::{Icon, IconMenuItem, Menu, MenuEvent, PredefinedMenuItem},
};

pub(super) mod badge;
mod flyout;
#[cfg(all(feature = "qa", debug_assertions))]
pub(in crate::ui) use flyout::capture;

struct Tray {
    badge: std::cell::RefCell<badge::Badge>,
    icon: TrayIcon,
    send: async_channel::Sender<Action>,
}
impl Global for Tray {}

fn glyph(cx: &App, path: &str) -> Option<Icon> {
    // Use the same small bundled SVGs as the title bar. GPUI gives us the
    // coverage mask in channel 4, independent of platform byte order.
    let bytes = cx
        .asset_source()
        .load(&format!("icons/{path}.svg"))
        .ok()??;
    let edge = if cfg!(target_os = "macos") { 32. } else { 16. };
    let image = cx
        .svg_renderer()
        .render_single_frame(&bytes, edge / 24.)
        .ok()?;
    let size = image.size(0);
    let mut rgba = image.as_bytes(0)?.to_vec();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel[..3].copy_from_slice(&[67, 80, 109]);
    }
    Icon::from_rgba(rgba, size.width.0 as u32, size.height.0 as u32).ok()
}

#[test]
fn tray_and_menu_have_bundled_images() {
    use gpui_kit::AssetSource;
    let badge = image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/tray.png")))
        .unwrap()
        .into_rgba8();
    assert!(badge.width() >= 16 && badge.width() == badge.height());
    assert!(badge.pixels().any(|p| p[3] > 0));
    let has_icon = |path: &str| {
        let asset = format!("icons/{path}.svg");
        let bytes = super::style::Icons.load(&asset).unwrap();
        assert!(bytes.is_some_and(|b| !b.is_empty()), "{asset}");
    };
    for (_, label, path) in menu().into_iter().flatten() {
        assert!(!label.trim().is_empty());
        has_icon(path);
    }
}

fn native_menu(cx: &App, send: async_channel::Sender<Action>) -> anyhow::Result<Menu> {
    let popup = Menu::new();
    let mut commands = Vec::new();
    for item in menu() {
        if let Some((action, label, path)) = item {
            let icon = glyph(cx, path);
            #[cfg(windows)]
            let button = IconMenuItem::new(label, true, icon, None);
            #[cfg(target_os = "macos")]
            let button = {
                let item = IconMenuItem::new(label, true, None, None);
                item.set_icon_templated(icon);
                item
            };
            commands.push((button.id().clone(), action));
            popup.append(&button)?;
        } else {
            popup.append(&PredefinedMenuItem::separator())?;
        }
    }
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        if let Some((_, action)) = commands.iter().find(|(id, _)| id == event.id()) {
            let _ = send.try_send(*action);
        }
    })));
    Ok(popup)
}

pub(super) fn install(cx: &mut App, dispatch: impl Fn(Action, &mut App) + 'static) {
    let (send, recv) = async_channel::bounded(32);
    let create = || -> anyhow::Result<_> {
        let png = include_bytes!(concat!(env!("OUT_DIR"), "/tray.png"));
        let image = image::load_from_memory(png)?.into_rgba8();
        let (width, height) = image.dimensions();
        let icon = tray_icon::Icon::from_rgba(image.into_raw(), width, height)?;
        Ok(TrayIconBuilder::new()
            .with_icon(icon)
            .with_menu(Box::new(native_menu(cx, send.clone())?))
            .with_menu_on_left_click(false)
            .with_menu_on_right_click(false)
            .with_tooltip(name())
            .build()?)
    };
    let icon = match create() {
        Ok(icon) => icon,
        Err(error) => {
            MenuEvent::set_event_handler(None);
            eprintln!("{}: {error:#}", name());
            return;
        }
    };
    cx.set_global(Tray {
        badge: Default::default(),
        icon,
        send: send.clone(),
    });
    flyout::install(cx, send);
    cx.spawn(async move |cx| {
        while let Ok(action) = recv.recv().await {
            cx.update(|cx| dispatch(action, cx));
        }
    })
    .detach();
    cx.on_app_quit(|cx| {
        MenuEvent::set_event_handler(None);
        cx.remove_global::<Tray>();
        std::future::ready(())
    })
    .detach();
}

pub(super) fn translate(cx: &App) {
    if let Some(tray) = cx.try_global::<Tray>()
        && let Ok(menu) = native_menu(cx, tray.send.clone())
    {
        tray.icon.set_menu(Some(Box::new(menu)));
        let _ = tray.icon.set_tooltip(Some(name()));
    }
}

/// The icon can disappear while Explorer is restarting. Never hide the
/// window until the shell has acknowledged this process's icon again.
pub(super) fn hide(w: &Window, cx: &App) -> bool {
    let Some(tray) = cx.try_global::<Tray>() else {
        return false;
    };
    if tray.icon.set_tooltip(Some(name())).is_err() {
        return false;
    }
    match HasWindowHandle::window_handle(w).ok().map(|h| h.as_raw()) {
        #[cfg(windows)]
        Some(RawWindowHandle::Win32(handle)) => {
            use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindowAsync};
            // The handle belongs to this live GPUI window. Posting the change
            // avoids re-entering the window close callback.
            unsafe { ShowWindowAsync(handle.hwnd.get() as _, SW_HIDE) != 0 }
        }
        #[cfg(target_os = "macos")]
        Some(RawWindowHandle::AppKit(handle)) => {
            use objc2::{msg_send, runtime::AnyObject};
            // Main-thread view owned by GPUI. Only order this window out.
            unsafe {
                let view = handle.ns_view.as_ptr().cast::<AnyObject>();
                let window: *mut AnyObject = msg_send![view, window];
                if window.is_null() {
                    return false;
                }
                let _: () = msg_send![window, orderOut: std::ptr::null::<AnyObject>()];
            }
            true
        }
        _ => false,
    }
}

pub(super) fn show(w: &Window, cx: &App) {
    #[cfg(windows)]
    if let Some(RawWindowHandle::Win32(handle)) =
        HasWindowHandle::window_handle(w).ok().map(|h| h.as_raw())
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsWindowVisible, SW_SHOW, ShowWindowAsync,
        };
        unsafe {
            let hwnd = handle.hwnd.get() as _;
            if IsWindowVisible(hwnd) == 0 {
                ShowWindowAsync(hwnd, SW_SHOW);
            }
        }
    }
    cx.activate(true);
    w.activate_window();
}

/// Covered windows still count as shown. GPUI's occlusion flag alone
/// cannot distinguish a covered window from a hidden or minimized one.
pub(super) fn shown(w: &Window) -> bool {
    match HasWindowHandle::window_handle(w).ok().map(|h| h.as_raw()) {
        #[cfg(windows)]
        Some(RawWindowHandle::Win32(handle)) => {
            use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
            let hwnd = handle.hwnd.get() as _;
            // Both queries use the live window owned by the foreground thread.
            unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
        }
        #[cfg(target_os = "macos")]
        Some(RawWindowHandle::AppKit(handle)) => {
            use objc2::{msg_send, runtime::AnyObject};
            unsafe {
                let view = handle.ns_view.as_ptr().cast::<AnyObject>();
                let window: *mut AnyObject = msg_send![view, window];
                if window.is_null() {
                    return false;
                }
                let visible: bool = msg_send![window, isVisible];
                let minimized: bool = msg_send![window, isMiniaturized];
                visible && !minimized
            }
        }
        _ => w.is_visible(),
    }
}

pub(super) fn set_shown(w: &Window, show_window: bool, cx: &App) {
    if show_window {
        show(w, cx)
    } else if !hide(w, cx) {
        w.minimize_window()
    }
}
