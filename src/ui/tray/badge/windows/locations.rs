//! Locate only the current user's launch surfaces. Windows can redirect the
//! Start menu, the programs list and individual pinned shortcut roots.
use super::{fs, shell_api};
use shell_api::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_ImplicitAppShortcuts, FOLDERID_Programs,
            FOLDERID_QuickLaunch, FOLDERID_StartMenu, FOLDERID_UserPinned, KF_FLAG_DONT_VERIFY,
            SHGetKnownFolderPath,
        },
    },
    core::GUID,
};
use std::{
    collections::HashSet,
    ffi::OsString,
    os::windows::{ffi::OsStringExt, fs::MetadataExt},
    path::{Component, Path, PathBuf, Prefix},
};

fn known(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the shell allocates the wide path. Copy it before freeing the
    // buffer, without requiring the user's folder name to be UTF-8.
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None).ok()?;
        if p.is_null() {
            return None;
        }
        let path = OsString::from_wide(p.as_wide());
        CoTaskMemFree(Some(p.0.cast()));
        Some(PathBuf::from(path))
    }
}

pub(super) fn roots(pins_only: bool) -> Vec<(PathBuf, bool)> {
    let mut roots = Vec::new();
    for id in [FOLDERID_UserPinned, FOLDERID_ImplicitAppShortcuts] {
        if let Some(dir) = known(&id) {
            roots.push((dir, true));
        }
    }
    if !pins_only {
        for id in [FOLDERID_StartMenu, FOLDERID_Programs, FOLDERID_QuickLaunch] {
            if let Some(dir) = known(&id) {
                roots.push((dir, true));
            }
        }
        // Never descend into the user's personal folders on the Desktop.
        if let Some(dir) = known(&FOLDERID_Desktop) {
            roots.push((dir, false));
        }
    }
    roots
}

fn local_directory(path: &Path) -> bool {
    path.is_absolute()
        && matches!(path.components().next(), Some(Component::Prefix(p))
            if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        && path
            .ancestors()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .all(|p| {
                fs::symlink_metadata(p)
                    .is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x400 == 0)
            })
}

/// Test roots can be supplied without touching any real pins. A redirected
/// folder or an inaccessible shortcut must not stop the rest of the update.
pub(super) fn shortcuts(roots: Vec<(PathBuf, bool)>) -> Vec<PathBuf> {
    let mut pending: Vec<_> = roots
        .into_iter()
        .filter(|(p, _)| local_directory(p))
        .collect();
    let mut visited = HashSet::new();
    let mut files = Vec::new();
    while let Some((dir, recursive)) = pending.pop() {
        if !visited.insert(dir.clone()) {
            continue;
        }
        let Ok(items) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in items.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.file_attributes() & 0x400 != 0 {
                continue;
            }
            let path = entry.path();
            if recursive && meta.is_dir() {
                pending.push((path, true));
            } else if meta.is_file()
                && path
                    .extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("lnk"))
            {
                files.push(path);
            }
        }
    }
    files
}
