//! The installer and all live icons use the same shape. The grayscale
//! component is glyph coverage, independent of the outer alpha mask.
use super::Tray;
use gpui_kit::App;
use image::RgbaImage;
use std::sync::{Arc, OnceLock, Weak};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[derive(Default)]
struct Icons(std::cell::RefCell<Badge>);
impl gpui_kit::Global for Icons {}

#[derive(Default)]
struct Badge {
    #[cfg(windows)]
    pins: Option<gpui_kit::Task<()>>,
    variant: Option<Arc<Variant>>,
    pending: Option<gpui_kit::Task<()>>,
}

struct Variant {
    color: u32,
    // Cache only the current variant, including for newly pinned shortcuts.
    file: OnceLock<Vec<u8>>,
}

impl Variant {
    fn new(color: u32) -> Self {
        Self {
            color,
            file: OnceLock::new(),
        }
    }
    fn bytes(&self) -> &[u8] {
        self.file.get_or_init(|| {
            #[cfg(windows)]
            {
                windows::ico(self.color)
            }
            #[cfg(target_os = "macos")]
            {
                png(&tinted(self.color, 256))
            }
        })
    }
}

fn tinted(color: u32, size: u32) -> RgbaImage {
    let bytes: &[u8] = match size {
        16 => include_bytes!(concat!(env!("OUT_DIR"), "/badge-16.png")),
        24 => include_bytes!(concat!(env!("OUT_DIR"), "/badge-24.png")),
        32 => include_bytes!(concat!(env!("OUT_DIR"), "/badge-32.png")),
        48 => include_bytes!(concat!(env!("OUT_DIR"), "/badge-48.png")),
        64 => include_bytes!(concat!(env!("OUT_DIR"), "/badge-64.png")),
        128 => include_bytes!(concat!(env!("OUT_DIR"), "/badge-128.png")),
        256 => include_bytes!(concat!(env!("OUT_DIR"), "/badge-256.png")),
        _ => unreachable!("invalid icon size"),
    };
    let mut mask = image::load_from_memory(bytes)
        .expect("bundled brand mask")
        .into_rgba8();
    let fg = crate::domain::tones::on_color(color);
    for pixel in mask.pixels_mut() {
        let t = u32::from(pixel[0]);
        for (v, bit) in pixel.0[..3].iter_mut().zip([16u32, 8, 0]) {
            *v = ((((color >> bit) & 255) * (255 - t) + ((fg >> bit) & 255) * t + 127) / 255) as u8;
        }
    }
    mask
}
fn png(icon: &RgbaImage) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    icon.write_to(&mut out, image::ImageFormat::Png)
        .expect("in-memory badge");
    out.into_inner()
}

#[cfg(target_os = "macos")]
fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|ty| ty.is_file()))
        .map(|e| e.path())
}

// Each sticky owns its pair of native icon handles. Closing a second
// window or changing its profile must not free another window's icons.
#[cfg(windows)]
#[derive(Default)]
pub(in crate::ui) struct WindowIcon(Option<u32>, windows::Caption);
#[cfg(windows)]
impl WindowIcon {
    pub(in crate::ui) fn update(&mut self, color: u32, w: &gpui_kit::Window, _cx: &App) {
        if self.0 != Some(color) {
            self.0 = Some(color);
            self.1.replace(color, w);
        }
    }
}

pub(in crate::ui) fn sync(color: u32, cx: &mut App) {
    if !cx.has_global::<Icons>() {
        cx.set_global(Icons::default());
    }
    let mut state = cx.global::<Icons>().0.borrow_mut();
    if state.variant.as_ref().is_some_and(|v| v.color == color) {
        return;
    }
    let variant = Arc::new(Variant::new(color));
    if let Some(tray) = cx.try_global::<Tray>()
        && let Ok(native) = tray_icon::Icon::from_rgba(tinted(color, 32).into_raw(), 32, 32)
    {
        let _ = tray.icon.set_icon(Some(native));
    }
    #[cfg(target_os = "macos")]
    macos::dock(variant.bytes());

    state.pending = Some(queue(Arc::downgrade(&variant), false, cx));
    state.variant = Some(variant);
}

// Recheck the small set of pins when returning from the shell. This also
// covers a shortcut created after the user last changed the palette.
#[cfg(windows)]
pub(in crate::ui) fn observe_pins(w: &mut gpui_kit::Window, cx: &mut crate::ui::Cx) {
    cx.observe_window_activation(w, |_, w, cx| {
        if w.is_window_active()
            && let Some(icons) = cx.try_global::<Icons>()
        {
            let mut state = icons.0.borrow_mut();
            if let Some(variant) = &state.variant {
                state.pins = Some(queue(Arc::downgrade(variant), true, cx));
            }
        }
    })
    .detach();
}

// Collapse rapid changes before accessing the shell. No periodic scans.
fn queue(variant: Weak<Variant>, _pins_only: bool, cx: &App) -> gpui_kit::Task<()> {
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(340))
            .await;
        if cfg!(test) || std::env::var_os("APP_SKIP_DESKTOP_SYNC").is_some() {
            return;
        }
        cx.background_executor()
            .spawn(async move {
                static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
                let Ok(_guard) = WRITE.lock() else {
                    return;
                };
                // A newer theme may have won while waiting for the shell.
                let Some(variant) = variant.upgrade() else {
                    return;
                };
                let Ok(exe) = std::env::current_exe() else {
                    return;
                };
                #[cfg(windows)]
                if let Ok(root) = crate::storage::data_dir() {
                    windows::refresh(_pins_only, &exe, &root, &variant);
                }
                #[cfg(target_os = "macos")]
                macos::refresh(&exe, variant.bytes());
            })
            .await;
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn theme_changes_color_but_not_shape_or_alpha() {
        let a = tinted(0x5264dc, 256);
        let b = tinted(0xf1d199, 256);
        assert!(a.pixels().zip(b.pixels()).all(|(x, y)| x[3] == y[3]));
        assert!(a.pixels().any(|p| p.0 == [82, 100, 220, 255]));
        assert!(b.pixels().any(|p| p.0 == [241, 209, 153, 255]));
        assert!(b.pixels().any(|p| p.0 == [16, 19, 26, 255]));
        assert!(a.pixels().any(|p| p[3] == 0));
    }
}
