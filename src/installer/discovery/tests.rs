use super::*;
use crate::{
    installer::{RECEIPT, VERSION, executable},
    storage,
};
use anyhow::Result;
use std::fs;

fn sandbox() -> Result<(tempfile::TempDir, PathBuf)> {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    let tmp = tempfile::Builder::new()
        .prefix("discovery-")
        .tempdir_in(target)?;
    let dir = storage::normal_path(tmp.path())?
        .join("音楽 café")
        .join(NAME);
    fs::create_dir_all(&dir)?;
    Ok((tmp, dir))
}

fn receipt(dir: &Path) -> Receipt {
    Receipt {
        #[cfg(target_os = "macos")]
        desktop_id: None,
        app: "dev.leafnote.desktop".into(),
        version: VERSION.into(),
        spec: Install {
            dir: dir.to_owned(),
            data: None,
            desktop: false,
            menu: false,
        },
        sha256: "0".repeat(64),

        #[cfg(windows)]
        shortcut_name: crate::ui::NAME.to_owned(),
    }
}

fn save(dir: &Path, record: &Receipt) -> Result<()> {
    fs::write(dir.join(RECEIPT), serde_json::to_vec(record)?)?;
    Ok(())
}

#[cfg(windows)]
fn installed(dir: &Path) -> Result<Receipt> {
    use crate::installer::{deploy, uninstaller};
    let exe = executable(dir);
    // Only the test harness and the embedded file are copied as data. Never
    // register, execute or modify an existing installation or user profile.
    fs::copy(std::env::current_exe()?, &exe)?;
    fs::write(
        uninstaller(dir),
        include_bytes!(concat!(env!("OUT_DIR"), "/Uninstall.exe")),
    )?;
    let mut record = receipt(dir);
    record.sha256 = deploy::hash(&exe)?;
    save(dir, &record)?;
    Ok(record)
}

#[cfg(target_os = "macos")]
fn mock_mach_headers(dir: &Path) -> Result<()> {
    let mut header = [0; 16];
    header[..4].copy_from_slice(&0xfeedfacfu32.to_le_bytes());
    header[4..8].copy_from_slice(&0x0100000cu32.to_le_bytes());
    header[12..].copy_from_slice(&2u32.to_le_bytes());
    fs::write(executable(dir), header)?;
    fs::write(dir.join("Uninstall.app/Contents/MacOS/Uninstall"), header)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn installed(dir: &Path) -> Result<Receipt> {
    use crate::installer::mac_bundle;
    mac_bundle::tests::fixture(dir)?;
    mock_mach_headers(dir)?;
    let mut record = receipt(dir);
    record.sha256 = mac_bundle::Snapshot::read(dir, "fixture")?.sha256;
    save(dir, &record)?;
    Ok(record)
}

#[test]
fn only_current_well_formed_receipts_are_candidates() -> Result<()> {
    let (_temp, dir) = sandbox()?;
    let file = dir.join(RECEIPT);
    assert!(at(&dir).is_none());
    fs::write(&file, b"{}")?;
    assert!(at(&dir).is_none());
    fs::write(&file, vec![0; 65537])?;
    assert!(at(&dir).is_none());
    let mut r = receipt(&dir);
    save(&dir, &r)?;
    assert!(at(&dir).is_none()); // only a receipt remains
    fs::create_dir_all(executable(&dir).parent().unwrap())?;
    fs::write(executable(&dir), b"not an executable")?;
    assert!(at(&dir).is_none());
    r.app = "other.desktop".into();
    save(&dir, &r)?;
    assert!(at(&dir).is_none());
    assert!(at(Path::new(NAME)).is_none());
    for bad in [
        "",
        "1",
        "1.2.3.4",
        "0.1.0\n",
        "../1.2.3",
        "1.02.3",
        "abc",
        "0.0.65536",
    ] {
        assert!(!valid_version(bad));
    }
    assert!(valid_version("12.30.405"));
    assert!(!digest(&"g".repeat(64)));
    Ok(())
}

#[test]
fn default_registered_and_typed_paths_use_the_same_files() -> Result<()> {
    let (_temp, dir) = sandbox()?;
    let record = installed(&dir)?;
    let copy = dir.clone();
    let expected = Existing {
        dir: dir.clone(),
        version: record.version.clone(),
    };
    assert_eq!(at(&dir).as_ref(), Some(&expected));
    // Do not query the host registry, Launch Services or actual default path.
    let missing = dir.join("missing").join(NAME);
    let found = scan_from(
        Some(missing.clone()),
        move |_| vec![missing, copy.clone(), copy],
        Duration::from_secs(20),
    );
    assert!(found.complete);
    assert_eq!(found.items.as_slice(), std::slice::from_ref(&expected));
    let same = dir.clone();
    assert_eq!(
        scan_from(
            Some(dir.clone()),
            move |_| vec![same],
            Duration::from_secs(20)
        )
        .items,
        [expected]
    );
    let marker = dir.join(storage::FLAG);
    fs::create_dir_all(marker.parent().unwrap())?;
    fs::write(&marker, b"1")?;
    assert!(at(&dir).is_none());
    fs::remove_file(marker)?;
    let mut bad = record;
    bad.spec.dir = dir.join("elsewhere");
    save(&dir, &bad)?;
    assert!(at(&dir).is_none());
    bad.spec.dir = dir.clone();
    bad.version = "99.98.97".into();
    save(&dir, &bad)?;
    assert!(at(&dir).is_none());
    bad.version = VERSION.into();
    save(&dir, &bad)?;
    let alias = dir.join("link");
    fs::hard_link(dir.join(RECEIPT), &alias)?;
    assert!(at(&dir).is_none());
    fs::remove_file(&alias)?;
    fs::hard_link(executable(&dir), &alias)?;
    assert!(at(&dir).is_none());
    fs::remove_file(alias)?;
    fs::write(executable(&dir), b"changed")?;
    assert!(at(&dir).is_none());
    Ok(())
}

#[test]
fn slow_system_query_has_a_deadline() {
    let (release, wait) = mpsc::channel::<()>();
    let start = Instant::now();
    let found = scan_from(
        None,
        move |_| {
            let _ = wait.recv_timeout(Duration::from_secs(5));
            Vec::new()
        },
        Duration::from_millis(30),
    );
    drop(release);
    assert!(!found.complete);
    assert!(found.items.is_empty());
    assert!(start.elapsed() < Duration::from_secs(2));
}
