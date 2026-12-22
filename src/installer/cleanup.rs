//! A location pointer identifies where to read. Only a second, matching
//! ownership record permits cleanup. Never enumerate user content for removal.
use super::*;
use crate::domain::settings::{Settings as Preferences, Startup as Mode};
use std::io::Write;

#[cfg(test)]
mod tests;

const OWNER: &str = ".leafnote-owner.json";
const POINTER: &str = "profile-location.json";
const LOCK: &str = "leafnote.lock";
const SETTINGS: &str = storage::database::NAME;
const UNKNOWN: &str = "无法确认数据归属，请取消勾选应用数据或检查所选目录";
const CHANGED: &str = "数据位置或文件已改变，请重新打开向导";

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Locations {
    pub anchor: PathBuf,
    pub active: PathBuf,
}

impl Locations {
    fn roots(&self) -> impl Iterator<Item = &PathBuf> {
        std::iter::once(&self.anchor).chain((self.active != self.anchor).then_some(&self.active))
    }
}

fn separate(a: &Path, b: &Path) -> bool {
    a.parent().is_some() && !a.starts_with(b) && !b.starts_with(a)
}

fn json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    ensure!(
        files::regular(path)?.is_some_and(|m| m.len() < 65536),
        tr(UNKNOWN)
    );
    serde_json::from_slice(&fs::read(path)?).context(tr(UNKNOWN))
}

