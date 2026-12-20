//! User-level registration only. Shortcut and uninstall ownership is checked
//! on both paths. Directory names are never interpolated into script source.
use super::*;
use std::{io, process::Command};
use winreg::{
    RegKey, RegValue,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE},
    transaction::Transaction,
    types::ToRegValue,
};

fn powershell(script: &'static str) -> Result<Command> {
    let exe = PathBuf::from(env::var_os("SystemRoot").context(tr("未找到系统目录"))?)
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut c = platform::hidden(exe);
    c.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    Ok(c)
}
fn link_command(receipt: &Receipt, add: bool) -> Result<Command> {
    let spec = &receipt.spec;
    let mut cmd = powershell(include_str!("links.ps1"))?;
    cmd.env("LEAFNOTE_PROGRAM", executable(&spec.dir))
        .env("LEAFNOTE_LINK_NAME", &receipt.shortcut_name)
        .env("LEAFNOTE_MENU", if spec.menu { "1" } else { "0" })
        .env("LEAFNOTE_DESKTOP", if spec.desktop { "1" } else { "0" })
        .env("LEAFNOTE_ADD_LINKS", if add { "1" } else { "0" });
    Ok(cmd)
}
fn links(receipt: &Receipt, add: bool) -> Result<()> {
    if !receipt.spec.desktop && !receipt.spec.menu {
        return Ok(());
    }
    let r = link_command(receipt, add)?.output()?;
    ensure!(
        r.status.success(),
        "{}",
        tr("无法处理快捷方式，请检查权限或是否有同名快捷方式")
    );
    Ok(())
}
pub(super) fn registry_path(exe: &Path) -> String {
    let id = platform::startup::identity(exe);
    format!(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\LeafNote-{}",
        id.rsplit('.').next().unwrap()
    )
}
pub(super) fn uninstall_string(dir: &Path) -> String {
    format!(r#""{}""#, uninstaller(dir).display())
}

// Registration and removal must agree byte for byte even after changing
// the app language. Never delete a key based only on its path or value count.
fn registration(r: &Receipt) -> Result<[(&'static str, RegValue); 9]> {
    let dir = &r.spec.dir;
    let exe = executable(dir);
    let kib = installed_kib(dir)?;
    Ok([
        ("DisplayName", r.shortcut_name.to_reg_value()),
        ("DisplayVersion", r.version.to_reg_value()),
        ("Publisher", "LeafNote".to_reg_value()),
        ("InstallLocation", dir.display().to_string().to_reg_value()),
        ("DisplayIcon", exe.display().to_string().to_reg_value()),
        ("UninstallString", uninstall_string(dir).to_reg_value()),
        ("EstimatedSize", kib.to_reg_value()),
        ("NoModify", 1u32.to_reg_value()),
        ("NoRepair", 1u32.to_reg_value()),
    ])
}

fn verify_registration(
    expected: &[(&str, RegValue)],
    read: impl Fn(&str) -> io::Result<RegValue>,
) -> Result<()> {
    for (name, value) in expected {
        ensure!(
            optional(read(name))?.as_ref() == Some(value),
            tr("卸载记录已变更")
        );
    }
    Ok(())
}

// A user may already have removed just the system integration. Never
// recreate it, regenerate shortcuts or touch the login and association keys.
pub(super) fn prepare_upgrade(old: &Receipt, next: &Receipt, staged: &Path) -> Result<Transaction> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let path = registry_path(&executable(&old.spec.dir));
    let tx = Transaction::new()?;
    if let Some(key) =
        optional(user.open_subkey_transacted_with_flags(&path, &tx, KEY_READ | KEY_SET_VALUE))?
    {
        let expected = registration(old)?;
        let meta = key.query_info()?;
        ensure!(
            meta.sub_keys == 0 && meta.values as usize == expected.len(),
            tr("卸载记录已变更")
        );
        verify_registration(&expected, |name| key.get_raw_value(name))?;
        // Hold both writes in the same transaction until the final files
        // and receipt have passed verification at their installed paths.
        key.set_value("DisplayVersion", &next.version)?;
        key.set_value("EstimatedSize", &installed_kib(staged)?)?;
    }
    Ok(tx)
}

#[test]
fn upgrade_requires_the_exact_existing_registration() -> Result<()> {
    // Use in-memory values only, including the same strings in a different
    // instance and a missing value in a partially overwritten registration.
    let expected = [
        ("InstallLocation", r"D:\QA\LeafNote".to_reg_value()),
        ("DisplayVersion", "0.0.0".to_reg_value()),
    ];
    let existing = |key: &str| match key {
        "InstallLocation" => Ok(r"D:\QA\LeafNote".to_reg_value()),
        _ => Ok("0.0.0".to_reg_value()),
    };
    verify_registration(&expected, existing)?;
    for name in ["InstallLocation", "DisplayVersion"] {
        assert!(
            verify_registration(&expected, |key| if key == name {
                Ok("other".to_reg_value())
            } else {
                existing(key)
            })
            .is_err()
        );
    }
    assert!(verify_registration(&expected, |_| Err(io::ErrorKind::NotFound.into())).is_err());
    Ok(())
}

fn installed_kib(dir: &Path) -> Result<u32> {
    let bytes = executable(dir).metadata()?.len() + uninstaller(dir).metadata()?.len();
    Ok(u32::try_from(bytes.div_ceil(1024))?)
}

pub(super) fn register(r: &Receipt) -> Result<()> {
    let spec = &r.spec;
    let exe = executable(&spec.dir);
    let path = registry_path(&exe);
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let tx = Transaction::new()?;
    let (key, status) = user.create_subkey_transacted(&path, &tx)?;
    ensure!(
        status == winreg::enums::REG_CREATED_NEW_KEY,
        "{}",
        tr("已存在安装记录，未覆盖")
    );
    for (name, value) in registration(r)? {
        key.set_raw_value(name, &value)?;
    }
    drop(key);
    links(r, true)?;
    if let Err(error) = tx.commit() {
        links(r, false)?;
        return Err(error.into());
    }
    Ok(())
}

fn optional<T>(value: io::Result<T>) -> io::Result<Option<T>> {
    match value {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// Both login mechanisms can exist without readable settings. Compare the
// command as well as the per-install name, never remove someone else's value.
pub(super) fn unregister(r: &Receipt) -> Result<()> {
    let dir = &r.spec.dir;
    let exe = executable(dir);
    let path = registry_path(&exe);
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let tx = Transaction::new()?;
    if let Some(key) =
        optional(user.open_subkey_transacted_with_flags(&path, &tx, KEY_READ | KEY_SET_VALUE))?
    {
        let mut matched = Vec::new();
        for (name, value) in registration(r)? {
            if let Some(existing) = optional(key.get_raw_value(name))? {
                ensure!(existing == value, tr("卸载记录已变更"));
                matched.push(name);
            }
        }
        ensure!(
            matched.is_empty()
                || matched.iter().any(|name| matches!(
                    *name,
                    "InstallLocation" | "DisplayIcon" | "UninstallString"
                )),
            tr("卸载记录已变更")
        );
        for name in &matched {
            key.delete_value(name)?;
        }
        let meta = key.query_info()?;
        drop(key);
        if !matched.is_empty() && meta.sub_keys == 0 && meta.values == 0 {
            user.delete_subkey_transacted(&path, &tx)?;
        }
    }
    let id = platform::startup::identity(&exe);
    if let Some(run) = optional(user.open_subkey_transacted_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        &tx,
        KEY_READ | KEY_SET_VALUE,
    ))? && let Some(value) = optional(run.get_value::<String, _>(&id))?
    {
        ensure!(
            value == format!(r#""{}" --login"#, exe.display()),
            tr("登录项已变更，未移除")
        );
        run.delete_value(&id)?;
    }
    let result = powershell(include_str!("remove_task.ps1"))?
        .env("LEAFNOTE_TASK_ID", &id)
        .env("LEAFNOTE_PROGRAM", &exe)
        .output()?;
    ensure!(
        result.status.success(),
        tr("无法移除登录任务，请检查任务归属和权限")
    );
    platform::associations::uninstall(&exe)?;
    links(r, false)?;
    tx.commit()?;
    Ok(())
}

// The running wizard locks the program. Only a full uninstall schedules
// removal, and the helper will revalidate all three files after process exit.
pub(super) fn finish(r: &Receipt) -> Result<()> {
    let dir = &r.spec.dir;
    powershell(include_str!("finish.ps1"))?
        .current_dir(dir.parent().context(tr("缺少父目录"))?)
        .env("LEAFNOTE_PROGRAM", executable(dir))
        .env("LEAFNOTE_INSTALL_HASH", &r.sha256)
        .env("LEAFNOTE_UNINSTALL_HASH", deploy::uninstaller_hash())
        .env("LEAFNOTE_RECEIPT_HASH", deploy::hash(&dir.join(RECEIPT))?)
        .env("LEAFNOTE_EXIT_PID", std::process::id().to_string())
        .spawn()?;
    Ok(())
}
