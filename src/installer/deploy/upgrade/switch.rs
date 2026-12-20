//! Only allowlisted files move. Each move and its inverse fail if the
//! destination is occupied, even if it appeared after our last check.
use super::*;
use std::{collections::BTreeSet, time::SystemTime};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    id: files::FileId,
    size: u64,
    modified: SystemTime,
}

impl Identity {
    fn read(path: &Path) -> Result<Self> {
        let (meta, id) = files::inspect(path)?.context(tr("安装目录已改变"))?;
        ensure!(meta.len() <= 128 * 1024 * 1024, tr("安装记录已改变"));
        #[cfg(windows)]
        ensure!(!meta.permissions().readonly(), tr("无法写入程序目录"));
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::MetadataExt;
            // SAFETY: geteuid takes no arguments and cannot fail.
            ensure!(
                meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o6022 == 0,
                tr("应用文件已重定向")
            );
        }
        Ok(Self {
            id,
            size: meta.len(),
            modified: meta.modified()?,
        })
    }

    fn verify(self, path: &Path) -> Result<()> {
        ensure!(Self::read(path)? == self, tr("安装记录已改变"));
        Ok(())
    }
}

// File IDs survive a rename. They cannot detect a same-size in-place edit
// with the timestamp restored, so never discard or restore by ID alone.
#[derive(Clone, Copy)]
pub(super) struct Stamp {
    identity: Identity,
    digest: [u8; 32],
}

impl Stamp {
    pub(super) fn read(path: &Path) -> Result<Self> {
        let identity = Identity::read(path)?;
        let mut file = fs::File::open(path)?.take(identity.size + 1);
        let mut digest = Sha256::new();
        ensure!(
            io::copy(&mut file, &mut digest)? == identity.size,
            tr("安装记录已改变")
        );
        identity.verify(path)?;
        Ok(Self {
            identity,
            digest: digest.finalize().into(),
        })
    }

    fn verify(self, path: &Path) -> Result<()> {
        self.identity.verify(path)?;
        let now = Self::read(path)?;
        ensure!(
            now.identity == self.identity && now.digest == self.digest,
            tr("安装记录已改变")
        );
        Ok(())
    }

    fn remove(self, path: &Path) -> Result<()> {
        self.verify(path)?;
        fs::remove_file(path)?;
        Ok(())
    }
}

