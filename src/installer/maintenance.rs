//! One installation per application and user. The first scan is for UI feedback;
//! the second, under an exclusive lease, is authoritative at commit time.
use super::{
    Install, deploy,
    discovery::{self, Existing},
    tr,
};
use anyhow::{Context as _, Result, ensure};

fn version(text: &str) -> Option<[u16; 3]> {
    let mut fields = text.split('.');
    let mut numbers = [0; 3];
    for part in &mut numbers {
        let field = fields.next()?;
        if !field.bytes().all(|b| b.is_ascii_digit()) || field.len() > 1 && field.starts_with('0') {
            return None;
        }
        *part = field.parse().ok()?;
    }
    fields.next().is_none().then_some(numbers)
}

pub(super) fn newer(installed: &str) -> bool {
    version(env!("CARGO_PKG_VERSION"))
        .zip(version(installed))
        .is_some_and(|(package, existing)| package > existing)
}

fn allowed(found: &[Existing], upgrade: Option<&Existing>) -> bool {
    match upgrade {
        None => found.is_empty(),
        // A manually entered location can be absent from the OS index.
        Some(item) => {
            newer(&item.version) && (found.is_empty() || found == std::slice::from_ref(item))
        }
    }
}

fn verified() -> Result<Vec<Existing>> {
    discovery::verified_scan().context(tr("无法完成安装检测，请检查磁盘连接后重试。"))
}

pub(super) fn install(spec: Install) -> Result<Install> {
    let _lease = lease().context(tr("正在进行另一项安装，请稍后重试。"))?;
    ensure!(
        allowed(&verified()?, None) && discovery::at(&spec.dir).is_none(),
        "{}",
        tr("已检测到安装副本，请重新打开向导查看版本。")
    );
    deploy::install(spec)
}

// Check before asking the user to close their app, and once more before
// consuming a confirmation. The deployment transaction checks it again.
pub(super) fn check_target(item: &Existing, confirmed: bool) -> Result<()> {
    ensure!(
        newer(&item.version)
            && discovery::at(&item.dir).as_ref() == Some(item)
            && (!confirmed || allowed(&verified()?, Some(item))),
        "{}",
        tr("安装状态已改变，请重新打开向导。")
    );
    deploy::check_upgrade_arch(&item.dir)
}

pub(super) fn upgrade(item: &Existing) -> Result<Install> {
    let _lease = lease().context(tr("正在进行另一项安装，请稍后重试。"))?;
    ensure!(
        allowed(&verified()?, Some(item)),
        "{}",
        tr("安装状态已改变，请重新打开向导。")
    );
    deploy::upgrade(item)
}

fn lease_name() -> String {
    let app = env!("CARGO_PKG_NAME");
    if cfg!(test) {
        format!("{app}.test.{}", std::process::id())
    } else {
        app.into()
    }
}

#[cfg(windows)]
fn lease() -> std::io::Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{FromRawHandle as _, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
    };
    let name: Vec<u16> = format!(r"Local\{}.setup", lease_name())
        .encode_utf16()
        .chain([0])
        .collect();
    // Only object existence matters. The kernel releases it if the wizard exits.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let guard = unsafe { OwnedHandle::from_raw_handle(handle) };
    if taken {
        return Err(std::io::ErrorKind::WouldBlock.into());
    }
    Ok(guard)
}

#[cfg(target_os = "macos")]
fn lease() -> Result<impl Drop> {
    use std::{
        env, fs,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
        path::PathBuf,
    };
    struct Guard(fs::File, PathBuf);
    fn same(file: &fs::File, path: &std::path::Path) -> bool {
        file.metadata()
            .ok()
            .zip(path.symlink_metadata().ok())
            .is_some_and(|(a, b)| {
                a.is_file()
                    && a.nlink() == 1
                    && a.uid() == unsafe { libc::geteuid() }
                    && a.dev() == b.dev()
                    && a.ino() == b.ino()
            })
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            if same(&self.0, &self.1) {
                let _ = fs::remove_file(&self.1);
            }
        }
    }
    let path = env::temp_dir().join(format!("{}.setup.{}.lock", lease_name(), unsafe {
        libc::geteuid()
    }));
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    file.try_lock()?;
    ensure!(same(&file, &path), "Setup lock changed");
    Ok(Guard(file, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_older_verified_install_can_be_upgraded() {
        let one = Existing {
            dir: "A".into(),
            version: "0.0.1".into(),
        };
        let other = Existing {
            dir: "B".into(),
            ..one.clone()
        };
        let equal = Existing {
            version: env!("CARGO_PKG_VERSION").into(),
            ..one.clone()
        };
        assert!(allowed(&[], None));
        assert!(!allowed(std::slice::from_ref(&one), None));
        assert!(!allowed(&[], Some(&equal)));
        assert!(allowed(std::slice::from_ref(&one), Some(&one)));
        assert!(allowed(&[], Some(&one)));
        assert!(!allowed(&[other.clone(), one.clone()], Some(&one)));
        assert!(!allowed(&[other], Some(&one)));
        assert!(version("0.10.0").unwrap() > version("0.9.99").unwrap());
        for bad in [
            "0.1",
            "0.0.0.1",
            "0.03.0",
            "0.0.0-beta",
            "65536.0.0",
            "+0.0.0",
            "65535.0.0",
        ] {
            assert!(!newer(bad));
        }
    }
    #[test]
    fn concurrent_wizards_cannot_both_write() {
        let owner = lease().unwrap();
        assert!(lease().is_err());
        drop(owner);
        assert!(lease().is_ok());
    }
}
