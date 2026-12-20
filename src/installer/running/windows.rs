//! A page-file backed registration, scoped to the logon session and the
//! canonical program path. It lives exactly as long as the UI process. Nothing
//! is written into the installation, and a tray-hidden window stays visible to
//! the wizard without a background thread or periodic polling.
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    io,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, FILETIME, GetLastError, HANDLE,
        INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    System::{
        Memory::{
            CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MapViewOfFile, OpenFileMappingW,
            PAGE_READWRITE, UnmapViewOfFile,
        },
        Threading::{
            GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
            WaitForSingleObject,
        },
    },
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Instance {
    image: PathBuf,
    pid: u32,
    started: u64,
}

fn name(image: &Path) -> Vec<u16> {
    let digest = Sha256::digest(image.as_os_str().as_encoded_bytes());
    format!(r"Local\{}.ui.{digest:x}", env!("CARGO_PKG_NAME"))
        .encode_utf16()
        .chain([0])
        .collect()
}

fn started(process: HANDLE) -> Result<u64> {
    let mut start = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // All four structures are writable and the process handle is live.
    if unsafe { GetProcessTimes(process, &mut start, &mut exit, &mut kernel, &mut user) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(u64::from(start.dwHighDateTime) << 32 | u64::from(start.dwLowDateTime))
}

fn image_path(process: HANDLE) -> Result<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(PathBuf::from(OsString::from_wide(&buf[..len as usize])).canonicalize()?)
}

// These fixed-width words have identical layouts under x86, x64 and ARM64.
// Readers close the mapping before doing any I/O, never keeping a stale
// registration alive while a prompt is on screen.
const SIZE: usize = size_of::<[u32; 3]>();

pub(crate) fn register() -> Option<OwnedHandle> {
    let image = std::env::current_exe().ok()?.canonicalize().ok()?;
    let stamp = started(unsafe { GetCurrentProcess() }).ok()?;
    let words = [std::process::id(), stamp as u32, (stamp >> 32) as u32];
    let key = name(&image);
    // INVALID_HANDLE_VALUE requests an unnamed backing file in system memory.
    unsafe {
        let raw = CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            ptr::null(),
            PAGE_READWRITE,
            0,
            SIZE as u32,
            key.as_ptr(),
        );
        if raw.is_null() {
            return None;
        }
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        let owner = OwnedHandle::from_raw_handle(raw);
        if exists {
            return None;
        }
        let view = MapViewOfFile(raw, FILE_MAP_WRITE, 0, 0, SIZE);
        if view.Value.is_null() {
            return None;
        }
        view.Value.cast::<[u32; 3]>().write_volatile(words);
        UnmapViewOfFile(view);
        Some(owner)
    }
}

fn read_identity(image: &Path) -> Result<Option<Instance>> {
    let key = name(image);
    // Only a registered GUI for this path has the mapping. The bytes are
    // untrusted, so the OS must independently confirm the process and image.
    let [pid, low, high] = unsafe {
        let raw = OpenFileMappingW(FILE_MAP_READ, 0, key.as_ptr());
        if raw.is_null() {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) {
                return Ok(None);
            }
            return Err(error.into());
        }
        let _mapping = OwnedHandle::from_raw_handle(raw);
        let view = MapViewOfFile(raw, FILE_MAP_READ, 0, 0, SIZE);
        if view.Value.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let words = view.Value.cast::<[u32; 3]>().read_volatile();
        UnmapViewOfFile(view);
        words
    };
    ensure!(
        pid != 0 && pid != std::process::id(),
        "Invalid desktop registration"
    );
    Ok(Some(Instance {
        image: image.to_owned(),
        pid,
        started: u64::from(low) | (u64::from(high) << 32),
    }))
}

impl Instance {
    fn open(&self, image: &Path, extra: u32) -> Result<OwnedHandle> {
        ensure!(self.pid != std::process::id(), "Cannot close the wizard");
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | extra;
        let raw = unsafe { OpenProcess(access, 0, self.pid) };
        if raw.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let owned = unsafe { OwnedHandle::from_raw_handle(raw) };
        ensure!(
            started(raw)? == self.started && image_path(raw)? == image,
            "The running application changed"
        );
        Ok(owned)
    }

