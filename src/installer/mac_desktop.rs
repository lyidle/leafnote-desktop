//! A Finder shortcut is an optional, independently styled Finder alias to the installed application.
//! Its path is derived locally. Never trust a path from an installation receipt.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const BUNDLE: &str = "LeafNote.app";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct LinkId {
    device: u64,
    inode: u64,
    created: u128,
}

fn matches(expected: LinkId, actual: LinkId, target: &Path, current: &Path) -> bool {
    expected == actual && current.as_os_str() == target.as_os_str()
}

fn link_path(desktop: &Path) -> io::Result<PathBuf> {
    if !desktop.is_absolute() || !fs::symlink_metadata(desktop)?.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(desktop.join(BUNDLE))
}

#[cfg(target_os = "macos")]
fn path() -> io::Result<PathBuf> {
    let user = directories::UserDirs::new().ok_or(io::ErrorKind::NotFound)?;
    link_path(user.desktop_dir().ok_or(io::ErrorKind::NotFound)?)
}

#[cfg(target_os = "macos")]
fn identity(file: &Path) -> io::Result<Option<LinkId>> {
    use std::os::unix::fs::MetadataExt;
    match fs::symlink_metadata(file) {
        Ok(meta) if meta.is_file() => Ok(Some(LinkId {
            device: meta.dev(),
            inode: meta.ino(),
            created: meta
                .created()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos()),
        })),
        Ok(_) => Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(target_os = "macos")]
fn alias_target(file: &Path) -> io::Result<PathBuf> {
    use objc2_foundation::{NSURL, NSURLBookmarkResolutionOptions as Options};
    let url = NSURL::from_file_path(file).ok_or(io::ErrorKind::InvalidInput)?;
    NSURL::URLByResolvingAliasFileAtURL_options_error(
        &url,
        Options::WithoutUI | Options::WithoutMounting,
    )
    .map_err(|e| io::Error::other(e.to_string()))?
    .to_file_path()
    .ok_or(io::ErrorKind::InvalidData.into())
}

#[cfg(target_os = "macos")]
fn publish_alias(file: &Path, target: &Path) -> io::Result<()> {
    use objc2_foundation::{NSURL, NSURLBookmarkCreationOptions as Options};
    // A Finder alias has its own icon metadata. Never attach a custom
    // icon to a symlink, which could write through to the signed bundle.
    let dest = NSURL::from_file_path(target).ok_or(io::ErrorKind::InvalidInput)?;
    let data = dest
        .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            Options::SuitableForBookmarkFile,
            None,
            None,
        )
        .map_err(|e| io::Error::other(e.to_string()))?;
    let stage = tempfile::tempdir_in(file.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let tmp = stage.path().join(BUNDLE);
    let url = NSURL::from_file_path(&tmp).ok_or(io::ErrorKind::InvalidInput)?;
    NSURL::writeBookmarkData_toURL_options_error(&data, &url, 0)
        .map_err(|e| io::Error::other(e.to_string()))?;
    if alias_target(&tmp)? != target {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // An atomic no-clobber publish, preserving the bookmark's attributes.
    fs::hard_link(tmp, file)
}

#[cfg(target_os = "macos")]
pub(super) struct Pending {
    file: PathBuf,
    target: PathBuf,
    pub(super) id: LinkId,
    committed: bool,
}

#[cfg(target_os = "macos")]
impl Pending {
    fn create(file: PathBuf, target: PathBuf) -> io::Result<Self> {
        publish_alias(&file, &target)?;
        let id = identity(&file)?.ok_or(io::ErrorKind::NotFound)?;
        Ok(Self {
            file,
            target,
            id,
            committed: false,
        })
    }
    pub(super) fn commit(mut self) {
        self.committed = true;
    }
}

#[cfg(target_os = "macos")]
impl Drop for Pending {
    fn drop(&mut self) {
        if !self.committed {
            let _ = unlink(&self.file, &self.target, self.id);
        }
    }
}

#[cfg(target_os = "macos")]
pub(super) fn prepare(dir: &Path) -> io::Result<Pending> {
    Pending::create(path()?, dir.join(BUNDLE))
}

#[cfg(target_os = "macos")]
fn unlink(file: &Path, target: &Path, id: LinkId) -> io::Result<()> {
    if let Some(actual) = identity(file)?
        && id == actual
        && matches(id, actual, target, &alias_target(file)?)
    {
        fs::remove_file(file)?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn remove(dir: &Path, id: Option<LinkId>) -> io::Result<()> {
    if let Some(id) = id {
        unlink(&path()?, &dir.join(BUNDLE), id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_recorded_link_to_this_installation_is_owned() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let file = link_path(temp.path())?;
        assert_eq!(file.parent(), Some(temp.path()));
        fs::write(&file, "other")?;
        assert!(link_path(&file).is_err());
        assert!(link_path(Path::new("Desktop")).is_err());
        let id = LinkId {
            device: 1,
            inode: 4,
            created: 9,
        };
        let stored = serde_json::from_slice(&serde_json::to_vec(&id)?)?;
        let target = temp.path().join("Apps").join(BUNDLE);
        assert!(matches(id, stored, &target, &target));
        assert!(!matches(id, stored, &target, &file));
        for other in [
            LinkId { device: 2, ..id },
            LinkId { inode: 3, ..id },
            LinkId { created: 5, ..id },
        ] {
            assert!(!matches(id, other, &target, &target));
        }
        assert_eq!(fs::read_to_string(file)?, "other");
        Ok(())
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn install_rolls_back_and_never_overwrites_a_replacement() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let file = link_path(temp.path())?;
        let target = temp.path().join("Apps").join(BUNDLE);
        fs::create_dir_all(&target)?;
        let create = || Pending::create(file.clone(), target.clone());
        drop(create()?);
        assert!(!file.exists());
        let first = create()?;
        let id = first.id;
        first.commit();
        assert!(create().is_err());
        assert_eq!(alias_target(&file)?, target);
        unlink(&file, &target, id)?;
        assert!(!file.exists());
        let changed = create()?;
        fs::remove_file(&file)?;
        fs::write(&file, "replacement")?;
        drop(changed);
        assert!(create().is_err());
        assert_eq!(fs::read_to_string(file)?, "replacement");
        Ok(())
    }
}
