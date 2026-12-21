use super::*;

fn fixture() -> Result<(tempfile::TempDir, Install, PathBuf)> {
    let temp = tempfile::tempdir()?;
    let base = storage::normal_path(temp.path())?;
    let root = base.join("profile");
    let spec = Install {
        dir: base.join("Applications").join("LeafNote"),
        data: Some(root.clone()),
        desktop: false,
        menu: false,
    };
    fs::create_dir_all(&spec.dir)?;
    let receipt = Receipt {
        #[cfg(target_os = "macos")]
        desktop_id: None,
        app: "dev.leafnote.desktop".to_owned(),
        version: VERSION.into(),
        spec: spec.clone(),
        sha256: "0".repeat(64),
        #[cfg(windows)]
        shortcut_name: tr(crate::ui::NAME).to_owned(),
    };
    fs::write(spec.dir.join(RECEIPT), serde_json::to_vec(&receipt)?)?;
    initialize(&spec)?;
    Ok((temp, spec, root))
}

fn data_only() -> Removal {
    Removal {
        program: false,
        system: false,
        data: true,
    }
}

#[test]
fn selection_requires_a_real_action_and_never_orphans_system_entries() {
    let mut choice = Removal::default();
    assert!(choice.program && choice.system && !choice.data && choice.valid());
    choice.set_program(false);
    assert!(choice.valid());
    choice.system = false;
    assert!(!choice.valid());
    choice.data = true;
    assert!(choice.valid());
    choice.program = true;
    assert!(!choice.valid());
    choice.set_program(true);
    assert!(choice.valid() && choice.system);
}

#[test]
fn default_keeps_profiles_and_opt_in_deletes_only_validated_app_files() -> Result<()> {
    let (temp, spec, root) = fixture()?;
    let external = temp.path().join("external");
    fs::create_dir(&external)?;
    let (db, mut cfg) = storage::Store::open(root.clone())?;
    cfg.switch_library(Some(external.clone()));
    let note = db.notes.join("note.md");
    let asset = db.notes.join("picture.png");
    let cache = storage::maintenance::index_path(&root)?;
    storage::search::Index::default().save(&cache)?;
    storage::maintenance::record(&root, storage::maintenance::Event::Started);
    let keep = storage::maintenance::cache(&root).join("personal.txt");
    db.save(&cfg)?;
    let settings = root.join(SETTINGS);
    let original = fs::read(&settings)?;
    let saved = [
        external.join("draft.md"),
        note,
        asset,
        keep,
        root.join("personal.json"),
    ];
    for path in &saved {
        fs::write(path, b"personal")?;
    }
    assert!(Plan::prepare(&spec, data_only(), &root).is_err());
    drop(db);
    Plan::prepare(&spec, Removal::default(), &root)?.apply(&spec)?;
    assert_eq!(fs::read(&settings)?, original);
    assert!(cache.is_file());
    Plan::prepare(&spec, data_only(), &root)?.apply(&spec)?;
    assert!(!settings.exists() && !cache.exists() && !root.join(LOCK).exists());
    assert!(!root.join("logs/events.log").exists());
    assert!(spec.dir.join(RECEIPT).is_file() && root.join(OWNER).is_file());
    let (db, cfg) = storage::Store::open(root.clone())?;
    db.save(&cfg)?;
    drop(db);
    Plan::prepare(
        &spec,
        Removal {
            data: true,
            ..Default::default()
        },
        &root,
    )?
    .apply(&spec)?;
    assert!(!root.join(OWNER).exists());
    initialize(&spec)?;
    for path in saved {
        assert_eq!(fs::read(path)?, b"personal");
    }
    Ok(())
}

#[test]
fn data_only_keeps_login_and_system_only_clears_just_login() -> Result<()> {
    let (_temp, spec, root) = fixture()?;
    let path = root.join(SETTINGS);
    let mode = Mode::Early;
    let mut cfg = Preferences {
        language: crate::i18n::Language::Japanese,
        startup: mode,
        startup_owner: Some(crate::platform::startup::identity(&executable(&spec.dir))),
        ..Default::default()
    };
    storage::profile::save(&path, &cfg, false)?;
    Plan::prepare(&spec, data_only(), &root)?.apply(&spec)?;
    let reset: Preferences = storage::profile::load(&path)?.unwrap();
    assert_eq!(reset.startup, mode);
    assert_eq!(reset.language, crate::i18n::Language::System);
    storage::profile::save(&path, &cfg, false)?;
    let system = Removal {
        program: false,
        ..Default::default()
    };
    Plan::prepare(&spec, system, &root)?.apply(&spec)?;
    cfg.startup = Mode::Off;
    cfg.startup_owner = None;
    let saved: Preferences = storage::profile::load(&path)?.unwrap();
    assert_eq!(serde_json::to_value(saved)?, serde_json::to_value(cfg)?);
    Ok(())
}

