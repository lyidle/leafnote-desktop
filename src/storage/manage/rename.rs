//! Rename exactly one selected item in its current directory, without replacing
//! an existing destination. Never open a note just to change its name.
use super::*;

#[derive(Clone)]
pub struct Rename {
    item: FileInfo,
    library: PathBuf,
}

impl Rename {
    pub fn inspect(root: &Path, path: &Path, data: &Path, external_note: bool) -> Result<Self> {
        let library = normal_path(root)?;
        let data = normal_path(data)?;
        let item = info(path)?;
        ensure!(path == normal_path(path)?, Message::new("文件路径已重定向"));
        ensure!(
            path != library
                && (path.starts_with(&library)
                    || (external_note && !item.dir && index::supported(path))),
            Message::new("请选择笔记库内的文件或文件夹")
        );
        ensure!(
            !data.starts_with(path)
                && (!path.starts_with(&data) || path.starts_with(data.join("Notes")))
                && !normal_path(&std::env::current_exe()?)?.starts_with(path),
            Message::new("不能重命名应用程序或数据目录")
        );
        Ok(Self { item, library })
    }

    pub fn source(&self) -> &Path {
        &self.item.path
    }
    pub fn folder(&self) -> bool {
        self.item.dir
    }

    pub fn destination(&self, name: &str) -> Result<PathBuf> {
        let name = name.trim();
        let from = self.source();
        ensure!(
            index::valid_leaf(name),
            Message::new("请输入有效的名称，不能使用路径或系统保留名")
        );
        let new = if self.folder() {
            from.with_file_name(name)
        } else if index::supported(from) {
            from.with_file_name(index::safe_name(name, from)?)
        } else {
            let mut to = from.with_file_name(name);
            if to.extension().is_none()
                && let Some(ext) = from.extension()
            {
                to.set_extension(ext);
            }
            to
        };
        ensure!(
            new.parent() == from.parent(),
            Message::new("只能在原文件夹内重命名")
        );
        if new.try_exists()? {
            ensure!(
                normal_path(&new)? == from,
                Message::new("该名称已被使用，请换一个名称")
            );
        }
        Ok(new)
    }

    pub fn apply(&self, root: &Path, target: &Path) -> Result<()> {
        let source = self.source();
        ensure!(
            root == self.library
                && source.parent() == target.parent()
                && normal_path(source)? == source
                && self.item == info(source)?,
            Message::new("原项目或目录已更改，请刷新后重试")
        );
        if source != target {
            move_exclusive(source, target)
                .with_context(|| Message::new("无法重命名，请检查名称、文件占用和写入权限"))?;
        }
        Ok(())
    }
}

#[cfg(windows)]
pub(super) fn move_exclusive(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (from, to) = (wide(from), wide(to));
    // Neither replace an existing name nor fall back to a cross-volume copy.
    // Both strings are nul-terminated and live until the call returns.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn move_exclusive(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // RENAME_EXCL denies an existing target, including a race after validation.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn move_exclusive(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // Both paths live through the call. The kernel enforces no replacement atomically.
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub(super) fn move_exclusive(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_checks_root_links_names_content_and_destination_races() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = normal_path(tmp.path())?;
        let data = create_folder(&root, &root, "data")?;
        let dir = create_folder(&root, &root, "小路")?;
        let note = dir.join("清晨.markdown");
        fs::write(&note, "随笔")?;
        let inspect = |p: &Path| Rename::inspect(&root, p, &data, false);
        assert!(inspect(&root).is_err() && inspect(&data).is_err());
        let plan = inspect(&note)?;
        for name in ["..", "AUX", "../其他", "1.exe", "新:名"] {
            assert!(plan.destination(name).is_err());
        }
        let new = plan.destination("日出")?;
        assert_eq!(new, dir.join("日出.markdown"));
        fs::write(&new, "保留")?;
        assert!(plan.apply(&root, &new).is_err());
        assert_eq!(fs::read_to_string(&new)?, "保留");
        assert_eq!(fs::read_to_string(&note)?, "随笔");
        let other = plan.destination("改名.md")?;
        fs::write(&note, "外部写入")?;
        assert!(plan.apply(&root, &other).is_err());
        let item = inspect(&dir)?;
        let to = item.destination("路上.2026")?;
        item.apply(&root, &to)?;
        assert_eq!(fs::read_to_string(to.join("清晨.markdown"))?, "外部写入");
        Ok(())
    }
}
