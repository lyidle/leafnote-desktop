//! Two independently signed bundles use this tiny launcher. Its own absolute
//! location selects a wizard. Finder arguments never select an operation.
#[cfg(target_os = "macos")]
#[path = "../i18n/launcher.rs"]
mod i18n;
#[cfg(any(target_os = "macos", test))]
mod mac_bundle;

#[cfg(target_os = "macos")]
use crate::i18n::tr;
#[cfg(any(target_os = "macos", test))]
use {
    anyhow::{Context, Result, ensure},
    mac_bundle::{Bundle, EDITOR, Snapshot, UNINSTALL, file_id},
    std::{fs, path::Path, process::Command},
};

#[cfg(any(target_os = "macos", test))]
const SETUP: Bundle = Bundle {
    folder: "LeafNote Setup.app",
    binary: "LeafNote",
    identifier: "dev.leafnote.setup",
};

#[cfg(any(target_os = "macos", test))]
fn uninstall_command(
    exe: &Path,
    error: &'static str,
    verify: impl Fn(Bundle, &Path) -> Result<()>,
) -> Result<Command> {
    #[derive(serde::Deserialize)]
    struct Location {
        dir: std::path::PathBuf,
    }
    #[derive(serde::Deserialize)]
    struct Receipt {
        app: String,
        version: String,
        spec: Location,
        sha256: String,
    }

    let root = exe.ancestors().nth(4).context(error)?;
    ensure!(
        root.is_absolute() && root.ends_with("LeafNote") && exe == UNINSTALL.executable(root),
        "{error}"
    );
    let record = root.join(".leafnote-install.json");
    let id = file_id(&record, error)?;
    ensure!(fs::symlink_metadata(&record)?.len() <= 65536, "{error}");
    let receipt: Receipt = serde_json::from_slice(&fs::read(&record)?)?;
    ensure!(
        receipt.app == EDITOR.identifier
            && receipt.version == env!("CARGO_PKG_VERSION")
            && receipt.spec.dir == root,
        "{error}"
    );
    // Even a broken link to a portable marker must block this entry point.
    match fs::symlink_metadata(root.join("data")) {
        Ok(meta) => {
            ensure!(meta.is_dir(), "{error}");
            ensure!(
                matches!(fs::symlink_metadata(root.join("data/portable.flag")),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound),
                "{error}"
            );
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let snapshot = Snapshot::read(root, error)?;
    for bundle in [UNINSTALL, EDITOR] {
        verify(bundle, root)?;
    }
    snapshot.check(&receipt.sha256, error)?;
    ensure!(file_id(&record, error)? == id, "{error}");
    let mut command = Command::new(EDITOR.executable(root));
    command.arg("--uninstall").current_dir(root);
    Ok(command)
}

#[cfg(target_os = "macos")]
fn launch() -> Result<()> {
    use mac_bundle::INSTALLED;
    let exe = std::env::current_exe()?;
    let invalid = tr("应用签名或资源校验失败");
    if exe.ends_with("Uninstall.app/Contents/MacOS/Uninstall") {
        uninstall_command(&exe, invalid, |bundle, root| bundle.verify(root, invalid))
            .context(invalid)?
            .spawn()?;
        return Ok(());
    }
    let root = exe.ancestors().nth(4).context(tr("请使用完整的安装包"))?;
    ensure!(
        exe == SETUP.executable(root),
        "{}",
        tr("请使用完整的安装包")
    );
    let resources = root.join(SETUP.folder).join("Contents/Resources");
    let mut payloads = Vec::new();
    for bundle in INSTALLED {
        let path = resources.join(format!("{}.zip", bundle.binary));
        let id = file_id(&path, tr("安装资源不可用"))?;
        payloads.push((path, id));
    }
    SETUP.verify(root, invalid)?;
    let tmp = tempfile::Builder::new()
        .prefix("LeafNote-setup-")
        .tempdir()?;
    let base = tmp.path().canonicalize()?;
    for (payload, id) in payloads {
        ensure!(file_id(&payload, invalid)? == id, "{invalid}");
        let result = Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(payload)
            .arg(&base)
            .status()?;
        ensure!(result.success(), "{}", tr("无法解压安装资源"));
    }
    for bundle in INSTALLED {
        bundle.verify(&base, invalid)?;
    }
    let child = Command::new(EDITOR.executable(&base))
        .arg("--install")
        .current_dir(&base)
        .status()?;
    ensure!(child.success(), "{}", tr("安装向导意外退出"));
    Ok(())
}

#[cfg(target_os = "macos")]
fn main() {
    if let Err(error) = launch() {
        rfd::MessageDialog::new()
            .set_title(tr("墨页"))
            .set_level(rfd::MessageLevel::Error)
            .set_description(error.to_string())
            .show();
        std::process::exit(1);
    }
}

// Cargo checks all optional binaries on the Windows packaging host as well.
#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(root: &Path, dir: &Path) -> Result<()> {
        let receipt = serde_json::json!({
            "app": EDITOR.identifier, "version": env!("CARGO_PKG_VERSION"),
            "spec": {"dir": dir}, "sha256": Snapshot::read(root, "fixture")?.sha256
        });
        fs::write(
            root.join(".leafnote-install.json"),
            serde_json::to_vec(&receipt)?,
        )?;
        Ok(())
    }

    #[test]
    fn mac_entry_only_prepares_the_interactive_wizard() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp
            .path()
            .canonicalize()?
            .join("with spaces")
            .join("LeafNote");
        mac_bundle::tests::fixture(&root)?;
        record(&root, &root)?;
        let exe = UNINSTALL.executable(&root);
        let verified = std::cell::RefCell::new(Vec::new());
        let command = uninstall_command(&exe, "invalid", |bundle, dir| {
            assert_eq!(dir, root);
            verified.borrow_mut().push(bundle.identifier);
            Ok(())
        })?;
        assert_eq!(
            verified.into_inner(),
            [UNINSTALL.identifier, EDITOR.identifier]
        );
        assert_eq!(command.get_program(), EDITOR.executable(&root));
        assert_eq!(command.get_current_dir(), Some(root.as_path()));
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["--uninstall"]);
        assert!(
            uninstall_command(&exe, "invalid", |bundle, _| {
                ensure!(bundle.identifier != EDITOR.identifier, "bad signature");
                Ok(())
            })
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn mac_entry_rejects_foreign_portable_and_changed_instances() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?.join("LeafNote");
        mac_bundle::tests::fixture(&root)?;
        let exe = UNINSTALL.executable(&root);
        let prepare = |path: &Path| uninstall_command(path, "invalid", |_, _| Ok(()));
        assert!(prepare(&exe).is_err());
        record(&root, &root.join("other"))?;
        assert!(prepare(&exe).is_err());
        record(&root, &root)?;
        assert!(prepare(&SETUP.executable(&root)).is_err());
        assert!(prepare(&EDITOR.executable(&root)).is_err());
        let marker = root.join("data/portable.flag");
        fs::create_dir(root.join("data"))?;
        fs::write(&marker, b"1")?;
        assert!(prepare(&exe).is_err());
        fs::remove_file(&marker)?;
        fs::write(EDITOR.executable(&root), b"changed")?;
        assert!(prepare(&exe).is_err());
        Ok(())
    }
}
