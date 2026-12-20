//! A normal UI holds a one-byte advisory read lock beyond EOF on its private
//! uninstall launcher. Nothing is written. The kernel supplies the owner PID
//! and releases the lock on close or process exit, including a crash.
use anyhow::{Context, Result, ensure};
use objc2::{
    class, extern_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, NSObject},
};
use std::{
    env,
    ffi::CStr,
    fs::File,
    io::{self, BufReader, Read},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::{Path, PathBuf},
};

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

extern_class!(
    #[unsafe(super(NSObject))]
    #[derive(Debug, PartialEq, Eq)]
    struct NSRunningApplication;
);

// AppKit documents NSRunningApplication as thread safe. Keep this particular
// object across the prompt, never a generic Objective-C object or just a PID.
unsafe impl Send for NSRunningApplication {}
unsafe impl Sync for NSRunningApplication {}

const CHANGED: &str = "The running application changed";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Installation {
    image: PathBuf,
    bundle_id: String,
    uid: u32,
    binary: (u64, u64),
    launcher: (u64, u64),
    receipt: (u64, u64),
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    install: Installation,
    pid: i32,
    started: (u64, u64),
    launched: Option<u64>,
    app: Retained<NSRunningApplication>,
}

fn installation_root(image: &Path) -> Result<&Path> {
    // <root>/<App>.app/Contents/MacOS/<App>
    image.ancestors().nth(4).context(CHANGED)
}

fn installation(target: Option<&Path>) -> Result<Option<(Installation, File)>> {
    let name = "leafnote";
    let executable = "LeafNote.app/Contents/MacOS/LeafNote";
    let image = if let Some(dir) = target {
        ensure!(dir.is_absolute(), "Expected an absolute installation path");
        dir.join(executable)
    } else {
        let image = env::current_exe()?;
        if !image.is_absolute()
            || !image.ends_with(executable)
            || env::var_os(format!("{}_DATA", name.to_ascii_uppercase())).is_some()
        {
            return Ok(None);
        }
        image
    };
    let dir = installation_root(&image)?;
    let open = |path: &Path| {
        File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW_ANY | libc::O_NONBLOCK)
            .open(path)
    };
    let receipt = match open(&dir.join(format!(".{name}-install.json"))) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let meta = receipt.metadata()?;
    ensure!(
        meta.is_file() && meta.nlink() == 1 && meta.len() <= 65536,
        CHANGED
    );
    let record: serde_json::Value = serde_json::from_reader(BufReader::new(receipt.take(65536)))?;
    // A migrated portable installation can have a receipt but no flag.
    match dir.join("data/portable.flag").symlink_metadata() {
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let bundle_id = format!("dev.{name}.desktop");
    ensure!(
        record["app"] == bundle_id && record.get("portable").is_none(),
        CHANGED
    );
    let location = &record["spec"]["dir"];
    ensure!(location == dir.to_str().context(CHANGED)?, CHANGED);
    // Deliberately use a file the normal UI never reopens. POSIX record locks
    // are released when the owner closes *any* descriptor for the same inode.
    let file = open(&dir.join("Uninstall.app/Contents/MacOS/Uninstall"))?;
    let id = |m: std::fs::Metadata| -> Result<_> {
        ensure!(
            m.is_file() && m.nlink() == 1 && m.mode() & 0o111 != 0,
            CHANGED
        );
        Ok((m.dev(), m.ino()))
    };
    let uid = unsafe { libc::getuid() };
    ensure!(uid == unsafe { libc::geteuid() }, CHANGED);
    Ok(Some((
        Installation {
            binary: id(open(&image)?.metadata()?)?,
            launcher: id(file.metadata()?)?,
            receipt: (meta.dev(), meta.ino()),
            image,
            bundle_id,
            uid,
        },
        file,
    )))
}

// Each UID has its own range of positive PIDs. F_GETLK can discover one UI
// or recheck just its byte even if another UI opened during confirmation.
fn record(file: &File, uid: u32, pid: Option<i32>, register: bool) -> Result<Option<i32>> {
    let base = i64::from(uid) << 31;
    let (command, kind) = if register {
        (libc::F_SETLK, libc::F_RDLCK)
    } else {
        (libc::F_GETLK, libc::F_WRLCK)
    };
    let mut lock = libc::flock {
        l_start: base + i64::from(pid.unwrap_or(1)),
        l_len: pid.map_or(i64::from(i32::MAX), |_| 1),
        l_whence: libc::SEEK_SET as _,
        l_type: kind,
        l_pid: 0,
    };
    // GETLK only asks which process would conflict, never takes a write lock.
    if unsafe { libc::fcntl(file.as_raw_fd(), command, &mut lock) } == -1 {
        return Err(io::Error::last_os_error().into());
    }
    if register || lock.l_type == libc::F_UNLCK {
        return Ok(None);
    }
    ensure!(
        lock.l_type == libc::F_RDLCK
            && lock.l_len == 1
            && lock.l_pid > 0
            && lock.l_start == base + i64::from(lock.l_pid)
            && lock.l_pid as u32 != std::process::id()
            && pid.is_none_or(|p| p == lock.l_pid),
        CHANGED
    );
    Ok(Some(lock.l_pid))
}

pub(crate) fn register() -> Option<File> {
    let (install, file) = installation(None).ok()??;
    record(&file, install.uid, Some(std::process::id() as i32), true).ok()?;
    Some(file)
}