#[test]
fn refuses_foreign_files_changed_selections_and_hard_links_before_deleting() -> Result<()> {
    let (temp, spec, root) = fixture()?;
    let path = root.join(SETTINGS);
    fs::write(&path, "{}")?;
    assert!(Plan::prepare(&spec, data_only(), &root).is_err());
    assert_eq!(fs::read(&path)?, b"{}");
    fs::remove_file(&path)?;
    storage::profile::save(&path, &Preferences::default(), true)?;
    let valid = fs::read(&path)?;
    assert!(Plan::prepare(&spec, data_only(), temp.path()).is_err());
    let invalid = root.join("logs/events.log");
    fs::create_dir_all(invalid.parent().unwrap())?;
    fs::write(&invalid, "unrelated")?;
    assert!(Plan::prepare(&spec, data_only(), &root).is_err());
    assert_eq!(fs::read(&path)?, valid);
    assert_eq!(fs::read(&invalid)?, b"unrelated");
    fs::remove_file(invalid)?;
    let other = temp.path().join("other");
    fs::hard_link(&path, &other)?;
    assert!(Plan::prepare(&spec, data_only(), &root).is_err());
    fs::remove_file(other)?;
    let plan = Plan::prepare(&spec, data_only(), &root)?;
    fs::write(&path, "changed")?;
    assert!(plan.apply(&spec).is_err());
    assert_eq!(fs::read(&path)?, b"changed");
    let mut foreign = spec.clone();
    foreign.dir = temp.path().join("other").join("LeafNote");
    assert!(initialize(&foreign).is_err());
    assert!(Plan::prepare(&foreign, data_only(), &root).is_err());
    Ok(())
}

#[test]
fn moved_profile_requires_both_owners_and_locks_and_can_reopen_after_reset() -> Result<()> {
    let (temp, spec, root) = fixture()?;
    let target = storage::normal_path(temp.path())?
        .join("moved")
        .join("LeafNote Data");
    fs::create_dir_all(&target)?;
    let pointer = root.join(POINTER);
    let settings = target.join(SETTINGS);
    let cfg = Preferences {
        language: crate::i18n::Language::Japanese,
        ..Default::default()
    };
    storage::profile::save(&settings, &cfg, true)?;
    let saved = fs::read(&settings)?;
    fs::write(&pointer, serde_json::to_vec(&target)?)?;
    assert!(Plan::prepare(&spec, data_only(), &target).is_err());
    assert_eq!(fs::read(&settings)?, saved);
    fs::remove_file(&pointer)?;
    crate::installer::copy_data_owner(&root, &target)?;
    fs::write(&pointer, serde_json::to_vec(&target)?)?;
    for dir in [&target, &root] {
        let lock = fs::File::create_new(dir.join(LOCK))?;
        fs2::FileExt::try_lock_exclusive(&lock)?;
        assert!(Plan::prepare(&spec, data_only(), &target).is_err());
    }
    assert!(Plan::prepare(&spec, data_only(), &root).is_err());
    Plan::prepare(&spec, data_only(), &target)?.apply(&spec)?;
    assert_eq!(locations(&spec)?.active, target);
    let (store, cfg) = storage::Store::open(spec.data_dir()?)?;
    assert_eq!(store.root, target);
    assert_eq!(cfg.language, crate::i18n::Language::System);
    drop(store);
    Plan::prepare(
        &spec,
        Removal {
            data: true,
            ..Default::default()
        },
        &target,
    )?
    .apply(&spec)?;
    assert!(!pointer.exists() && !settings.exists() && !target.join(OWNER).exists());
    Ok(())
}

#[cfg(windows)]
#[test]
fn registration_failure_rolls_back_only_fresh_markers() -> Result<()> {
    let (temp, mut spec, root) = fixture()?;
    initialize(&spec)?.rollback()?;
    assert!(root.join(OWNER).is_file());
    let other = storage::normal_path(temp.path())?.join("new");
    spec.data = Some(other.clone());
    let record = spec.dir.join(RECEIPT);
    let mut receipt = Receipt::read(&spec.dir)?;
    receipt.spec = spec.clone();
    fs::write(&record, serde_json::to_vec(&receipt)?)?;
    let staged = initialize(&spec)?;
    let unrelated = other.join("keep");
    fs::write(&unrelated, b"mine")?;
    staged.rollback()?;
    assert!(!other.join(OWNER).exists());
    assert_eq!(fs::read(unrelated)?, b"mine");
    initialize(&spec)?.rollback()?;
    fs::write(other.join(SETTINGS), "foreign")?;
    assert!(initialize(&spec).is_err());
    assert_eq!(fs::read(other.join(SETTINGS))?, b"foreign");
    Ok(())
}
