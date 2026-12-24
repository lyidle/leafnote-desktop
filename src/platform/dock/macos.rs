use super::{Anchor, Edge, Grip, Rect, Sample};
use anyhow::{Result, ensure};
use gpui_kit::{Window, WindowBackgroundAppearance};
use objc2::{
    class, msg_send,
    runtime::{AnyObject, Bool},
};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

// AppKit screen coordinates increase upwards. Negating the upper Y keeps
// secondary screens above and below the primary in a single coordinate space.
impl From<NSRect> for Rect {
    fn from(f: NSRect) -> Self {
        Self {
            left: f.origin.x.round() as i32,
            right: (f.origin.x + f.size.width).round() as i32,
            top: -(f.origin.y + f.size.height).round() as i32,
            bottom: -f.origin.y.round() as i32,
        }
    }
}
impl From<Rect> for NSRect {
    fn from(f: Rect) -> Self {
        Self::new(
            NSPoint::new(f.left as f64, -f.bottom as f64),
            NSSize::new(f.width() as f64, f.height() as f64),
        )
    }
}

// All calls are synchronous on the UI thread. Keep only plain geometry and
// styling between calls. Never store a raw NSView/NSWindow past a callback.
fn native(w: &Window) -> Result<(*mut AnyObject, *mut AnyObject)> {
    let RawWindowHandle::AppKit(h) = HasWindowHandle::window_handle(w)
        .map_err(|_| anyhow::anyhow!(crate::i18n::tr("窗口句柄不可用")))?
        .as_raw()
    else {
        anyhow::bail!(crate::i18n::tr("无法获取便签视图"))
    };
    let view = h.ns_view.as_ptr().cast::<AnyObject>();
    unsafe {
        let window: *mut AnyObject = msg_send![view, window];
        let layer: *mut AnyObject = msg_send![view, layer];
        ensure!(
            !window.is_null() && !layer.is_null(),
            crate::i18n::tr("无法获取便签窗口")
        );
        Ok((window, layer))
    }
}
fn work_area(window: *mut AnyObject) -> Option<Rect> {
    unsafe {
        let screen: *mut AnyObject = msg_send![window, screen];
        if screen.is_null() {
            return None;
        }
        let area: NSRect = msg_send![screen, visibleFrame];
        Some(area.into())
    }
}

pub fn sample(w: &Window, _: &gpui_kit::App) -> Option<Sample> {
    let (window, _) = native(w).ok()?;
    unsafe {
        let mini: Bool = msg_send![window, isMiniaturized];
        if mini.as_bool() {
            return None;
        }
        let frame: NSRect = msg_send![window, frame];
        let frame = Rect::from(frame);
        let p: NSPoint = msg_send![class!(NSEvent), mouseLocation];
        let buttons: usize = msg_send![class!(NSEvent), pressedMouseButtons];
        Some(Sample {
            frame,
            work: work_area(window)?,
            scale: 1.,
            pressed: buttons != 0,
            inside: frame.contains(p.x.floor() as i32, (-p.y).floor() as i32),
        })
    }
}

pub fn snap(w: &Window, _: Sample, a: Anchor) -> Result<()> {
    let (window, _) = native(w)?;
    let f: NSRect = a.frame.into();
    unsafe {
        let _: () = msg_send![window,setFrameOrigin:f.origin];
    }
    Ok(())
}

pub struct Fold {
    frame: Rect,
    min: NSSize,
    style: usize,
    shadow: Bool,
    radius: f64,
    corners: usize,
    masks: Bool,
}

pub fn prepare(w: &Window) -> Result<Fold> {
    let (window, layer) = native(w)?;
    unsafe {
        let frame: NSRect = msg_send![window, frame];
        let saved = Fold {
            frame: frame.into(),
            min: msg_send![window, contentMinSize],
            style: msg_send![window, styleMask],
            shadow: msg_send![window, hasShadow],
            radius: msg_send![layer, cornerRadius],
            corners: msg_send![layer, maskedCorners],
            masks: msg_send![layer, masksToBounds],
        };
        let existing: *mut AnyObject = msg_send![layer, mask];
        ensure!(
            existing.is_null(),
            crate::i18n::tr("便签正在进行系统窗口动画")
        );
        let _: () = msg_send![window,setContentMinSize:NSSize::new(1.,1.)];
        let _: () = msg_send![window,setStyleMask:0usize];
        let _: () = msg_send![window,setHasShadow:Bool::NO];
        w.set_background_appearance(WindowBackgroundAppearance::Transparent);
        Ok(saved)
    }
}

