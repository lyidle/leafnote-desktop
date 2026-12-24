//! A taskbar or menu bar flyout is a transient, themed GPUI panel. It must work when the
//! main window is hidden. Never borrow an app entity from the shell callback.
use super::{Action, Tray, menu};
use crate::ui::popup::{self, Item};
use async_channel::Sender;
use gpui_kit::{
    AnyWindowHandle, App, Bounds, DisplayId, Pixels, Point, Size, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, point, px, size,
};
use tray_icon::{MouseButton as Button, MouseButtonState, TrayIconEvent};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
};

fn rows(send: Sender<Action>) -> Vec<Item> {
    let mut rows = vec![];
    let mut divider = false;
    for (index, item) in menu().into_iter().enumerate() {
        let Some((action, label, icon)) = item else {
            divider = !rows.is_empty();
            continue;
        };
        let tx = send.clone();
        let mut row = Item::new(format!("tray-{index}"), icon, label, move |_, _| {
            let _ = tx.try_send(action);
        });
        if divider {
            row = row.separate();
            divider = false;
        }
        if matches!(action, Action::Exit) {
            row = row.danger();
        }
        rows.push(row);
    }
    rows
}

fn place(at: Point<Pixels>, work: Bounds<Pixels>, need: Size<Pixels>) -> Bounds<Pixels> {
    let width = need.width.min(work.size.width);
    let height = need.height.min(work.size.height);
    let relative = at - work.origin;
    let x = (relative.x - width / 2.).clamp(px(0.), work.size.width - width);
    let y = if relative.y >= height {
        relative.y - height
    } else {
        relative.y
    };
    Bounds::new(
        work.origin + point(x, y.clamp(px(0.), work.size.height - height)),
        size(width, height),
    )
}

// NSStatusItem may appear on another display, including a screen above the
// primary one. Resolve its window, not NSScreen.mainScreen or the player.
// AppKit already expresses these frames in points, including on Retina.
#[cfg(target_os = "macos")]
fn anchor(_: i32, _: i32, cx: &App) -> Option<(DisplayId, Point<Pixels>)> {
    use objc2::{msg_send, runtime::AnyObject};
    use objc2_foundation::{NSRect, NSString};
    let item = cx.try_global::<Tray>()?.icon.ns_status_item()?;
    // SAFETY: called on GPUI's main thread, after the status button event.
    // Keep the item alive until all non-owning references have been used.
    unsafe {
        let button: *mut AnyObject = msg_send![&*item, button];
        let window: *mut AnyObject = msg_send![button.as_ref()?, window];
        let screen: *mut AnyObject = msg_send![window.as_ref()?, screen];
        let screen = screen.as_ref()?;
        let description: *mut AnyObject = msg_send![screen, deviceDescription];
        let key = NSString::from_str("NSScreenNumber");
        let num: *mut AnyObject = msg_send![description.as_ref()?, objectForKey: &*key];
        let id: usize = msg_send![num.as_ref()?, unsignedIntegerValue];
        let full: NSRect = msg_send![screen, frame];
        let icon: NSRect = msg_send![window, frame];
        let x = icon.origin.x - full.origin.x + icon.size.width / 2.;
        let y = full.origin.y + full.size.height - icon.origin.y;
        Some((DisplayId::new(id as u64), point(px(x as f32), px(y as f32))))
    }
}

#[cfg(windows)]
fn anchor(x: i32, y: i32, cx: &App) -> Option<(DisplayId, Point<Pixels>)> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    // The shell reports physical desktop pixels. GPUI uses the target
    // display's DPI even for a secondary monitor with a negative origin.
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_null() || unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let id = DisplayId::new(monitor as u64);
    let screen = cx.displays().into_iter().find(|d| d.id() == id)?;
    let pixels = (info.rcMonitor.right - info.rcMonitor.left).max(1);
    let scale = f32::from(screen.bounds().size.width) / pixels as f32;
    let at = point(px(x as f32 * scale), px(y as f32 * scale));
    Some((id, at))
}

pub(in crate::ui) fn prompt_display(
    cx: &App,
) -> Option<std::rc::Rc<dyn gpui_kit::PlatformDisplay>> {
    #[cfg(windows)]
    let (id, _) = {
        let mut cursor = POINT::default();
        // SAFETY: the system writes the current screen position into this POINT.
        if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut cursor) } == 0 {
            return None;
        }
        anchor(cursor.x, cursor.y, cx)?
    };
    #[cfg(target_os = "macos")]
    let (id, _) = anchor(0, 0, cx)?;
    cx.displays().into_iter().find(|display| display.id() == id)
}

fn placement(x: i32, y: i32, need: Size<Pixels>, cx: &App) -> Option<(DisplayId, Bounds<Pixels>)> {
    let (id, at) = anchor(x, y, cx)?;
    let work = cx
        .displays()
        .into_iter()
        .find(|d| d.id() == id)?
        .visible_bounds();
    if work.size.width < px(96.) || work.size.height < px(88.) {
        return None;
    }
    Some((id, place(at, work, need)))
}

fn options(bounds: Bounds<Pixels>, display_id: Option<DisplayId>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id,
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_minimizable: false,
        is_resizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    }
}

