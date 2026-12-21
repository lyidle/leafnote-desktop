//! A drop fixes one destination. Only the copy worker enumerates descendants;
//! both operations publish with the same exclusive native rename.
use super::{COPY_PREFIX, normal_path, plain, rename::move_exclusive, visible};
use crate::i18n::{Message, tr};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read},
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

pub mod incoming;
const CHANGED: &str = "文件或目录已更改，请刷新后重试";
const OCCUPIED: &str = "目标文件夹中已存在同名项目，不能覆盖";

#[derive(Clone, Debug)]
pub struct Transfer {
    library: PathBuf,
    data: PathBuf,
    source: PathBuf,
    destination: PathBuf,
    copy: bool,
    checked: Checked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Checked {
    library: Id,
    data: Id,
    parent: Id,
    source: Stamp,
}

impl Transfer {
    /// Only point lookups here. The caller can check open documents against
    /// these exact paths before moving or sending this plan to a copy worker.
    pub fn inspect(
        root: &Path,
        source: &Path,
        parent: &Path,
        data: &Path,
        copy: bool,
    ) -> Result<Self> {
        let checked = check_paths(root, source, parent, data)?;
        ensure!(
            copy || source.parent() != Some(parent),
            Message::new("项目已在此文件夹中")
        );
        let destination = choose_name(source, parent, checked.source.dir, copy)?;
        Ok(Self {
            library: root.to_owned(),
            data: data.to_owned(),
            source: source.to_owned(),
            destination,
            copy,
            checked,
        })
    }

    pub fn source(&self) -> &Path {
        &self.source
    }

    pub fn destination(&self) -> &Path {
        &self.destination
    }

    fn validate(&self, root: &Path, copy: bool) -> Result<()> {
        ensure!(copy == self.copy, Message::new("拖放操作类型已更改"));
        ensure!(
            root == self.library,
            Message::new("笔记库已切换，请刷新后重试")
        );
        let parent = self
            .destination
            .parent()
            .with_context(|| Message::new("目标文件夹无效"))?;
        ensure!(
            check_paths(root, &self.source, parent, &self.data)? == self.checked,
            Message::new(CHANGED)
        );
        ensure!(!occupied(&self.destination)?, Message::new(OCCUPIED));
        Ok(())
    }

    pub fn apply_move(&self, root: &Path) -> Result<()> {
        self.validate(root, false)?;
        move_exclusive(&self.source, &self.destination)
            .with_context(|| Message::new("无法移动，请检查目标是否重名、文件占用和写入权限"))
    }

    /// Run on a worker. A partial copy must never appear at the final path.
    pub fn apply_copy(&self, root: &Path) -> Result<()> {
        self.validate(root, true)?;
        let parent = self
            .destination
            .parent()
            .with_context(|| Message::new("目标文件夹无效"))?;
        with_staging(parent, |payload, stage| {
            ensure!(
                directory(parent)? == self.checked.parent,
                Message::new(CHANGED)
            );
            let copied = copy_tree(&self.source, payload, self.checked.source, stage)?;
            let ready = Stamp::read(payload)?;
            copied.verify(&self.source, payload)?;
            self.validate(root, true)?;
            let wrapper = payload
                .parent()
                .with_context(|| Message::new("临时目录无效"))?;
            ensure!(
                directory(wrapper)? == stage && Stamp::read(payload)? == ready,
                Message::new(CHANGED)
            );
            move_exclusive(payload, &self.destination)
                .with_context(|| Message::new("无法完成复制，请检查目标是否重名或被占用"))
        })
    }
}

fn with_staging(parent: &Path, publish: impl FnOnce(&Path, Id) -> Result<()>) -> Result<()> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(COPY_PREFIX).rand_bytes(12);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let mut temp = builder
        .tempdir_in(parent)
        .with_context(|| Message::new("无法创建复制临时目录"))?;
    // Never recursively remove a replacement after an external rename.
    temp.disable_cleanup(true);
    let stage = directory(temp.path())?;
    let result = publish(&temp.path().join("item"), stage);
    if directory(temp.path()).ok() == Some(stage) {
        if let Err(error) = result {
            temp.close().with_context(|| {
                Message::from_error(&error).context("{0}，无法清理复制临时目录")
            })?;
            return Err(error);
        }
        // The rename has committed. Only the empty wrapper belongs to us.
        let _ = fs::remove_dir(temp.path());
    }
    result
}

