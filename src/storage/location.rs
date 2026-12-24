//! Resolve one profile location while keeping the instance identity and Notes stable.
use super::*;

pub(crate) const FOLDER: &str = "LeafNote Data";
const POINTER: &str = "profile-location.json";
const INVALID: &str = "应用数据位置不可用，请检查原目录及所选目录";
const OCCUPIED: &str = "请另选位置，目标数据目录必须为空且与笔记库和原数据目录分开";

pub(super) fn regular(path: &Path) -> Result<bool> {
    let info = match fs::symlink_metadata(path) {
        Ok(info) => info,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        info.is_file() && normal_path(path)? == path,
        Message::new(INVALID)
    );
    Ok(true)
}

pub(super) fn lock(root: &Path) -> Result<fs::File> {
    let path = root.join("leafnote.lock");
    regular(&path).with_context(|| Message::new("锁文件路径已改变"))?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    fs2::FileExt::try_lock_exclusive(&lock)
        .with_context(|| Message::new("此数据目录已由另一个墨页窗口使用"))?;
    Ok(lock)
}

fn separate(a: &Path, b: &Path) -> bool {
    !a.starts_with(b) && !b.starts_with(a)
}

pub(crate) fn active(anchor: &Path) -> Result<PathBuf> {
    let path = anchor.join(POINTER);
    if !regular(&path)? {
        return Ok(anchor.to_owned());
    }
    ensure!(path.metadata()?.len() < 65536, Message::new(INVALID));
    let root: PathBuf =
        serde_json::from_slice(&fs::read(path)?).with_context(|| Message::new(INVALID))?;
    ensure!(
        root.is_absolute()
            && root.ends_with(FOLDER)
            && separate(&root, anchor)
            && root.is_dir()
            && normal_path(&root)? == root
            && regular(&root.join(database::NAME))?
            && !regular(&root.join(POINTER))?,
        Message::new(INVALID)
    );
    Ok(root)
}

impl Store {
    pub fn change_data(&mut self, parent: &Path, library: &Path, cfg: &Settings) -> Result<()> {
        let parent = normal_path(parent)?;
        let target = parent.join(FOLDER);
        if target == self.root {
            return Ok(());
        }
        let exe = normal_path(&env::current_exe()?)?;
        ensure!(
            parent.is_dir()
                && separate(&target, &self.anchor)
                && separate(&target, &self.root)
                && separate(&target, library)
                && !exe.starts_with(&target)
                && !target.starts_with(program_dir(&exe)?),
            Message::new(OCCUPIED)
        );
        let pointer = serde_json::to_vec(&target)?;
        ensure!(
            pointer.len() < 65536 && active(&self.anchor)? == self.root,
            Message::new(INVALID)
        );
        if !target.try_exists()? {
            fs::create_dir(&target)?;
        }
        ensure!(
            normal_path(&target)? == target
                && target.is_dir()
                && fs::read_dir(&target)?.next().is_none(),
            Message::new(OCCUPIED)
        );
        let lock = lock(&target)?;
        // Publish only after a complete, non-overwriting settings write. On
        // failure the old profile, open documents and both old locks survive.
        self.writer.finish();
        profile::save(
            &target.join(database::NAME),
            &Self::portable(cfg.clone(), &self.notes),
            true,
        )?;
        #[cfg(not(target_os = "linux"))]
        crate::installer::copy_data_owner(&self.root, &target)?;
        let path = self.anchor.join(POINTER);
        if self.root == self.anchor {
            file::new_file(&path, &pointer)?;
        } else {
            file::atomic_write(&path, &pointer)?;
        }
        self.root = target;
        if !crate::incident::silent() {
            crate::incident::attach(&self.root);
        }
        self.profile_lock = Some(lock);
        Ok(())
    }

    // Existing file operations protect the current profile. Protect the
    // original dispatch and default notebook roots too after a change.
    pub fn protect_anchor(&self, path: &Path) -> Result<()> {
        ensure!(
            self.anchor == self.root
                || separate(path, &self.anchor)
                || (path != self.notes && path.starts_with(&self.notes)),
            Message::new("不能删除应用数据目录")
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_switch_keeps_books_and_both_locks_until_reopen() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = normal_path(tmp.path())?;
        let anchor = base.join("portable");
        let (mut store, mut cfg) = Store::open(anchor.clone())?;
        let note = new_note(&store.notes, false)?;
        fs::write(&note, "keep")?;
        cfg.remember(note.clone());
        store.save(&cfg)?;
        let old = fs::read(anchor.join(database::NAME))?;
        let library = base.join("notebook");
        fs::create_dir(&library)?;
        cfg.switch_library(Some(library.clone()));
        store.change_data(&base, &library, &cfg)?;
        assert_eq!(store.root, base.join(FOLDER));
        assert_eq!(store.notes, anchor.join("Notes"));
        assert!(Store::open(anchor.clone()).is_err());
        assert!(Store::open(store.root.clone()).is_err());
        assert!(store.protect_anchor(&anchor).is_err());
        assert!(store.protect_anchor(&store.notes).is_err());
        store.protect_anchor(&note)?;
        drop(store);
        let (mut store, cfg) = Store::open(anchor.clone())?;
        assert_eq!(cfg.directory.as_ref(), Some(&library));
        assert_eq!(cfg.recent, std::slice::from_ref(&note));
        let next = base.join("next");
        fs::create_dir(&next)?;
        store.change_data(&next, &library, &cfg)?;
        assert_eq!(active(&anchor)?, next.join(FOLDER));
        assert_eq!(fs::read(anchor.join(database::NAME))?, old);
        assert_eq!(fs::read_to_string(&note)?, "keep");
        Ok(())
    }

    #[test]
    fn bad_or_busy_location_never_overwrites_or_falls_back() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let base = normal_path(tmp.path())?;
        let anchor = base.join("profile");
        let (mut store, cfg) = Store::open(anchor.clone())?;
        let library = store.notes.clone();
        fs::create_dir(base.join(FOLDER))?;
        let occupied = base.join(FOLDER).join(database::NAME);
        fs::write(&occupied, "keep")?;
        for parent in [&base, &library, &anchor, &occupied] {
            assert!(store.change_data(parent, &library, &cfg).is_err());
        }
        assert_eq!(fs::read_to_string(occupied)?, "keep");
        assert_eq!(store.root, anchor);
        assert!(!anchor.join(POINTER).exists());
        fs::write(anchor.join(POINTER), b"invalid")?;
        drop(store);
        assert!(Store::open(anchor.clone()).is_err());
        assert!(!anchor.join(database::NAME).exists());
        Ok(())
    }
}