pub(super) fn install(cx: &mut App, actions: Sender<Action>) {
    let (tx, rx) = async_channel::bounded(1);
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button_state: MouseButtonState::Up,
            button,
            position,
            ..
        } = event
        {
            if button == Button::Right || (cfg!(target_os = "macos") && button == Button::Left) {
                let _ = tx.try_send((position.x as i32, position.y as i32));
            } else if button == Button::Left {
                let _ = actions.try_send(Action::Open);
            }
        }
    }));
    cx.spawn(async move |cx| {
        let mut previous: Option<AnyWindowHandle> = None;
        while let Ok((x, y)) = rx.recv().await {
            let opening = cx.update(|cx| {
                if let Some(last) = previous.take() {
                    let _ = last.update(cx, |_, w, _| w.remove_window());
                }
                let tray = cx.try_global::<Tray>()?;
                let colors = *cx.try_global::<popup::Colors>()?;
                let entries = rows(tray.send.clone());
                let (id, bounds) = placement(x, y, popup::tray_size(&entries), cx)?;
                Some(cx.open_window(options(bounds, Some(id)), move |w, cx| {
                    w.activate_window();
                    popup::tray_panel(entries, colors, w, cx)
                }))
            });
            if let Some(job) = opening
                && let Ok(handle) = job.await
            {
                previous = Some(handle.into());
            } else {
                // Retain access to the app if a display or the GPU disappears.
                cx.update(|cx| {
                    if let Some(tray) = cx.try_global::<Tray>() {
                        tray.icon.show_menu();
                    }
                });
            }
        }
    })
    .detach();
}

#[cfg(all(feature = "qa", debug_assertions))]
pub(in crate::ui) fn capture(out: std::path::PathBuf, cx: &mut App) -> gpui_kit::Task<()> {
    // Exercise the real transparent popup without creating or invoking a shell icon.
    let (tx, _rx) = async_channel::bounded(1);
    let entries = rows(tx);
    let colors = *cx.global::<popup::Colors>();
    let target = popup::tray_size(&entries);
    let bounds = Bounds::centered(None, target, cx);
    let opening = cx.open_window(
        WindowOptions {
            show: false,
            focus: false,
            ..options(bounds, None)
        },
        move |w, cx| popup::tray_panel(entries, colors, w, cx),
    );
    cx.spawn(async move |cx| {
        let panel: AnyWindowHandle = opening.await.unwrap().into();
        panel
            .update(cx, |_, w, _| crate::ui::qa::size_hidden(w, target))
            .unwrap();
        for _ in 0..80 {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(20))
                .await;
            let ready = panel
                .update(cx, |_, w, cx| {
                    assert!(!w.is_visible() && !w.is_window_active());
                    w.bounds_changed(cx);
                    let viewport = w.viewport_size();
                    if (viewport.width - target.width).abs() > px(1.)
                        || (viewport.height - target.height).abs() > px(1.)
                    {
                        return false;
                    }
                    assert!(popup::active(w, cx));
                    w.draw(cx).clear(cx);
                    w.draw(cx).clear(cx);
                    let frame = w.render_to_image().unwrap();
                    assert!(frame.pixels().any(|pixel| pixel[3] == 255));
                    for x in [0, frame.width() - 1] {
                        for y in [0, frame.height() - 1] {
                            assert_eq!(frame.get_pixel(x, y)[3], 0, "tray corner at {x},{y}");
                        }
                    }
                    frame.save(out.join("tray.png")).unwrap();
                    w.remove_window();
                    true
                })
                .unwrap();
            if ready {
                return;
            }
        }
        panic!("hidden tray panel never reached {target:?}");
    })
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    use gpui_kit::{Empty, TestAppContext};

    #[test]
    fn menu_stays_in_work_area_on_every_edge() {
        let work = Bounds::new(point(px(-1536.), px(-300.)), size(px(1536.), px(820.)));
        for (x, y) in [(-1550., -330.), (-40., -299.), (-12., 600.), (-1000., 10.)] {
            for need in [size(px(238.), px(286.)), size(px(2018.), px(900.))] {
                let panel = place(point(px(x), px(y)), work, need);
                assert!(panel.left() >= work.left() && panel.right() <= work.right());
                assert!(panel.top() >= work.top() && panel.bottom() <= work.bottom());
            }
        }
        let below = place(
            point(px(800.), px(20.)),
            Bounds::new(Point::default(), size(px(900.), px(700.))),
            size(px(245.), px(214.)),
        );
        assert_eq!(below.top(), px(20.));
    }

    #[gpui_kit::test]
    fn tray_panel_is_independent_and_dismisses_on_escape_or_selection(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let origin = cx.open_window(size(px(700.), px(500.)), |_, _| Empty);
        let colors = popup::Colors {
            paper: 0xf1f4fa,
            text: 0x202430,
            sub: 0x43506d,
            hover: 0xc9d8f0,
            accent: 0x355899,
            border: 0xc3cde1,
            danger: 0x982436,
        };
        let (tx, rx) = async_channel::bounded(2);
        for key in ["escape", "enter", "end enter"] {
            let entries = rows(tx.clone());
            let bounds = Bounds::new(point(px(20.), px(20.)), popup::tray_size(&entries));
            cx.update(|cx| {
                let opening = cx.open_window(options(bounds, None), move |w, cx| {
                    w.activate_window();
                    popup::tray_panel(entries, colors, w, cx)
                });
                cx.spawn(async move |_| {
                    opening.await.unwrap();
                })
                .detach();
            });
            cx.run_until_parked();
            assert_eq!(cx.windows().len(), 2);
            let flyout = cx
                .windows()
                .into_iter()
                .find(|w| w.window_id() != origin.window_id())
                .unwrap();
            cx.simulate_keystrokes(flyout, key);
            cx.run_until_parked();
            assert_eq!(cx.windows().len(), 1, "{key}");
            assert_eq!(cx.windows()[0].window_id(), origin.window_id());
            match key {
                "escape" => assert!(rx.is_empty()),
                "enter" => assert!(matches!(rx.try_recv(), Ok(Action::Open))),
                _ => assert!(matches!(rx.try_recv(), Ok(Action::Exit))),
            }
        }
    }
}