fn check_paths(root: &Path, source: &Path, parent: &Path, data: &Path) -> Result<Checked> {
    ensure!(
        root.is_absolute()
            && source != root
            && source.starts_with(root)
            && parent.starts_with(root),
        Message::new("只能在当前笔记库内移动或复制项目")
    );
    ensure!(
        !parent.starts_with(source),
        Message::new("不能将文件夹放入自身或子文件夹")
    );
    let library = directory(root)?;
    let data_id = directory(data)?;
    let notes = data.join("Notes");
    ensure!(
        !data.starts_with(source)
            && source != notes
            && (!source.starts_with(data) || source.starts_with(&notes))
            && (!parent.starts_with(data) || parent.starts_with(&notes))
            && !normal_path(&std::env::current_exe()?)?.starts_with(source),
        Message::new("不能移动或复制应用程序、数据目录或默认笔记库本身")
    );
    for path in [source, parent] {
        let mut current = root.to_owned();
        for component in path.strip_prefix(root)?.components() {
            let Component::Normal(name) = component else {
                bail!(Message::new("无效的笔记库路径"));
            };
            #[cfg(windows)]
            ensure!(
                !name.as_encoded_bytes().contains(&b':'),
                Message::new("文件名无效")
            );
            current.push(name);
            let meta = fs::symlink_metadata(&current)?;
            ensure!(
                plain(&meta) && visible(name, meta.is_dir()),
                Message::new("不能拖放隐藏目录、链接或特殊文件")
            );
        }
    }
    Ok(Checked {
        library,
        data: data_id,
        parent: directory(parent)?,
        source: Stamp::read(source)?,
    })
}

// A dangling link also owns its name. Only NotFound means it can be used.
fn occupied(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| Message::new("无法检查目标名称")),
    }
}

fn choose_name(source: &Path, parent: &Path, dir: bool, copy: bool) -> Result<PathBuf> {
    let name = source
        .file_name()
        .with_context(|| Message::new("文件名无效"))?;
    let original = parent.join(name);
    if !occupied(&original)? {
        return Ok(original);
    }
    ensure!(copy, Message::new(OCCUPIED));
    let stem = if dir {
        name
    } else {
        source
            .file_stem()
            .with_context(|| Message::new("文件名无效"))?
    };
    let suffix = tr(" - 副本");
    for n in 1..100_000 {
        let mut name = stem.to_owned();
        name.push(suffix);
        if n > 1 {
            name.push(format!(" {n}"));
        }
        if !dir && let Some(ext) = source.extension() {
            name.push(".");
            name.push(ext);
        }
        let candidate = parent.join(name);
        if !occupied(&candidate)? {
            return Ok(candidate);
        }
    }
    bail!(Message::new("未找到可用的副本名称"))
}

// The parent can acquire unrelated children (including our own staging
// directory). Compare its identity, not its last-write time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Id {
    volume: u64,
    number: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Stamp {
    id: Id,
    dir: bool,
    len: u64,
    modified: SystemTime,
    changed: i128,
}

fn directory(path: &Path) -> Result<Id> {
    let stamp = Stamp::read(path)?;
    ensure!(stamp.dir, Message::new("请选择文件夹作为目标"));
    Ok(stamp.id)
}