pub(super) fn locations(spec: &Install) -> Result<Locations> {
    let anchor = spec.data_anchor()?;
    ensure!(
        (spec.data.is_none() && anchor == spec.dir.join("data")) || separate(&anchor, &spec.dir),
        tr("请选择独立的数据目录")
    );
    files::directory(&anchor).context(tr("数据目录与文件同名"))?;
    let pointer = anchor.join(POINTER);
    let active = if files::regular(&pointer)?.is_some() {
        let root: PathBuf = json(&pointer)?;
        ensure!(
            separate(&root, &spec.dir)
                && separate(&root, &anchor)
                && files::directory(&root)?
                && files::regular(&root.join(SETTINGS))?.is_some()
                && files::regular(&root.join(POINTER))?.is_none()
                && storage::location::active(&anchor)? == root,
            tr("数据目录无效")
        );
        root
    } else {
        anchor.clone()
    };
    Ok(Locations { anchor, active })
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Owner {
    program: PathBuf,
    anchor: PathBuf,
    root: PathBuf,
}

impl Owner {
    fn new(spec: &Install, root: &Path) -> Result<Self> {
        Ok(Self {
            program: spec.dir.clone(),
            anchor: spec.data_anchor()?,
            root: root.to_owned(),
        })
    }

    fn check(&self) -> Result<()> {
        let owner: Self = json(&self.root.join(OWNER))?;
        ensure!(&owner == self, tr(UNKNOWN));
        Ok(())
    }

    fn write(&self) -> Result<()> {
        ensure!(files::directory(&self.root)?, tr(UNKNOWN));
        let mut file = tempfile::NamedTempFile::new_in(&self.root)?;
        let bytes = serde_json::to_vec(self)?;
        ensure!(bytes.len() < 65536, tr("数据目录无效"));
        file.write_all(&bytes)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(self.root.join(OWNER))
            .map_err(|e| e.error)?;
        Ok(())
    }
}

// Setup seeds the first record from the published receipt. A subsequent
// data move must copy it from the verified active profile before publishing
// its pointer. Portable and development profiles have neither record.
pub(crate) fn copy_data_owner(source: &Path, target: &Path) -> Result<()> {
    let path = source.join(OWNER);
    let spec = if files::regular(&path)?.is_some() {
        let owner: Owner = json(&path)?;
        let spec = Receipt::read(&owner.program)?.spec;
        ensure!(
            owner == Owner::new(&spec, source)?
                && locations(&spec)?.active == source
                && separate(target, source)
                && separate(target, &owner.anchor)
                && separate(target, &spec.dir),
            tr(UNKNOWN)
        );
        spec
    } else if source.ends_with("LeafNote") && files::regular(&source.join(RECEIPT))?.is_some() {
        let spec = Receipt::read(source)?.spec;
        ensure!(spec.data_anchor()? == target, tr(UNKNOWN));
        spec
    } else {
        return Ok(());
    };
    Owner::new(&spec, target)?.write()
}

/// Only a previous, verified local data directory may share the new
/// installation root. Do not adopt a portable copy or arbitrary user files.
pub(super) fn retained(spec: &Install) -> Result<bool> {
    if !files::directory(&spec.dir)? {
        return Ok(false);
    }
    let occupied = tr("目标已存在。为保护现有数据，请选择另一个父目录，或先卸载已安装的应用。");
    let mut children = fs::read_dir(&spec.dir)?;
    ensure!(
        spec.data.is_none()
            && children
                .next()
                .transpose()?
                .is_some_and(|f| f.file_name() == "data")
            && children.next().is_none(),
        "{occupied}"
    );
    let dirs = locations(spec)?;
    ensure!(
        files::regular(&dirs.anchor.join("portable.flag"))?.is_none(),
        "{occupied}"
    );
    for dir in dirs.roots() {
        Owner::new(spec, dir)?.check().context(occupied)?;
    }
    Ok(true)
}

pub(super) struct Initialized {
    marker: Option<Owner>,
    created_dir: bool,
}

impl Initialized {
    pub(super) fn rollback(self) -> Result<()> {
        if let Some(owner) = self.marker {
            owner.check()?;
            fs::remove_file(owner.root.join(OWNER))?;
            if self.created_dir {
                let _ = fs::remove_dir(owner.root);
            }
        }
        Ok(())
    }
}

pub(super) fn initialize(spec: &Install) -> Result<Initialized> {
    let locations = locations(spec)?;
    let root = &locations.anchor;
    let created_dir = !files::directory(root)?;
    if files::regular(&root.join(OWNER))?.is_some() {
        for dir in locations.roots() {
            Owner::new(spec, dir)?.check()?;
        }
        return Ok(Initialized {
            marker: None,
            created_dir,
        });
    }
    if !created_dir {
        // A previous opt-in reset can leave notes, music or unrelated files.
        // Reject collisions with our files without opening any user libraries.
        for name in [
            SETTINGS,
            LOCK,
            POINTER,
            "portable.flag",
            "cache/search.lni",
            "logs/events.log",
            "logs/previous.log",
        ] {
            ensure!(
                files::regular(&root.join(name))?.is_none(),
                tr("数据目录已有其他内容，请选择空目录或本次安装的数据目录")
            );
        }
    }
    files::create_directory(root)?;
    let marker = Owner::new(spec, root)?;
    if let Err(error) = super::copy_data_owner(&spec.dir, root).and_then(|()| marker.check()) {
        if created_dir {
            let _ = fs::remove_dir(root);
        }
        return Err(error);
    }
    Ok(Initialized {
        marker: Some(marker),
        created_dir,
    })
}

struct KnownFile {
    path: PathBuf,
    digest: String,
}

impl KnownFile {
    fn snapshot(path: PathBuf) -> Result<Self> {
        ensure!(
            files::regular(&path)?.is_some_and(|m| !m.permissions().readonly()),
            tr(UNKNOWN)
        );
        let digest = deploy::hash(&path)?;
        Ok(Self { path, digest })
    }

    fn verify(&self) -> Result<()> {
        ensure!(
            files::regular(&self.path)?.is_some() && deploy::hash(&self.path)? == self.digest,
            tr(CHANGED)
        );
        Ok(())
    }
}

fn preferences(path: &Path, exe: &Path) -> Result<Option<Preferences>> {
    let Some(cfg) = storage::profile::load(path).context(tr(UNKNOWN))? else {
        return Ok(None);
    };
    ensure!(
        storage::database::check(path.parent().context(tr(UNKNOWN))?)?,
        tr(UNKNOWN)
    );
    let id = crate::platform::startup::identity(exe);
    ensure!(
        cfg.startup_owner.as_ref().is_none_or(|owner| owner == &id),
        tr(UNKNOWN)
    );
    Ok(Some(cfg))
}

fn extra_files(root: &Path, files: &mut Vec<KnownFile>) -> Result<()> {
    let cache = storage::maintenance::cache(root).join(storage::search::NAME);
    if files::regular(&cache)?.is_some() {
        storage::search::Index::load(&cache).context(tr(UNKNOWN))?;
        files.push(KnownFile::snapshot(cache)?);
    }
    for name in [storage::maintenance::LOG, "previous.log"] {
        let path = storage::maintenance::logs(root).join(name);
        if let Some(meta) = files::regular(&path)? {
            ensure!(meta.len() <= 193 * 1024, tr(UNKNOWN));
            for line in fs::read_to_string(&path)?.lines() {
                serde_json::from_str::<storage::maintenance::LogEntry>(line)
                    .context(tr(UNKNOWN))?;
            }
            files.push(KnownFile::snapshot(path)?);
        }
    }
    Ok(())
}

pub(super) struct Plan {
    locations: Locations,
    locks: Vec<(PathBuf, fs::File)>,
    files: Vec<KnownFile>,
    settings: Option<(KnownFile, Preferences)>,
    selection: Removal,
}

impl Plan {
    // Acquire both instance locks and validate the entire list before any OS
    // changes. A busy or unrecognized profile leaves the program recoverable.
    pub(super) fn prepare(spec: &Install, selection: Removal, displayed: &Path) -> Result<Self> {
        ensure!(selection.valid(), tr("请选择要清理的项目"));
        let locations = locations(spec)?;
        ensure!(locations.active == displayed, tr(CHANGED));
        let mut locks = Vec::new();
        let mut files = Vec::new();
        let mut settings = None;
        let exe = executable(&spec.dir);
        for root in locations.roots() {
            let path = root.join(LOCK);
            if let Some(meta) = files::regular(&path)? {
                ensure!(meta.len() == 0, tr(UNKNOWN));
                let file = fs::File::open(&path)?;
                fs2::FileExt::try_lock_exclusive(&file).context(tr("请先退出墨页和所有便签"))?;
                locks.push((path, file));
            }
            if !files::directory(root)? || (!selection.data && selection.program) {
                continue;
            }
            let owner = Owner::new(spec, root)?;
            if selection.data {
                owner.check()?;
            } else if root != &locations.active || owner.check().is_err() {
                continue;
            }
            let path = root.join(SETTINGS);
            let cfg = preferences(&path, &exe)?;
            if selection.data {
                extra_files(root, &mut files)?;
            }
            if let Some(mut cfg) = cfg {
                let prior = KnownFile::snapshot(path)?;
                if selection.data {
                    let keep_login = !selection.system && cfg.startup != Mode::Off;
                    if !selection.program
                        && root == &locations.active
                        && (locations.active != locations.anchor || keep_login)
                    {
                        let mut fresh = Preferences::default();
                        if keep_login {
                            fresh.startup = cfg.startup;
                            fresh.startup_owner = cfg.startup_owner;
                        }
                        settings = Some((prior, fresh));
                    } else {
                        files.push(prior);
                    }
                } else if root == &locations.active && cfg.startup != Mode::Off {
                    cfg.startup = Mode::Off;
                    cfg.startup_owner = None;
                    settings = Some((prior, cfg));
                }
            }
        }
        if selection.program && selection.data && locations.anchor != locations.active {
            files.insert(0, KnownFile::snapshot(locations.anchor.join(POINTER))?);
        }
        Ok(Self {
            locations,
            locks,
            files,
            settings,
            selection,
        })
    }

    pub(super) fn apply(&self, spec: &Install) -> Result<()> {
        ensure!(locations(spec)? == self.locations, tr(CHANGED));
        if self.selection.data {
            for root in self.locations.roots() {
                if files::directory(root)? {
                    Owner::new(spec, root)?.check()?;
                }
            }
        }
        // Recheck the whole set before touching the first file. In particular
        // a modified index must not leave a moved profile without its pointer.
        for file in &self.files {
            file.verify()?;
        }
        if let Some((prior, cfg)) = &self.settings {
            prior.verify()?;
            Owner::new(spec, &self.locations.active)?.check()?;
            storage::profile::save(&prior.path, cfg, false)?;
        }
        if !self.selection.data {
            return Ok(());
        }
        for file in &self.files {
            file.verify()?;
            fs::remove_file(&file.path)?;
        }
        for (path, _) in &self.locks {
            ensure!(
                files::regular(path)?.is_some_and(|meta| meta.len() == 0),
                tr(CHANGED)
            );
            fs::remove_file(path)?;
        }
        for root in self.locations.roots() {
            if !files::directory(root)? {
                continue;
            }
            for subdir in [
                storage::maintenance::cache(root),
                storage::maintenance::logs(root),
            ] {
                if files::directory(&subdir)? {
                    let _ = fs::remove_dir(subdir);
                }
            }
            if self.selection.program {
                Owner::new(spec, root)?.check()?;
                #[cfg(windows)]
                storage::desktop_icons::release(root);
                // Keep the installation identity next to retained originals.
                // A later install can then reclaim this exact data directory
                // without moving, scanning, or deleting any user files.
                if root == &spec.dir.join("data") && fs::read_dir(root)?.take(2).count() > 1 {
                    continue;
                }
                fs::remove_file(root.join(OWNER))?;
                let _ = fs::remove_dir(root);
            }
        }
        Ok(())
    }
}
