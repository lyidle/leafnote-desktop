use super::*;
use anyhow::Context;
use std::ptr::{null, null_mut};
use windows_sys::Win32::UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL};
use winreg::{
    RegKey,
    enums::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
};
mod handler;
mod registration;
use registration::Registration;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn query(ext: &str, kind: ASSOCSTR) -> Option<String> {
    let name = wide(&format!(".{ext}"));
    let mut n = 0;
    // SAFETY: null output requests the required UTF-16 length, including NUL.
    unsafe {
        AssocQueryStringW(
            ASSOCF_NOTRUNCATE | ASSOCF_INIT_IGNOREUNKNOWN,
            kind,
            name.as_ptr(),
            null(),
            null_mut(),
            &mut n,
        );
    }
    if !(2..=32768).contains(&n) {
        return None;
    }
    let mut buf = vec![0_u16; n as usize];
    // SAFETY: buf contains exactly n UTF-16 units and both buffers live through the call.
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_NOTRUNCATE | ASSOCF_INIT_IGNOREUNKNOWN,
            kind,
            name.as_ptr(),
            null(),
            buf.as_mut_ptr(),
            &mut n,
        )
    };
    if hr != 0 {
        return None;
    }
    let s = String::from_utf16(&buf[..buf.iter().position(|c| *c == 0)?]).ok()?;
    (!s.is_empty()).then_some(s)
}

/// A new extension can be registered without displacing any current app.
/// Fail closed on a denied query and when even a machine-level mapping exists.
fn unclaimed(ext: &str) -> bool {
    if query(ext, ASSOCSTR_PROGID).is_some() || query(ext, ASSOCSTR_EXECUTABLE).is_some() {
        return false;
    }
    RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey(format!(".{ext}"))
        .and_then(|k| k.get_raw_value(""))
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

fn status(exe: &Path, reg: &Registration, ext: &'static str) -> Status {
    let target = query(ext, ASSOCSTR_EXECUTABLE);
    let ours = match target.as_deref() {
        Some(p) => {
            p.to_lowercase() == exe.to_string_lossy().to_lowercase()
                || crate::storage::normal_path(Path::new(p)).is_ok_and(|path| path == exe)
        }
        None => {
            query(ext, ASSOCSTR_PROGID).is_some_and(|id| id.eq_ignore_ascii_case(&reg.prog_id(ext)))
                && reg.registered(ext)
        }
    };
    // The view resolves our name in its current UI language.
    let current = if ours
        || target
            .as_deref()
            .and_then(|p| Path::new(p).file_name())
            .is_some_and(|name| name.eq_ignore_ascii_case("OpenWith.exe"))
    {
        None
    } else {
        query(ext, ASSOCSTR_FRIENDLYAPPNAME).or_else(|| {
            Some(
                Path::new(target.as_deref()?)
                    .file_stem()?
                    .to_string_lossy()
                    .into_owned(),
            )
        })
    };
    Status {
        extensions: vec![ext],
        current,
        ours,
        registered: reg.registered(ext),
    }
}

pub(super) fn inspect(exe: &Path) -> Result<Vec<Status>> {
    let reg = Registration::new(exe)?;
    Ok(EXTENSIONS
        .iter()
        .map(|ext| status(exe, &reg, ext))
        .collect())
}

fn notify() {
    // SAFETY: SHCNE_ASSOCCHANGED has no item payload.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST | SHCNF_FLUSH,
            null(),
            null(),
        );
    }
}

const DEFAULTS: &str = "ms-settings:defaultapps";
fn settings_url(name: &str, build: u32) -> String {
    if build >= 22000 {
        // Our per-user name contains only ASCII letters, digits and dots.
        format!("{DEFAULTS}?registeredAppUser={name}")
    } else {
        DEFAULTS.to_owned()
    }
}
fn launch(uri: &str) -> bool {
    let url = wide(uri);
    // SAFETY: the URI is a fixed Windows settings scheme with a path digest.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            windows_sys::w!("open"),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    (result as isize) > 32
}

