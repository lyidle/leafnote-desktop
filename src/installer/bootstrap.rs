//! Small Windows package entry point. Stream the sealed payload to a unique
//! temporary directory, verify the exact binary, run its normal setup UI,
//! then discard the temporary copy immediately after the wizard exits.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[path = "../i18n/launcher.rs"]
mod i18n;
#[cfg(windows)]
#[path = "../native_report.rs"]
mod native_report;

use crate::i18n::tr;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Seek},
    process::Command,
};

// A single bounded Brotli payload follows the launcher PE sections.
#[path = "../packed/pe.rs"]
mod pe;

fn unpack() -> Result<()> {
    let mut packed = fs::File::open(std::env::current_exe()?)?;
    let at = pe::offset(&mut packed).context(tr("无法定位安装资源"))?;
    packed.seek(io::SeekFrom::Start(at))?;
    let mut header = [0u8; 52];
    packed.read_exact(&mut header)?;
    let compressed = u32::from_le_bytes(header[12..16].try_into()?) as u64;
    let size = u32::from_le_bytes(header[16..20].try_into()?) as u64;
    ensure!(
        &header[..12] == b"LeafNoteBr03"
            && (1..=128 * 1024 * 1024).contains(&size)
            && (1..=size).contains(&compressed)
            && at + header.len() as u64 + compressed <= packed.metadata()?.len(),
        "{}",
        tr("安装包不完整")
    );
    let tmp = tempfile::Builder::new()
        .prefix("LeafNoteSetup-")
        .tempdir()?;
    let path = tmp.path().join("LeafNote.exe");
    {
        let mut exe = fs::File::create_new(&path)?;
        let decoder = brotli_decompressor::Decompressor::new((&mut packed).take(compressed), 65536);
        ensure!(
            io::copy(&mut decoder.take(size + 1), &mut exe)? == size,
            "{}",
            tr("解压长度不符")
        );
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1); // FILE_SHARE_READ. Keep this handle through launch.
    }
    let mut file = options.open(&path)?;
    let mut check = Sha256::new();
    io::copy(&mut file, &mut check)?;
    ensure!(
        check.finalize().as_slice() == &header[20..],
        "{}",
        tr("程序校验失败，请重新获取安装包")
    );
    if std::env::args_os()
        .nth(1)
        .is_none_or(|arg| arg != "--verify-package")
    {
        let status = Command::new(&path)
            .current_dir(tmp.path())
            .arg("--install")
            .status()?;
        ensure!(status.success(), "{}", tr("安装向导未正常退出"));
    }
    drop(file);
    tmp.close()?;
    Ok(())
}
fn main() {
    if let Err(error) = unpack() {
        let message = format!("{}\n{error}", tr("无法启动墨页安装向导"));
        eprintln!("{message}");
        #[cfg(windows)]
        if std::env::args_os()
            .nth(1)
            .is_none_or(|arg| arg != "--verify-package")
        {
            native_report::show(tr("墨页"), &message, tr("关闭窗口"));
        }
        std::process::exit(1);
    }
}