impl Stamp {
    fn read(path: &Path) -> Result<Self> {
        #[cfg(windows)]
        let stamp = {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
            };
            let file = File::options()
                .access_mode(FILE_READ_ATTRIBUTES)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(path)?;
            Self::of(&file)?
        };
        #[cfg(unix)]
        let stamp = Self::unix(&fs::symlink_metadata(path)?)?;
        ensure!(normal_path(path)? == path, Message::new("文件路径已重定向"));
        Ok(stamp)
    }

    #[cfg(unix)]
    fn of(file: &File) -> Result<Self> {
        Self::unix(&file.metadata()?)
    }

    #[cfg(unix)]
    fn unix(meta: &fs::Metadata) -> Result<Self> {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            plain(meta) && (meta.is_dir() || meta.nlink() == 1),
            Message::new("不能拖放链接或特殊文件")
        );
        Ok(Self {
            id: Id {
                volume: meta.dev(),
                number: meta.ino(),
            },
            dir: meta.is_dir(),
            len: meta.len(),
            modified: meta.modified()?,
            changed: i128::from(meta.ctime()) * 1_000_000_000 + i128::from(meta.ctime_nsec()),
        })
    }

    #[cfg(windows)]
    fn of(file: &File) -> Result<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandle,
            GetFileInformationByHandleEx,
        };
        let meta = file.metadata()?;
        ensure!(plain(&meta), Message::new("不能拖放重解析点或特殊文件"));
        let handle = file.as_raw_handle();
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        let mut basic = FILE_BASIC_INFO::default();
        // SAFETY: file owns the handle throughout both calls. Each out
        // parameter points at a writable instance of the requested structure.
        unsafe {
            if GetFileInformationByHandle(handle, &mut info) == 0
                || GetFileInformationByHandleEx(
                    handle,
                    FileBasicInfo,
                    (&raw mut basic).cast(),
                    size_of::<FILE_BASIC_INFO>() as u32,
                ) == 0
            {
                return Err(io::Error::last_os_error().into());
            }
        }
        ensure!(
            meta.is_dir() || info.nNumberOfLinks == 1,
            Message::new("不能拖放硬链接")
        );
        Ok(Self {
            id: Id {
                volume: info.dwVolumeSerialNumber.into(),
                number: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
            },
            dir: meta.is_dir(),
            len: meta.len(),
            modified: meta.modified()?,
            changed: basic.ChangeTime.into(),
        })
    }
}

fn copy_file(from: &Path, to: &Path, expected: Stamp) -> Result<Id> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        };
        options
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ);
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let mut input = options.open(from)?;
    ensure!(Stamp::of(&input)? == expected, Message::new(CHANGED));
    let mut output = File::create_new(to)?;
    // Even an actively growing file cannot make this copy run indefinitely.
    let bytes = io::copy(&mut input.by_ref().take(expected.len), &mut output)?;
    ensure!(
        bytes == expected.len && Stamp::of(&input)? == expected,
        Message::new(CHANGED)
    );
    output.sync_all()?;
    Ok(Stamp::of(&output)?.id)
}

// Recheck earlier siblings after a long copy without retaining a manifest of
// paths or loading file contents. Directory iteration order is unspecified.
#[derive(Default, PartialEq, Eq)]
struct Tree {
    count: u64,
    fingerprint: u64,
}

impl Tree {
    fn add(&mut self, relative: &Path, stamp: Stamp, staged: bool) {
        let mut hash = DefaultHasher::new();
        relative.hash(&mut hash);
        // Creating children necessarily changes the staged directory times.
        if staged && stamp.dir {
            stamp.id.hash(&mut hash);
        } else {
            stamp.hash(&mut hash);
        }
        self.count += 1;
        self.fingerprint ^= hash.finish();
    }
}

struct Copied {
    source: Tree,
    staged: Tree,
}

impl Copied {
    fn verify(&self, source: &Path, payload: &Path) -> Result<()> {
        for (root, expected, staged) in
            [(payload, &self.staged, true), (source, &self.source, false)]
        {
            let mut current = Tree::default();
            visit(root, |_, relative, stamp, _| {
                current.add(relative, stamp, staged);
                Ok(())
            })?;
            ensure!(&current == expected, Message::new(CHANGED));
        }
        Ok(())
    }
}

