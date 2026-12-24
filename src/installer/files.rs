//! Mutating setup paths must never traverse an alias, including a junction
//! above an otherwise ordinary file. A missing leaf is different from a link.
use super::*;
use std::{io, path::Component};

const UNSAFE: &str = "路径已重定向或文件归属不明，已停止操作";

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    ensure!(!meta.is_symlink(), tr(UNSAFE));
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            tr(UNSAFE)
        );
    }
    Ok(Some(meta))
}

pub(super) fn directory(dir: &Path) -> Result<bool> {
    ensure!(dir.is_absolute(), tr(UNSAFE));
    ensure!(
        !dir.components().any(|p| matches!(p, Component::ParentDir)),
        tr(UNSAFE)
    );
    #[cfg(windows)]
    ensure!(
        dir.components().all(|p| match p {
            Component::Normal(name) => name
                .to_str()
                .is_some_and(|s| !s.contains(':') && !s.ends_with([' ', '.'])),
            _ => true,
        }),
        tr(UNSAFE)
    );
    let mut path = PathBuf::new();
    for part in dir.components() {
        match part {
            Component::RootDir => {}
            #[cfg(windows)]
            Component::Prefix(prefix) if matches!(prefix.kind(), std::path::Prefix::Disk(_)) => {}
            Component::Normal(name) => {
                path.push(name);
                let Some(meta) = metadata(&path)? else {
                    return Ok(false);
                };
                ensure!(meta.is_dir(), tr(UNSAFE));
                continue;
            }
            _ => anyhow::bail!(tr(UNSAFE)),
        }
        path.push(part);
    }
    ensure!(storage::normal_path(dir)? == dir, tr(UNSAFE));
    Ok(true)
}

pub(crate) fn regular(path: &Path) -> Result<Option<fs::Metadata>> {
    Ok(inspect(path)?.map(|(meta, _)| meta))
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct FileId(u64, u64);

pub(super) fn inspect(path: &Path) -> Result<Option<(fs::Metadata, FileId)>> {
    if !directory(path.parent().context(tr(UNSAFE))?)? {
        return Ok(None);
    }
    let Some(meta) = metadata(path)? else {
        return Ok(None);
    };
    ensure!(
        meta.is_file() && storage::normal_path(path)? == path,
        tr(UNSAFE)
    );
    #[cfg(windows)]
    let id = {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let file = fs::File::open(path)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: file stays open and info is a writable structure of the expected size.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error().into());
        }
        ensure!(info.nNumberOfLinks == 1, tr(UNSAFE));
        FileId(
            info.dwVolumeSerialNumber.into(),
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        )
    };
    #[cfg(unix)]
    let id = {
        use std::os::unix::fs::MetadataExt;
        ensure!(meta.nlink() == 1, tr(UNSAFE));
        FileId(meta.dev(), meta.ino())
    };
    Ok(Some((meta, id)))
}

#[cfg(not(target_os = "linux"))]
pub(super) fn create_directory(path: &Path) -> Result<()> {
    if !directory(path)? {
        fs::create_dir_all(path)?;
        ensure!(directory(path)?, tr(UNSAFE));
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn exclusive(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both strings are NUL terminated and live across the call.
    // Neither REPLACE_EXISTING nor COPY_ALLOWED is set.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn exclusive(from: &Path, to: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both path buffers are valid C strings until rename returns.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
