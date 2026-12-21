//! Imports use a fresh, editable destination name. The complete selection is
//! staged next to the destination and published with one no-replace rename.
//! No extraction, overwriting or rewrites of the original Markdown.
use super::*;
use crate::{
    markdown::media::{self, Source},
    storage::{
        file,
        index::{self, Cancel, cancelled},
    },
};
use std::collections::{BTreeMap, HashSet};
use walkdir::WalkDir;

pub enum SourceSet {
    Directory(PathBuf),
    Files(Vec<PathBuf>),
}

#[derive(Debug)]
struct Item {
    relative: PathBuf,
    stamp: Stamp,
    group: usize,
}
#[derive(Debug, Default)]
pub struct Group {
    pub title: String,
    pub notes: usize,
    pub bytes: u64,
    pub count: usize,
    filter: String,
}
impl Group {
    pub fn matches(&self, q: &str) -> bool {
        self.filter.contains(q)
    }
}
#[derive(Debug)]
pub struct Plan {
    pub source: PathBuf,
    pub target: PathBuf,
    pub groups: Vec<Group>,
    pub name: String,
    pub renamed: bool,
    pub single: bool,
    base: PathBuf,
    source_id: Id,
    destination_id: Id,
    entries: Vec<Item>,
}
fn check(token: &Cancel) -> Result<()> {
    ensure!(!cancelled(token), Message::new("已取消"));
    Ok(())
}

