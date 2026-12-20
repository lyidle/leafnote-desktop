//! The launcher and editor agree on a fixed set of signed files. Never take
//! paths to copy, launch or remove from the receipt or a directory listing.
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy)]
pub struct Bundle {
    pub folder: &'static str,
    pub binary: &'static str,
    pub identifier: &'static str,
}

pub const EDITOR: Bundle = Bundle {
    folder: "LeafNote.app",
    binary: "LeafNote",
    identifier: "dev.leafnote.desktop",
};
pub const UNINSTALL: Bundle = Bundle {
    folder: "Uninstall.app",
    binary: "Uninstall",
    identifier: "dev.leafnote.uninstall",
};
pub const INSTALLED: [Bundle; 2] = [EDITOR, UNINSTALL];

impl Bundle {
    pub fn executable(self, root: &Path) -> PathBuf {
        root.join(self.folder)
            .join("Contents/MacOS")
            .join(self.binary)
    }

    pub fn files(self, error: &'static str) -> Result<Vec<PathBuf>> {
        let contents = Path::new(self.folder).join("Contents");
        let mut files = vec![
            contents.join("Info.plist"),
            contents.join("MacOS").join(self.binary),
            contents.join("Resources/LeafNote.icns"),
            contents.join("_CodeSignature/CodeResources"),
        ];
        // Mirror mac-resources.mjs. Never infer files to delete by scanning Resources.
        let mut codes = std::collections::HashSet::new();
        for row in include_str!("../../locales/languages.tsv").lines().skip(1) {
            let tag = row.split('\t').nth(1).context(error)?;
            let code = if tag == "zh-CN" { "zh-Hans" } else { tag };
            let mut parts = code.split('-');
            let language = parts.next().unwrap();
            ensure!(
                (2..=8).contains(&language.len())
                    && language.bytes().all(|b| b.is_ascii_alphabetic())
                    && parts.all(|part| (1..=8).contains(&part.len())
                        && part.bytes().all(|b| b.is_ascii_alphanumeric()))
                    && codes.insert(code.to_ascii_lowercase()),
                "{}",
                error
            );
            files.push(contents.join(format!("Resources/{code}.lproj/InfoPlist.strings")));
        }
        ensure!(!codes.is_empty(), "{}", error);
        Ok(files)
    }

