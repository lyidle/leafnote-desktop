//! Keep the foreground tied to the caption, even if pointer capture or
//! activation changes between drawing the icon and the hover background.
#[cfg(any(windows, target_os = "linux"))]
use super::*;
use gpui_kit::component::TitleBar;

pub(crate) trait DesktopTitleBar {
    fn caption_buttons(self, foreground: u32) -> Self;
}

impl DesktopTitleBar for TitleBar {
    fn caption_buttons(self, foreground: u32) -> Self {
        #[cfg(any(windows, target_os = "linux"))]
        {
            self.window_controls(false).child(Buttons(foreground))
        }
        #[cfg(target_os = "macos")]
        {
            let _ = foreground;
            self
        }
    }
}

#[cfg(any(windows, target_os = "linux"))]
#[derive(IntoElement)]
struct Buttons(u32);

#[cfg(any(windows, target_os = "linux"))]
impl RenderOnce for Buttons {
    fn render(self, w: &mut Window, _: &mut App) -> impl IntoElement {
        use crate::i18n::tr;
        use gpui_kit::{
            base::TestSupportExt as _,
            component::{Icon, IconName, Sizable as _, TITLE_BAR_HEIGHT},
        };
        let controls = w.window_controls();
        let button = |id: &'static str, name: &'static str, area, icon, tint: u32| {
            // The enclosing bar registers its Drag hitbox first. Occlude it so
            // Windows sees the caption button (including native Snap Layouts).
            let button = row()
                .id(id)
                .test_support()
                .role(Role::Button)
                .aria_label(name)
                .occlude()
                .window_control_area(area)
                .h_full()
                .w(TITLE_BAR_HEIGHT)
                .flex_shrink_0()
                .justify_center()
                .text_color(rgb(self.0))
                .hover(move |s| s.bg(rgba((tint << 8) | 0x25)))
                .active(move |s| s.bg(rgba((tint << 8) | 0x42)))
                .child(Icon::new(icon).small());
            // Route client (touch/accessibility) and non-client clicks once.
            // Consume both phases before the drag region or native fallback.
            button
                .on_mouse_down(MouseButton::Left, |_, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(move |_, w, cx| {
                    cx.stop_propagation();
                    #[cfg(windows)]
                    activate(id, w);
                    #[cfg(target_os = "linux")]
                    match id {
                        "minimize" => w.minimize_window(),
                        "maximize" | "restore" => w.zoom_window(),
                        _ => {
                            let view = w.root::<gpui_kit::base::Root>().flatten().and_then(|r| {
                                r.read(cx).view().clone().downcast::<crate::ui::Room>().ok()
                            });
                            if let Some(view) = view {
                                view.update(cx, |v, cx| v.close_requested(w, cx));
                            } else {
                                w.remove_window();
                            }
                        }
                    }
                })
        };
        let mut group = row().h_full().flex_shrink_0();
        if controls.minimize {
            group = group.child(button(
                "minimize",
                tr("最小化"),
                WindowControlArea::Min,
                IconName::WindowMinimize,
                self.0,
            ));
        }
        if controls.maximize {
            let (id, name, icon) = if w.is_maximized() {
                ("restore", tr("还原"), IconName::WindowRestore)
            } else {
                ("maximize", tr("最大化"), IconName::WindowMaximize)
            };
            group = group.child(button(id, name, WindowControlArea::Max, icon, self.0));
        }
        group.child(button(
            "close",
            tr("关闭窗口"),
            WindowControlArea::Close,
            IconName::WindowClose,
            0xf23e48,
        ))
    }
}

#[cfg(windows)]
fn activate(id: &str, w: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        PostMessageW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE, WM_SYSCOMMAND,
    };
    // Defer to the same close handler as Alt+F4, including unsaved changes,
    // tray preferences and the installer's in-progress guard.
    if let Ok(handle) = HasWindowHandle::window_handle(w)
        && let RawWindowHandle::Win32(win) = handle.as_raw()
    {
        // GPUI's Windows zoom() always maximizes. Use the restore command
        // when the same button is clicked again.
        let command = match id {
            "minimize" => SC_MINIMIZE,
            "restore" => SC_RESTORE,
            "maximize" => SC_MAXIMIZE,
            _ => SC_CLOSE,
        };
        unsafe {
            PostMessageW(win.hwnd.get() as _, WM_SYSCOMMAND, command as usize, 0);
        }
    }
}
