//! A second file-open uses the existing app and its shared document map.
//! The mailbox is private to the chosen data directory. No network listener,
//! polling loop, shell command or arbitrary URL is involved.
use super::{index, normal_path};
use crate::i18n::Message;
use anyhow::{Context, Result, ensure};
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

const MAX: usize = 256 * 1024;
const FOLDER: &str = "open-requests";
#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub files: Vec<PathBuf>,
    pub sticky: bool,
}
impl Request {
    pub fn local(mut self) -> Self {
        self.files.retain(|p| {
            if !p.is_absolute() || !index::supported(p) {
                return false;
            }
            let path = p.to_string_lossy();
            !path.starts_with(r"\\") && !path.starts_with("//") && p.is_file()
        });
        self.files.truncate(512);
        self
    }
}
pub enum Event {
    Open(Request),
    Mailbox,
}
pub type Sender = async_channel::Sender<Event>;
fn folder(root: &Path) -> Result<PathBuf> {
    let dir = root.join(FOLDER);
    fs::create_dir_all(&dir)?;
    ensure!(
        !dir.is_symlink() && normal_path(&dir)? == dir,
        Message::new("文件打开队列已重定向")
    );
    Ok(dir)
}
pub fn send(root: &Path, request: Request) -> Result<()> {
    let dir = folder(&normal_path(root)?)?;
    let mut temp = tempfile::Builder::new()
        .prefix("leaf-")
        .rand_bytes(18)
        .tempfile_in(&dir)?;
    let bytes = serde_json::to_vec(&request)?;
    ensure!(bytes.len() <= MAX, Message::new("一次打开的文件过多"));
    temp.write_all(&bytes)?;
    let path = temp.path().with_extension("open");
    drop(temp.persist_noclobber(&path)?);
    // The owning instance may still be loading the font or constructing its
    // first window. Acknowledge delivery before the second process exits.
    for _ in 0..80 {
        if !path.try_exists()? {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if path.parent() == Some(&dir)
        && fs::symlink_metadata(&path).is_ok_and(|m| m.is_file())
        && fs::read(&path)? == bytes
    {
        fs::remove_file(path)?;
    }
    anyhow::bail!(Message::new(
        "已有墨页实例占用此数据目录，未确认文件打开请求。请在原窗口打开。"
    ))
}
fn owned(path: &Path) -> bool {
    path.extension().is_some_and(|s| s == "open")
        && path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix("leaf-"))
            .is_some_and(|id| id.len() == 18 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
}
pub fn listen(root: &Path, tx: Sender) -> Result<notify::RecommendedWatcher> {
    let dir = folder(root)?;
    let listener = tx.clone();
    let mut watcher = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
        if let Ok(event) = e
            && event.paths.iter().any(|p| owned(p))
        {
            let _ = listener.try_send(Event::Mailbox);
        }
    })?;
    watcher.watch(&dir, RecursiveMode::NonRecursive)?;
    let _ = tx.try_send(Event::Mailbox);
    Ok(watcher)
}
pub fn receive(root: &Path) -> Result<Vec<Request>> {
    let dir = folder(root)?;
    let mut out = vec![];
    for entry in fs::read_dir(&dir)? {
        let path = entry?.path();
        if !owned(&path) || path.parent() != Some(&dir) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file()
            || meta.len() > MAX as u64
            || normal_path(&path).ok().as_ref() != Some(&path)
        {
            continue;
        }
        let Ok(content) = fs::read(&path) else {
            continue;
        };
        let Ok(request) = serde_json::from_slice::<Request>(&content) else {
            continue;
        };
        if fs::remove_file(&path).is_ok()
            && meta
                .modified()?
                .elapsed()
                .with_context(|| Message::new("无效的请求时间"))?
                < Duration::from_secs(15)
        {
            out.push(request.local());
        }
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_fresh_local_markdown_requests_are_consumed() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = normal_path(tmp.path())?;
        let notes = folder(&root)?;
        let file = root.join("例子.md");
        fs::write(&file, "hello")?;
        let keep = notes.join("personal.open");
        fs::write(&keep, "hello")?;
        let a = Request {
            files: vec![file.clone(), PathBuf::from("foo.md"), root.join("run.exe")],
            sticky: true,
        };
        fs::write(
            notes.join("leaf-012345678901234567.open"),
            serde_json::to_vec(&a)?,
        )?;
        let mut result = receive(&root)?;
        assert_eq!(result.len(), 1);
        let r = result.pop().unwrap();
        assert_eq!(r.files, vec![file]);
        assert!(r.sticky && keep.is_file());
        assert!(receive(&root)?.is_empty());
        Ok(())
    }
}
