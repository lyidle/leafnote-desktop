//! All maintenance is constrained to exact LeafNote-owned paths.
use super::search::NAME;
use crate::i18n::Message;
use anyhow::{Result, ensure};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

static LOG_ACCESS: std::sync::Mutex<()> = std::sync::Mutex::new(());
const MAX_LOG: u64 = 192 * 1024;
pub const LOG: &str = "events.log";
const LAST: &str = "previous.log";
pub fn cache(root: &Path) -> PathBuf {
    root.join("cache")
}
pub fn logs(root: &Path) -> PathBuf {
    root.join("logs")
}
fn ensure_dir(root: &Path, dir: &Path) -> Result<()> {
    ensure!(dir.parent() == Some(root), Message::new("数据目录不正确"));
    fs::create_dir_all(dir)?;
    ensure!(
        dir.canonicalize()?.parent() == Some(root.canonicalize()?.as_path()) && !dir.is_symlink(),
        Message::new("数据目录已重定向")
    );
    Ok(())
}
pub fn validate_existing(root: &Path) -> Result<()> {
    for dir in [cache(root), logs(root)] {
        if dir.try_exists()? || dir.is_symlink() {
            ensure_dir(root, &dir)?;
        }
    }
    Ok(())
}
pub fn directory(root: &Path, is_log: bool) -> Result<PathBuf> {
    let path = if is_log { logs(root) } else { cache(root) };
    ensure_dir(root, &path)?;
    Ok(path)
}
pub fn index_path(root: &Path) -> Result<PathBuf> {
    let dir = directory(root, false)?;
    let path = dir.join(NAME);
    ensure!(!path.is_symlink(), Message::new("索引文件已重定向"));
    Ok(path)
}
fn remove(root: &Path, dir: &Path, names: &[&str]) -> Result<()> {
    if !dir.try_exists()? {
        return Ok(());
    }
    ensure_dir(root, dir)?;
    for name in names {
        let path = dir.join(name);
        if path.try_exists()? {
            let canonical = path.canonicalize()?;
            ensure!(
                canonical.parent() == Some(dir.canonicalize()?.as_path())
                    && fs::symlink_metadata(&path)?.is_file(),
                Message::new("文件路径已改变")
            );
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}
pub fn clean(root: &Path, is_log: bool) -> Result<()> {
    if is_log {
        let _guard = LOG_ACCESS.lock().unwrap_or_else(|e| e.into_inner());
        remove(root, &logs(root), &[LOG, LAST])
    } else {
        remove(root, &cache(root), &[NAME])
    }
}
pub fn usage(root: &Path, is_log: bool) -> u64 {
    let files = if is_log {
        vec![logs(root).join(LOG), logs(root).join(LAST)]
    } else {
        vec![cache(root).join(NAME)]
    };
    files
        .iter()
        .filter_map(|p| fs::symlink_metadata(p).ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}
// Keep log files free of note names and contents. Persist the event ID,
// and localize only when the user views the recent entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Started,
    Interrupted,
    Panic,
    Error,
    OpenQueueFailed,
    ScanFailed,
    IndexUpdated,
    IndexFailed,
    CacheFailed,
    Removed,
    LoadFailed,
    SaveFailed,
    Copied,
    Moved,
    Renamed,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct LogEntry {
    at: String,
    event: Event,
    source: Option<String>,
    version: String,
}
impl std::fmt::Display for LogEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let key = match self.event {
            Event::Started => "已启动",
            Event::Interrupted => "上次未正常退出",
            Event::Panic => "程序异常",
            Event::Error => "操作失败",
            Event::OpenQueueFailed => "无法接收其他进程的打开请求",
            Event::ScanFailed => "笔记目录扫描失败",
            Event::IndexUpdated => "已更新搜索索引",
            Event::IndexFailed => "搜索索引更新失败",
            Event::CacheFailed => "搜索缓存写入失败",
            Event::Removed => "已清理删除项及搜索索引",
            Event::LoadFailed => "载入笔记失败",
            Event::SaveFailed => "保存笔记失败，已保留内存中的更改",
            Event::Copied => "项目已复制",
            Event::Moved => "项目已移动",
            Event::Renamed => "项目已重命名",
        };
        write!(f, "{}   {}", self.at, crate::i18n::tr(key))?;
        if let Some(at) = &self.source {
            write!(f, " {at}")?;
        }
        Ok(())
    }
}

#[track_caller]
pub fn record(root: &Path, event: Event) {
    let Ok(_guard) = LOG_ACCESS.try_lock() else {
        return;
    };
    let failed = matches!(
        event,
        Event::Error
            | Event::LoadFailed
            | Event::SaveFailed
            | Event::IndexFailed
            | Event::CacheFailed
            | Event::ScanFailed
            | Event::OpenQueueFailed
    );
    let _ = write_log(
        root,
        event,
        if failed {
            Some(crate::incident::caller())
        } else {
            None
        },
    );
}
pub fn panic_at(root: &Path, source: &str) {
    let Ok(_guard) = LOG_ACCESS.try_lock() else {
        return;
    };
    let _ = write_log(root, Event::Panic, Some(source.to_string()));
}
pub fn export(root: &Path, dest: &Path) -> Result<()> {
    let _guard = LOG_ACCESS.lock().unwrap_or_else(|e| e.into_inner());
    use anyhow::Context as _;
    use std::io::Read;
    let dir = directory(root, true)?;
    ensure!(
        dest.parent()
            .context(Message::new("请选择文件位置"))?
            .canonicalize()?
            != dir.canonicalize()?
            && !dest.is_symlink(),
        Message::new("请选择日志目录以外的位置")
    );
    let mut data = String::new();
    for name in [LAST, LOG] {
        let path = dir.join(name);
        if !path.try_exists()? {
            continue;
        }
        ensure!(
            fs::symlink_metadata(&path)?.is_file(),
            Message::new("日志文件已重定向")
        );
        let mut content = String::new();
        fs::File::open(path)?
            .take(MAX_LOG + 1024)
            .read_to_string(&mut content)?;
        for entry in content
            .lines()
            .filter_map(|line| serde_json::from_str::<LogEntry>(line).ok())
        {
            data.push_str(&serde_json::to_string(&entry)?);
            data.push('\n');
        }
    }
    super::file::atomic_write(dest, data.as_bytes())
}
fn write_log(root: &Path, event: Event, source: Option<String>) -> Result<()> {
    let dir = directory(root, true)?;
    let file = dir.join(LOG);
    ensure!(!file.is_symlink(), Message::new("日志文件已重定向"));
    if file.metadata().is_ok_and(|m| m.len() >= MAX_LOG) {
        remove(root, &dir, &[LAST])?;
        fs::rename(&file, dir.join(LAST))?;
    }
    let mut out = OpenOptions::new().create(true).append(true).open(file)?;
    let entry = LogEntry {
        at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        event,
        source,
        version: format!(
            "{} {} {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
    };
    writeln!(out, "{}", serde_json::to_string(&entry)?)?;
    Ok(())
}
pub fn recent(root: &Path) -> Vec<LogEntry> {
    let path = logs(root).join(LOG);
    if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_LOG + 1024) {
        return vec![];
    }
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .rev()
        .take(40)
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_owned_files_removed() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        record(root, Event::Started);
        let raw = fs::read_to_string(logs(root).join(LOG))?;
        assert!(raw.contains("started"));
        panic_at(root, "file.rs:42");
        let dest = root.join("export.log");
        export(root, &dest)?;
        assert!(fs::read_to_string(dest)?.contains("file.rs:42"));
        assert!(export(root, &logs(root).join(LOG)).is_err());
        assert!(!raw.contains("已启动"));
        let entries = recent(root);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].event, Event::Panic);
        assert_eq!(entries[1].event, Event::Started);
        assert!(entries[1].to_string().ends_with("已启动"));
        record(root, Event::Error);
        let last = recent(root).remove(0).source.unwrap();
        assert!(last.starts_with("maintenance.rs:") && !last.contains(env!("CARGO_MANIFEST_DIR")));
        fs::write(logs(root).join("my.md"), b"mine")?;
        fs::write(index_path(root)?, b"cache")?;
        clean(root, true)?;
        clean(root, false)?;
        assert_eq!(usage(root, false) + usage(root, true), 0);
        assert!(logs(root).join("my.md").exists());
        Ok(())
    }
}
