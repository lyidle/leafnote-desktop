use super::*;
mod locations;
use ::windows as shell_api;
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use shell_api::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance,
            CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ,
        },
        UI::Shell::{
            IShellLinkW, SHCNE_UPDATEDIR, SHCNE_UPDATEITEM, SHCNF_FLUSHNOWAIT, SHCNF_PATHW,
            SHChangeNotify, SLGP_RAWPATH, ShellLink,
        },
    },
    core::{Interface, PCWSTR},
};
use std::{
    fs,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, HICON, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR,
    SendMessageW, WM_SETICON,
};

#[derive(Default)]
pub(super) struct Caption {
    hwnd: isize,
    icons: [HICON; 2],
}
impl Drop for Caption {
    fn drop(&mut self) {
        for handle in self.icons {
            if !handle.is_null() {
                // Only release the two handles we created. WM_SETICON can
                // return shared application resources, never free those.
                unsafe {
                    DestroyIcon(handle);
                }
            }
        }
    }
}
impl Caption {
    pub(super) fn replace(&mut self, color: u32, window: &Window) {
        let icons = [24, 64].map(|side| {
            let bytes = png(&tinted(color, side));
            // SAFETY: PNG icon data remains valid throughout the call.
            unsafe {
                CreateIconFromResourceEx(
                    bytes.as_ptr(),
                    bytes.len() as u32,
                    1,
                    0x30000,
                    side as i32,
                    side as i32,
                    LR_DEFAULTCOLOR,
                )
            }
        });
        let mut next = Self { hwnd: 0, icons };
        if next.icons.iter().all(|h| !h.is_null()) && next.apply(window) {
            *self = next;
        }
    }
    pub(super) fn apply(&mut self, window: &Window) -> bool {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return false;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return false;
        };
        if self.hwnd == win.hwnd.get() {
            return true;
        }
        self.hwnd = win.hwnd.get();
        for (size, icon) in [ICON_SMALL, ICON_BIG].into_iter().zip(self.icons) {
            // SAFETY: same-thread window, icons are owned by the active tray.
            unsafe {
                SendMessageW(self.hwnd as _, WM_SETICON, size as usize, icon as isize);
            }
        }
        true
    }
}

pub(super) fn ico(color: u32) -> Vec<u8> {
    let sizes = [16, 24, 32, 48, 64, 128, 256];
    let mut bytes = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = vec![];
    let start = 6 + 16 * sizes.len();
    for n in sizes {
        let frame = png(&tinted(color, n));
        bytes.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        bytes.extend((frame.len() as u32).to_le_bytes());
        bytes.extend(((start + data.len()) as u32).to_le_bytes());
        data.extend(frame);
    }
    bytes.extend(data);
    bytes
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn same_file_name(name: &[u16], exe: &Path) -> bool {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    let Some(end) = name.iter().position(|v| *v == 0) else {
        return false;
    };
    let mut expanded = Vec::new();
    let path = if name[..end].contains(&(b'%' as u16)) {
        expanded.resize(32768, 0u16);
        // Shell links created manually may contain an environment variable.
        // Expand it locally, without invoking Resolve or opening the target.
        let len = unsafe {
            windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW(
                name.as_ptr(),
                expanded.as_mut_ptr(),
                expanded.len() as u32,
            )
        } as usize;
        if len == 0 || len > expanded.len() {
            return false;
        }
        &expanded[..len - 1]
    } else {
        &name[..end]
    };
    let requested = PathBuf::from(OsString::from_wide(path));
    // Reject unrelated, relative or network shortcuts without resolving
    // their targets. Only canonicalize a local candidate with our path.
    if !requested.is_absolute() || !requested.as_os_str().eq_ignore_ascii_case(exe.as_os_str()) {
        return false;
    }
    fs::canonicalize(&requested).is_ok_and(|p| fs::canonicalize(exe).is_ok_and(|e| p == e))
}

fn stamp(path: &Path) -> Option<(u64, u64, u64)> {
    let m = fs::symlink_metadata(path).ok()?;
    (m.is_file() && m.file_attributes() & 0x400 == 0 && m.file_size() <= 1024 * 1024).then_some((
        m.creation_time(),
        m.last_write_time(),
        m.file_size(),
    ))
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
fn init() -> Option<Apartment> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .or_else(|_| CoInitializeEx(None, COINIT_MULTITHREADED).ok())
            .ok()
            .map(|_| Apartment)
    }
}

fn load(path: &Path) -> shell_api::core::Result<(IShellLinkW, IPersistFile)> {
    // Never call Resolve: the raw target suffices, and we must not ask the
    // shell to find missing executables or display a prompt.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(PCWSTR(wide(path).as_ptr()), STGM_READ)?;
        Ok((link, file))
    }
}

pub(super) fn refresh(pins_only: bool, exe: &Path, cache: &Path, variant: &Variant) {
    let Some(_apartment) = init() else { return };
    update_links(locations::roots(pins_only), exe, cache, variant);
}