fn pending(changes: &Changes, mut ours: impl FnMut(&'static str) -> bool) -> Extensions {
    let mut result = Extensions::new();
    for &ext in &changes.bind {
        if !ours(ext) {
            result.push(ext);
        }
    }
    for &ext in &changes.release {
        if ours(ext) {
            result.push(ext);
        }
    }
    result
}

fn apply(exe: &Path, reg: &Registration, changes: &Changes) -> Result<Extensions> {
    if reg
        .change(changes, false)
        .context(crate::i18n::tr("未能注册打开方式"))?
    {
        notify();
    }
    for &ext in &changes.bind {
        if !status(exe, reg, ext).ours {
            handler::request(exe, ext)?;
        }
    }
    // Re-read the effective handler. An existing system default takes
    // precedence over file-type registration, even for an elevated process.
    Ok(pending(changes, |ext| status(exe, reg, ext).ours))
}

pub(super) fn request(exe: &Path, changes: &Changes) -> Result<String> {
    let reg = Registration::new(exe)?;
    let unresolved = apply(exe, &reg, changes)?;
    if unresolved.is_empty() {
        return Ok(crate::i18n::tr("已核对所选后缀的打开方式").into());
    }
    let build = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"Software\Microsoft\Windows NT\CurrentVersion")
        .and_then(|key| key.get_value::<String, _>("CurrentBuildNumber"))
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let uri = if unresolved.iter().any(|e| reg.registered(e)) {
        settings_url(&reg.name, build)
    } else {
        DEFAULTS.to_owned()
    };
    ensure!(
        launch(&uri) || (uri != DEFAULTS && launch(DEFAULTS)),
        crate::i18n::tr("已注册打开方式，请在 Windows 的「设置 → 应用 → 默认应用」中选择墨页")
    );
    Ok(crate::i18n::tf(
        "请在 Windows 中确认 {0}，返回后会自动核对。",
        &[&label(&unresolved)],
    ))
}

pub(super) fn unregister(exe: &Path, extensions: &[&'static str]) -> Result<()> {
    let reg = Registration::new(exe)?;
    if reg.change(
        &Changes {
            release: extensions.to_vec(),
            ..Default::default()
        },
        true,
    )? {
        notify();
    }
    Ok(())
}

pub(super) fn forget(exe: &Path, ext: &'static str) -> Result<String> {
    let reg = Registration::new(exe)?;
    ensure!(
        !status(exe, &reg, ext).ours,
        crate::i18n::tr("请先在系统中选择其他默认应用")
    );
    unregister(exe, &[ext])?;
    Ok(crate::i18n::tf(
        "已从 .{0} 的打开方式中移除此处的墨页",
        &[&ext],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unresolved_choices_require_the_system_ui() {
        let changes = Changes {
            bind: vec!["md", "mdown"],
            release: vec!["txt"],
        };
        assert!(pending(&changes, |ext| ext != "txt").is_empty());
        assert_eq!(pending(&changes, |ext| ext != "mdown"), ["mdown", "txt"]);
    }

    #[test]
    fn settings_links_follow_windows_version() {
        assert_eq!(settings_url("LeafNote.abc", 19045), DEFAULTS);
        assert_eq!(
            settings_url("LeafNote.abc", 26100),
            "ms-settings:defaultapps?registeredAppUser=LeafNote.abc"
        );
    }
    #[test]
    fn querying_shell_is_read_only_and_covers_each_supported_extension() -> Result<()> {
        let exe = crate::storage::normal_path(&std::env::current_exe()?)?;
        let rows = inspect(&exe)?;
        assert_eq!(rows.len(), EXTENSIONS.len());
        for row in rows {
            assert!(!row.ours && !row.registered);
            assert!(row.current.as_deref().is_none_or(|s| !s.contains('\0')));
        }
        Ok(())
    }
}
