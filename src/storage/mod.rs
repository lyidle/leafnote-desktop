pub(crate) mod database;
#[cfg(windows)]
pub(crate) mod desktop_icons;
pub mod dispatch;
mod endings;
pub mod file;
pub mod find;
pub mod index;
pub(crate) mod location;
pub(crate) mod profile;
pub mod watch;

use crate::domain::settings::{Settings, Startup};
use crate::i18n::{Message, tr};
use anyhow::{Context, Result, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub const FLAG: &str = "data/portable.flag";

pub fn program_dir(exe: &Path) -> Result<PathBuf> {
    if exe.ends_with("Contents/MacOS/LeafNote") {
        return Ok(exe
            .ancestors()
            .nth(4)
            .with_context(|| Message::new("无法定位应用目录"))?
            .to_owned());
    }
    Ok(exe
        .parent()
        .with_context(|| Message::new("无法定位程序目录"))?
        .to_owned())
}
pub fn data_dir() -> Result<PathBuf> {
    if let Some(custom) = env::var_os("LEAFNOTE_DATA") {
        crate::installer::layout(&program_dir(&env::current_exe()?)?)?;
        let path = PathBuf::from(custom);
        ensure!(
            path.is_absolute(),
            Message::new("LEAFNOTE_DATA 需要使用绝对路径")
        );
        return Ok(path);
    }
    data_dir_for(&env::current_exe()?)
}

pub(crate) fn data_dir_for(exe: &Path) -> Result<PathBuf> {
    let home = program_dir(exe)?;
    use crate::installer::Layout;
    match crate::installer::layout(&home)? {
        #[cfg(not(target_os = "linux"))]
        Layout::Installed => return crate::installer::installed_data(&home),
        Layout::Portable => {
            let marker = home.join(FLAG);
            let meta = fs::symlink_metadata(&marker)?;
            ensure!(
                meta.is_file()
                    && meta.len() == 1
                    && !home.join("data").is_symlink()
                    && normal_path(&marker)? == marker
                    && fs::read(&marker)? == b"1",
                Message::new("便携数据目录不可用")
            );
            return Ok(home.join("data"));
        }
        Layout::Standalone => {}
    }
    if cfg!(debug_assertions) {
        return Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("local")
            .join("dev-data"));
    }
    // An unpackaged release uses a sibling data directory just like the
    // installed app. Never follow a redirected data directory.
    let data = if cfg!(target_os = "linux") {
        directories::BaseDirs::new()
            .context("XDG_DATA_HOME")?
            .data_local_dir()
            .join("leafnote")
    } else {
        home.join("data")
    };
    if fs::symlink_metadata(&data).is_ok() {
        ensure!(
            data.is_dir() && !data.is_symlink() && normal_path(&data)? == data,
            Message::new("数据目录无效")
        );
    }
    Ok(data)
}

pub struct Store {
    /// The installation or portable root anchors the instance lock, file
    /// dispatch and the default notebook across profile location changes.
    pub anchor: PathBuf,
    pub root: PathBuf,
    pub notes: PathBuf,
    writer: std::sync::Arc<profile::Writer>,
    _lock: fs::File,
    profile_lock: Option<fs::File>,
}
impl Drop for Store {
    fn drop(&mut self) {
        self.writer.finish();
    }
}
impl Store {
    pub fn mark_running(&self) -> bool {
        crate::incident::mark(&self.root, &self._lock)
    }
    pub fn open(root: PathBuf) -> Result<(Self, Settings)> {
        Self::open_for(root, &env::current_exe()?)
    }

