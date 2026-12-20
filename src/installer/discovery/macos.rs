use super::Receipt;
use crate::installer::{files, mac_bundle};
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{NSArray, NSString, NSURL};
use std::{
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
};

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn LSCopyApplicationURLsForBundleIdentifier(
        identifier: *const c_void,
        error: *mut *mut c_void,
    ) -> *mut c_void;
}

// CoreServices is already in the cross SDK. Use Launch Services without a
// main-thread AppKit object or an external process. Only Rust paths escape.
pub(super) fn registered(deadline: std::time::Instant) -> Vec<PathBuf> {
    if std::time::Instant::now() >= deadline {
        return Vec::new();
    }
    autoreleasepool(|_| {
        let identifier = NSString::from_str("dev.leafnote.desktop");
        // SAFETY: NSString/CFString and NSArray/CFArray of NSURL/CFURL are
        // toll-free bridged. Copy returns an owned array or null on failure.
        let urls = unsafe {
            let raw = LSCopyApplicationURLsForBundleIdentifier(
                Retained::as_ptr(&identifier).cast(),
                std::ptr::null_mut(),
            );
            Retained::<NSArray<NSURL>>::from_raw(raw.cast())
        };
        let Some(urls) = urls else { return Vec::new() };
        (0..urls.count())
            .take_while(|_| std::time::Instant::now() < deadline)
            .filter_map(|i| {
                let url = urls.objectAtIndex(i);
                if !url.isFileURL() {
                    return None;
                }
                let app = PathBuf::from(url.path()?.to_string());
                if !app.is_absolute() || !app.ends_with("LeafNote.app") {
                    return None;
                }
                app.parent().map(Path::to_owned)
            })
            .collect()
    })
}

fn info(dir: &Path, name: &str, identifier: &str, version: &str) -> Option<()> {
    use std::io::Read;
    let contents = dir.join(format!("{name}.app/Contents"));
    let exe = contents.join("MacOS").join(name);
    files::regular(&exe).ok()??;
    let mut header = [0; 16];
    fs::File::open(exe).ok()?.read_exact(&mut header).ok()?;
    // The two release targets are thin 64-bit Mach-O executables.
    if header[..4] != 0xfeedfacfu32.to_le_bytes()
        || !matches!(
            u32::from_le_bytes(header[4..8].try_into().ok()?),
            0x01000007 | 0x0100000c
        )
        || header[12..] != 2u32.to_le_bytes()
    {
        return None;
    }
    let path = contents.join("Info.plist");
    if files::regular(&path).ok()??.len() > 65536 {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    for (key, value) in [
        ("CFBundleIdentifier", identifier),
        ("CFBundleExecutable", name),
        ("CFBundleVersion", version),
        ("CFBundlePackageType", "APPL"),
    ] {
        let key = format!("<key>{key}</key>");
        if text.matches(&key).count() != 1
            || !text.contains(&format!("{key}<string>{value}</string>"))
        {
            return None;
        }
    }
    Some(())
}

pub(super) fn verify(dir: &Path, record: &Receipt) -> Option<()> {
    info(dir, "LeafNote", "dev.leafnote.desktop", &record.version)?;
    info(dir, "Uninstall", "dev.leafnote.uninstall", &record.version)?;
    // Snapshot::read pins CFBundleVersion to the running editor. Discovery
    // checks the version in the receipt above, using the same file list and seal.
    use sha2::{Digest, Sha256};
    use std::{
        io,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
    };
    let volume = fs::symlink_metadata(dir).ok()?.dev();
    let mut seal = Sha256::new();
    for bundle in mac_bundle::INSTALLED {
        for relative in bundle.files("bundle").ok()? {
            let path = dir.join(&relative);
            let id = mac_bundle::file_id(&path, "bundle").ok()?;
            let mut file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&path)
                .ok()?;
            let meta = file.metadata().ok()?;
            if meta.dev() != volume || meta.len() > 128 * 1024 * 1024 {
                return None;
            }
            let mut hash = Sha256::new();
            io::copy(&mut file, &mut hash).ok()?;
            if mac_bundle::file_id(&path, "bundle").ok()? != id {
                return None;
            }
            seal.update(relative.as_os_str().as_encoded_bytes());
            seal.update(meta.ino().to_le_bytes());
            seal.update(hash.finalize());
        }
    }
    (format!("{:x}", seal.finalize()) == record.sha256).then_some(())
}
