#[path = "src/i18n/build.rs"]
mod catalog;
#[cfg(windows)]
#[path = "scripts/lib/build-uninstall.rs"]
mod uninstaller;
use std::{env, fs, path::PathBuf};
fn rounded(x: f32, y: f32, width: f32, height: f32, r: f32) -> bool {
    let dx = (x.abs() - width / 2. + r).max(0.);
    let dy = (y.abs() - height / 2. + r).max(0.);
    dx * dx + dy * dy <= r * r
}
fn icon(n: u32) -> Vec<u8> {
    render_icon(n, false)
}
pub fn render_icon(n: u32, mask: bool) -> Vec<u8> {
    let mut pixels = Vec::new();
    let steps = if n > 256 { 2 } else { 5 };
    for y in 0..n {
        for x in 0..n {
            let mut value = [0u32; 4];
            for j in 0..steps {
                for i in 0..steps {
                    let x = (x as f32 + (i as f32 + 0.5) / steps as f32) / n as f32 - 0.5;
                    let y = (y as f32 + (j as f32 + 0.5) / steps as f32) / n as f32 - 0.5;
                    if !rounded(x, y, 0.94, 0.94, 0.255) {
                        continue;
                    }
                    // A folded page and a leaf cut out of its lower corner.
                    let page = rounded(x, y, 0.51, 0.59, 0.058) && x - y < 0.409;
                    let fold = x > 0.10 && y < -0.135;
                    let line = rounded(x + 0.046, y + 0.085, 0.245, 0.035, 0.018)
                        || rounded(x + 0.085, y + 0.005, 0.165, 0.035, 0.018);
                    let u = (x - 0.051 + y - 0.105) * 0.707;
                    let v = (x - 0.051 - (y - 0.105)) * 0.707;
                    let leaf = u.abs() < 0.09 * (1.0 - (v / 0.162).powi(2));
                    let color = if mask {
                        if page && fold {
                            [172; 3]
                        } else if page && !line && !leaf {
                            [255; 3]
                        } else {
                            [0; 3]
                        }
                    } else if page && fold {
                        [180, 214, 255]
                    } else if page && !line && !leaf {
                        [255, 255, 255]
                    } else {
                        [
                            68 + (22. * (0.5 - y)) as u32,
                            82 + (60. * (0.5 - y)) as u32,
                            211 + (25. * (0.5 - y)) as u32,
                        ]
                    };
                    for idx in 0..3 {
                        value[idx] += color[idx];
                    }
                    value[3] += 1;
                }
            }
            for c in &value[..3] {
                pixels.push((c / value[3].max(1)) as u8);
            }
            pixels.push((value[3] * 255 / (steps * steps)) as u8);
        }
    }
    let mut bytes = vec![];
    {
        let mut e = png::Encoder::new(&mut bytes, n, n);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&pixels).unwrap();
    }
    bytes
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    #[cfg(windows)]
    if uninstaller::resource_job(&out) {
        return;
    }
    println!("cargo:rerun-if-changed=src/i18n/build.rs");
    // Avoid resizing images in the middle of a theme transition.
    for size in [16, 24, 32, 48, 64, 128, 256] {
        fs::write(
            out.join(format!("badge-{size}.png")),
            render_icon(size, true),
        )
        .unwrap();
    }
    fs::write(out.join("tray.png"), icon(32)).unwrap();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        fs::write(out.join("app-linux.png"), icon(256)).unwrap();
    }
    catalog::generate(&out);
    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        if env::var("PROFILE").as_deref() == Ok("release") {
            // Match the stripped release profile for both MSVC and rust-lld.
            println!("cargo:rustc-link-arg=/DEBUG:NONE");
            println!("cargo:rustc-link-arg=/OPT:REF,ICF");
        }
        // GPUI already supplies the main manifest. The unpacker must also
        // request the caller's token, including on 32-bit Windows.
        if env::var_os("CARGO_FEATURE_PACKED_SETUP").is_some() {
            println!("cargo:rustc-link-arg-bin=leafnote-setup=/MANIFEST:EMBED");
            println!(
                "cargo:rustc-link-arg-bin=leafnote-setup=/MANIFESTUAC:level='asInvoker' uiAccess='false'"
            );
        }
        let sizes = [16, 24, 32, 48, 64, 128, 256];
        let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
        let mut offset = 6 + sizes.len() as u32 * 16;
        let mut images = Vec::new();
        for n in sizes {
            let image = icon(n);
            ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
            ico.extend((image.len() as u32).to_le_bytes());
            ico.extend(offset.to_le_bytes());
            offset += image.len() as u32;
            images.extend(image);
        }
        ico.extend(images);
        let path = out.join("LeafNote.ico");
        fs::write(&path, ico).unwrap();
        winresource::WindowsResource::new()
            .set_resource_file(out.join("leafnote.rc").to_str().unwrap())
            .compile()
            .unwrap();
        uninstaller::build(&out, "LeafNote", "墨页", "墨页卸载向导");
    }
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        let dir = out.join("LeafNote.iconset");
        fs::create_dir_all(&dir).unwrap();
        for n in [16, 32, 128, 256, 512] {
            for factor in [1, 2] {
                let variant = if factor == 2 { "@2x" } else { "" };
                fs::write(
                    dir.join(format!("icon_{n}x{n}{variant}.png")),
                    icon(n * factor),
                )
                .unwrap();
            }
        }
    }
}