    pub(crate) fn open_for(root: PathBuf, exe: &Path) -> Result<(Self, Settings)> {
        fs::create_dir_all(&root).with_context(|| Message::new("无法创建数据目录"))?;
        let anchor = normal_path(&root)?;
        let lock = location::lock(&anchor)?;
        let root = location::active(&anchor)?;
        let profile_lock = (root != anchor)
            .then(|| location::lock(&root))
            .transpose()?;
        maintenance::validate_existing(&root)?;
        let mut settings = Self::read_settings(&root)
            .inspect_err(|_| maintenance::record(&root, maintenance::Event::Error))?;
        settings.normalize();
        // A portable profile may have been moved or cloned. A user-level
        // registration tied to the old executable cannot start this copy.
        if settings.startup != crate::domain::settings::Startup::Off {
            let id = crate::platform::startup::identity(&normal_path(exe)?);
            if settings.startup_owner.as_deref() != Some(&id) {
                settings.startup = crate::domain::settings::Startup::Off;
                settings.startup_owner = None;
            }
        }
        let notes = anchor.join("Notes");
        expand_paths(&mut settings, &notes)?;
        fs::create_dir_all(&notes)?;
        ensure!(
            normal_path(&notes)? == notes,
            Message::new("默认笔记目录已重定向，请通过打开文件夹选择外部笔记库")
        );
        Ok((
            Self {
                root,
                notes,
                anchor,
                writer: Default::default(),
                _lock: lock,
                profile_lock,
            },
            settings,
        ))
    }
    fn read_settings(root: &Path) -> Result<Settings> {
        Ok(profile::load(&root.join(database::NAME))?.unwrap_or_default())
    }
    pub fn deferred_save(
        &self,
        settings: &Settings,
    ) -> impl FnOnce() -> Result<bool> + Send + 'static + use<> {
        let writer = self.writer.clone();
        let token = writer.issue();
        let path = self.root.join(database::NAME);
        let notes = self.notes.clone();
        let snapshot = settings.clone();
        move || writer.commit(token, &path, &Self::portable(snapshot, &notes))
    }
    pub fn save(&self, settings: &Settings) -> Result<()> {
        ensure!(self.deferred_save(settings)()?);
        Ok(())
    }

    /// Publish the UI selection only if the installed copy can reopen it.
    /// The caller rolls the platform operation back on an error.
    pub fn save_startup(&self, cfg: &mut Settings, exe: &Path, mode: Startup) -> Result<()> {
        let before = (cfg.startup, cfg.startup_owner.take());
        cfg.startup = mode;
        cfg.startup_owner = (mode != Startup::Off).then(|| crate::platform::startup::identity(exe));
        if let Err(error) = self.save(cfg) {
            (cfg.startup, cfg.startup_owner) = before;
            return Err(error);
        }
        Ok(())
    }

    fn portable(mut stored: Settings, notes: &Path) -> Settings {
        for path in stored.file_paths_mut() {
            if let Ok(relative) = path.strip_prefix(notes) {
                *path = relative.to_owned();
            }
        }
        stored
    }
}
/// Store notebook-relative filenames so recents and custom order survive a
/// drive-letter change, while explicitly opened external folders stay absolute.
fn expand_paths(settings: &mut Settings, notes: &Path) -> Result<()> {
    for path in settings.file_paths_mut() {
        if path.is_relative() {
            ensure!(
                !path.as_os_str().is_empty()
                    && path
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_))),
                Message::new("设置中含有无效相对路径")
            );
            *path = notes.join(&*path);
        }
    }
    ensure!(
        settings.directory.as_ref().is_none_or(|p| p.is_absolute()),
        Message::new("外部目录应使用绝对路径")
    );
    Ok(())
}
#[cfg(test)]
pub fn new_note(folder: &Path, sticky: bool) -> Result<PathBuf> {
    create_note(folder, sticky, "")
}