impl Plan {
    pub fn inspect(
        set: SourceSet,
        target: PathBuf,
        root: &Path,
        data: &Path,
        token: &Cancel,
    ) -> Result<Self> {
        let destination_id = directory(&target)?;
        ensure!(
            target.starts_with(root) && !data.starts_with(&target) && target != data,
            Message::new("目标文件夹无效")
        );
        let mut paths = BTreeMap::new();
        let mut single = false;
        let base = match set {
            SourceSet::Directory(parent) => {
                let parent = normal_path(&parent)?;
                ensure!(
                    parent.file_name().is_some()
                        && !target.starts_with(&parent)
                        && !data.starts_with(&parent),
                    Message::new("请勿导入包含目标或应用数据的目录")
                );
                directory(&parent)?;
                let walker = WalkDir::new(&parent)
                    .follow_links(false)
                    .into_iter()
                    .filter_entry(|v| {
                        v.depth() == 0
                            || (visible(v.file_name(), v.file_type().is_dir())
                                && !v.file_name().as_encoded_bytes().starts_with(b"."))
                    });
                for result in walker {
                    check(token)?;
                    let entry = result?;
                    if entry.depth() == 0 {
                        continue;
                    }
                    let path = entry.path();
                    ensure!(
                        plain(&fs::symlink_metadata(path)?),
                        Message::new("导入目录包含链接或特殊文件")
                    );
                    if entry.file_type().is_file() {
                        paths.insert(path.to_owned(), Stamp::read(path)?);
                    }
                }
                parent
            }
            SourceSet::Files(files) => {
                let base = files
                    .first()
                    .and_then(|p| p.parent())
                    .context(Message::new("请选择笔记文件"))?;
                let base = normal_path(base)?;
                directory(&base)?;
                for path in &files {
                    check(token)?;
                    ensure!(
                        index::markdown(path)
                            && path
                                .parent()
                                .is_some_and(|p| normal_path(p).is_ok_and(|p| p == base)),
                        Message::new("请选择同一文件夹中的 Markdown 笔记")
                    );
                    let stamp = Stamp::read(path)?;
                    ensure!(!stamp.dir, Message::new("请选择笔记文件"));
                    paths.insert(path.clone(), stamp);
                    let page = file::read(path, Default::default(), None, None)?;
                    for entry in media::all(path, &page.slice, &page.text, token)? {
                        check(token)?;
                        if let Source::Local(image) = media::resolve(&base, &entry.src)
                            && media::supported_image(&image)
                            && image.starts_with(&base)
                            && image.is_file()
                            && let Ok(normal) = normal_path(&image)
                            && normal.starts_with(&base)
                            && normal == image
                        {
                            paths.insert(normal.clone(), Stamp::read(&normal)?);
                        }
                    }
                }
                single = paths.len() == 1;
                base
            }
        };
        let source_id = directory(&base)?;
        let mut entries = vec![];
        let mut groups: Vec<Group> = vec![];
        let mut keys = BTreeMap::new();
        for (path, stamp) in paths {
            check(token)?;
            let relative = path.strip_prefix(&base)?.to_owned();
            ensure!(
                relative
                    .components()
                    .all(|c| matches!(c, Component::Normal(_))),
                Message::new(CHANGED)
            );
            let group_name = relative.iter().next().context(Message::new("文件名无效"))?;
            let group = *keys.entry(group_name.to_owned()).or_insert_with(|| {
                let title = group_name.to_string_lossy().into_owned();
                groups.push(Group {
                    filter: title.to_lowercase(),
                    title,
                    ..Default::default()
                });
                groups.len() - 1
            });
            let g = &mut groups[group];
            g.notes += usize::from(index::markdown(&path));
            g.count += 1;
            g.bytes += stamp.len;
            if relative.components().count() > 1 {
                g.filter.push('\n');
                g.filter
                    .push_str(&relative.to_string_lossy().to_lowercase());
            }
            entries.push(Item {
                relative,
                stamp,
                group,
            });
        }
        ensure!(
            groups.iter().any(|g| g.notes > 0),
            Message::new("没有找到 Markdown 笔记")
        );
        let source = if single {
            base.join(&entries[0].relative)
        } else {
            base.clone()
        };
        let name = choose_name(&source, &target, !single, true)?;
        let renamed = name.file_name() != source.file_name();
        let name = name
            .file_name()
            .and_then(|s| s.to_str())
            .context(Message::new("文件名无效"))?
            .to_owned();
        Ok(Self {
            source,
            target,
            groups,
            name,
            renamed,
            single,
            base,
            source_id,
            destination_id,
            entries,
        })
    }
    pub fn valid(&self, name: &str) -> bool {
        !name.trim().is_empty()
            && index::valid_leaf(name)
            && !name.starts_with('.')
            && (!self.single || index::markdown(Path::new(name)))
    }
    pub fn publish(
        &self,
        name: &str,
        selected: &HashSet<usize>,
        token: &Cancel,
    ) -> Result<PathBuf> {
        ensure!(self.valid(name), Message::new("文件名无效"));
        ensure!(
            self.groups
                .iter()
                .enumerate()
                .any(|(i, g)| selected.contains(&i) && g.notes > 0),
            Message::new("请选择笔记文件")
        );
        let dest = self.target.join(name);
        let unchanged = || -> Result<()> {
            check(token)?;
            ensure!(
                directory(&self.target)? == self.destination_id
                    && directory(&self.base)? == self.source_id,
                Message::new(CHANGED)
            );
            ensure!(!occupied(&dest)?, Message::new(OCCUPIED));
            Ok(())
        };
        unchanged()?;
        with_staging(&self.target, |payload, stage| {
            if !self.single {
                fs::create_dir(payload)?
            }
            let check_stage = || -> Result<()> {
                check(token)?;
                ensure!(
                    directory(payload.parent().unwrap())? == stage,
                    Message::new(CHANGED)
                );
                Ok(())
            };
            let mut copied = vec![];
            for item in self.entries.iter().filter(|e| selected.contains(&e.group)) {
                check_stage()?;
                let from = self.base.join(&item.relative);
                ensure!(Stamp::read(&from)? == item.stamp, Message::new(CHANGED));
                let to = if self.single {
                    payload.to_owned()
                } else {
                    payload.join(&item.relative)
                };
                let parent = to.parent().context(Message::new(CHANGED))?;
                if !self.single {
                    let mut dir = payload.to_owned();
                    for part in parent.strip_prefix(payload)?.iter() {
                        dir.push(part);
                        if !dir.try_exists()? {
                            fs::create_dir(&dir)?;
                        }
                        directory(&dir)?;
                    }
                }
                let id = copy_file(&from, &to, item.stamp)?;
                let ready = Stamp::read(&to)?;
                ensure!(ready.id == id, Message::new(CHANGED));
                copied.push((from, item.stamp, to, ready));
            }
            for (from, old, to, ready) in copied {
                check(token)?;
                ensure!(
                    Stamp::read(&from)? == old && Stamp::read(&to)? == ready,
                    Message::new(CHANGED)
                );
            }
            check_stage()?;
            unchanged()?;
            move_exclusive(payload, &dest)
                .context(Message::new("无法完成复制，请检查目标是否重名或被占用"))
        })?;
        Ok(dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_preserve_links_and_never_overwrite_changes() -> Result<()> {
        let t = tempfile::tempdir()?;
        let base = normal_path(t.path())?;
        let target = base.join("notes");
        let source = base.join("工作");
        fs::create_dir_all(target.join("工作"))?;
        fs::create_dir_all(source.join("图集"))?;
        fs::create_dir_all(source.join("2025"))?;
        fs::write(source.join("图集/a.png"), b"png")?;
        let note = source.join("一.md");
        fs::write(&note, "![图片](图集/a.png)")?;
        fs::write(source.join("2025/二.md"), "note")?;
        let data = base.join("app");
        let cancel = Cancel::default();
        let plan = Plan::inspect(
            SourceSet::Directory(source.clone()),
            target.clone(),
            &target,
            &data,
            &cancel,
        )?;
        assert!(plan.renamed && plan.groups.iter().any(|g| g.matches("二.md")));
        let ids = plan
            .groups
            .iter()
            .enumerate()
            .filter_map(|(n, g)| (!g.matches("2025")).then_some(n))
            .collect();
        assert!(plan.publish("工作", &ids, &cancel).is_err());
        assert!(plan.publish("../unexpected", &ids, &cancel).is_err());
        let dest = plan.publish(&plan.name, &ids, &cancel)?;
        assert!(
            dest.join("一.md").is_file()
                && dest.join("图集/a.png").is_file()
                && !dest.join("2025").exists()
        );
        let files = Plan::inspect(
            SourceSet::Files(vec![note.clone()]),
            target.clone(),
            &target,
            &data,
            &cancel,
        )?;
        let all = (0..files.groups.len()).collect();
        let bundle = files.publish("bundle", &all, &cancel)?;
        assert!(bundle.join("图集/a.png").is_file() && bundle.join("一.md").is_file());
        fs::write(&note, "change")?;
        assert!(files.publish("changed", &all, &cancel).is_err());
        assert!(!target.join("changed").exists());
        let single = Plan::inspect(
            SourceSet::Files(vec![note.clone()]),
            target.clone(),
            &target,
            &data,
            &cancel,
        )?;
        assert!(single.single);
        index::cancel(&cancel);
        assert!(
            single
                .publish("stop.md", &HashSet::from([0]), &cancel)
                .is_err()
        );
        assert!(!target.join("stop.md").exists());
        assert_eq!(fs::read_to_string(&note)?, "change");
        Ok(())
    }
}
