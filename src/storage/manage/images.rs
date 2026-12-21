//! Build a reverse reference set only for a pending deletion. Notes are
//! ordinary files and can be changed by other editors while LeafNote is closed.
use super::{FileInfo, info, plain, visible};
use crate::{
    markdown::media::{self, Source},
    storage::{file, index, normal_path},
};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
};
use walkdir::WalkDir;

/// A reference in another note can only veto a deletion. Resolve it without
/// opening its destination (which could be on a remote or disconnected disk).
fn key(path: &Path) -> String {
    let mut p = PathBuf::new();
    for c in path.components() {
        if c == Component::ParentDir {
            p.pop();
        } else {
            p.push(c.as_os_str());
        }
    }
    p.to_string_lossy().to_lowercase()
}

fn references(note: &Path, text: &str, mut visit: impl FnMut(String)) {
    let Some(parent) = note.parent() else { return };
    media::references(text, |src| {
        if let Source::Local(path) = media::resolve(parent, src)
            && media::supported_image(&path)
        {
            visit(key(&path));
        }
    });
}

pub(super) fn protect_open(images: &mut Vec<FileInfo>, note: &Path, text: &str) {
    if images.is_empty() {
        return;
    }
    let mut seen = HashSet::new();
    references(note, text, |path| {
        seen.insert(path);
    });
    if !seen.is_empty() {
        images.retain(|file| !seen.contains(&key(&file.path)));
    }
}