/// Keep the text layout stable during the transition. Only resize the actual
/// window for the resting grip so the surrounding desktop receives clicks.
pub fn clip(w: &Window, saved: &Fold, grip: Grip, parked: bool) -> Result<()> {
    let (window, layer) = native(w)?;
    unsafe {
        let flipped: Bool = msg_send![layer, isGeometryFlipped];
        // CACornerMask bits in order: minX/minY, maxX/minY, minX/maxY, maxX/maxY.
        let corners: usize = match grip.edge {
            Edge::Left => 0b1010,
            Edge::Right => 0b0101,
            Edge::Top if flipped.as_bool() => 0b1100,
            Edge::Top => 0b0011,
        };
        let transaction = class!(CATransaction);
        let _: () = msg_send![transaction, begin];
        let _: () = msg_send![transaction, setDisableActions:Bool::YES];
        let r = grip.rect;
        if parked {
            let _: () = msg_send![layer,setMask:std::ptr::null_mut::<AnyObject>()];
            let _: () = msg_send![layer,setMaskedCorners:corners];
            let _: () = msg_send![layer,setCornerRadius:grip.radius as f64];
            let _: () = msg_send![layer,setMasksToBounds:Bool::YES];
            let rect: NSRect = r.into();
            let _: () = msg_send![window,setFrame:rect,display:Bool::YES];
        } else {
            let f = saved.frame;
            let mut mask: *mut AnyObject = msg_send![layer, mask];
            if mask.is_null() {
                let _: () = msg_send![layer,setCornerRadius:0f64];
                let full: NSRect = f.into();
                let _: () = msg_send![window,setFrame:full,display:Bool::YES];
                mask = msg_send![class!(CALayer), layer];
                let black: *mut AnyObject = msg_send![class!(NSColor), blackColor];
                let color: *const CGColor = msg_send![black, CGColor];
                let _: () = msg_send![mask,setBackgroundColor:color];
                let _: () = msg_send![layer,setMask:mask];
            }
            let y = if flipped.as_bool() {
                r.top - f.top
            } else {
                f.bottom - r.bottom
            };
            let local = NSRect::new(
                NSPoint::new((r.left - f.left) as f64, y as f64),
                NSSize::new(r.width() as f64, r.height() as f64),
            );
            let _: () = msg_send![mask,setFrame:local];
            let _: () = msg_send![mask,setMaskedCorners:corners];
            let _: () = msg_send![mask,setCornerRadius:grip.radius as f64];
        }
        let _: () = msg_send![transaction, commit];
        Ok(())
    }
}
pub fn expand(w: &Window, saved: &Fold) -> Result<()> {
    let (window, layer) = native(w)?;
    let rect: NSRect = work_area(window)
        .map_or(saved.frame, |work| saved.frame.clamp_to(work))
        .into();
    unsafe {
        let _: () = msg_send![layer,setMask:std::ptr::null_mut::<AnyObject>()];
        let _: () = msg_send![layer,setCornerRadius:saved.radius];
        let _: () = msg_send![layer,setMaskedCorners:saved.corners];
        let _: () = msg_send![layer,setMasksToBounds:saved.masks];
        w.set_background_appearance(WindowBackgroundAppearance::Opaque);
        let _: () = msg_send![window,setStyleMask:saved.style];
        let _: () = msg_send![window,setTitlebarAppearsTransparent:Bool::YES];
        let _: () = msg_send![window,setTitleVisibility:1isize];
        let _: () = msg_send![window,setContentMinSize:saved.min];
        let _: () = msg_send![window,setHasShadow:saved.shadow];
        let _: () = msg_send![window,setFrame:rect,display:Bool::YES];
    }
    Ok(())
}
