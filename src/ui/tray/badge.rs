//! The installer and all live icons use the same shape. The grayscale
//! component is glyph coverage, independent of the outer alpha mask.
use super::Tray;
use gpui_kit::App;
use image::{
    RgbaImage,
    imageops::{FilterType, resize},
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[derive(Default)]
pub(super) struct Badge {
    color: Option<u32>,
    pending: Option<gpui_kit::Task<()>>,
}

fn tinted(color: u32) -> RgbaImage {
    let mut mask = image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/badge.png")))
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
fn scaled(icon: &RgbaImage, n: u32) -> RgbaImage {
    resize(icon, n, n, FilterType::Triangle)
}
fn png(icon: &RgbaImage) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    icon.write_to(&mut out, image::ImageFormat::Png)
        .expect("in-memory badge");
    out.into_inner()
}

// Neither a shortcut's name nor its creator determines ownership. Only
// normal files directly on the desktop can be considered, never symlinks.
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
    pub(in crate::ui) fn update(&mut self, color: u32, w: &gpui_kit::Window, cx: &App) {
        if self.0 != Some(color) && cx.has_global::<Tray>() {
            self.0 = Some(color);
            self.1.replace(&tinted(color), w);
        }
    }
}

pub(in crate::ui) fn sync(color: u32, cx: &mut App) {
    let Some(tray) = cx.try_global::<Tray>() else {
        return;
    };
    let mut state = tray.badge.borrow_mut();
    if state.color == Some(color) {
        return;
    }
    state.color = Some(color);
    let small = tinted(color);
    let tray_pixels = scaled(&small, 32);
    if let Ok(native) = tray_icon::Icon::from_rgba(tray_pixels.into_raw(), 32, 32) {
        let _ = tray.icon.set_icon(Some(native));
    }
    #[cfg(target_os = "macos")]
    macos::dock(&png(&small));

    // Collapse rapid changes. No file enumeration while the color picker
    // is dragged. No persistent background timer or desktop watcher.
    state.pending = Some(cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(320))
            .await;
        let current = cx.update(|cx| {
            cx.try_global::<Tray>()
                .is_some_and(|t| t.badge.borrow().color == Some(color))
        });
        if !current || cfg!(test) || std::env::var_os("APP_SKIP_DESKTOP_SYNC").is_some() {
            return;
        }
        cx.background_executor()
            .spawn(async move {
                static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
                let Ok(_guard) = WRITE.lock() else {
                    return;
                };
                let Some(dirs) = directories::UserDirs::new() else {
                    return;
                };
                let Some(dir) = dirs.desktop_dir() else {
                    return;
                };
                let Ok(exe) = std::env::current_exe() else {
                    return;
                };
                #[cfg(windows)]
                if let Some(cache) =
                    directories::ProjectDirs::from("dev", "", env!("CARGO_PKG_NAME"))
                {
                    windows::refresh(dir, &exe, cache.cache_dir(), &small);
                }
                #[cfg(target_os = "macos")]
                macos::refresh(dir, &exe, &png(&small));
            })
            .await;
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn theme_changes_color_but_not_shape_or_alpha() {
        let a = tinted(0x5264dc);
        let b = tinted(0xf1d199);
        assert!(a.pixels().zip(b.pixels()).all(|(x, y)| x[3] == y[3]));
        assert!(a.pixels().any(|p| p.0 == [82, 100, 220, 255]));
        assert!(b.pixels().any(|p| p.0 == [241, 209, 153, 255]));
        assert!(b.pixels().any(|p| p.0 == [16, 19, 26, 255]));
        assert!(a.pixels().any(|p| p[3] == 0));
    }
}