fn started(pid: i32, uid: u32) -> Result<Option<(u64, u64)>> {
    ensure!(pid > 0 && pid as u32 != std::process::id(), CHANGED);
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = size_of::<libc::proc_bsdinfo>() as i32;
    let n = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if n <= 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            return Ok(None);
        }
        return Err(error.into());
    }
    ensure!(n == size, CHANGED);
    // Only a full PROC_PIDTBSDINFO result initializes the entire structure.
    let p = unsafe { info.assume_init() };
    ensure!(
        p.pbi_pid == pid as u32 && p.pbi_uid == uid && p.pbi_ruid == uid && p.pbi_svuid == uid,
        CHANGED
    );
    Ok((p.pbi_status != libc::SZOMB).then_some((p.pbi_start_tvsec, p.pbi_start_tvusec)))
}

fn inspect(install: Installation, file: &File, pid: i32) -> Result<Instance> {
    let stamp = started(pid, install.uid)?.context(CHANGED)?;
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let n = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    ensure!(
        n > 0
            && CStr::from_bytes_until_nul(&path)?.to_bytes()
                == install.image.as_os_str().as_bytes(),
        CHANGED
    );
    // All objects are retained until their borrowed strings have been read.
    // LaunchServices may omit launchDate for a directly launched executable.
    let (app, launched) = unsafe {
        let app: Option<Retained<NSRunningApplication>> =
            msg_send![class!(NSRunningApplication), runningApplicationWithProcessIdentifier: pid];
        let app = app.context(CHANGED)?;
        let actual: i32 = msg_send![&*app, processIdentifier];
        let bundle: Option<Retained<AnyObject>> = msg_send![&*app, bundleIdentifier];
        let bundle = bundle.context(CHANGED)?;
        let id: *const libc::c_char = msg_send![&*bundle, UTF8String];
        ensure!(
            !id.is_null() && CStr::from_ptr(id).to_bytes() == install.bundle_id.as_bytes(),
            CHANGED
        );
        let url: Option<Retained<AnyObject>> = msg_send![&*app, executableURL];
        let url = url.context(CHANGED)?;
        let path: *const libc::c_char = msg_send![&*url, fileSystemRepresentation];
        ensure!(
            actual == pid
                && !path.is_null()
                && CStr::from_ptr(path).to_bytes() == install.image.as_os_str().as_bytes(),
            CHANGED
        );
        let date: Option<Retained<AnyObject>> = msg_send![&*app, launchDate];
        let launched = date.map(|date| {
            let time: f64 = msg_send![&*date, timeIntervalSinceReferenceDate];
            time.to_bits()
        });
        (app, launched)
    };
    ensure!(
        record(file, install.uid, Some(pid), false)?.is_some(),
        CHANGED
    );
    ensure!(started(pid, install.uid)? == Some(stamp), CHANGED);
    Ok(Instance {
        install,
        pid,
        started: stamp,
        launched,
        app,
    })
}

pub(crate) fn current() -> Result<Option<Instance>> {
    let Some((install, file)) = installation(None)? else {
        return Ok(None);
    };
    find_instance(install, file)
}

/// Setup runs from a different bundle. Bind confirmation to the selected
/// installation and the exact registered UI, just as in the removal wizard.
pub(crate) fn at(dir: &Path) -> Result<Option<Instance>> {
    let (install, file) = installation(Some(dir))?.context("Invalid upgrade target")?;
    find_instance(install, file)
}

pub(crate) fn active_at(dir: &Path) -> Result<bool> {
    Ok(at(dir)?.is_some())
}

fn find_instance(install: Installation, file: File) -> Result<Option<Instance>> {
    let Some(pid) = record(&file, install.uid, None, false)? else {
        return Ok(None);
    };
    let uid = install.uid;
    // Losing the first candidate must not silently skip a second one.
    match autoreleasepool(|_| inspect(install, &file, pid)) {
        Ok(instance) => Ok(Some(instance)),
        Err(_) if started(pid, uid)?.is_none() && record(&file, uid, None, false)?.is_none() => {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

impl Instance {
    pub(crate) fn force_close(self) -> Result<()> {
        autoreleasepool(|_| {
            let Some(stamp) = started(self.pid, self.install.uid)? else {
                return Ok(());
            };
            ensure!(stamp == self.started, CHANGED);
            // Reopen the token's original root, never the wizard's executable
            // or whichever UI happens to be first in the registration range.
            let dir = installation_root(&self.install.image)?;
            let (install, file) = installation(Some(dir))?.context(CHANGED)?;
            ensure!(install == self.install, CHANGED);
            let now = match inspect(install, &file, self.pid) {
                Ok(now) => now,
                Err(_) if started(self.pid, self.install.uid)?.is_none() => return Ok(()),
                Err(error) => return Err(error),
            };
            ensure!(
                now.started == self.started && now.launched == self.launched && now.app == self.app,
                CHANGED
            );
            // AppKit can invalidate a PID when an application exits. Check the
            // retained object itself and only send the request to that object.
            let pid: i32 = unsafe { msg_send![&*self.app, processIdentifier] };
            let terminated: bool = unsafe { msg_send![&*self.app, isTerminated] };
            if terminated || pid != self.pid {
                ensure!(started(self.pid, self.install.uid)?.is_none(), CHANGED);
                return Ok(());
            }
            let sent: bool = unsafe { msg_send![&*self.app, forceTerminate] };
            // forceTerminate is asynchronous. Bound the wait to this confirmed
            // operation on the worker and never send a second request.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while let Some(stamp) = started(self.pid, self.install.uid)? {
                ensure!(stamp == self.started, CHANGED);
                ensure!(
                    sent && std::time::Instant::now() < deadline,
                    "Application is still running"
                );
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            Ok(())
        })
    }
}