pub fn create_note(folder: &Path, sticky: bool, initial: &str) -> Result<PathBuf> {
    let name = if sticky {
        tr("新建便签")
    } else {
        tr("未命名")
    };
    for idx in 1..100_000 {
        let name = if idx == 1 {
            format!("{name}.md")
        } else {
            format!("{name} {idx}.md")
        };
        let path = folder.join(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                use std::io::Write;
                file.write_all(initial.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(e).with_context(|| Message::new("无法新建笔记，请检查文件夹权限"));
            }
        }
    }
    anyhow::bail!(Message::new("未找到可用的文件名"))
}
pub fn normal_path(path: &Path) -> Result<PathBuf> {
    let path = path.canonicalize()?;
    #[cfg(windows)]
    if let Some(s) = path.to_str().and_then(|s| s.strip_prefix(r"\\?\"))
        && !s.starts_with("UNC")
    {
        return Ok(s.into());
    }
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_failure_keeps_the_saved_selection_and_owner() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (store, mut settings) = Store::open(tmp.path().join("profile"))?;
        let exe = env::current_exe()?;
        let id = crate::platform::startup::identity(&exe);
        settings.startup = Startup::Standard;
        settings.startup_owner = Some(id.clone());
        fs::create_dir(store.root.join(database::NAME))?;
        for mode in [Startup::Early, Startup::Off] {
            assert!(store.save_startup(&mut settings, &exe, mode).is_err());
            assert_eq!(settings.startup, Startup::Standard);
            assert_eq!(settings.startup_owner.as_ref(), Some(&id));
        }
        Ok(())
    }
    #[test]
    fn portable_move_rebases_local_files_only() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let home = normal_path(tmp.path())?;
        let (store, mut cfg) = Store::open(home.join("source"))?;
        let local = new_note(&store.notes, false)?;
        let external = new_note(&home, false)?;
        cfg.recent = vec![local, external.clone()];
        cfg.manual = cfg.recent.clone();
        cfg.pinned_notes = cfg.recent.clone();
        store.save(&cfg)?;
        drop(store);
        fs::rename(home.join("source"), home.join("moved"))?;
        let (store, cfg) = Store::open(home.join("moved"))?;
        assert_eq!(cfg.recent, vec![store.notes.join("未命名.md"), external]);
        assert_eq!(cfg.manual, cfg.recent);
        assert_eq!(cfg.pinned_notes, cfg.recent);
        Ok(())
    }
    #[test]
    fn each_library_keeps_its_order_through_move_and_deletion() -> Result<()> {
        use index::Sort;
        let tmp = tempfile::tempdir()?;
        let base = normal_path(tmp.path())?;
        let other = base.join("资料");
        fs::create_dir(&other)?;
        let (store, mut cfg) = Store::open(base.join("portable"))?;
        let note = new_note(&store.notes, false)?;
        cfg.sort = Sort::Manual;
        cfg.manual = vec![note];
        cfg.switch_library(Some(other.clone()));
        assert_eq!(cfg.sort, Sort::Modified);
        cfg.sort = Sort::Name;
        cfg.descending = false;
        store.save(&cfg)?;
        drop(store);
        fs::rename(base.join("portable"), base.join("moved"))?;
        let (store, mut cfg) = Store::open(base.join("moved"))?;
        let path = store.notes.join("未命名.md");
        cfg.switch_library(None);
        assert_eq!(cfg.sort, Sort::Manual);
        assert_eq!(cfg.manual.as_slice(), std::slice::from_ref(&path));
        cfg.switch_library(Some(other));
        assert_eq!(cfg.sort, Sort::Name);
        assert!(!cfg.descending);
        cfg.forget_files(&[&path].into_iter().collect());
        cfg.switch_library(None);
        assert!(cfg.manual.is_empty());
        Ok(())
    }
    #[test]
    fn isolation_roundtrip_and_open_protection() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().to_path_buf();
        let (store, mut s) = Store::open(root.clone())?;
        assert!(Store::open(root.clone()).is_err());
        s.remember(new_note(&store.notes, false)?);
        assert_ne!(s.recent[0], new_note(&store.notes, false)?);
        s.sync = false;
        s.profiles[1].typography.gap = 27;
        store.save(&s)?;
        drop(store);
        let (_, copy) = Store::open(root)?;
        assert_eq!(copy.recent, s.recent);
        assert_eq!(copy.profiles, s.profiles);
        Ok(())
    }
}
pub mod maintenance;
pub mod manage;
pub mod search;
