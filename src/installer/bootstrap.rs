//! Small Windows package entry point. Stream the sealed payload to a unique
//! temporary directory, verify the exact binary, run its normal setup UI,
//! then discard the temporary copy immediately after the wizard exits.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[path = "../i18n/launcher.rs"]
mod i18n;

use crate::i18n::tr;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Seek},
    process::Command,
};

// The executable stores the compressed program followed by the unmodified
// compressed font. Both streams are bounded and covered by the same digest.
#[path = "../packed/pe.rs"]
mod pe;

fn unpack() -> Result<()> {
    let mut packed = fs::File::open(std::env::current_exe()?)?;
    let at = pe::offset(&mut packed, None).context(tr("无法定位安装资源"))?;
    packed.seek(io::SeekFrom::Start(at))?;
    let mut header = [0u8; 56];
    packed.read_exact(&mut header)?;
    let compressed = u32::from_le_bytes(header[12..16].try_into()?) as u64;
    let size = u32::from_le_bytes(header[16..20].try_into()?) as u64;
    let font = u32::from_le_bytes(header[20..24].try_into()?) as u64;
    ensure!(
        &header[..12] == b"LeafNoteBr02"
            && (1..=128 * 1024 * 1024).contains(&size)
            && (13..size).contains(&font)
            && (1..=size).contains(&compressed)
            && at + header.len() as u64 + compressed + font <= packed.metadata()?.len(),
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
        let code_size = size - font;
        ensure!(
            io::copy(&mut decoder.take(code_size + 1), &mut exe)? == code_size,
            "{}",
            tr("解压长度不符")
        );
        packed.seek(io::SeekFrom::Start(at + header.len() as u64 + compressed))?;
        ensure!(
            io::copy(&mut packed.take(font), &mut exe)? == font,
            "{}",
            tr("字体资源不完整")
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
        check.finalize().as_slice() == &header[24..],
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
            use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
            let text: Vec<_> = message.encode_utf16().chain([0]).collect();
            let title: Vec<_> = tr("墨页").encode_utf16().chain([0]).collect();
            // The UTF-16 buffers live until the synchronous error dialog exits.
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    text.as_ptr(),
                    title.as_ptr(),
                    MB_ICONERROR | MB_OK,
                );
            }
        }
        std::process::exit(1);
    }
}
