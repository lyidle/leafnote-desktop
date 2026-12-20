//! Apply optional setup choices to the installed app, never the installer.
use super::*;
use crate::{
    domain::settings::Startup,
    i18n::Language,
    platform::{associations as links, startup},
};
use gpui_kit::BackgroundExecutor;

#[derive(Clone, Default)]
pub(super) struct Choices {
    pub library: Option<PathBuf>,
    pub startup: Startup,
    pub language: Language,
    pub suffixes: links::Extensions,
}

#[derive(Default)]
pub(super) struct Summary {
    pub settings_error: Option<String>,
    pub associations: Option<String>,
}

pub(super) fn checked(selected: &links::Extensions, rows: &[links::Status]) -> String {
    let (done, left): (links::Extensions, links::Extensions) = selected
        .iter()
        .copied()
        .partition(|ext| rows.iter().any(|r| r.extensions.contains(ext) && r.ours));
    let mut result = vec![];
    if !done.is_empty() {
        result.push(tf("已关联 {0}", &[&links::label(&done)]));
    }
    if !left.is_empty() {
        result.push(tf("未关联 {0}", &[&links::label(&left)]));
    }
    result.join("   ·   ")
}

impl Choices {
    pub fn validate_library(&self, spec: &Install) -> Result<()> {
        if let Some(path) = &self.library {
            let data = spec.data_dir()?;
            ensure!(
                path.is_dir()
                    && storage::normal_path(path)? == *path
                    && !spec.dir.starts_with(path)
                    && !path.starts_with(&spec.dir)
                    && !data.starts_with(path)
                    && (!path.starts_with(&data) || path.starts_with(data.join("Notes"))),
                "{}",
                tr("请选择与程序和应用数据分开的笔记文件夹")
            );
        }
        Ok(())
    }
    pub fn toggle(&mut self, group: &[&'static str]) {
        let selected = group.iter().all(|s| self.suffixes.contains(s));
        self.suffixes.retain(|e| !group.contains(e));
        if !selected {
            self.suffixes.extend_from_slice(group);
        }
    }

    pub async fn apply(&self, spec: &Install, pool: &BackgroundExecutor) -> Summary {
        let mut notes = Summary::default();
        let install = spec.clone();
        let mode = self.startup;
        let language = self.language;
        let library = self.library.clone();
        let result = pool
            .spawn(async move {
                configure_preferences(&install, mode, language, library.as_deref(), startup::apply)
            })
            .await;
        if let Err(err) = result {
            notes.settings_error = Some(tf(
                "无法保存安装选项 · {0}",
                &[&crate::i18n::user_error(&err)],
            ));
        }
        if !self.suffixes.is_empty() {
            let result = links::request(
                executable(&spec.dir),
                links::Changes {
                    bind: self.suffixes.clone(),
                    ..Default::default()
                },
                pool,
            )
            .await;
            notes.associations = Some(result.unwrap_or_else(|e| {
                tf(
                    "请在「设置 → 文件关联」重试 · {0}",
                    &[&crate::i18n::user_error(&e)],
                )
            }));
        }
        notes
    }
}

// A change on the completion page must not replay any installation actions.
pub(super) fn save_language(spec: &Install, language: Language) -> Result<()> {
    ensure!(
        Receipt::read(&spec.dir)?.spec == *spec,
        tr("安装记录不可用")
    );
    let locations = cleanup::locations(spec)?;
    let (store, mut cfg) = storage::Store::open_for(locations.anchor, &executable(&spec.dir))?;
    if cfg.language != language {
        cfg.language = language;
        store.save(&cfg)?;
    }
    Ok(())
}

// The default follows the system without creating a profile during setup.
fn configure_preferences(
    spec: &Install,
    mode: Startup,
    language: Language,
    library: Option<&Path>,
    apply: impl Fn(&Path, Startup) -> Result<()>,
) -> Result<()> {
    let data = spec.data_dir()?;
    if language == Language::System
        && mode == Startup::Off
        && library.is_none()
        && !storage::location::active(&data)?
            .join("settings.json")
            .try_exists()?
    {
        return Ok(());
    }
    let exe = storage::normal_path(&executable(&spec.dir))?;
    let (store, mut cfg) = storage::Store::open_for(data, &exe)?;
    let previous = cfg.startup;
    // Uninstall removes the system entry while preserving the profile.
    // Reinstalling to the same path must restore an explicitly chosen mode.
    let startup_change = mode != Startup::Off || previous != Startup::Off;
    let library_change =
        library.is_some_and(|p| p != cfg.directory.as_ref().unwrap_or(&store.notes));
    if let Some(path) = library.filter(|_| library_change) {
        ensure!(
            path.is_dir() && storage::normal_path(path)? == path,
            "{}",
            tr("笔记目录不可用，请重新选择文件夹")
        );
        cfg.switch_library((path != store.notes).then(|| path.to_owned()));
    }
    let language_change = language != Language::System && language != cfg.language;
    if !startup_change && !language_change && !library_change {
        return Ok(());
    }
    if language_change {
        cfg.language = language;
    }
    if !startup_change {
        return store.save(&cfg);
    }
    apply(&exe, mode)?;
    if let Err(error) = store.save_startup(&mut cfg, &exe, mode) {
        apply(&exe, previous).context(tr("保存设置失败，无法撤回登录项"))?;
        return Err(error);
    }
    Ok(())
}

// Use the installed preference when removing the app. An unreadable or
// missing profile should never block uninstallation or be overwritten.
pub(super) fn installed_preferences(
    spec: &Install,
) -> Option<(Language, Option<PathBuf>, PathBuf)> {
    #[derive(Deserialize)]
    struct Preference {
        language: Language,
        directory: Option<PathBuf>,
    }
    let anchor = storage::normal_path(&spec.data_dir().ok()?).ok()?;
    let root = storage::location::active(&anchor).ok()?;
    let path = root.join("settings.json");
    let info = fs::symlink_metadata(&path).ok()?;
    if !info.is_file() || info.len() >= 16 * 1024 * 1024 {
        return None;
    }
    let cfg = serde_json::from_slice::<Preference>(&fs::read(path).ok()?).ok()?;
    Some((cfg.language, cfg.directory, root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn selecting_a_language_never_registers_the_app_or_overwrites_a_saved_choice_on_default()
    -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let spec = Install {
            dir: tmp.path().join("LeafNote"),
            data: Some(tmp.path().join("data")),
            menu: false,
            desktop: false,
        };
        let exe = executable(&spec.dir);
        fs::create_dir_all(exe.parent().unwrap())?;
        fs::write(exe, "test")?;
        let no_login = |_: &Path, _: Startup| -> Result<()> { panic!("unexpected login change") };
        assert_eq!(installed_preferences(&spec), None);
        for language in [Language::Japanese, Language::English, Language::Chinese] {
            configure_preferences(&spec, Startup::Off, language, None, no_login)?;
            assert_eq!(installed_preferences(&spec).unwrap().0, language);
            configure_preferences(&spec, Startup::Off, Language::System, None, no_login)?;
            let (_store, cfg) = storage::Store::open(spec.data_dir()?)?;
            assert_eq!(cfg.language, language);
            assert_eq!(cfg.startup, Startup::Off);
        }
        Ok(())
    }

    #[test]
    fn optional_setup_choices_only_target_the_installed_copy() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let spec = Install {
            dir: tmp.path().join("LeafNote"),
            data: Some(tmp.path().join("data")),
            menu: false,
            desktop: false,
        };
        let mut options = Choices::default();
        assert_eq!(options.startup, Startup::Off);
        assert!(options.suffixes.is_empty());
        options.toggle(&["md"]);
        options.toggle(&links::markdown());
        assert_eq!(options.suffixes, links::markdown());
        options.toggle(&["txt"]);
        options.toggle(&links::markdown());
        assert_eq!(options.suffixes, vec!["txt"]);
        configure_preferences(&spec, Startup::Off, Language::System, None, |_, _| {
            panic!("unexpected change")
        })?;
        assert!(!spec.data_dir()?.exists());
        let exe = executable(&spec.dir);
        fs::create_dir_all(exe.parent().unwrap())?;
        fs::write(&exe, "test")?;
        let exe = storage::normal_path(&exe)?;
        let events = RefCell::new(Vec::new());
        let apply = |path: &Path, mode| {
            assert_eq!(path, exe);
            events.borrow_mut().push(mode);
            Ok(())
        };
        let library = storage::normal_path(tmp.path())?.join("Writing");
        fs::create_dir(&library)?;
        options.library = Some(storage::normal_path(tmp.path())?);
        assert!(options.validate_library(&spec).is_err());
        options.library = Some(library.clone());
        options.validate_library(&spec)?;
        for mode in [Startup::Standard, Startup::Early, Startup::Off] {
            configure_preferences(&spec, mode, Language::System, Some(&library), apply)?;
            let (_store, cfg) = storage::Store::open_for(spec.data_dir()?, &exe)?;
            assert_eq!(cfg.startup, mode);
            assert_eq!(cfg.directory.as_ref(), Some(&library));
            assert_eq!(
                cfg.startup_owner,
                (mode != Startup::Off).then(|| startup::identity(&exe))
            );
        }
        assert_eq!(
            events.into_inner(),
            [Startup::Standard, Startup::Early, Startup::Off]
        );
        Ok(())
    }
}
