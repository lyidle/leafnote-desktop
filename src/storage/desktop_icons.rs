//! A Windows shortcut keeps an absolute reference to its icon. Keep those
//! files outside normal cache eviction, even while the application is closed.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

const REPARSE: u32 = 0x400;
const PREFIX: &str = concat!(env!("CARGO_PKG_NAME"), "-");
const HEADER: &[u8] = &[0, 0, 1, 0, 7, 0];

fn directory(root: &Path, create: bool) -> Option<PathBuf> {
    if !root.is_absolute() {
        return None;
    }
    let dir = root.join("desktop-icons");
    // Do not follow a redirected parent, even to create an empty folder.
    for part in dir.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if create
            && fs::symlink_metadata(part).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            fs::create_dir(part).ok()?;
        }
        let meta = fs::symlink_metadata(part).ok()?;
        if !meta.is_dir() || meta.file_attributes() & REPARSE != 0 {
            return None;
        }
    }
    Some(dir)
}

fn name(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    format!("{PREFIX}{:x}.ico", digest)
}

fn contents(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.file_attributes() & REPARSE != 0 || meta.len() > 512 * 1024 {
        return None;
    }
    fs::read(path).ok()
}

pub(crate) fn store(root: &Path, bytes: &[u8]) -> Option<PathBuf> {
    let dir = directory(root, true)?;
    let dest = dir.join(name(bytes));
    if fs::symlink_metadata(&dest).is_ok() {
        return (contents(&dest)? == bytes).then_some(dest);
    }
    let mut f = tempfile::NamedTempFile::new_in(&dir).ok()?;
    f.write_all(bytes).ok()?;
    f.persist_noclobber(&dest).ok()?;
    Some(dest)
}

/// Only called on full removal. A changed icon, foreign file or link stays put.
pub(crate) fn release(root: &Path) {
    let Some(dir) = directory(root, false) else {
        return;
    };
    let Ok(files) = fs::read_dir(&dir) else {
        return;
    };
    for file in files.flatten() {
        let leaf = file.file_name();
        if let Some(key) = leaf.to_str()
            && key.starts_with(PREFIX)
            && key.ends_with(".ico")
            && let Some(bytes) = contents(&file.path())
            && bytes.starts_with(HEADER)
            && name(&bytes) == key
        {
            let _ = fs::remove_file(file.path());
        }
    }
    let _ = fs::remove_dir(&dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuse_variant_and_release_only_unchanged_product_icons() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let one = store(dir, HEADER).unwrap();
        assert_eq!(store(dir, HEADER).unwrap(), one);
        let two = store(dir, &[HEADER, b"alternate"].concat()).unwrap();
        let user_icon = one.with_file_name("mine.ico");
        fs::copy(&one, &user_icon).unwrap();
        fs::write(&two, "replacement").unwrap();
        assert!(store(dir, &[HEADER, b"alternate"].concat()).is_none());
        release(dir);
        assert!(!one.exists());
        assert_eq!(fs::read(two).unwrap(), b"replacement");
        assert_eq!(fs::read(user_icon).unwrap(), HEADER);
    }

    #[test]
    fn full_uninstall_leaves_no_empty_icon_directory() {
        let root = tempfile::tempdir().unwrap();
        let icon = store(root.path(), HEADER).unwrap();
        release(root.path());
        assert!(!icon.parent().unwrap().exists());
    }
}
