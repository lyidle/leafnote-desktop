use super::{Anchor, Edge, Grip, Rect, Sample};
use anyhow::{Result, ensure};
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
        WindowsAndMessaging::*,
    },
};

pub struct Fold;

fn handle(w: &Window) -> Option<HWND> {
    let RawWindowHandle::Win32(h) = HasWindowHandle::window_handle(w).ok()?.as_raw() else {
        return None;
    };
    Some(h.hwnd.get() as _)
}
impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

pub fn sample(w: &Window, _: &gpui_kit::App) -> Option<Sample> {
    let h = handle(w)?;
    // The GPUI client excludes DWM's invisible resize margin. Do all hit
    // testing in screen space and include the margin only in the native calls.
    unsafe {
        if IsIconic(h) != 0 || IsZoomed(h) != 0 || IsWindowVisible(h) == 0 {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut r = RECT::default();
        let mut origin = POINT::default();
        let mut pointer = POINT::default();
        if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) == 0
            || GetClientRect(h, &mut r) == 0
            || ClientToScreen(h, &mut origin) == 0
        {
            return None;
        }
        // A non-input desktop has no system pointer. An isolated smoke
        // window there can only receive synthetic, window-local hover events.
        let has_pointer = GetCursorPos(&mut pointer) != 0;
        if !has_pointer && crate::ui::activate_on_open() {
            return None;
        }
        let frame = Rect::from(r).at(origin.x, origin.y);
        Some(Sample {
            frame,
            work: info.rcWork.into(),
            scale: w.scale_factor(),
            pressed: GetAsyncKeyState(VK_LBUTTON.into()) < 0
                || GetAsyncKeyState(VK_RBUTTON.into()) < 0,
            inside: has_pointer && frame.contains(pointer.x, pointer.y),
        })
    }
}

// Hidden QA windows do not participate in pointer hit testing or snapping.
// Measure their own client rectangle without moving a window on the desktop.
#[cfg(all(feature = "qa", debug_assertions))]
impl Sample {
    pub(crate) fn offscreen(w: &Window) -> Self {
        let h = handle(w).unwrap();
        let mut r = RECT::default();
        let mut origin = POINT::default();
        unsafe {
            assert_eq!(IsWindowVisible(h), 0);
            assert_ne!(GetClientRect(h, &mut r), 0);
            assert_ne!(ClientToScreen(h, &mut origin), 0);
        }
        let frame = Rect::from(r).at(origin.x, origin.y);
        Self {
            frame,
            work: frame,
            scale: w.scale_factor(),
            pressed: false,
            inside: false,
        }
    }
}

fn outer(w: &Window) -> Result<(HWND, Rect)> {
    let h = handle(w).ok_or_else(|| anyhow::anyhow!(crate::i18n::tr("窗口句柄不可用")))?;
    let mut r = RECT::default();
    ensure!(
        unsafe { GetWindowRect(h, &mut r) } != 0,
        crate::i18n::tr("无法读取便签窗口位置")
    );
    Ok((h, r.into()))
}

pub fn snap(w: &Window, sample: Sample, anchor: Anchor) -> Result<()> {
    let (h, r) = outer(w)?;
    let x = r.left + anchor.frame.left - sample.frame.left;
    let y = r.top + anchor.frame.top - sample.frame.top;
    ensure!(
        unsafe {
            SetWindowPos(
                h,
                std::ptr::null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        } != 0,
        crate::i18n::tr("无法移动便签窗口")
    );
    Ok(())
}

// Make the rounded rectangle longer on the outside, then intersect it with
// the grip's bounds. Only the two corners facing the desktop remain round.
// CreateRoundRectRgn excludes one extra pixel at the right and bottom edges.
fn region(grip: Grip, outer: Rect) -> Result<HRGN> {
    let mut r = grip.rect;
    r = r.at(r.left - outer.left, r.top - outer.top);
    let mut rounded = r;
    let radius = grip.radius;
    match grip.edge {
        Edge::Left => rounded.left -= radius,
        Edge::Top => rounded.top -= radius,
        Edge::Right => rounded.right += radius,
    }
    unsafe {
        let shape = CreateRoundRectRgn(
            rounded.left,
            rounded.top,
            rounded.right + 1,
            rounded.bottom + 1,
            2 * radius,
            2 * radius,
        );
        ensure!(!shape.is_null(), crate::i18n::tr("无法创建便签圆角"));
        let clip = CreateRectRgn(r.left, r.top, r.right, r.bottom);
        let valid = !clip.is_null() && CombineRgn(shape, shape, clip, RGN_AND) != RGN_ERROR;
        if !clip.is_null() {
            DeleteObject(clip);
        }
        if !valid {
            DeleteObject(shape);
            anyhow::bail!(crate::i18n::tr("无法创建便签边条"));
        }
        Ok(shape)
    }
}

pub fn prepare(w: &Window) -> Result<Fold> {
    outer(w)?;
    Ok(Fold)
}

pub fn clip(w: &Window, _: &Fold, grip: Grip, _: bool) -> Result<()> {
    let (h, r) = outer(w)?;
    let shape = region(grip, r)?;
    unsafe {
        // SetWindowRgn takes ownership on success. This leaves the original
        // window dimensions and the editor's layout/scroll position alone.
        if SetWindowRgn(h, shape, 1) == 0 {
            DeleteObject(shape);
            anyhow::bail!(crate::i18n::tr("无法收起便签"));
        }
    }
    Ok(())
}

pub fn expand(w: &Window, _: &Fold) -> Result<()> {
    let (h, _) = outer(w)?;
    ensure!(
        unsafe { SetWindowRgn(h, std::ptr::null_mut(), 1) } != 0,
        crate::i18n::tr("无法展开便签")
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_two_inner_corners_are_rounded_on_each_edge() {
        let outer = Rect {
            left: -820,
            top: 80,
            right: -220,
            bottom: 580,
        };
        for scale in [1., 1.25, 1.5, 2.] {
            for edge in [Edge::Left, Edge::Top, Edge::Right] {
                let sample = Sample {
                    frame: outer,
                    work: outer,
                    scale,
                    pressed: false,
                    inside: false,
                };
                let grip = sample.grip(Anchor { edge, frame: outer }, Default::default());
                let r = grip.rect;
                let (x, y) = (r.left - outer.left, r.top - outer.top);
                let (end_x, end_y) = (x + r.width() - 1, y + r.height() - 1);
                let shape = region(grip, outer).unwrap();
                unsafe {
                    let test = |x, y| PtInRegion(shape, x, y) != 0;
                    let corners = [
                        test(x, y),
                        test(end_x, y),
                        test(x, end_y),
                        test(end_x, end_y),
                    ];
                    let center = test((x + end_x) / 2, (y + end_y) / 2);
                    let edges = [
                        test(x - 1, y),
                        test(x, end_y + 1),
                        test(end_x + 1, y),
                        test(end_x, y - 1),
                    ];
                    DeleteObject(shape);
                    assert!(center && !edges.into_iter().any(|b| b));
                    assert_eq!(
                        corners,
                        match edge {
                            Edge::Left => [true, false, true, false],
                            Edge::Top => [true, true, false, false],
                            Edge::Right => [false, true, false, true],
                        },
                        "{edge:?} at {scale}"
                    );
                }
            }
        }
    }
}