    pub fn check_info(self, root: &Path, error: &'static str) -> Result<()> {
        let path = root.join(self.folder).join("Contents/Info.plist");
        file_id(&path, error)?;
        ensure!(fs::symlink_metadata(&path)?.len() <= 65536, "{error}");
        let plist = fs::read_to_string(path)?;
        for (key, value) in [
            ("CFBundleIdentifier", self.identifier),
            ("CFBundleExecutable", self.binary),
            ("CFBundlePackageType", "APPL"),
            ("CFBundleVersion", env!("CARGO_PKG_VERSION")),
        ] {
            let key = format!("<key>{key}</key>");
            ensure!(
                plist.matches(&key).count() == 1
                    && plist.contains(&format!("{key}<string>{value}</string>")),
                "{error}"
            );
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    pub fn verify(self, root: &Path, error: &'static str) -> Result<()> {
        self.check_info(root, error)?;
        for path in self.files(error)? {
            file_id(&root.join(path), error)?;
        }
        self.verify_signature(root, error)
    }

    // Discovery has already validated the installed version against its
    // receipt. The source bundle also passes check_info for this package.
    #[cfg(target_os = "macos")]
    pub fn verify_signature(self, root: &Path, error: &'static str) -> Result<()> {
        let status = std::process::Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict"])
            .arg(format!("-R=identifier \"{}\"", self.identifier))
            .arg(root.join(self.folder))
            .status()?;
        ensure!(status.success(), "{error}");
        Ok(())
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct FileId {
    volume: u64,
    inode: u64,
    size: u64,
    modified: std::time::SystemTime,
}

pub fn file_id(path: &Path, error: &'static str) -> Result<FileId> {
    ensure!(path.is_absolute(), "{error}");
    let mut parent = PathBuf::new();
    for part in path.parent().context(error)?.components() {
        ensure!(!matches!(part, std::path::Component::ParentDir), "{error}");
        parent.push(part);
        if matches!(part, std::path::Component::Normal(_)) {
            ensure!(fs::symlink_metadata(&parent)?.is_dir(), "{error}");
        }
    }
    let meta = fs::symlink_metadata(path)?;
    ensure!(meta.is_file() && meta.len() > 0, "{error}");
    #[cfg(unix)]
    let (volume, inode) = {
        ensure!(path.canonicalize()? == path, "{error}");
        use std::os::unix::fs::MetadataExt;
        let executable = path.parent().is_some_and(|p| p.ends_with("MacOS"));
        ensure!(
            meta.nlink() == 1 && safe_mode(meta.mode(), executable),
            "{error}"
        );
        (meta.dev(), meta.ino())
    };
    #[cfg(all(test, windows))]
    let (volume, inode) = {
        // The Windows test host has no POSIX mode bits. Exercise the same
        // identity checks with its volume serial and file index.
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let file = fs::File::open(path)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: file stays open and info points to writable storage.
        ensure!(
            unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } != 0
                && info.nNumberOfLinks == 1,
            "{error}"
        );
        (
            u64::from(info.dwVolumeSerialNumber),
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        )
    };
    Ok(FileId {
        volume,
        inode,
        size: meta.len(),
        modified: meta.modified()?,
    })
}

fn safe_mode(mode: u32, executable: bool) -> bool {
    mode & 0o7022 == 0
        && mode & 0o400 != 0
        && if executable {
            mode & 0o100 != 0
        } else {
            mode & 0o111 == 0
        }
}

pub struct Snapshot {
    pub files: Vec<(PathBuf, FileId)>,
    pub sha256: String,
}

impl Snapshot {
    // Bind the receipt to the installed files, including the helper, metadata,
    // resource seals and localizations. A rename of the staging root preserves
    // their inodes. Device numbers may change when remounting a volume.
    pub fn read(root: &Path, error: &'static str) -> Result<Self> {
        #[cfg(unix)]
        let volume = std::os::unix::fs::MetadataExt::dev(&fs::symlink_metadata(root)?);
        let mut digest = Sha256::new();
        let mut files = Vec::new();
        for bundle in INSTALLED {
            bundle.check_info(root, error)?;
            for relative in bundle.files(error)? {
                let path = root.join(&relative);
                let id = file_id(&path, error)?;
                #[cfg(unix)]
                ensure!(id.volume == volume, "{error}");
                let mut content = Sha256::new();
                io::copy(&mut fs::File::open(&path)?, &mut content)?;
                ensure!(file_id(&path, error)? == id, "{error}");
                digest.update(relative.as_os_str().as_encoded_bytes());
                digest.update(id.inode.to_le_bytes());
                digest.update(content.finalize());
                files.push((path, id));
            }
        }
        Ok(Self {
            files,
            sha256: format!("{:x}", digest.finalize()),
        })
    }

    pub fn check(&self, expected: &str, error: &'static str) -> Result<()> {
        ensure!(self.sha256 == expected, "{error}");
        for (path, id) in &self.files {
            ensure!(file_id(path, error)? == *id, "{error}");
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn fixture(root: &Path) -> Result<()> {
        for bundle in INSTALLED {
            for relative in bundle.files("fixture")? {
                let file = root.join(relative);
                fs::create_dir_all(file.parent().unwrap())?;
                fs::write(&file, b"sample")?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = if file == bundle.executable(root) {
                        0o755
                    } else {
                        0o644
                    };
                    fs::set_permissions(&file, fs::Permissions::from_mode(mode))?;
                }
            }
            let info = format!(
                "<key>CFBundleIdentifier</key><string>{}</string>\n<key>CFBundleExecutable</key><string>{}</string>\n<key>CFBundlePackageType</key><string>APPL</string>\n<key>CFBundleVersion</key><string>{}</string>",
                bundle.identifier,
                bundle.binary,
                env!("CARGO_PKG_VERSION")
            );
            fs::write(root.join(bundle.folder).join("Contents/Info.plist"), info)?;
        }
        Ok(())
    }

    #[test]
    fn mac_bundle_modes_are_checked_before_use() {
        assert!(safe_mode(0o100755, true));
        assert!(safe_mode(0o100644, false));
        assert!(!safe_mode(0o644, true));
        assert!(!safe_mode(0o755, false));
        assert!(!safe_mode(0o777, true));
        assert!(!safe_mode(0o4755, true));
    }

    #[test]
    fn mac_bundle_binds_content_and_file_identity() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        fixture(&root)?;
        let expected = Snapshot::read(&root, "fixture")?;
        let helper = UNINSTALL.executable(&root);
        let other = root.join("other");
        fs::hard_link(&helper, &other)?;
        assert!(Snapshot::read(&root, "link").is_err());
        fs::remove_file(&other)?;
        fs::rename(&helper, &other)?;
        fs::copy(&other, &helper)?;
        let replaced = Snapshot::read(&root, "fixture")?;
        assert!(expected.check(&expected.sha256, "identity").is_err());
        assert_ne!(expected.sha256, replaced.sha256);
        fs::write(&helper, b"changed")?;
        assert!(
            replaced
                .check(&replaced.sha256, "changed in place")
                .is_err()
        );
        assert_ne!(replaced.sha256, Snapshot::read(&root, "fixture")?.sha256);
        let plist = root.join(UNINSTALL.folder).join("Contents/Info.plist");
        fs::copy(root.join(EDITOR.folder).join("Contents/Info.plist"), plist)?;
        assert!(Snapshot::read(&root, "wrong identifier").is_err());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn mac_bundle_rejects_linked_parents_and_missing_execute_bit() -> Result<()> {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        fixture(&root)?;
        let binary = UNINSTALL.executable(&root);
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o644))?;
        assert!(Snapshot::read(&root, "mode").is_err());
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755))?;
        let moved = root.join("moved");
        let parent = binary.parent().unwrap();
        fs::rename(parent, &moved)?;
        symlink(&moved, parent)?;
        assert!(Snapshot::read(&root, "symlink").is_err());
        assert_eq!(fs::read(moved.join("Uninstall"))?, b"sample");
        Ok(())
    }
}
