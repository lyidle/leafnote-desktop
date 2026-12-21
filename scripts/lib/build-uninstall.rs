//! Build the small, separate launcher with the same target toolchain as Cargo.
use std::{env, path::Path, process::Command};

const SOURCE: &str = "scripts/lib/uninstall.rs";

// winresource always prints Cargo linker directives. Capture them in a child
// build script so the launcher's icon and VERSIONINFO never enter the app.
pub fn resource_job(out: &Path) -> bool {
    if env::args_os().nth(1).as_deref() != Some("--uninstall-resources".as_ref()) {
        return false;
    }
    winresource::WindowsResource::new()
        .set_resource_file(out.join("uninstall.rc").to_str().unwrap())
        .compile_for("uninstall")
        .expect("compile Uninstall.exe resources");
    true
}

// File properties use the same product and wizard strings as the application.
fn write_resources(out: &Path, app: &str, product: &str, title: &str) {
    use std::{fmt::Write, fs};
    unsafe extern "system" {
        fn LocaleNameToLCID(name: *const u16, flags: u32) -> u32;
    }
    fn row<'a>(table: &'a str, key: &str) -> std::str::Split<'a, char> {
        table
            .lines()
            .find(|line| line.split_once('\t').is_some_and(|(k, _)| k == key))
            .unwrap_or_else(|| panic!("missing launcher property {key}"))
            .split('\t')
    }

    let launcher = fs::read_to_string("locales/launcher.tsv").unwrap();
    let installer = fs::read_to_string("locales/installer.tsv").unwrap();
    let tags = launcher.lines().next().unwrap().split('\t');
    let names = row(&launcher, product);
    let descriptions = row(&installer, title);
    let captions = row(&launcher, "关闭窗口");
    let icon = out
        .join(format!("{app}.ico"))
        .to_str()
        .unwrap()
        .replace('\\', "\\\\");
    let mut rc = format!("#pragma code_page(65001)\nLANGUAGE 0, 0\n1 ICON \"{icon}\"\n");
    let version = out.join("uninstall-version.rc");
    // Offline SDKs provide rc.exe without adding WinRes.h to INCLUDE.
    rc.push_str(
        r#"
#define DS_SETFONT 0x40
#define DS_CENTER 0x800
#define WS_POPUP 0x80000000
#define WS_CAPTION 0xc00000
#define WS_SYSMENU 0x80000
#define WS_MINIMIZEBOX 0x20000
#define WS_EX_APPWINDOW 0x40000
#define SS_NOPREFIX 0x80
#define ES_READONLY 0x800
#define ES_MULTILINE 4
#define ES_AUTOVSCROLL 0x40
#define WS_VSCROLL 0x200000
#define WS_TABSTOP 0x10000
#define BS_OWNERDRAW 11
"#,
    );
    for (((tag, name), description), close) in tags.zip(names).zip(descriptions).zip(captions) {
        if tag == "key" {
            continue;
        }
        let wide: Vec<_> = tag.encode_utf16().chain([0]).collect();
        let id = unsafe { LocaleNameToLCID(wide.as_ptr(), 0) } as u16;
        assert_ne!(id, 0, "invalid Windows locale: {tag}");
        writeln!(rc, "LANGUAGE {}, {}", id & 0x3ff, id >> 10).unwrap();
        // This report must be available even when the installed app is missing.
        // Dialog units follow the system font size. No secondary runtime is loaded.
        let caption = description.replace('"', "\"\"");
        let button = close.replace('"', "\"\"");
        writeln!(rc, r#"
81 DIALOGEX 0, 0, 286, 143
STYLE DS_SETFONT | DS_CENTER | WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX
EXSTYLE WS_EX_APPWINDOW
CAPTION "{caption}"
FONT 10, "Segoe UI"
BEGIN
    LTEXT "{caption}", 4, 14, 12, 258, 20, SS_NOPREFIX
    CONTROL "", 3, "EDIT", ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL | WS_VSCROLL | WS_TABSTOP, 14, 35, 258, 66
    CONTROL "{button}", 1, "BUTTON", BS_OWNERDRAW | WS_TABSTOP, 210, 112, 62, 21
END"#).unwrap();
        winresource::WindowsResource::new()
            .set_language(id)
            .set("ProductName", name)
            .set("CompanyName", app)
            .set("FileDescription", description)
            .set("OriginalFilename", "Uninstall.exe")
            .set("InternalName", "Uninstall")
            .write_resource_file(&version)
            .unwrap();
        rc.push_str(&fs::read_to_string(&version).unwrap());
    }
    fs::write(out.join("uninstall.rc"), rc).unwrap();
}

pub fn build(out: &Path, app: &str, product: &str, description: &str) {
    // The launcher uses an unquoted, fixed ASCII basename for argv[0].
    assert!(!app.is_empty() && app.bytes().all(|b| b.is_ascii_alphanumeric()));
    println!("cargo:rerun-if-changed=scripts/lib/build-uninstall.rs");
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-env-changed=RC_PATH");
    write_resources(out, app, product, description);
    let rc = Command::new(env::current_exe().unwrap())
        .arg("--uninstall-resources")
        .output()
        .expect("run the resource compiler");
    assert!(
        rc.status.success(),
        "Uninstall.exe resources failed:\n{}{}",
        String::from_utf8_lossy(&rc.stdout),
        String::from_utf8_lossy(&rc.stderr)
    );

    let mut rustc = Command::new(env::var_os("RUSTC").unwrap());
    rustc
        .arg(SOURCE)
        .arg("--target")
        .arg(env::var_os("TARGET").unwrap());
    if let Some(linker) = env::var_os("RUSTC_LINKER") {
        rustc
            .arg("-C")
            .arg(format!("linker={}", linker.to_str().unwrap()));
    }
    // Includes --sysroot for downloaded targets and the ARM64 rust-lld/SDK paths.
    let flags = env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    let status = rustc
        .args(flags.split('\x1f').filter(|flag| !flag.is_empty()))
        .env("UNINSTALL_APP", format!("{app}.exe"))
        .args([
            "--edition=2024",
            "-Cpanic=abort",
            "-Copt-level=s",
            "-Clto",
            "-Clink-arg=/NODEFAULTLIB",
            "-Clink-arg=/DEBUG:NONE",
            // Installed copies are compared byte-for-byte with the embedded image.
            "-Clink-arg=/Brepro",
            "-Clink-arg=/ENTRY:launch",
            "-Clink-arg=/MANIFEST:EMBED",
            "-Clink-arg=/MANIFESTUAC:level='asInvoker' uiAccess='false'",
        ])
        .arg(format!(
            "-Clink-arg={}",
            out.join("uninstall_res.res").display()
        ))
        .arg("-o")
        .arg(out.join("Uninstall.exe"))
        .status()
        .expect("run rustc for Uninstall.exe");
    assert!(
        status.success(),
        "Uninstall.exe compilation failed: {status}"
    );
}
