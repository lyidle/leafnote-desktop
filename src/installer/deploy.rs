use super::*;
use anyhow::bail;
use sha2::{Digest, Sha256};
use std::io::{self, Write};

#[cfg(windows)]
const UNINSTALLER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/Uninstall.exe"));

#[cfg(windows)]
pub(super) fn uninstaller_hash() -> String {
    format!("{:x}", Sha256::digest(UNINSTALLER))
}

pub(super) fn hash(file: &Path) -> Result<String> {
    let mut digest = Sha256::new();
    io::copy(&mut fs::File::open(file)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

#[cfg(windows)]
fn copy_binary(exe: &Path, stage: &Path) -> Result<()> {
    let mut program = fs::File::create_new(executable(stage))?;
    io::copy(&mut fs::File::open(exe)?, &mut program)?;
    program.sync_all()?;
    drop(program);
    let path = uninstaller(stage);
    let mut launcher = fs::File::create_new(&path)?;
    launcher.write_all(UNINSTALLER)?;
    launcher.sync_all()?;
    drop(launcher);
    ensure!(
        UNINSTALLER.starts_with(b"MZ") && hash(&path)? == uninstaller_hash(),
        tr("复制校验失败，未写入安装目录")
    );
    Ok(())
}
#[cfg(any(target_os = "macos", test))]
fn copy_bundles(
    exe: &Path,
    stage: &Path,
    verify: impl Fn(mac_bundle::Bundle, &Path, &'static str) -> Result<()>,
) -> Result<()> {
    use mac_bundle::{EDITOR, INSTALLED, file_id};
    let error = tr("请使用完整的应用包");
    let root = exe.ancestors().nth(4).context(error)?;
    ensure!(
        exe == EDITOR.executable(root) && root.is_absolute(),
        "{error}"
    );
    // Validate both sources before writing anything. Never merge a bundle
    // from disk with a pre-existing tree or follow an existing destination.
    for bundle in INSTALLED {
        verify(bundle, root, error)?;
    }
    for bundle in INSTALLED {
        for relative in bundle.files(error)? {
            let input = root.join(&relative);
            let output = stage.join(&relative);
            let id = file_id(&input, tr("源文件已重定向"))?;
            let mut source = fs::File::open(&input)?;
            files::create_directory(output.parent().context(error)?)?;
            let mut target = fs::File::create_new(&output)?;
            io::copy(&mut source, &mut target)?;
            target.set_permissions(source.metadata()?.permissions())?;
            target.sync_all()?;
            ensure!(file_id(&input, error)? == id, "{error}");
            file_id(&output, error)?;
        }
        verify(bundle, stage, tr("安装副本签名校验失败"))?;
    }
    Ok(())
}

mod upgrade;

pub(super) fn check_upgrade_arch(dir: &std::path::Path) -> anyhow::Result<()> {
    upgrade::same_arch(dir)
}

pub(super) fn upgrade(item: &super::discovery::Existing) -> anyhow::Result<super::Install> {
    upgrade::run(item)
}

// Shared by fresh installs and upgrades. This only writes into an empty
// staging area. Profile initialization and system integration stay separate.
fn payload(spec: Install, source: &Path, tmp: &Path) -> Result<Receipt> {
    #[cfg(windows)]
    copy_binary(source, tmp)?;
    #[cfg(target_os = "macos")]
    copy_bundles(source, tmp, mac_bundle::Bundle::verify)?;
    let sha256 = hash(&executable(tmp))?;
    ensure!(
        sha256 == hash(source)?,
        "{}",
        tr("复制校验失败，未写入安装目录")
    );
    #[cfg(target_os = "macos")]
    let sha256 = mac_bundle::Snapshot::read(tmp, tr("安装副本签名校验失败"))?.sha256;
    Ok(Receipt {
        #[cfg(target_os = "macos")]
        desktop_id: None,
        app: "dev.leafnote.desktop".into(),
        #[cfg(windows)]
        shortcut_name: tr(crate::ui::NAME).into(),
        version: VERSION.into(),
        spec,
        sha256,
    })
}

fn write_receipt(tmp: &Path, receipt: &Receipt) -> Result<()> {
    let mut file = fs::File::create_new(tmp.join(RECEIPT))?;
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(&serde_json::to_vec_pretty(receipt)?)?;
    file.sync_all()?;
    Ok(())
}

mod publish;

/// Publish an entire new program tree, or just the staged application
/// entries beside an authenticated data directory left by removal.
fn stage(mut spec: Install, source: &Path) -> Result<Receipt> {
    ensure!(
        spec.dir.is_absolute() && spec.dir.file_name().is_some_and(|f| f == "LeafNote"),
        "{}",
        tr("请选择安装父目录")
    );
    let parent = spec.dir.parent().context(tr("缺少父目录"))?;
    files::create_directory(parent)?;
    let parent = storage::normal_path(parent)?;
    spec.dir = parent.join("LeafNote");
    if !spec.dir.is_symlink() && spec.dir.is_dir() {
        layout(&spec.dir)?;
    }
    let retained = cleanup::retained(&spec)?;
    cleanup::locations(&spec)?;
    let scratch = tempfile::Builder::new()
        .prefix(".leafnote-setup-")
        .tempdir_in(&parent)?;
    let tmp = scratch.path();
    let receipt = payload(spec, source, tmp)?;
    #[cfg(target_os = "macos")]
    let (receipt, link) = {
        let link = receipt
            .spec
            .desktop
            .then(|| mac_desktop::prepare(&receipt.spec.dir))
            .transpose()
            .context(tr(
                "无法创建桌面快捷方式。请检查桌面权限和同名项目，或关闭选项后重试。",
            ))?;
        let desktop_id = link.as_ref().map(|entry| entry.id);
        (
            Receipt {
                desktop_id,
                ..receipt
            },
            link,
        )
    };
    write_receipt(tmp, &receipt)?;
    ensure!(
        receipt.spec.dir.parent() == Some(&parent) && cleanup::retained(&receipt.spec)? == retained,
        tr("安装路径已改变")
    );
    publish::install(scratch, &receipt.spec.dir, retained)?;
    #[cfg(target_os = "macos")]
    if let Some(link) = link {
        link.commit();
    }
    Ok(receipt)
}

pub(super) fn install(spec: Install) -> Result<Install> {
    #[cfg(windows)]
    let register = windows::register;
    #[cfg(target_os = "macos")]
    let register = |_: &Receipt| Ok(());
    install_with(spec, &env::current_exe()?, register)
}

fn install_with(
    spec: Install,
    source: &Path,
    register: impl FnOnce(&Receipt) -> Result<()>,
) -> Result<Install> {
    let receipt = stage(spec, source)?;
    let setup = || -> Result<()> {
        check(&receipt)?;
        let profile = cleanup::initialize(&receipt.spec)?;
        if let Err(error) = register(&receipt) {
            profile.rollback()?;
            return Err(error);
        }
        Ok(())
    };
    if let Err(e) = setup() {
        let details = remove_checked(&receipt);
        if details.is_err() {
            bail!(tf(
                "注册失败。请检查已复制的文件 {0} · {1}",
                &[&receipt.spec.dir.display(), &crate::i18n::user_error(&e)],
            ))
        }
        return Err(e);
    }
    Ok(receipt.spec)
}
fn check_receipt(r: &Receipt) -> Result<()> {
    let home = &r.spec.dir;
    ensure!(
        home.is_absolute()
            && home.file_name().is_some_and(|f| f == "LeafNote")
            && !home.is_symlink()
            && storage::normal_path(home)? == *home,
        "{}",
        tr("安装目录已改变")
    );
    ensure!(Receipt::read(home)? == *r, "{}", tr("安装记录已改变"));
    Ok(())
}

fn check(r: &Receipt) -> Result<()> {
    check_receipt(r)?;
    let home = &r.spec.dir;
    #[cfg(windows)]
    {
        let exe = executable(home);
        ensure!(
            files::regular(&exe)?.is_some() && hash(&exe)? == r.sha256,
            "{}",
            tr("程序文件已更改，未执行删除")
        );
        let launcher = uninstaller(home);
        ensure!(
            files::regular(&launcher)?.is_some_and(|m| m.len() == UNINSTALLER.len() as u64)
                && hash(&launcher)? == uninstaller_hash(),
            tr("卸载程序已更改，请恢复原文件后重试")
        );
    }
    #[cfg(target_os = "macos")]
    checked_bundles(home, &r.sha256)?;
    Ok(())
}
#[cfg(any(target_os = "macos", test))]
fn checked_bundles(dir: &Path, expected: &str) -> Result<mac_bundle::Snapshot> {
    let snapshot = mac_bundle::Snapshot::read(dir, tr("应用文件已重定向"))?;
    snapshot.check(expected, tr("程序文件已更改，未执行删除"))?;
    Ok(snapshot)
}

#[cfg(any(target_os = "macos", test))]
fn remove_bundles(dir: &Path, expected: &str) -> Result<()> {
    use mac_bundle::{INSTALLED, file_id};
    let receipt = dir.join(RECEIPT);
    let changed = tr("安装记录已改变");
    let redirected = tr("应用文件已重定向");
    let receipt_id = file_id(&receipt, changed)?;
    // Preflight both complete lists before the first unlink. In particular a
    // foreign Uninstall.app must never lead to partial removal of LeafNote.app.
    let snapshot = checked_bundles(dir, expected)?;
    ensure!(file_id(&receipt, changed)? == receipt_id, "{changed}");
    for (path, id) in snapshot.files {
        ensure!(file_id(&path, redirected)? == id, "{redirected}");
        fs::remove_file(&path)?;
        if path.ends_with("InfoPlist.strings")
            && let Some(parent) = path.parent()
            && matches!(files::directory(parent), Ok(true))
        {
            let _ = fs::remove_dir(parent);
        }
    }
    for bundle in INSTALLED {
        let app = dir.join(bundle.folder);
        for child in [
            "Contents/MacOS",
            "Contents/Resources",
            "Contents/_CodeSignature",
            "Contents",
            "",
        ] {
            let path = app.join(child);
            if matches!(files::directory(&path), Ok(true)) {
                let _ = fs::remove_dir(path);
            }
        }
    }
    ensure!(file_id(&receipt, changed)? == receipt_id, "{changed}");
    Ok(())
}

#[cfg(target_os = "macos")]
fn remove_desktop(r: &Receipt) -> Result<()> {
    mac_desktop::remove(&r.spec.dir, r.desktop_id)
        .context(tr("无法移除桌面快捷方式。请检查桌面权限后重试。"))
}

fn remove_checked(r: &Receipt) -> Result<()> {
    let dir = &r.spec.dir;
    #[cfg(windows)]
    {
        check(r)?;
        fs::remove_file(uninstaller(dir))?;
        fs::remove_file(executable(dir))?;
    }
    #[cfg(target_os = "macos")]
    {
        check_receipt(r)?;
        remove_desktop(r)?;
        remove_bundles(dir, &r.sha256)?;
    }
    fs::remove_file(dir.join(RECEIPT))?;
    let _ = fs::remove_dir(dir);
    Ok(())
}
pub(super) fn current() -> Result<Receipt> {
    let exe = env::current_exe()?;
    ensure!(
        files::regular(&exe)?.is_some(),
        tr("请使用已安装的应用卸载")
    );
    let root = storage::program_dir(&exe)?;
    let receipt = Receipt::read(&root)?;
    ensure!(executable(&root) == exe, "{}", tr("请使用已安装的应用卸载"));
    Ok(receipt)
}
#[cfg(target_os = "macos")]
fn remove_login(exe: &Path) -> Result<()> {
    let agents = directories::BaseDirs::new()
        .context(tr("未找到用户目录"))?
        .home_dir()
        .join("Library/LaunchAgents");
    let id = crate::platform::startup::identity(exe);
    let path = agents.join(format!("{id}.plist"));
    let Some(meta) = files::regular(&path)? else {
        return Ok(());
    };
    ensure!(meta.len() < 65536, tr("登录项已变更，未移除"));
    let raw = fs::read_to_string(&path)?;
    let escaped = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    ensure!(raw.contains(&format!("<key>Label</key><string>{id}</string>"))
        && raw.contains(&format!("<key>ProgramArguments</key><array><string>{escaped}</string><string>--login</string></array>"))
        && raw.matches("<key>").count() == 5, tr("登录项已变更，未移除"));
    platform::startup::apply(exe, crate::domain::settings::Startup::Off)
}

pub(super) async fn uninstall(
    spec: Install,
    selection: Removal,
    displayed: PathBuf,
    #[cfg(target_os = "macos")] release: crate::platform::associations::Changes,
    pool: &gpui_kit::BackgroundExecutor,
) -> Result<Install> {
    let (receipt, plan) = pool
        .spawn(async move {
            let receipt = current()?;
            ensure!(receipt.spec == spec, tr("安装记录已改变"));
            check(&receipt)?;
            let plan = cleanup::Plan::prepare(&spec, selection, &displayed)?;
            Ok::<_, anyhow::Error>((receipt, plan))
        })
        .await?;
    // AppKit needs the main thread and a user-chosen replacement for a
    // current default. Cancellation leaves the program and profile intact.
    #[cfg(target_os = "macos")]
    if selection.system && !release.is_empty() {
        crate::platform::associations::request(executable(&receipt.spec.dir), release, pool)
            .await?;
    }
    pool.spawn(async move {
        check(&receipt)?;
        if selection.system {
            #[cfg(windows)]
            windows::unregister(&receipt)?;
            #[cfg(target_os = "macos")]
            {
                if !selection.program {
                    remove_desktop(&receipt)?;
                }
                remove_login(&executable(&receipt.spec.dir))?;
            }
        }
        plan.apply(&receipt.spec)?;
        if selection.program {
            #[cfg(windows)]
            {
                check(&receipt)?;
                windows::finish(&receipt)?;
            }
            #[cfg(target_os = "macos")]
            remove_checked(&receipt)?;
        }
        Ok(receipt.spec)
    })
    .await
}
#[cfg(test)]
mod mac_tests {
    use super::*;
    use mac_bundle::{Bundle, EDITOR, Snapshot, UNINSTALL, tests::fixture};

    #[test]
    fn mac_copy_verifies_both_sources_and_copies_only_known_files() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let base = storage::normal_path(temp.path())?;
        let input = base.join("input");
        let stage = base.join("stage");
        fixture(&input)?;
        let extra = Path::new("Uninstall.app/Contents/Resources/extra.md");
        fs::write(input.join(extra), b"note")?;
        let source = EDITOR.executable(&input);
        assert!(
            copy_bundles(&source, &stage, |bundle, _, _| {
                ensure!(bundle.identifier != UNINSTALL.identifier, "signature");
                Ok(())
            })
            .is_err()
        );
        assert!(!stage.exists());
        let checks = std::cell::RefCell::new(Vec::new());
        copy_bundles(&source, &stage, |bundle, root, error| {
            checks
                .borrow_mut()
                .push((bundle.identifier, root.to_owned()));
            bundle.check_info(root, error)
        })?;
        assert_eq!(
            checks.into_inner(),
            [
                (EDITOR.identifier, input.clone()),
                (UNINSTALL.identifier, input.clone()),
                (EDITOR.identifier, stage.clone()),
                (UNINSTALL.identifier, stage.clone()),
            ]
        );
        assert!(!stage.join(extra).exists());
        assert!(copy_bundles(&source, &stage, Bundle::check_info).is_err());
        let expected = Snapshot::read(&stage, "test")?.sha256;
        let home = base.join("LeafNote");
        fs::rename(&stage, &home)?;
        fs::write(home.join(RECEIPT), b"receipt")?;
        fs::write(home.join(extra), b"mine")?;
        fs::write(home.join("other.md"), b"unrelated")?;
        remove_bundles(&home, &expected)?;
        assert!(!home.join(EDITOR.folder).exists());
        assert!(!UNINSTALL.executable(&home).exists());
        assert_eq!(fs::read(home.join(extra))?, b"mine");
        assert_eq!(fs::read(home.join("other.md"))?, b"unrelated");
        Ok(())
    }

    #[test]
    fn mac_removal_preflights_the_helper_before_touching_either_bundle() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = storage::normal_path(temp.path())?.join("LeafNote");
        fixture(&root)?;
        fs::write(root.join(RECEIPT), b"receipt")?;
        let expected = Snapshot::read(&root, "test")?.sha256;
        let seal = root.join("Uninstall.app/Contents/_CodeSignature/CodeResources");
        fs::write(&seal, b"changed")?;
        assert!(remove_bundles(&root, &expected).is_err());
        assert!(EDITOR.executable(&root).is_file());
        assert!(UNINSTALL.executable(&root).is_file());
        fs::remove_file(seal)?;
        assert!(remove_bundles(&root, &expected).is_err());
        assert!(EDITOR.executable(&root).is_file());
        assert!(root.join(RECEIPT).is_file());
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the Windows release executable"]
    fn measure_release_install() -> Result<()> {
        let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
        // The test executable embeds its own architecture's uninstall launcher.
        // Never count its bytes towards a different architecture's installation.
        let cpu = match std::env::consts::ARCH {
            "x86" => "i686",
            other => other,
        };
        let exe = target.join(format!("{cpu}-pc-windows-msvc/package/leafnote.exe"));
        ensure!(exe.try_exists()?, "请先构建 Windows {cpu} 发布版");
        let tmp = tempfile::tempdir_in(target)?;
        let parent = storage::normal_path(tmp.path())?;
        let folder = parent.join("LeafNote");
        let data = parent.join("LeafNote Data");
        let receipt = stage(
            Install {
                dir: folder.clone(),
                data: Some(data.clone()),
                desktop: false,
                menu: false,
            },
            &exe,
        )?;
        check(&receipt)?;
        assert_eq!(fs::read_dir(&folder)?.count(), 3);
        let installed =
            executable(&folder).metadata()?.len() + uninstaller(&folder).metadata()?.len();
        let metadata = folder.join(RECEIPT).metadata()?.len();
        println!(
            "install {cpu} · binary {installed} B + receipt {metadata} B = {} B · {:.3} MiB",
            installed + metadata,
            (installed + metadata) as f64 / 1048576.
        );
        fs::create_dir(&data)?;
        fs::write(data.join("保留.md"), "我的笔记")?;
        remove_checked(&receipt)?;
        assert!(!folder.exists());
        assert_eq!(fs::read_to_string(data.join("保留.md"))?, "我的笔记");
        Ok(())
    }

    #[test]
    fn portable_overlay_is_blocked_and_verified_reinstall_preserves_both_libraries() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let parent = storage::normal_path(tmp.path())?;
        let previous = parent.join("previous.exe");
        let next = parent.join("next.exe");
        fs::write(&previous, b"original build")?;
        fs::write(&next, b"new build")?;
        let data = parent.join("LeafNote Data");
        let spec = Install {
            dir: parent.join("LeafNote"),
            data: Some(data.clone()),
            desktop: false,
            menu: false,
        };
        let old = stage(spec.clone(), &previous)?;
        let exe = executable(&spec.dir);
        let receipt = spec.dir.join(RECEIPT);
        let record = fs::read(&receipt)?;
        let (store, cfg) = storage::Store::open(data.clone())?;
        store.save(&cfg)?;
        let settings = fs::read(data.join("leafnote.db"))?;
        fs::write(store.notes.join("保留.md"), "installed")?;
        drop(store);
        assert_eq!(storage::data_dir_for(&exe)?, data);

        // A portable marker alone is a conflict, even with the original binary.
        let portable = spec.dir.join("data");
        fs::create_dir(&portable)?;
        fs::write(spec.dir.join(storage::FLAG), "1")?;
        fs::write(portable.join("我的笔记.md"), "portable")?;
        assert!(storage::data_dir_for(&exe).is_err());
        assert!(Receipt::read(&spec.dir).is_err());
        assert!(remove_checked(&old).is_err());
        fs::copy(&next, &exe)?;
        assert!(storage::data_dir_for(&exe).is_err());
        assert!(stage(spec.clone(), &next).is_err());
        assert!(remove_checked(&old).is_err());
        assert_eq!(fs::read(&receipt)?, record);
        assert_eq!(hash(&exe)?, hash(&next)?);
        assert!(!portable.join("leafnote.db").exists());

        // Isolate the portable files. An unverified replacement still cannot
        // be removed. Restore the exact former payload before uninstalling it.
        let backup = parent.join("portable-backup");
        fs::create_dir(&backup)?;
        fs::rename(portable, backup.join("data"))?;
        assert!(remove_checked(&old).is_err());
        fs::rename(&exe, executable(&backup))?;
        fs::copy(&previous, &exe)?;
        remove_checked(&old)?;
        let new = stage(spec, &next)?;
        check(&new)?;
        assert_ne!(old.sha256, new.sha256);
        assert_eq!(storage::data_dir_for(&exe)?, data);
        assert_eq!(fs::read(data.join("leafnote.db"))?, settings);
        assert_eq!(fs::read_to_string(data.join("Notes/保留.md"))?, "installed");
        assert_eq!(
            storage::data_dir_for(&executable(&backup))?,
            backup.join("data")
        );
        assert_eq!(
            fs::read_to_string(backup.join("data/我的笔记.md"))?,
            "portable"
        );
        Ok(())
    }

    #[test]
    fn local_profile_reinstall_and_cleanup_keep_original_files() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let parent = storage::normal_path(temp.path())?;
        let source = parent.join("setup.exe");
        fs::write(&source, b"MZ test payload")?;
        let spec = Install {
            desktop: false,
            menu: false,
            dir: parent.join("LeafNote"),
            data: None,
        };
        let root = spec.dir.join("data");
        assert_eq!(spec.data_anchor()?, root);
        let fail = |_: &Receipt| -> Result<()> { anyhow::bail!("registration failed") };
        assert!(install_with(spec.clone(), &source, fail).is_err());
        assert!(!spec.dir.exists());
        install_with(spec.clone(), &source, |_| Ok(()))?;
        assert_eq!(storage::data_dir_for(&executable(&spec.dir))?, root);
        let (store, cfg) = storage::Store::open(root.clone())?;
        store.save(&cfg)?;
        let original = store.notes.join("日记.md");
        fs::write(&original, b"personal")?;
        drop(store);
        let db = root.join(storage::database::NAME);
        let before = fs::read(&db)?;
        let remove = || -> Result<()> { remove_checked(&Receipt::read(&spec.dir)?) };
        remove()?;
        assert_eq!(fs::read(&db)?, before);
        fs::write(spec.dir.join("unrelated"), b"keep")?;
        assert!(stage(spec.clone(), &source).is_err());
        fs::remove_file(spec.dir.join("unrelated"))?;
        fs::write(spec.dir.join(storage::FLAG), b"1")?;
        assert!(stage(spec.clone(), &source).is_err());
        fs::remove_file(spec.dir.join(storage::FLAG))?;
        assert!(install_with(spec.clone(), &source, fail).is_err());
        assert_eq!(fs::read(&db)?, before);
        assert!(!executable(&spec.dir).exists());
        install_with(spec.clone(), &source, |_| Ok(()))?;
        assert_eq!(fs::read(&db)?, before);
        let plan = cleanup::Plan::prepare(
            &spec,
            Removal {
                data: true,
                ..Default::default()
            },
            &root,
        )?;
        plan.apply(&spec)?;
        drop(plan);
        remove()?;
        assert!(!db.exists());
        assert_eq!(fs::read(&original)?, b"personal");
        install_with(spec, &source, |_| Ok(()))?;
        assert_eq!(fs::read(&original)?, b"personal");
        Ok(())
    }

    #[test]
    fn failed_registration_removes_both_binaries_and_only_new_data() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let parent = storage::normal_path(tmp.path())?;
        let source = parent.join("setup.exe");
        fs::write(&source, b"fixture")?;
        let data = parent.join("profile");
        let spec = Install {
            dir: parent.join("LeafNote"),
            data: Some(data.clone()),
            desktop: false,
            menu: false,
        };
        let fail = |r: &Receipt| -> Result<()> {
            assert_eq!(fs::read(uninstaller(&r.spec.dir))?, UNINSTALLER);
            assert!(data.is_dir());
            anyhow::bail!("registration failed")
        };
        assert!(install_with(spec.clone(), &source, fail).is_err());
        assert!(!spec.dir.exists() && !data.exists());
        fs::create_dir(&data)?;
        let keep = data.join("draft.md");
        fs::write(&keep, b"personal")?;
        assert!(install_with(spec.clone(), &source, fail).is_err());
        assert!(!spec.dir.exists());
        assert_eq!(fs::read(keep)?, b"personal");
        assert_eq!(fs::read_dir(data)?.count(), 1);
        Ok(())
    }

    #[test]
    fn finish_language_only_changes_the_installed_profile() -> Result<()> {
        use crate::i18n::Language;
        let tmp = tempfile::tempdir()?;
        let base = storage::normal_path(tmp.path())?;
        let binary = base.join("setup-source.exe");
        fs::write(&binary, b"MZ sample")?;
        let spec = Install {
            dir: base.join("LeafNote"),
            data: Some(base.join("data")),
            desktop: false,
            menu: false,
        };
        let receipt = stage(spec, &binary)?;
        let spec = &receipt.spec;
        let data = spec.data_dir()?;
        {
            let (store, mut cfg) = storage::Store::open(data.clone())?;
            cfg.minimize_to_tray = Some(false);
            cfg.language = Language::Chinese;
            store.save(&cfg)?;
        }
        crate::installer::integration::save_language(spec, Language::Japanese)?;
        {
            let (_store, cfg) = storage::Store::open(data.clone())?;
            assert_eq!(cfg.language, Language::Japanese);
            assert_eq!(cfg.minimize_to_tray, Some(false));
        }
        let mut changed = spec.clone();
        changed.data = Some(base.join("other-profile"));
        assert!(crate::installer::integration::save_language(&changed, Language::English).is_err());
        assert!(!changed.data_dir()?.exists());
        crate::installer::integration::save_language(spec, Language::System)?;
        assert_eq!(storage::Store::open(data)?.1.language, Language::System);
        Ok(())
    }

    #[test]
    fn sandbox_deploy_and_remove() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let parent = storage::normal_path(tmp.path())?;
        let binary = parent.join("payload.exe");
        fs::write(&binary, b"MZ test")?;
        let spec = Install {
            dir: parent.join("LeafNote"),
            data: Some(parent.join("墨页数据")),
            desktop: false,
            menu: false,
        };
        let r = stage(spec.clone(), &binary)?;
        assert!(spec.dir.join(RECEIPT).is_file());
        let launcher = uninstaller(&spec.dir);
        assert_eq!(fs::read(&launcher)?, UNINSTALLER);
        assert_eq!(
            windows::uninstall_string(&spec.dir),
            format!(r#""{}""#, launcher.display())
        );
        let mut damaged = UNINSTALLER.to_vec();
        damaged[0] ^= 1;
        fs::write(&launcher, damaged)?;
        assert!(remove_checked(&r).is_err());
        assert!(spec.dir.join(RECEIPT).exists() && executable(&spec.dir).exists());
        fs::write(&launcher, UNINSTALLER)?;
        let alias = parent.join("other-launcher.exe");
        fs::hard_link(&launcher, &alias)?;
        assert!(remove_checked(&r).is_err());
        fs::remove_file(alias)?;
        check(&r)?;
        assert!(!spec.dir.join("data").exists());
        assert_eq!(installed_data(&spec.dir)?, spec.data.clone().unwrap());
        assert!(stage(spec.clone(), &binary).is_err());
        fs::write(spec.dir.join("notes.md"), b"mine")?;
        fs::write(executable(&spec.dir), b"foreign")?;
        assert!(remove_checked(&r).is_err());
        fs::copy(&binary, executable(&spec.dir))?;
        remove_checked(&r)?;
        assert!(
            !launcher.exists()
                && !executable(&spec.dir).exists()
                && !spec.dir.join(RECEIPT).exists()
        );
        assert_eq!(fs::read(spec.dir.join("notes.md"))?, b"mine");
        Ok(())
    }
}
