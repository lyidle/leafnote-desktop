//! The native wizard runs from a verified copy of the same program that
//! is installed. Setup launchers themselves never handle document open events.
mod cleanup;
mod deploy;
mod discovery;
pub(crate) mod files;
mod integration;
#[cfg(any(target_os = "macos", test))]
mod mac_bundle;
#[cfg(any(target_os = "macos", test))]
mod mac_desktop;
mod maintenance;
pub(crate) mod running;
#[cfg(windows)]
mod windows;
mod wizard;
use crate::{
    i18n::{tf, tr},
    platform, storage,
};
use anyhow::{Context, Result, ensure};
pub(crate) use cleanup::copy_data_owner;
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
pub use wizard::show;

const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RECEIPT: &str = ".leafnote-install.json";

#[derive(Clone, Serialize, Deserialize, Debug, Eq, PartialEq)]
pub struct Install {
    dir: PathBuf,
    data: Option<PathBuf>,
    desktop: bool,
    menu: bool,
}
#[derive(Serialize, Deserialize, Debug, Eq, PartialEq)]
struct Receipt {
    #[cfg(target_os = "macos")]
    desktop_id: Option<mac_desktop::LinkId>,
    app: String,
    #[cfg(windows)]
    shortcut_name: String,
    version: String,
    spec: Install,
    // Windows hashes the executable. macOS binds both signed bundles to this installation.
    sha256: String,
}
fn executable(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        dir.join("LeafNote.exe")
    } else {
        dir.join("LeafNote.app/Contents/MacOS/LeafNote")
    }
}
#[cfg(windows)]
fn uninstaller(dir: &Path) -> PathBuf {
    dir.join("Uninstall.exe")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Removal {
    program: bool,
    system: bool,
    data: bool,
}
impl Default for Removal {
    fn default() -> Self {
        Self {
            program: true,
            system: true,
            data: false,
        }
    }
}
impl Removal {
    fn valid(self) -> bool {
        (self.system || self.data) && (!self.program || self.system)
    }

    fn set_program(&mut self, on: bool) {
        self.program = on;
        self.system |= on;
    }
}

impl Install {
    fn suggested() -> Result<Self> {
        let base = directories::BaseDirs::new().context(tr("未找到用户目录"))?;
        let dir = if cfg!(windows) {
            base.data_local_dir().join("Programs")
        } else {
            base.home_dir().join("Applications")
        }
        .join("LeafNote");
        Ok(Self {
            dir,
            data: None,
            desktop: true,
            menu: cfg!(windows),
        })
    }
    fn data_anchor(&self) -> Result<PathBuf> {
        // None follows the chosen installation, including a different parent.
        ensure!(self.dir.is_absolute(), tr("数据目录无效"));
        Ok(self.data.clone().unwrap_or_else(|| self.dir.join("data")))
    }
    fn data_dir(&self) -> Result<PathBuf> {
        self.data_anchor()
    }
}
/// A broken link or an unreadable marker must not turn an installation into
/// a new, apparently empty portable profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Layout {
    Standalone,
    Installed,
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
        (true, false) => Ok(Layout::Installed),
        (false, true) => Ok(Layout::Portable),
        (false, false) => Ok(Layout::Standalone),
    }
}

impl Receipt {
    fn read(home: &Path) -> Result<Self> {
        files::directory(home)?;
        files::directory(&home.join("data"))?;
        ensure!(
            layout(home)? == Layout::Installed,
            "{}",
            tr("没有安装记录，请从已安装的墨页运行卸载")
        );
        let file = home.join(RECEIPT);
        let meta = files::regular(&file)?.context(tr("没有安装记录，请从已安装的墨页运行卸载"))?;
        ensure!(
            meta.is_file() && meta.len() <= 65536,
            "{}",
            tr("安装记录不可用")
        );
        let r: Self = serde_json::from_slice(&fs::read(file)?)?;
        #[cfg(windows)]
        ensure!(
            crate::i18n::is_app_name(&r.shortcut_name),
            "{}",
            tr("安装记录不可用")
        );
        ensure!(
            r.app == "dev.leafnote.desktop" && r.spec.dir == home && home.is_absolute(),
            "{}",
            tr("安装记录与目录不符")
        );
        ensure!(
            r.spec
                .data
                .as_ref()
                .is_none_or(|d| d.is_absolute() && !d.starts_with(home) && !home.starts_with(d)),
            "{}",
            tr("数据目录无效")
        );
        Ok(r)
    }
}
pub fn installed_here() -> bool {
    deploy::current().is_ok()
}
pub(crate) fn installed_data(home: &Path) -> Result<PathBuf> {
    Receipt::read(home)?.spec.data_dir()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_install_defaults_to_desktop_and_windows_start_menu() -> Result<()> {
        let spec = Install::suggested()?;
        assert_eq!((spec.desktop, spec.menu), (true, cfg!(windows)));
        Ok(())
    }

    #[test]
    fn suggested_paths_use_native_separators() -> Result<()> {
        let spec = Install::suggested()?;
        let parent = if cfg!(windows) {
            "Programs"
        } else {
            "Applications"
        };
        assert!(spec.dir.ends_with(Path::new(parent).join("LeafNote")));
        assert_eq!(spec.data_dir()?, spec.dir.join("data"));
        for path in [&spec.dir, &spec.data_dir()?, &executable(&spec.dir)] {
            assert!(path.is_absolute());
            #[cfg(windows)]
            assert!(!path.to_string_lossy().contains('/'), "{}", path.display());
        }
        Ok(())
    }
}