// Check each entry before opening it as a directory, including Windows
// reparse points that are not reported as symlinks. Keep only the active path.
fn visit(root: &Path, mut f: impl FnMut(&Path, &Path, Stamp, usize) -> Result<()>) -> Result<()> {
    let mut pending = Vec::new();
    let mut path = root.to_owned();
    loop {
        let stamp = Stamp::read(&path)?;
        let relative = path.strip_prefix(root)?;
        if stamp.dir
            && let Some(name) = relative.file_name()
        {
            ensure!(
                !name.as_encoded_bytes().starts_with(COPY_PREFIX.as_bytes()),
                Message::new("目录中有尚未完成的复制，请稍后重试")
            );
        }
        f(&path, relative, stamp, pending.len())?;
        if stamp.dir {
            pending.push(fs::read_dir(&path)?);
        }
        loop {
            let Some(dir) = pending.last_mut() else {
                return Ok(());
            };
            if let Some(entry) = dir.next() {
                path = entry?.path();
                break;
            }
            pending.pop();
        }
    }
}

fn copy_tree(source: &Path, payload: &Path, expected: Stamp, stage: Id) -> Result<Copied> {
    let mut copied = Copied {
        source: Tree::default(),
        staged: Tree::default(),
    };
    let mut parents = vec![stage];
    visit(source, |path, relative, stamp, depth| {
        ensure!(
            stamp.id.volume == expected.id.volume,
            Message::new("不能复制跨卷挂载的子目录")
        );
        let to = if relative.as_os_str().is_empty() {
            ensure!(stamp == expected, Message::new(CHANGED));
            payload.to_owned()
        } else {
            payload.join(relative)
        };
        parents.truncate(depth + 1);
        let parent = to.parent().with_context(|| Message::new("临时目录无效"))?;
        ensure!(
            parents.get(depth).copied() == Some(directory(parent)?),
            Message::new(CHANGED)
        );
        let written = if stamp.dir {
            fs::create_dir(&to)?;
            let written = Stamp::read(&to)?;
            ensure!(written.dir, Message::new(CHANGED));
            parents.push(written.id);
            written
        } else {
            let id = copy_file(path, &to, stamp)?;
            let written = Stamp::read(&to)?;
            ensure!(
                written.id == id && !written.dir && written.len == stamp.len,
                Message::new(CHANGED)
            );
            written
        };
        copied.source.add(relative, stamp, false);
        copied.staged.add(relative, written, true);
        Ok(())
    })?;
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{index, manage::children};

    fn library() -> Result<(tempfile::TempDir, PathBuf, PathBuf)> {
        let tmp = tempfile::tempdir()?;
        let root = normal_path(tmp.path())?.join("笔记库");
        let data = root.join("墨页/data");
        fs::create_dir_all(data.join("Notes"))?;
        Ok((tmp, root, data))
    }

    #[test]
    fn plans_keep_the_selected_name_and_operation() -> Result<()> {
        fn worker<T: Send + 'static>() {}
        worker::<Transfer>();
        let (_tmp, root, data) = library()?;
        let target = root.join("目标");
        fs::create_dir(&target)?;
        for (name, duplicate) in [
            ("日记.v2.MD", "日记.v2 - 副本.MD"),
            ("包.tar.gz", "包.tar - 副本.gz"),
            ("附件", "附件 - 副本"),
        ] {
            let source = root.join(name);
            fs::write(&source, "原件")?;
            let inspect =
                |parent: &Path, copy| Transfer::inspect(&root, &source, parent, &data, copy);
            assert!(inspect(&root, false).is_err());
            let copy = inspect(&root, true)?;
            assert_eq!(copy.source(), source);
            assert_eq!(copy.destination(), root.join(duplicate));
            assert!(copy.apply_move(&root).is_err());
            let plan = inspect(&target, false)?;
            assert_eq!(plan.destination(), target.join(name));
            assert!(plan.apply_copy(&root).is_err());
            assert!(plan.apply_move(&target).is_err());
            fs::write(plan.destination(), "已有")?;
            assert!(plan.apply_move(&root).is_err());
            assert_eq!(inspect(&target, false).unwrap_err().to_string(), OCCUPIED);
            let copy = inspect(&target, true)?;
            assert_eq!(copy.destination(), target.join(duplicate));
            fs::write(copy.destination(), "后来写入")?;
            assert!(copy.apply_copy(&root).is_err());
            assert_eq!(fs::read_to_string(copy.destination())?, "后来写入");
            assert_eq!(fs::read_to_string(plan.destination())?, "已有");
            assert_eq!(fs::read_to_string(&source)?, "原件");
        }
        Ok(())
    }

    #[test]
    #[cfg(any(windows, target_os = "macos"))]
    fn moves_files_and_whole_directories_without_replacing() -> Result<()> {
        let (_tmp, root, data) = library()?;
        let notes = data.join("Notes");
        let folder = root.join("相册.2026");
        fs::create_dir(&folder)?;
        let image = root.join("照片.png");
        fs::write(&image, [0, 255, 1])?;
        let original = Stamp::read(&image)?.id;
        let file = Transfer::inspect(&root, &image, &folder, &data, false)?;
        file.apply_move(&root)?;
        assert!(!image.exists());
        assert_eq!(Stamp::read(file.destination())?.id, original);
        let plan = Transfer::inspect(&root, &folder, &notes, &data, false)?;
        plan.apply_move(&root)?;
        assert!(!folder.exists());
        assert_eq!(fs::read(plan.destination().join("照片.png"))?, [0, 255, 1]);

        fs::write(&image, "保留")?;
        assert!(move_exclusive(&plan.destination().join("照片.png"), &image).is_err());
        assert_eq!(fs::read(&image)?, "保留".as_bytes());
        assert_eq!(fs::read(plan.destination().join("照片.png"))?, [0, 255, 1]);
        Ok(())
    }

    #[test]
    #[cfg(any(windows, target_os = "macos"))]
    fn copies_complete_folders_and_numbered_notes_on_a_worker() -> Result<()> {
        let (_tmp, _, data) = library()?;
        let root = data.join("Notes");
        let source = root.join("归档.2026");
        fs::create_dir_all(source.join("assets/空目录"))?;
        let bytes = vec![0xf5; 256 * 1024 + 19];
        fs::write(source.join("assets/附件.bin"), &bytes)?;
        fs::write(source.join("无扩展名"), [])?;
        let note = source.join("随笔.md");
        let text = "\u{feff}第一行\r\n第二行\n";
        fs::write(&note, text)?;
        let copy = Transfer::inspect(&root, &source, &root, &data, true)?;
        let dest = root.join("归档.2026 - 副本");
        assert_eq!(copy.destination(), dest);
        let worker_root = root.clone();
        std::thread::spawn(move || copy.apply_copy(&worker_root))
            .join()
            .unwrap()?;
        assert!(dest.join("assets/空目录").is_dir());
        assert_eq!(fs::read(dest.join("assets/附件.bin"))?, bytes);
        assert_eq!(fs::metadata(dest.join("无扩展名"))?.len(), 0);
        assert_eq!(fs::read_to_string(dest.join("随笔.md"))?, text);
        let first = Transfer::inspect(&root, &note, &source, &data, true)?;
        first.apply_copy(&root)?;
        let next = Transfer::inspect(&root, &note, &source, &data, true)?;
        assert_eq!(next.destination(), source.join("随笔 - 副本 2.md"));
        next.apply_copy(&root)?;
        fs::write(next.destination(), "独立编辑")?;
        assert_eq!(fs::read_to_string(&note)?, text);
        assert_eq!(fs::read_to_string(first.destination())?, text);
        assert_eq!(fs::read_dir(&root)?.count(), 2);
        assert_eq!(fs::read_dir(&source)?.count(), 5);
        let to_root = Transfer::inspect(&root, &note, &root, &data, true)?;
        assert_eq!(to_root.destination(), root.join("随笔.md"));
        to_root.apply_copy(&root)?;
        assert_eq!(fs::read_to_string(to_root.destination())?, text);
        Ok(())
    }

    #[test]
    fn only_visible_library_paths_and_safe_parents_are_accepted() -> Result<()> {
        let (_tmp, root, data) = library()?;
        let outside = root.parent().unwrap();
        let folder = root.join("文件夹");
        let child = folder.join("子目录");
        let git = root.join(".git");
        let staging = root.join(format!("{COPY_PREFIX}other"));
        let note = root.join("随笔.md");
        let settings = data.join("leafnote.db");
        for dir in [&child, &git, &staging] {
            fs::create_dir_all(dir)?;
        }
        for file in [
            &note,
            &settings,
            &git.join("配置"),
            &outside.join("外部.md"),
        ] {
            fs::write(file, "原件")?;
        }
        let entries = children(&root, &root, &index::Cancel::default())?;
        assert!(entries.iter().all(|e| e.path != staging && e.path != git));
        assert!(entries.iter().any(|e| e.path == note));
        for copy in [true, false] {
            let inspect =
                |path: &Path, parent: &Path| Transfer::inspect(&root, path, parent, &data, copy);
            for src in [
                root.as_path(),
                &data,
                data.parent().unwrap(),
                &data.join("Notes"),
                &settings,
                &git,
                &git.join("配置"),
                &staging,
                &outside.join("外部.md"),
                &root.join("../外部.md"),
            ] {
                assert!(inspect(src, &folder).is_err(), "{}", src.display());
            }
            for parent in [
                outside,
                &note,
                &git,
                &staging,
                &data,
                &root.join("文件夹/.."),
            ] {
                assert!(inspect(&note, parent).is_err(), "{}", parent.display());
            }
            assert!(inspect(&folder, &folder).is_err());
            assert!(inspect(&folder, &child).is_err());
            assert!(inspect(&note, &data.join("Notes")).is_ok());
        }
        Ok(())
    }

    #[test]
    fn refuses_replaced_source_or_parent_and_edited_files() -> Result<()> {
        let (_tmp, root, data) = library()?;
        let parent = root.join("收件箱");
        let note = root.join("原件.md");
        fs::create_dir(&parent)?;
        fs::write(&note, "first")?;
        let plans = || -> Result<_> {
            Ok((
                Transfer::inspect(&root, &note, &parent, &data, false)?,
                Transfer::inspect(&root, &note, &parent, &data, true)?,
            ))
        };
        let reject = |(moving, copying): (Transfer, Transfer)| {
            assert!(moving.apply_move(&root).is_err());
            assert!(copying.apply_copy(&root).is_err());
            assert!(!moving.destination().exists());
        };
        let before = plans()?;
        fs::write(&note, "edited")?;
        reject(before);
        let before = plans()?;
        let modified = fs::metadata(&note)?.modified()?;
        fs::rename(&note, root.join("保留原件.md"))?;
        fs::write(&note, "second")?;
        File::options()
            .write(true)
            .open(&note)?
            .set_modified(modified)?;
        reject(before);
        let before = plans()?;
        fs::rename(&parent, root.join("旧目录"))?;
        fs::create_dir(&parent)?;
        reject(before);
        assert_eq!(fs::read_to_string(&note)?, "second");
        let source = root.join("新目录");
        fs::create_dir(&source)?;
        let before = (
            Transfer::inspect(&root, &source, &parent, &data, false)?,
            Transfer::inspect(&root, &source, &parent, &data, true)?,
        );
        fs::rename(&source, root.join("原目录"))?;
        fs::create_dir(&source)?;
        reject(before);
        assert_eq!(fs::read_dir(parent)?.count(), 0);
        Ok(())
    }

    #[test]
    fn verifies_earlier_files_and_the_staged_tree_again_before_publish() -> Result<()> {
        let (_tmp, root, _data) = library()?;
        let folder = root.join("源");
        fs::create_dir(&folder)?;
        let note = folder.join("笔记.md");
        fs::write(&note, "before")?;
        for change_source in [false, true] {
            let temp = tempfile::tempdir_in(&root)?;
            let payload = temp.path().join("item");
            let copied = copy_tree(
                &folder,
                &payload,
                Stamp::read(&folder)?,
                directory(temp.path())?,
            )?;
            copied.verify(&folder, &payload)?;
            if change_source {
                fs::write(&note, "after")?;
            } else {
                fs::write(payload.join("意外新增"), [])?;
            }
            assert!(copied.verify(&folder, &payload).is_err());
        }
        Ok(())
    }

    #[test]
    fn incomplete_subtree_is_never_published_and_only_our_staging_is_removed() -> Result<()> {
        let (_tmp, root, data) = library()?;
        let source = root.join("目录");
        let other = source.join(format!("下级/{COPY_PREFIX}unrelated"));
        let target = root.join("目标");
        fs::create_dir_all(&other)?;
        fs::write(other.join("保留"), "未完成")?;
        fs::create_dir(&target)?;
        let plan = Transfer::inspect(&root, &source, &target, &data, true)?;
        assert!(plan.apply_copy(&root).is_err());
        assert_eq!(fs::read_dir(target)?.count(), 0);
        assert_eq!(fs::read_to_string(other.join("保留"))?, "未完成");
        Ok(())
    }

    #[test]
    fn cleanup_does_not_delete_an_external_replacement() -> Result<()> {
        let (_tmp, root, _data) = library()?;
        let moved = root.join("原临时目录");
        let mut replacement = PathBuf::new();
        let result = with_staging(&root, |payload, _| {
            let temp = payload.parent().unwrap();
            fs::rename(temp, &moved)?;
            fs::create_dir(temp)?;
            replacement = temp.join("外部文件");
            fs::write(&replacement, "保留")?;
            bail!("中止复制")
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(replacement)?, "保留");
        assert!(moved.is_dir());
        Ok(())
    }

    #[test]
    fn links_cannot_expose_protected_files_or_redirect_a_copy() -> Result<()> {
        #[cfg(unix)]
        use std::os::unix::fs::symlink as symlink_dir;
        #[cfg(windows)]
        use std::os::windows::fs::symlink_dir;

        let (_tmp, root, data) = library()?;
        let source = root.join("目录");
        let target = root.join("目标");
        fs::create_dir(&source)?;
        fs::create_dir(&target)?;
        let secret = data.join("leafnote.db");
        fs::write(&secret, "保留")?;
        let alias = source.join("别名");
        fs::hard_link(&secret, &alias)?;
        assert!(Transfer::inspect(&root, &alias, &target, &data, true).is_err());
        let plan = Transfer::inspect(&root, &source, &target, &data, true)?;
        assert!(plan.apply_copy(&root).is_err());
        assert_eq!(fs::read_dir(&target)?.count(), 0);
        fs::remove_file(&alias)?;

        if let Err(error) = symlink_dir(&data, &alias) {
            // Accounts without the symbolic-link privilege still test hard links.
            #[cfg(windows)]
            if error.raw_os_error() == Some(1314) {
                return Ok(());
            }
            return Err(error.into());
        }
        assert!(Transfer::inspect(&root, &alias, &target, &data, true).is_err());
        assert!(
            Transfer::inspect(&root, &alias.join("leafnote.db"), &target, &data, false).is_err()
        );
        assert!(Transfer::inspect(&root, &target, &alias, &data, true).is_err());
        let plan = Transfer::inspect(&root, &source, &target, &data, true)?;
        assert!(plan.apply_copy(&root).is_err());
        assert_eq!(fs::read_dir(&target)?.count(), 0);
        assert_eq!(fs::read_to_string(&secret)?, "保留");

        let dangling = target.join("目录");
        symlink_dir(root.join("不存在"), &dangling)?;
        assert!(Transfer::inspect(&root, &source, &target, &data, false).is_err());
        let plan = Transfer::inspect(&root, &source, &target, &data, true)?;
        assert_eq!(plan.destination(), target.join("目录 - 副本"));
        assert!(dangling.is_symlink());
        Ok(())
    }
}
