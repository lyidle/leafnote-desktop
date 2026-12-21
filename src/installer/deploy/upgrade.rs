//! In-place upgrade, after the caller has acquired the per-user lease.
//! The installed receipt remains authoritative for profile and shortcut choices.
use super::*;
use discovery::Existing;
use std::io::Read;
use switch::{Staging, Stamp};

mod switch;
#[cfg(all(test, windows))]
mod tests;

pub(super) fn run(item: &Existing) -> Result<Install> {
    #[cfg(windows)]
    let prepare = |old: &Receipt, next: &Receipt, staged: &Path| {
        let tx = windows::prepare_upgrade(old, next, staged)?;
        Ok(move || Ok(tx.commit()?))
    };
    #[cfg(target_os = "macos")]
    let prepare = |_: &Receipt, _: &Receipt, _: &Path| Ok(|| Ok(()));
    upgrade_with(item, &env::current_exe()?, running::active_at, prepare)
}

fn paths() -> Result<Vec<PathBuf>> {
    #[cfg(windows)]
    let mut paths = vec![executable(Path::new("")), uninstaller(Path::new(""))];
    #[cfg(target_os = "macos")]
    let mut paths = {
        let mut files = Vec::new();
        for bundle in mac_bundle::INSTALLED {
            files.extend(bundle.files(tr("应用文件已重定向"))?);
        }
        let exe = executable(Path::new(""));
        files.sort_by_key(|path| path != &exe);
        files
    };
    paths.push(RECEIPT.into());
    Ok(paths)
}

#[cfg(windows)]
fn native(path: &Path) -> Result<bool> {
    use std::io::{Seek, SeekFrom};
    let mut file = fs::File::open(path)?;
    let mut dos = [0; 64];
    file.read_exact(&mut dos)?;
    let pe = u32::from_le_bytes(dos[60..].try_into()?);
    if &dos[..2] != b"MZ" || pe > 4096 - 24 {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(pe.into()))?;
    let mut coff = [0; 6];
    file.read_exact(&mut coff)?;
    let machine = u16::from_le_bytes(coff[4..].try_into()?);
    Ok(&coff[..4] == b"PE\0\0"
        && matches!(
            (env::consts::ARCH, machine),
            ("x86", 0x014c) | ("x86_64", 0x8664) | ("aarch64", 0xaa64)
        ))
}

#[cfg(target_os = "macos")]
fn native(path: &Path) -> Result<bool> {
    let mut header = [0; 8];
    fs::File::open(path)?.read_exact(&mut header)?;
    let cpu = u32::from_le_bytes(header[4..].try_into()?);
    Ok(header[..4] == 0xfeedfacfu32.to_le_bytes()
        && matches!(
            (env::consts::ARCH, cpu),
            ("x86_64", 0x01000007) | ("aarch64", 0x0100000c)
        ))
}

pub(super) fn same_arch(dir: &Path) -> Result<()> {
    #[cfg(windows)]
    let helper = uninstaller(dir);
    #[cfg(target_os = "macos")]
    let helper = dir.join("Uninstall.app/Contents/MacOS/Uninstall");
    ensure!(
        native(&executable(dir))? && native(&helper)?,
        tr("请使用与已安装程序相同架构的升级包。")
    );
    Ok(())
}

#[cfg(windows)]
fn guard(dir: &Path) -> Result<[fs::File; 3]> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ,
    };
    // Opening an active image for write fails even when its UI is hidden.
    // Keep other writers off both images and the receipt through rollback.
    // The receipt itself needs only read access. No bytes are written.
    let open = |path| {
        fs::File::options()
            .write(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .context(tr("请先退出墨页和所有便签"))
    };
    let receipt = fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(dir.join(RECEIPT))
        .context(tr("安装记录已改变"))?;
    Ok([open(executable(dir))?, open(uninstaller(dir))?, receipt])
}

fn upgrade_with<C: FnOnce() -> Result<()>>(
    item: &Existing,
    source: &Path,
    active: impl Fn(&Path) -> Result<bool>,
    prepare: impl FnOnce(&Receipt, &Receipt, &Path) -> Result<C>,
) -> Result<Install> {
    let dir = &item.dir;
    let changed = tr("安装记录已改变");
    ensure!(
        maintenance::newer(&item.version),
        tr("已存在安装记录，未覆盖")
    );
    let old = Receipt::read(dir)?;
    ensure!(old.version == item.version, "{changed}");
    let paths = paths()?;
    let originals = paths
        .iter()
        .map(|relative| Ok((relative.clone(), Stamp::read(&dir.join(relative))?)))
        .collect::<Result<Vec<_>>>()?;
    ensure!(discovery::at(dir).as_ref() == Some(item), "{changed}");
    same_arch(dir)?;
    #[cfg(target_os = "macos")]
    for bundle in mac_bundle::INSTALLED {
        bundle.verify_signature(dir, tr("安装副本签名校验失败"))?;
    }
    let idle = || -> Result<()> {
        let quit = tr("请先退出墨页和所有便签");
        ensure!(!active(dir).context(quit)?, "{quit}");
        Ok(())
    };
    idle()?;

    let mut stage = Staging::create(dir)?;
    let copied = payload(old.spec.clone(), source, &stage.dir).and_then(|next| {
        #[cfg(windows)]
        let next = Receipt {
            shortcut_name: old.shortcut_name.clone(),
            ..next
        };
        #[cfg(target_os = "macos")]
        let next = Receipt {
            desktop_id: old.desktop_id,
            ..next
        };
        write_receipt(&stage.dir, &next)?;
        Ok(next)
    });
    let inventory = stage.inventory(&paths);
    let next = copied.inspect_err(|_| stage.retain_confirmed(source))?;
    inventory?;
    let invalid = tr("复制校验失败，未写入安装目录");
    ensure!(
        discovery::verified_payload(&stage.dir, &next).is_some(),
        "{invalid}"
    );
    same_arch(&stage.dir)?;
    ensure!(discovery::matches_receipt(&stage.dir, &next), "{invalid}");

    // No writes to the installation have occurred. Check the original again
    // after the potentially long copy and acquire all resources before moving.
    ensure!(
        Receipt::read(dir)? == old && discovery::at(dir).as_ref() == Some(item),
        "{changed}"
    );
    let commit = prepare(&old, &next, &stage.dir)?;
    #[cfg(windows)]
    let _guards = (guard(dir)?, guard(&stage.dir)?);
    stage.switch(dir, &originals, idle, || {
        check(&next)?;
        ensure!(discovery::matches_receipt(dir, &next), "{changed}");
        commit()
    })?;
    Ok(next.spec)
}
