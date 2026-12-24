//! Distribution packages install a read-only binary. Mutable state belongs to the user.
use crate::{i18n::tr, storage};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[path = "files.rs"]
pub(crate) mod files;

pub const RECEIPT: &str = ".leafnote-install.json";

pub fn installed_here() -> bool {
    // No application-owned uninstall wizard. System packages belong to the package manager.
    false
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Layout {
    Standalone,
    Portable,
}

pub(crate) fn layout(home: &Path) -> Result<Layout> {
    let present = |name: &str| -> Result<bool> {
        match fs::symlink_metadata(home.join(name)) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    };
    match (present(RECEIPT)?, present(storage::FLAG)?) {
        (true, true) => anyhow::bail!(
            "{}",
            tr(
                "安装记录与便携标记冲突。请备份并移出便携版 data 文件夹，恢复原程序后再卸载或升级。"
            )
        ),
        (true, false) => anyhow::bail!(tr("安装记录不可用")),
        (false, true) => Ok(Layout::Portable),
        (false, false) => Ok(Layout::Standalone),
    }
}
