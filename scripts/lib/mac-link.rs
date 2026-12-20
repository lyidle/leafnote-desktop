//! Host-side Cargo/rust-lld bridge. Only used for Windows -> macOS builds.
//! The generated Metal source uses the exact GPUI version in Cargo.lock.
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, exit};

fn main() {
    let driver = env::current_exe().expect("cross compiler path");
    let name = driver.file_stem().unwrap().to_str().unwrap();
    if matches!(name, "cc" | "cpp" | "ar") {
        let mut zig = Command::new(driver.with_file_name("ziglang").join("zig.exe"));
        let args = env::args_os().skip(1);
        if name == "ar" {
            zig.arg("ar").args(args);
        } else {
            let target = match env::var("LEAFNOTE_MAC_ARCH").unwrap().as_str() {
                "arm64" => "aarch64-macos.12.0",
                "x86_64" => "x86_64-macos.12.0",
                _ => panic!("unsupported Apple architecture"),
            };
            zig.args([if name == "cpp" { "c++" } else { "cc" }, "-target", target]);
            // cc-rs supplies clang's own target and minimum-version switches.
            zig.args(args.filter(|arg| {
                let s = arg.to_string_lossy();
                !s.starts_with("--target=") && !s.starts_with("-mmacosx-version-min=")
            }));
        }
        exit(zig.status().expect("run Zig").code().unwrap_or(1));
    }
    let mut args = env::args_os().skip(1).peekable();
    if !args
        .peek()
        .is_some_and(|s| s == "-flavor" || s.to_string_lossy().starts_with('@'))
    {
        // As RUSTC_WRAPPER, arrange for GPUI's host-gated shader generator
        // to have produced the include file before compiling the target.
        if env::var("CARGO_PKG_NAME").as_deref() == Ok("gpui_platform_apple")
            && let Some(dir) = env::var_os("OUT_DIR")
        {
            let file = PathBuf::from(dir).join("stitched_shaders.metal");
            let shader = fs::read(env::var_os("LEAFNOTE_METAL").unwrap()).unwrap();
            if fs::read(&file).ok().as_ref() != Some(&shader) {
                fs::write(file, shader).expect("place Metal shader in GPUI build directory");
            }
        }
        let compiler = args.next().expect("compiler");
        let status = Command::new(compiler).args(args).status().expect("rustc");
        exit(status.code().unwrap_or(1));
    }

    // Darwin lld tokenizes response files as Unix paths. Translate separators
    // inside the individual quoted arguments before feeding it the file.
    let mut lld = Command::new(env::var_os("LEAFNOTE_LLD").expect("linker"));
    for arg in args {
        let arg = arg.to_string_lossy();
        if let Some(path) = arg.strip_prefix('@') {
            let input = fs::read_to_string(path).expect("rustc linker arguments");
            let fixed = input.replace('\\', "/");
            let output = PathBuf::from(path).with_extension("darwin.rsp");
            fs::write(&output, fixed).expect("write corrected response");
            lld.arg(format!("@{}", output.display()));
        } else {
            lld.arg(arg.replace('\\', "/"));
        }
    }
    exit(lld.status().expect("run rust-lld").code().unwrap_or(1));
}