fn update_links(roots: Vec<(PathBuf, bool)>, exe: &Path, cache: &Path, variant: &Variant) {
    let mut icon = None;
    let mut changed = std::collections::HashSet::new();
    let mut target = vec![0u16; 32768];
    for path in locations::shortcuts(roots) {
        let Some(before) = stamp(&path) else { continue };
        let Ok((link, store)) = load(&path) else {
            continue;
        };
        target[0] = 0;
        // SAFETY: all buffers live through these synchronous COM calls on
        // the current apartment. Leave all non-icon properties untouched.
        unsafe {
            if link
                .GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
                .is_err()
                || !same_file_name(&target, exe)
            {
                continue;
            }
            if icon.is_none() {
                icon =
                    crate::storage::desktop_icons::store(cache, variant.bytes()).map(|p| wide(&p));
            }
            let Some(ico) = icon.as_ref() else {
                return;
            };
            let mut old = vec![0u16; 32768];
            let mut index = 0;
            if link.GetIconLocation(&mut old, &mut index).is_ok()
                && old.starts_with(ico)
                && index == 0
            {
                continue;
            }
            let name = wide(&path);
            if link.SetIconLocation(PCWSTR(ico.as_ptr()), 0).is_ok()
                && stamp(&path) == Some(before)
                && store.Save(PCWSTR(name.as_ptr()), true).is_ok()
            {
                if let Some(parent) = path.parent() {
                    changed.insert(parent.to_owned());
                }
                SHChangeNotify(
                    SHCNE_UPDATEITEM,
                    SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
                    Some(name.as_ptr().cast()),
                    None,
                );
            }
        }
    }
    // Notify each affected menu once. Preserve Explorer's global cache and pin order.
    for dir in changed {
        let name = wide(&dir);
        unsafe {
            SHChangeNotify(
                SHCNE_UPDATEDIR,
                SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
                Some(name.as_ptr().cast()),
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_matches_target_not_name_preserves_arguments_and_skips_other_apps()
    -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let desk = root.path().join("桌面测试");
        fs::create_dir(&desk)?;
        let cache = root.path().join("cache");
        let exe = std::env::current_exe()?;
        let manual = desk.join("手动 renamed.lnk");
        let second = desk.join("Player.LNK");
        let unrelated = desk.join("other.lnk");
        let start = root.path().join("Start Menu");
        let programs = start.join("Programs");
        let pinned = root.path().join("User Pinned");
        let implicit = pinned.join("ImplicitAppShortcuts");
        let menu = programs.join("Tools").join("Manual shortcut.lnk");
        let taskbar = pinned.join("TaskBar").join("renamed.lnk");
        let start_pin = pinned.join("StartMenu").join("Pinned.lnk");
        let app_pin = implicit.join("123").join("Alias.lnk");
        let private = desk.join("Notes").join("Keep.lnk");
        for path in [&menu, &taskbar, &start_pin, &app_pin, &private] {
            fs::create_dir_all(path.parent().unwrap())?;
        }
        let roots = vec![
            (desk.clone(), false),
            (start, true),
            (pinned, true),
            (programs, true),
            (implicit, true),
        ];
        let _apartment = init().expect("test COM");
        let params = wide(Path::new("--my-custom-arguments"));
        unsafe {
            for (path, target) in [
                (&manual, &exe),
                (&second, &exe),
                (&menu, &exe),
                (&taskbar, &exe),
                (&start_pin, &exe),
                (&app_pin, &exe),
                (&private, &exe),
                (&unrelated, &exe.with_file_name("other.exe")),
            ] {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(PCWSTR(wide(target).as_ptr()))?;
                link.SetWorkingDirectory(PCWSTR(wide(&desk).as_ptr()))?;
                link.SetArguments(PCWSTR(params.as_ptr()))?;
                link.cast::<IPersistFile>()?
                    .Save(PCWSTR(wide(path).as_ptr()), true)?;
            }
        }
        assert_eq!(locations::shortcuts(roots.clone()).len(), 7);
        let untouched = fs::read(&private)?;
        let original = fs::read(&unrelated)?;
        let mut previous = vec![];
        for color in [0x634ede, 0xa23857] {
            let variant = Variant::new(color);
            let expected = ico(color);
            update_links(roots.clone(), &exe, &cache, &variant);
            let state = fs::read(&manual)?;
            assert_ne!(state, previous);
            assert_eq!(fs::read(&private)?, untouched);
            for path in [&manual, &second, &menu, &taskbar, &start_pin, &app_pin] {
                let (link, _) = load(path)?;
                let mut args = [0; 512];
                let mut wd = [0; 1024];
                let mut name = vec![0; 32768];
                let mut index = -1;
                unsafe {
                    link.GetArguments(&mut args)?;
                    link.GetWorkingDirectory(&mut wd)?;
                    link.GetIconLocation(&mut name, &mut index)?;
                }
                assert_eq!(index, 0);
                assert!(args.starts_with(&params));
                assert!(wd.starts_with(&wide(&desk)));
                let end = name.iter().position(|v| *v == 0).unwrap();
                let file = PathBuf::from(String::from_utf16(&name[..end])?);
                assert!(file.starts_with(&cache));
                assert_eq!(fs::read(file)?, expected);
            }
            update_links(roots.clone(), &exe, &cache, &variant);
            assert_eq!(fs::read(&manual)?, state);
            previous = state;
            assert_eq!(fs::read(&unrelated)?, original);
        }
        Ok(())
    }
}
