//! Never invoke the real registration or process checks from a test. Only
//! copies of test resources inside a private directory are used as data.
use super::*;
use std::{cell::Cell, io::BufRead, os::windows::fs::OpenOptionsExt};

fn sandbox() -> Result<(tempfile::TempDir, PathBuf)> {
    let tmp = tempfile::Builder::new()
        .prefix("upgrade-")
        .tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("target"))?;
    let dir = storage::normal_path(tmp.path())?
        .join("音楽 café")
        .join("LeafNote");
    fs::create_dir_all(&dir)?;
    Ok((tmp, dir))
}

// Change the VERSIONINFO string on the *fixture* only, including the
// launcher's copy embedded in the test image. Never run the resulting file.
fn older(mut bytes: Vec<u8>) -> Result<Vec<u8>> {
    let wide = |s: &str| {
        s.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    let key = wide("FileVersion");
    let current = wide(VERSION);
    let old = wide("0.0.0");
    let mut pos = 0;
    let mut count = 0;
    while pos < bytes.len() {
        pos += (&bytes[pos..]).skip_until(b'F')?;
        let start = pos - 1;
        if start < 6 || !bytes[start..].starts_with(&key) {
            continue;
        }
        let text = (start + key.len()).next_multiple_of(4);
        if bytes.get(text..).is_some_and(|s| s.starts_with(&current)) {
            bytes[start - 4..start - 2].copy_from_slice(&((old.len() / 2) as u16).to_le_bytes());
            bytes[text..text + old.len()].copy_from_slice(&old);
            count += 1;
        }
    }
    ensure!(count > 0);
    Ok(bytes)
}

fn fixture(dir: &Path) -> Result<Existing> {
    let source = env::current_exe()?;
    let data = dir.parent().unwrap().join("自定数据");
    fs::create_dir(&data)?;
    fs::write(data.join("preferences"), b"my language")?;
    fs::write(dir.join("personal.txt"), b"mine")?;
    let spec = Install {
        dir: dir.into(),
        data: Some(data),
        menu: true,
        desktop: false,
    };
    fs::write(executable(dir), older(fs::read(&source)?)?)?;
    fs::write(uninstaller(dir), older(UNINSTALLER.to_vec())?)?;
    let old = Receipt {
        app: "dev.leafnote.desktop".into(),
        spec,
        version: "0.0.0".into(),
        shortcut_name: crate::ui::NAME.into(),
        sha256: hash(&executable(dir))?,
    };
    write_receipt(dir, &old)?;
    let item = Existing {
        dir: dir.into(),
        version: old.version,
    };
    assert_eq!(discovery::at(dir).as_ref(), Some(&item));
    Ok(item)
}

fn assert_preserved(spec: &Install) -> Result<()> {
    assert_eq!(
        fs::read(spec.data.as_ref().unwrap().join("preferences"))?,
        b"my language"
    );
    assert_eq!(fs::read(spec.dir.join("personal.txt"))?, b"mine");
    assert_eq!(fs::read_dir(&spec.dir)?.count(), 4);
    Ok(())
}

#[test]
fn upgrades_both_executables_and_preserves_existing_choices() -> Result<()> {
    let (_tmp, dir) = sandbox()?;
    let item = fixture(&dir)?;
    let old = Receipt::read(&dir)?;
    let calls = Cell::new(0);
    let committed = Cell::new(false);
    let installed = upgrade_with(
        &item,
        &env::current_exe()?,
        |_| {
            calls.set(calls.get() + 1);
            Ok(false)
        },
        |original, next, staged| {
            assert_eq!(original, &old);
            assert_eq!(next.shortcut_name, old.shortcut_name);
            assert_eq!(next.spec, old.spec);
            assert_eq!(next.version, VERSION);
            assert_eq!(fs::read(uninstaller(staged))?, UNINSTALLER);
            Ok(|| {
                assert_eq!(Receipt::read(&dir)?.version, VERSION);
                committed.set(true);
                Ok(())
            })
        },
    )?;
    assert!(committed.get());
    assert_eq!(calls.get(), 2);
    assert_eq!(installed, old.spec);
    assert_preserved(&installed)?;
    assert_eq!(discovery::at(&dir).unwrap().version, VERSION);
    assert_eq!(fs::read(uninstaller(&dir))?, UNINSTALLER);
    Ok(())
}

#[test]
fn commit_error_restores_every_original_file() -> Result<()> {
    let (_tmp, dir) = sandbox()?;
    let item = fixture(&dir)?;
    let old = Receipt::read(&dir)?;
    let receipt = fs::read(dir.join(RECEIPT))?;
    let launcher = fs::read(uninstaller(&dir))?;
    let result = upgrade_with(
        &item,
        &env::current_exe()?,
        |_| Ok(false),
        |_, _, _| {
            Ok(|| {
                assert_eq!(Receipt::read(&dir)?.version, VERSION);
                bail!("injected registration failure")
            })
        },
    );
    assert_eq!(
        result.unwrap_err().to_string(),
        "injected registration failure"
    );
    assert_eq!(fs::read(dir.join(RECEIPT))?, receipt);
    assert_eq!(fs::read(uninstaller(&dir))?, launcher);
    assert_eq!(hash(&executable(&dir))?, old.sha256);
    assert_preserved(&old.spec)
}

#[test]
fn rejects_version_mismatch_busy_or_changed_installation() -> Result<()> {
    let (_tmp, dir) = sandbox()?;
    let mut item = fixture(&dir)?;
    let old = Receipt::read(&dir)?;
    let source = env::current_exe()?;
    let prepare =
        |_: &Receipt, _: &Receipt, _: &Path| Ok(|| -> Result<()> { panic!("unexpected commit") });
    for version in [VERSION, "65535.65535.65535", "0.0", "0.0.1"] {
        item.version = version.into();
        assert!(upgrade_with(&item, &source, |_| Ok(false), prepare).is_err());
    }
    item.version = old.version.clone();
    let mut unrecognized = serde_json::to_value(&old)?;
    unrecognized["spec"]["unrecognized"] = true.into();
    let original = fs::read(dir.join(RECEIPT))?;
    let foreign = serde_json::to_vec(&unrecognized)?;
    fs::write(dir.join(RECEIPT), &foreign)?;
    assert!(upgrade_with(&item, &source, |_| Ok(false), prepare).is_err());
    assert_eq!(fs::read(dir.join(RECEIPT))?, foreign);
    fs::write(dir.join(RECEIPT), original)?;
    let checked = Cell::new(false);
    let error = upgrade_with(&item, &source, |_| Ok(checked.replace(true)), prepare).unwrap_err();
    assert_eq!(error.to_string(), tr("请先退出墨页和所有便签"));
    let lock = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(executable(&dir))?;
    assert!(guard(&dir).is_err());
    drop(lock);
    let launcher = uninstaller(&dir);
    let mut contents = fs::read(&launcher)?;
    contents.extend_from_slice(b"tampered");
    fs::write(&launcher, &contents)?;
    assert!(upgrade_with(&item, &source, |_| Ok(false), prepare).is_err());
    assert_eq!(fs::read(launcher)?, contents);
    assert_eq!(Receipt::read(&dir)?, old);
    assert_preserved(&old.spec)
}

type Originals = Vec<(PathBuf, Stamp)>;

fn transaction(dir: &Path) -> Result<(Staging, Originals)> {
    let names = paths()?;
    let mut originals = Vec::new();
    let mut stage = Staging::create(dir)?;
    for name in &names {
        let path = dir.join(name);
        fs::write(&path, b"old")?;
        originals.push((name.clone(), Stamp::read(&path)?));
        fs::write(stage.dir.join(name), b"new")?;
    }
    stage.inventory(&names)?;
    Ok((stage, originals))
}

fn edit_without_metadata_change(path: &Path) -> Result<()> {
    let modified = path.metadata()?.modified()?;
    let mut file = fs::File::options().write(true).open(path)?;
    file.write_all(b"alt")?;
    file.set_modified(modified)?;
    drop(file);
    assert_eq!(path.metadata()?.modified()?, modified);
    assert_eq!(path.metadata()?.len(), 3);
    Ok(())
}

#[test]
fn content_change_before_cutover_stops_the_whole_batch() -> Result<()> {
    let (_tmp, dir) = sandbox()?;
    let (stage, originals) = transaction(&dir)?;
    let changed = stage.dir.join(RECEIPT);
    edit_without_metadata_change(&changed)?;
    assert!(
        stage
            .switch(
                &dir,
                &originals,
                || panic!("unexpected cutover"),
                || panic!("unexpected commit")
            )
            .is_err()
    );
    drop(stage);
    assert_eq!(fs::read(changed)?, b"alt");
    for (name, _) in originals {
        assert_eq!(fs::read(dir.join(name))?, b"old");
    }
    Ok(())
}

#[test]
fn receipt_cannot_be_edited_while_switching() -> Result<()> {
    let (_tmp, dir) = sandbox()?;
    let (_stage, _) = transaction(&dir)?;
    let file = dir.join(RECEIPT);
    let locks = guard(&dir)?;
    assert!(fs::File::options().write(true).open(&file).is_err());
    drop(locks);
    fs::File::options().write(true).open(file)?;
    Ok(())
}

#[test]
fn never_overwrites_a_late_collision_or_an_unrelated_file() -> Result<()> {
    let (_tmp, dir) = sandbox()?;
    let (stage, originals) = transaction(&dir)?;
    let foreign = stage.dir.join("previous-1");
    fs::write(&foreign, b"foreign")?;
    assert!(
        stage
            .switch(
                &dir,
                &originals,
                || panic!("unexpected cutover"),
                || panic!("unexpected commit")
            )
            .is_err()
    );
    drop(stage);
    for (name, _) in originals {
        assert_eq!(fs::read(dir.join(name))?, b"old");
    }
    assert_eq!(fs::read(foreign)?, b"foreign");
    Ok(())
}

#[test]
fn collision_during_the_second_move_rolls_back_the_first() -> Result<()> {
    let (_tmp, dir) = sandbox()?;
    let (stage, originals) = transaction(&dir)?;
    let foreign = stage.dir.join("previous-1");
    assert!(
        stage
            .switch(
                &dir,
                &originals,
                || {
                    fs::write(&foreign, b"foreign")?;
                    Ok(())
                },
                || panic!("unexpected commit")
            )
            .is_err()
    );
    drop(stage);
    assert_eq!(fs::read(foreign)?, b"foreign");
    for (name, _) in originals {
        assert_eq!(fs::read(dir.join(name))?, b"old");
    }
    Ok(())
}

#[test]
fn failed_copy_never_claims_a_foreign_occupant() -> Result<()> {
    let (_tmp, dir) = sandbox()?;
    let mut stage = Staging::create(&dir)?;
    let source = dir.join("source");
    fs::write(&source, b"known input")?;
    let program = executable(&stage.dir);
    let foreign = uninstaller(&stage.dir);
    fs::write(&foreign, b"unrelated")?;
    assert!(copy_binary(&source, &stage.dir).is_err());
    assert!(stage.inventory(&paths()?).is_err());
    stage.retain_confirmed(&source);
    drop(stage);
    assert!(!program.exists());
    assert_eq!(fs::read(foreign)?, b"unrelated");
    Ok(())
}

#[test]
fn rollback_keeps_a_replaced_file_and_the_original_backup() -> Result<()> {
    let (_tmp, dir) = sandbox()?;
    let (stage, originals) = transaction(&dir)?;
    let backup = stage.dir.join("previous-0");
    let error = stage
        .switch(
            &dir,
            &originals,
            || Ok(()),
            || {
                edit_without_metadata_change(&executable(&dir))?;
                bail!("injected conflict")
            },
        )
        .unwrap_err();
    assert!(error.to_string().contains(&*stage.dir.to_string_lossy()));
    drop(stage);
    assert_eq!(fs::read(backup)?, b"old");
    assert_eq!(fs::read(executable(&dir))?, b"alt");
    assert_eq!(fs::read(dir.join(RECEIPT))?, b"old");
    assert_eq!(fs::read(uninstaller(&dir))?, b"old");
    Ok(())
}

#[test]
fn rejects_a_different_machine_type() -> Result<()> {
    let (_tmp, dir) = sandbox()?;
    let path = uninstaller(&dir);
    let mut bytes = UNINSTALLER.to_vec();
    let offset = u32::from_le_bytes(bytes[60..64].try_into()?) as usize + 4;
    let other = if cfg!(target_arch = "aarch64") {
        0x8664u16
    } else {
        0xaa64u16
    };
    bytes[offset..offset + 2].copy_from_slice(&other.to_le_bytes());
    fs::write(&path, bytes)?;
    assert!(!native(&path)?);
    // Both images must agree with this package. The preflight is read-only.
    fs::write(executable(&dir), UNINSTALLER)?;
    assert_eq!(
        same_arch(&dir).unwrap_err().to_string(),
        tr("请使用与已安装程序相同架构的升级包。")
    );
    fs::write(&path, UNINSTALLER)?;
    same_arch(&dir)?;
    Ok(())
}
