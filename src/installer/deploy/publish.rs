//! Publish program files without ever swapping or merging a data directory.
use super::*;

pub(super) fn install(stage: tempfile::TempDir, dest: &Path, retained: bool) -> Result<()> {
    if !retained {
        files::exclusive(stage.path(), dest).context(tr("无法写入程序目录"))?;
        let _ = stage.keep();
        return Ok(());
    }
    publish_entries(stage.path(), dest)
}

#[cfg(target_os = "macos")]
fn identity(path: &Path) -> Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        (meta.is_file() || meta.is_dir()) && storage::normal_path(path)? == path,
        tr("安装路径已改变")
    );
    Ok((meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn identity(path: &Path) -> Result<files::FileId> {
    Ok(files::inspect(path)?.context(tr("安装路径已改变"))?.1)
}

fn publish_entries(stage: &Path, dest: &Path) -> Result<()> {
    let mut entries = fs::read_dir(stage)?.collect::<std::io::Result<Vec<_>>>()?;
    // Keep the installation undiscoverable until both binaries (on macOS,
    // both complete signed bundles) have arrived. Never overwrite a late file.
    entries.sort_by_key(|item| (item.file_name() == RECEIPT, item.file_name()));
    let mut published = Vec::new();
    let result = (|| {
        for item in entries {
            let from = item.path();
            let to = dest.join(item.file_name());
            ensure!(
                item.file_name() != "data" && files::directory(dest)?,
                tr("安装路径已改变")
            );
            let id = identity(&from)?;
            files::exclusive(&from, &to).context(tr("无法写入程序目录"))?;
            published.push((from, to, id));
        }
        Ok(())
    })();
    if result.is_err() {
        for (from, to, id) in published.into_iter().rev() {
            ensure!(
                files::directory(dest)? && identity(&to)? == id,
                tr("安装路径已改变")
            );
            files::exclusive(&to, &from).context(tr("无法写入程序目录"))?;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_late_collision_restores_the_staged_files_and_never_touches_user_data() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let parent = storage::normal_path(temp.path())?;
        let stage = parent.join("stage");
        let dest = parent.join("dest");
        fs::create_dir(&stage)?;
        fs::create_dir_all(dest.join("data"))?;
        fs::write(dest.join("data/keep"), b"mine")?;
        fs::write(stage.join("app"), b"app")?;
        fs::write(stage.join(RECEIPT), b"new")?;
        fs::write(dest.join(RECEIPT), b"late")?;
        assert!(publish_entries(&stage, &dest).is_err());
        assert_eq!(fs::read(dest.join(RECEIPT))?, b"late");
        assert_eq!(fs::read(dest.join("data/keep"))?, b"mine");
        assert_eq!(fs::read(stage.join("app"))?, b"app");
        assert!(!dest.join("app").exists());
        Ok(())
    }
}
