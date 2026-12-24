//! Default handlers are a system decision. Loading settings never registers
//! anything. Setup and Preferences both call the same explicit request.
use crate::storage::index::EXTENSIONS;
use anyhow::{Result, ensure};
use gpui_kit::BackgroundExecutor;
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

pub type Extensions = Vec<&'static str>;

/// Only rows the user actually changed. Never convert unchecked, untouched
/// suffixes into a request to reset someone else's preferred application.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub bind: Extensions,
    pub release: Extensions,
    #[cfg(target_os = "macos")]
    pub replacements: Vec<(Extensions, PathBuf)>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.bind.is_empty() && self.release.is_empty()
    }

    fn validate(&self) -> Result<()> {
        let mut types = self.bind.clone();
        types.extend_from_slice(&self.release);
        validate(&types)?;
        let n = types.len();
        types.sort_unstable();
        types.dedup();
        ensure!(n == types.len(), crate::i18n::tr("文件类型不能重复选择"));
        Ok(())
    }
}

pub fn markdown() -> Extensions {
    EXTENSIONS.iter().copied().filter(|s| *s != "txt").collect()
}

pub fn label(exts: &[&str]) -> String {
    exts.iter()
        .map(|e| format!(".{e}"))
        .collect::<Vec<_>>()
        .join("  ")
}

#[derive(Clone, Debug)]
pub struct Status {
    pub extensions: Extensions,
    pub current: Option<String>,
    pub ours: bool,
    #[cfg(windows)]
    pub registered: bool,
}

fn validate(exts: &[&str]) -> Result<()> {
    ensure!(
        !exts.is_empty() && exts.iter().all(|e| EXTENSIONS.contains(e)),
        crate::i18n::tr("请选择支持的文件类型")
    );
    Ok(())
}

/// AppKit requests run on the main thread. Windows shell queries can load
/// handler metadata, so keep them off the UI thread.
pub async fn inspect(pool: &BackgroundExecutor) -> Result<Vec<Status>> {
    inspect_for(std::env::current_exe()?, pool).await
}

pub async fn inspect_for(exe: PathBuf, pool: &BackgroundExecutor) -> Result<Vec<Status>> {
    let exe = crate::storage::normal_path(&exe)?;
    #[cfg(target_os = "linux")]
    {
        pool.spawn(async move { linux::inspect(&exe) }).await
    }
    #[cfg(windows)]
    {
        pool.spawn(async move { windows::inspect(&exe) }).await
    }
    #[cfg(target_os = "macos")]
    {
        let _ = pool;
        macos::inspect(&exe)
    }
}

pub async fn request(exe: PathBuf, changes: Changes, pool: &BackgroundExecutor) -> Result<String> {
    changes.validate()?;
    let exe = crate::storage::normal_path(&exe)?;
    #[cfg(target_os = "linux")]
    {
        pool.spawn(async move { linux::request(&exe, &changes) })
            .await
    }
    #[cfg(windows)]
    {
        pool.spawn(async move { windows::request(&exe, &changes) })
            .await
    }
    #[cfg(target_os = "macos")]
    {
        let _ = pool;
        macos::request(&exe, &changes).await
    }
}

#[cfg(windows)]
pub async fn forget(ext: &'static str, pool: &BackgroundExecutor) -> Result<String> {
    validate(&[ext])?;
    pool.spawn(async move {
        let exe = crate::storage::normal_path(&std::env::current_exe()?)?;
        windows::forget(&exe, ext)
    })
    .await
}

#[cfg(windows)]
pub fn uninstall(exe: &Path) -> Result<()> {
    windows::unregister(&crate::storage::normal_path(exe)?, EXTENSIONS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_omits_plain_text_and_rejects_other_suffixes() {
        assert_eq!(label(&markdown()), ".md  .markdown  .mdown  .mkd");
        assert!(validate(&markdown()).is_ok());
        assert!(validate(&["txt"]).is_ok());
        for bad in [&[][..], &["md", "exe"], &[".md"], &["../md"], &["md\\open"]] {
            assert!(validate(bad).is_err());
        }
    }
}