/// Never walk a junction or resolve an untrusted path before validating each
/// directory. A notebook can contain relative links to a sibling directory.
fn local_file(root: &Path, protected: &Path, path: &Path) -> Option<FileInfo> {
    if !media::supported_image(path) {
        return None;
    }
    let mut p = root.to_owned();
    for component in path.strip_prefix(root).ok()?.components() {
        match component {
            Component::Normal(name) if visible(name, true) && name != ".svn" => {
                p.push(name);
                if p.starts_with(protected) && !p.starts_with(protected.join("Notes")) {
                    return None;
                }
                if !plain(&fs::symlink_metadata(&p).ok()?) {
                    return None;
                }
            }
            Component::ParentDir if p != root => {
                p.pop();
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    if p == root || normal_path(&p).ok()? != p {
        return None;
    }
    let item = info(&p).ok()?;
    if item.dir {
        return None;
    }
    // A pasted image may have been replaced by the user. Leave it intact
    // when the bytes no longer match the name assigned at paste time.
    if let Some(digest) = p.file_stem()?.to_str()?.strip_prefix("img-")
        && digest.len() == 64
        && digest.bytes().all(|c| c.is_ascii_hexdigit())
    {
        let mut hash = Sha256::new();
        std::io::copy(&mut fs::File::open(&p).ok()?, &mut hash).ok()?;
        if format!("{:x}", hash.finalize()) != digest {
            return None;
        }
    }
    Some(item)
}

pub(super) fn exclusive(root: &Path, target: &Path, protected: &Path) -> Result<Vec<FileInfo>> {
    if !index::markdown(target) {
        return Ok(Vec::new());
    }
    let parent = target.parent().unwrap_or(root);
    let page = file::read(target, Default::default(), None, None)?;
    let gallery = media::all(target, &page.slice, &page.text, &index::Cancel::default())?;
    let mut images = BTreeMap::new();
    for entry in gallery {
        if let Source::Local(path) = media::resolve(parent, &entry.src)
            && let Some(file) = local_file(root, protected, &path)
        {
            images.insert(file.path.clone(), file);
        }
    }
    if images.is_empty() {
        return Ok(Vec::new());
    }
    let mut remaining: HashSet<_> = images.keys().map(|p| key(p)).collect();
    let entries = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            e.depth() == 0 || !e.file_type().is_dir() || visible(e.file_name(), true)
        });
    for result in entries {
        let entry = result?;
        let path = entry.path();
        // Plain text is not listed, but it can still hold a shared link.
        if path == target || !entry.file_type().is_file() || !index::supported(path) {
            continue;
        }
        ensure!(plain(&entry.metadata()?));
        let mut start = file::Start::default();
        let mut stamp = None;
        loop {
            let page = file::read(path, start, None, stamp)?;
            references(path, &page.text, |key| {
                remaining.remove(&key);
            });
            if remaining.is_empty() {
                return Ok(Vec::new());
            }
            if !page.slice.has_next() {
                break;
            }
            // If a long line was split through a link we cannot prove
            // exclusivity. Only keep the option to delete the note.
            ensure!(page.text.ends_with('\n'));
            start = page.slice.next;
            stamp = Some(page.slice.stamp);
        }
    }
    Ok(images
        .into_values()
        .filter(|f| remaining.contains(&key(&f.path)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::manage::Deletion;

    #[test]
    fn preview_counts_only_local_images_not_used_by_other_notes() -> Result<()> {
        let t = tempfile::tempdir()?;
        let parent = normal_path(t.path())?;
        let root = parent.join("vault");
        let sub = root.join("notes");
        fs::create_dir_all(&sub)?;
        let data = parent.join("app");
        fs::create_dir(&data)?;
        let note = sub.join("note.md");
        let shared = root.join("shared image.png");
        let html = root.join("html.svg");
        let refdef = root.join("ref.png");
        let single = sub.join("own.jpg");
        let outside = parent.join("outside.png");
        let in_code = sub.join("example.svg");
        let replaced = sub.join(format!("img-{}.png", "a".repeat(64)));
        for path in [
            &shared, &html, &refdef, &single, &outside, &in_code, &replaced,
        ] {
            fs::write(path, b"test")?;
        }
        fs::write(
            &note,
            format!(
                "![s](../shared%20image.png) ![](../html.svg) ![](../ref.png) ![](own.jpg) ![](own.jpg) ![](../../outside.png) ![](https://example.org/a.png) ![]({})\n\n    ![](example.svg)",
                replaced.file_name().unwrap().to_string_lossy()
            ),
        )?;
        let other = root.join("another.md");
        fs::write(
            &other,
            "[photo](<shared image.png>)\n\n<img src='html.svg'>\n\n![pic][ref]\n\n[ref]: ref.png",
        )?;
        let plan = Deletion::inspect(&root, &note, &data)?;
        assert_eq!(
            plan.image_names().collect::<Vec<_>>(),
            [Path::new("notes/own.jpg")]
        );
        let cancel = index::Cancel::default();
        index::cancel(&cancel);
        assert!(plan.apply_checked(&cancel).is_err());
        assert!(note.exists() && single.exists());
        let mut open = plan.clone();
        open.preserve_references(&other, "[[notes/own.jpg|elsewhere]]");
        assert_eq!(open.attachments(), 0);
        fs::write(root.join("new.md"), "![](notes/own.jpg)")?;
        assert!(plan.apply().is_err());
        assert!(note.exists() && single.exists());
        fs::remove_file(root.join("new.md"))?;
        plan.apply()?;
        assert!(!note.exists() && !single.exists());
        for path in [&shared, &html, &refdef, &outside, &in_code, &replaced] {
            assert!(path.exists());
        }
        Ok(())
    }

    #[test]
    fn incomplete_checks_or_opt_out_only_remove_the_note() -> Result<()> {
        let t = tempfile::tempdir()?;
        let root = normal_path(t.path())?;
        let app = root.join("data");
        fs::create_dir(&app)?;
        let a = root.join("a.md");
        let image = root.join("a.png");
        fs::write(&image, b"image")?;
        fs::write(&a, "![](a.png)")?;
        let mut plan = Deletion::inspect(&root, &a, &app)?;
        assert_eq!(plan.count(), 2);
        plan.remove_images = false;
        assert_eq!(plan.count(), 1);
        plan.apply()?;
        assert!(image.exists() && !a.exists());
        fs::write(&a, "![](a.png)")?;
        fs::write(root.join("broken.md"), [0xff, 0x81, 0x0])?;
        let plan = Deletion::inspect(&root, &a, &app)?;
        assert!(plan.image_check_failed);
        plan.apply()?;
        assert!(image.exists() && !a.exists());
        Ok(())
    }
}