#[cfg(windows)]
fn exclusive(from: &Path, to: &Path) -> io::Result<()> {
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
fn exclusive(from: &Path, to: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both path buffers are valid C strings until rename returns.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn move_file(from: &Path, to: &Path, expected: Stamp) -> Result<()> {
    expected.identity.verify(from)?;
    ensure!(files::regular(to)?.is_none(), tr("安装路径已改变"));
    exclusive(from, to).context(tr("无法写入程序目录"))
}

struct Move {
    from: PathBuf,
    to: PathBuf,
    stamp: Stamp,
}

pub(super) struct Staging {
    pub(super) dir: PathBuf,
    copies: Vec<(PathBuf, Stamp)>,
    dirs: BTreeSet<PathBuf>,
}

impl Staging {
    pub(super) fn create(home: &Path) -> Result<Self> {
        let mut builder = tempfile::Builder::new();
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = builder
            .prefix(".leafnote-upgrade-")
            .tempdir_in(home)?
            .keep();
        ensure!(files::directory(&dir)?, tr("安装目录已改变"));
        Ok(Self {
            dir,
            copies: Vec::new(),
            dirs: BTreeSet::new(),
        })
    }

    pub(super) fn inventory(&mut self, paths: &[PathBuf]) -> Result<()> {
        for relative in paths {
            ensure!(
                relative
                    .components()
                    .all(|p| matches!(p, std::path::Component::Normal(_))),
                tr("安装路径已改变")
            );
            let path = self.dir.join(relative);
            for parent in path.ancestors().skip(1).take_while(|p| *p != self.dir) {
                self.dirs.insert(parent.to_owned());
            }
            if let Ok(stamp) = Stamp::read(&path) {
                self.copies.push((path, stamp));
            }
        }
        ensure!(self.copies.len() == paths.len(), tr("安装目录已改变"));
        Ok(())
    }

    // On a failed create_new, a file at an expected name might have been
    // placed by another writer. Only discard copies proven against the input.
    pub(super) fn retain_confirmed(&mut self, source: &Path) {
        self.copies.retain(|(path, stamp)| {
            if path.ends_with(RECEIPT) || stamp.identity.verify(path).is_err() {
                return false;
            }
            #[cfg(windows)]
            let expected = if path == &uninstaller(&self.dir) {
                Some(uninstaller_hash())
            } else {
                hash(source).ok()
            };
            #[cfg(target_os = "macos")]
            let expected = source.ancestors().nth(4).and_then(|root| {
                let input = root.join(path.strip_prefix(&self.dir).ok()?);
                files::regular(&input).ok()??;
                hash(&input).ok()
            });
            expected.is_some_and(|digest| hash(path).is_ok_and(|actual| actual == digest))
        });
    }

    pub(super) fn switch(
        &self,
        home: &Path,
        old: &[(PathBuf, Stamp)],
        before_switch: impl FnOnce() -> Result<()>,
        commit: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        ensure!(
            self.dir.parent() == Some(home)
                && old.len() == self.copies.len()
                && old
                    .iter()
                    .zip(&self.copies)
                    .all(|((relative, _), (path, _))| self.dir.join(relative) == *path),
            tr("安装路径已改变")
        );
        // Hash outside the cutover window. Reject a late replacement or an
        // occupied backup slot before making even one original unavailable.
        for (i, ((relative, original), (path, copy))) in old.iter().zip(&self.copies).enumerate() {
            original.verify(&home.join(relative))?;
            copy.verify(path)?;
            ensure!(
                files::regular(&self.dir.join(format!("previous-{i}")))?.is_none(),
                tr("安装路径已改变")
            );
        }
        before_switch()?;
        let mut journal = Vec::with_capacity(2 * old.len());
        let mut transfer = |from: &Path, to: PathBuf, stamp: Stamp| -> Result<()> {
            move_file(from, &to, stamp)?;
            journal.push(Move {
                from: from.to_owned(),
                to: to.clone(),
                stamp,
            });
            stamp.identity.verify(&to)
        };
        // Make the old main executable unavailable first. Publish the new
        // main executable last, after the launcher, resources and receipt.
        let result = (|| {
            for (i, (relative, stamp)) in old.iter().enumerate() {
                transfer(
                    &home.join(relative),
                    self.dir.join(format!("previous-{i}")),
                    *stamp,
                )?;
            }
            for ((relative, _), (path, stamp)) in old.iter().zip(&self.copies).rev() {
                transfer(path, home.join(relative), *stamp)?;
            }
            commit()
        })();
        if let Err(error) = result {
            let mut restored = true;
            for change in journal.iter().rev() {
                if change
                    .stamp
                    .verify(&change.to)
                    .and_then(|()| move_file(&change.to, &change.from, change.stamp))
                    .and_then(|()| change.stamp.identity.verify(&change.from))
                    .is_err()
                {
                    restored = false;
                }
            }
            // A conflicting file is never overwritten, even during recovery.
            // Keep any unrestored originals and report their exact directory.
            if !restored {
                return Err(error.context(format!(
                    "{} · {}",
                    tr("无法写入程序目录"),
                    self.dir.display()
                )));
            }
            return Err(error);
        }
        // No rollback beyond the registry commit. Leave changed/locked
        // backups in place rather than deleting a file we no longer own.
        for change in &journal[..old.len()] {
            let _ = change.stamp.remove(&change.to);
        }
        Ok(())
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        for (path, stamp) in &self.copies {
            let _ = stamp.remove(path);
        }
        for path in self.dirs.iter().rev().chain([&self.dir]) {
            if matches!(files::directory(path), Ok(true)) {
                let _ = fs::remove_dir(path);
            }
        }
    }
}