    // Called only after a dedicated confirmation, with the exact identity
    // observed before the user was prompted. Never act on a name or PID alone.
    pub(crate) fn force_close(self) -> Result<()> {
        let Some(now) = read_identity(&self.image)? else {
            return Ok(());
        };
        ensure!(now == self, "The running application changed");
        let process = self.open(&self.image, PROCESS_TERMINATE)?;
        let handle = process.as_raw_handle();
        // The same handle that passed the identity check is used for both
        // termination and waiting, even if the PID is subsequently recycled.
        unsafe {
            if TerminateProcess(handle, 1) == 0 && WaitForSingleObject(handle, 0) != WAIT_OBJECT_0 {
                return Err(io::Error::last_os_error().into());
            }
            ensure!(
                WaitForSingleObject(handle, 5000) == WAIT_OBJECT_0,
                "Application is still running"
            );
        }
        Ok(())
    }
}

pub(crate) fn at(dir: &Path) -> Result<Option<Instance>> {
    live(&dir.join("LeafNote.exe").canonicalize()?)
}

pub(crate) fn active_at(dir: &Path) -> Result<bool> {
    Ok(at(dir)?.is_some())
}

pub(crate) fn current() -> Result<Option<Instance>> {
    live(&std::env::current_exe()?.canonicalize()?)
}

fn live(image: &Path) -> Result<Option<Instance>> {
    let Some(id) = read_identity(image)? else {
        return Ok(None);
    };
    let handle = id.open(image, 0)?;
    match unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) } {
        WAIT_OBJECT_0 => Ok(None),
        WAIT_TIMEOUT => Ok(Some(id)),
        _ => Err(io::Error::last_os_error().into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context as _;
    use std::{
        io::BufRead,
        process::{Command, Stdio},
    };

    // Only the current test binary is involved. The fixture automatically
    // exits on a broken pipe if the test fails before the close step.
    #[test]
    fn closing_requires_the_confirmed_live_registration() -> Result<()> {
        const CHILD: &str = "RUST_DESKTOP_TEST_REGISTRATION";
        if std::env::var_os(CHILD).is_some() {
            let _lease = register().context("register test child")?;
            println!("registered");
            let _ = io::stdin().read_line(&mut String::new());
            return Ok(());
        }
        let path = std::env::current_exe()?.canonicalize()?;
        let other_path = path.with_file_name("other-copy.exe");
        assert_ne!(name(&path), name(&other_path));
        assert!(current()?.is_none());
        let launch = |binary: &Path| -> Result<std::process::Child> {
            let mut child = Command::new(binary)
                .args([
                    "--exact",
                    std::thread::current().name().unwrap(),
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;
            let mut output = io::BufReader::new(child.stdout.take().unwrap());
            ensure!(
                (&mut output)
                    .lines()
                    .map_while(std::result::Result::ok)
                    .any(|s| s.ends_with("registered"))
            );
            child.stdout = Some(output.into_inner());
            Ok(child)
        };
        let mut child = launch(&path)?;
        let token = current()?.context("registered test child")?;
        assert_eq!(token.pid, child.id());
        assert!(token.open(&other_path, 0).is_err());
        assert!(register().is_none());
        let mut stale = token.clone();
        stale.started = stale.started.wrapping_add(1);
        assert!(stale.force_close().is_err());
        assert!(child.try_wait()?.is_none());
        // An upgrade wizard runs from a different executable. Start two copies
        // of our test binary and restart just the upgrade target mid-prompt.
        let dir = tempfile::tempdir_in(path.parent().unwrap())?;
        let other = dir.path().join("LeafNote.exe");
        std::fs::copy(&path, &other)?;
        let mut first = launch(&other)?;
        let original = at(dir.path())?.context("separate installation")?;
        assert_eq!(original.pid, first.id());
        drop(first.stdin.take());
        assert!(first.wait()?.success());
        assert!(!active_at(dir.path())?);
        let mut replacement = launch(&other)?;
        assert!(original.force_close().is_err());
        assert!(replacement.try_wait()?.is_none());
        let confirmed = at(dir.path())?.context("replacement")?;
        assert_eq!(confirmed.pid, replacement.id());
        confirmed.force_close()?;
        assert_eq!(replacement.wait()?.code(), Some(1));
        assert!(child.try_wait()?.is_none());
        token.clone().force_close()?;
        assert_eq!(child.wait()?.code(), Some(1));
        assert!(current()?.is_none());
        token.force_close()?;
        Ok(())
    }
}
