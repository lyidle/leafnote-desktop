//! Per-install, per-user login entries. A scheduler change is only made by an
//! explicit settings or setup action, never by loading preferences.
use crate::domain::settings::Startup;
use anyhow::Result;
#[cfg(not(target_os = "linux"))]
use anyhow::ensure;
use sha2::{Digest, Sha256};
use std::path::Path;
pub fn identity(exe: &Path) -> String {
    format!("dev.leafnote.login.{}", install_id(exe))
}

pub(super) fn install_id(exe: &Path) -> String {
    let mut name = exe.to_string_lossy().to_string();
    if cfg!(windows) {
        name = name.to_lowercase();
    }
    format!("{:x}", Sha256::digest(name.as_bytes()))[..16].to_owned()
}

#[cfg(windows)]
pub fn apply(exe: &Path, mode: Startup) -> Result<()> {
    use anyhow::Context;
    use std::io::ErrorKind;
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    ensure!(exe.is_absolute(), crate::i18n::tr("程序路径无效"));
    let id = identity(exe);
    let (reg, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    let old = reg.get_value::<String, _>(&id).ok();
    let standard = format!("\"{}\" --login", exe.display());
    let restore = || -> Result<()> {
        if let Some(old) = &old {
            reg.set_value(&id, old)?;
        } else if let Err(e) = reg.delete_value(&id)
            && e.kind() != ErrorKind::NotFound
        {
            return Err(e.into());
        }
        Ok(())
    };
    if mode == Startup::Standard {
        reg.set_value(&id, &standard)?;
    } else if let Err(e) = reg.delete_value(&id)
        && e.kind() != ErrorKind::NotFound
    {
        return Err(e.into());
    }
    let result = (|| -> Result<()> {
        let powershell = std::path::PathBuf::from(
            std::env::var_os("SystemRoot").context(crate::i18n::tr("系统目录不可用"))?,
        )
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let out = super::hidden(powershell)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("startup.ps1"),
            ])
            .env("LEAFNOTE_TASK_ID", &id)
            .env("LEAFNOTE_TASK_EXE", exe)
            .env(
                "LEAFNOTE_TASK_ON",
                if mode == Startup::Early { "1" } else { "0" },
            )
            .output()?;
        ensure!(
            out.status.success(),
            crate::i18n::tr("无法修改当前用户的登录任务，请检查任务计划程序权限")
        );
        Ok(())
    })();
    if result.is_err() {
        restore()?;
    }
    result
}

#[cfg(any(target_os = "macos", test))]
fn plist(exe: &Path, mode: Startup) -> String {
    let id = identity(exe);
    let path = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let process = if mode == Startup::Early {
        "Interactive"
    } else {
        "Standard"
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{id}</string>
<key>ProgramArguments</key><array><string>{path}</string><string>--login</string></array>
<key>LimitLoadToSessionType</key><string>Aqua</string>
<key>ProcessType</key><string>{process}</string>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
    )
}
#[cfg(target_os = "macos")]
pub fn apply(exe: &Path, mode: Startup) -> Result<()> {
    use anyhow::Context;
    use std::fs;
    let base = directories::BaseDirs::new().context(crate::i18n::tr("找不到主目录"))?;
    let agents = base.home_dir().join("Library/LaunchAgents");
    fs::create_dir_all(&agents)?;
    let path = agents.join(format!("{}.plist", identity(exe)));
    ensure!(!path.is_symlink(), crate::i18n::tr("登录任务文件已重定向"));
    if mode == Startup::Off {
        if path.try_exists()? {
            ensure!(
                path.canonicalize()?.parent() == Some(agents.canonicalize()?.as_path()),
                crate::i18n::tr("登录项路径无效")
            );
            fs::remove_file(path)?;
        }
    } else {
        crate::storage::file::atomic_write(&path, plist(exe, mode).as_bytes())?;
    }
    Ok(())
}
pub fn normal_priority() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, NORMAL_PRIORITY_CLASS, SetPriorityClass,
        };
        SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
    }
}
#[cfg(target_os = "linux")]
pub fn apply(exe: &Path, next: Startup) -> Result<()> {
    crate::linux::desktop_entry::autostart(
        exe,
        &identity(exe),
        next != Startup::Off,
        next == Startup::Early,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_are_data_and_login_agents_are_user_scoped() {
        let p = Path::new("/Users/Me/Apps & Notes/LeafNote");
        assert_ne!(identity(p), identity(Path::new("/Applications/LeafNote")));
        assert!(plist(p, Startup::Early).contains("Apps &amp; Notes"));
        assert!(plist(p, Startup::Early).contains("Interactive"));
        assert!(plist(p, Startup::Standard).contains("Standard"));
        let ps = include_str!("startup.ps1");
        assert!(ps.contains("Priority = 3") && ps.contains("RunLevel = 0"));
    }
}
