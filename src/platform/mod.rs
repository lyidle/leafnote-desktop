pub mod associations;
pub mod dock;
pub mod notices;
pub mod startup;
#[cfg(windows)]
use anyhow::Context as _;
use anyhow::Result;
use gpui_kit::Window;
#[cfg(not(target_os = "linux"))]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{path::Path, process::Command};

/// Identify this binary, even when the OS is emulating a different CPU.
pub fn build_target() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "Windows x64",
        ("windows", "x86") => crate::i18n::tr("Windows x86 · 32 位"),
        ("windows", "aarch64") => "Windows ARM64",
        ("macos", "aarch64") => crate::i18n::tr("macOS · Apple 芯片"),
        ("macos", "x86_64") => "macOS · Intel",
        ("linux", "x86_64") => "Linux x64",
        ("linux", "aarch64") => "Linux ARM64",
        (_, arch) => arch,
    }
}

pub fn reveal(path: &Path, inside: bool) -> Result<()> {
    anyhow::ensure!(path.try_exists()?, crate::i18n::tr("文件或目录不存在"));
    #[cfg(target_os = "linux")]
    {
        let folder = if inside {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        anyhow::ensure!(
            folder.is_absolute() && folder.is_dir(),
            crate::i18n::tr("文件或目录不存在")
        );
        Command::new("xdg-open").arg(folder).spawn()?;
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new(
            std::path::PathBuf::from(
                std::env::var_os("SystemRoot").context(crate::i18n::tr("系统目录不可用"))?,
            )
            .join("explorer.exe"),
        );
        if !inside {
            cmd.arg("/select,");
        }
        cmd.arg(path).spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("/usr/bin/open");
        if !inside {
            cmd.arg("-R");
        }
        cmd.arg(path).spawn()?;
    }
    Ok(())
}

/// SW_SHOWNOACTIVATE prevents activation only at the moment of showing the
/// window. A background test must also stay out of focus for later tab opens,
/// window closes, process messages and non-interactive position changes.
#[cfg(windows)]
pub(crate) fn background_window(w: &Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let Ok(handle) = HasWindowHandle::window_handle(w) else {
        return;
    };
    let RawWindowHandle::Win32(h) = handle.as_raw() else {
        return;
    };
    // SAFETY: this is the newly opened GPUI window owned by this UI thread.
    // Extended style bits are 32-bit values for both 32- and 64-bit windows.
    unsafe {
        let hwnd = h.hwnd.get() as _;
        let current = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongW(hwnd, GWL_EXSTYLE, (current | WS_EX_NOACTIVATE) as i32);
    }
}

#[cfg(target_os = "linux")]
pub fn pin(w: &mut Window, top: bool) -> Result<()> {
    crate::linux::above(w, top)
}

#[cfg(not(target_os = "linux"))]
pub fn pin(w: &mut Window, top: bool) -> Result<()> {
    let handle = HasWindowHandle::window_handle(w)
        .map_err(|_| anyhow::anyhow!(crate::i18n::tr("窗口句柄不可用")))?
        .as_raw();
    #[cfg(windows)]
    if let RawWindowHandle::Win32(handle) = handle {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        // HWND belongs to this GPUI window on the UI thread.
        let ok = unsafe {
            SetWindowPos(
                handle.hwnd.get() as _,
                if top { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if let RawWindowHandle::AppKit(handle) = handle {
        use objc2::{msg_send, runtime::AnyObject};
        // NSFloatingWindowLevel / NSNormalWindowLevel. AppKit is main-thread only.
        unsafe {
            let view = handle.ns_view.as_ptr().cast::<AnyObject>();
            let window: *mut AnyObject = msg_send![view, window];
            anyhow::ensure!(!window.is_null(), crate::i18n::tr("无法获取便签窗口"));
            let _: () = msg_send![window,setLevel:if top {3isize}else{0isize}];
        }
        return Ok(());
    }
    anyhow::bail!(crate::i18n::tr("窗口暂不支持置顶"))
}
#[cfg(windows)]
pub fn hidden(program: impl AsRef<std::ffi::OsStr>) -> Command {
    use std::os::windows::process::CommandExt as _;
    let mut c = Command::new(program);
    c.creation_flags(0x08000000);
    c
}
