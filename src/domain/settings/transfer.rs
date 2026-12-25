//! Section archives describe preferences, never notes or the search index.
//! Imported OS integrations are proposals, not permission to change defaults.
use super::*;
use crate::{
    domain::appearance::{Callout, CodeTheme, Paint, Typography, View},
    domain::code_colors::CodeLibrary,
    i18n::{Language, tr},
    storage::{file, index::EXTENSIONS},
};
use anyhow::{Context, Result, ensure};
use std::{collections::HashSet, fs::File, io::Read};

const LIMIT: u64 = 16 * 1024 * 1024;
const FORMAT: &str = "leafnote.preferences/1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    All,
    General,
    Space,
    Callouts,
    Code,
    Keys,
    Links,
    Files,
    Locations,
}
impl Part {
    pub fn slug(self) -> &'static str {
        match self {
            Self::All => "settings",
            Self::General => "general",
            Self::Space => "typography",
            Self::Callouts => "callouts",
            Self::Code => "code",
            Self::Keys => "shortcuts",
            Self::Links => "associations",
            Self::Files => "files",
            Self::Locations => "folders",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::All => tr("全部配置"),
            Self::General => tr("常规设置"),
            Self::Space => tr("文字与间距"),
            Self::Callouts => tr("提示块"),
            Self::Code => tr("代码样式"),
            Self::Keys => tr("快捷键"),
            Self::Links => tr("文件关联"),
            Self::Files => tr("文件与拖拽"),
            Self::Locations => tr("文件位置"),
        }
    }
    pub fn needs_links(self) -> bool {
        matches!(self, Self::All | Self::Links)
    }
    pub fn targeted(self) -> bool {
        matches!(self, Self::Space | Self::Callouts | Self::Code)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    format: String,
    payload: Payload,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locations {
    pub root: PathBuf,
    pub folder: PathBuf,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "section", content = "data", deny_unknown_fields)]
pub enum Payload {
    All {
        config: Box<Settings>,
        links: Vec<String>,
        locations: Locations,
    },
    General {
        language: Language,
        views: [View; 2],
        startup: Startup,
        auto_save: [bool; 2],
        auto_hide: bool,
        grip: GripSize,
        minimize_to_tray: Option<bool>,
        single_click_open: bool,
        typeface: crate::domain::typeface::Typeface,
        motion_mode: MotionMode,
        smart_pairs: bool,
        allow_remote: bool,
        index_mode: super::IndexMode,
        search: crate::storage::index::Search,
    },
    Space(Typography),
    Callouts(Vec<Callout>),
    Callout(Callout),
    Code(CodeLibrary),
    CodeTheme(CodeTheme),
    Keys {
        bindings: Bindings,
        modifier: DragModifier,
    },
    Links(Vec<String>),
    Files {
        view: LibraryView,
        copy_by_default: bool,
        manual_drag: bool,
        sort: Sort,
        descending: bool,
        manual: Vec<PathBuf>,
        sidebar_width: f32,
        sidebar_open: bool,
    },
    Locations(Locations),
}
impl Payload {
    pub fn from_config(
        c: &Settings,
        part: Part,
        target: usize,
        locations: Locations,
        links: Vec<String>,
    ) -> Self {
        let p = &c.profiles[target];
        match part {
            Part::All => {
                let mut config = Box::new(c.clone());
                config.startup_owner = None;
                config.recent.clear();
                config.pinned_notes.clear();
                Self::All {
                    config,
                    links,
                    locations,
                }
            }
            Part::General => Self::General {
                language: c.language,
                views: c.profiles.each_ref().map(|p| p.view),
                startup: c.startup,
                auto_save: c.auto_save,
                auto_hide: c.auto_hide,
                grip: c.grip,
                minimize_to_tray: c.minimize_to_tray,
                single_click_open: c.single_click_open,
                typeface: c.typeface,
                motion_mode: c.motion_mode,
                smart_pairs: c.smart_pairs,
                allow_remote: c.allow_remote,
                index_mode: c.index_mode,
                search: c.search,
            },
            Part::Space => Self::Space(p.typography.clone()),
            Part::Callouts => Self::Callouts(p.callouts.clone()),
            Part::Code => Self::Code(p.code.clone()),
            Part::Keys => Self::Keys {
                bindings: c.keys.clone(),
                modifier: c.browser.modifier,
            },
            Part::Files => Self::Files {
                view: c.browser.view,
                copy_by_default: c.browser.copy_by_default,
                manual_drag: c.browser.manual_drag,
                sort: c.sort,
                descending: c.descending,
                manual: c.manual.clone(),
                sidebar_width: c.sidebar_width,
                sidebar_open: c.sidebar_open,
            },
            Part::Links => Self::Links(links),
            Part::Locations => Self::Locations(locations),
        }
    }
    pub fn part(&self) -> Part {
        match self {
            Self::All { .. } => Part::All,
            Self::General { .. } => Part::General,
            Self::Space(_) => Part::Space,
            Self::Callouts(_) | Self::Callout(_) => Part::Callouts,
            Self::Code(_) | Self::CodeTheme(_) => Part::Code,
            Self::Keys { .. } => Part::Keys,
            Self::Links(_) => Part::Links,
            Self::Files { .. } => Part::Files,
            Self::Locations(_) => Part::Locations,
        }
    }
    pub fn links(&self) -> Option<&[String]> {
        match self {
            Self::All { links, .. } | Self::Links(links) => Some(links),
            _ => None,
        }
    }
    pub fn locations(&self) -> Option<&Locations> {
        match self {
            Self::All { locations, .. } | Self::Locations(locations) => Some(locations),
            _ => None,
        }
    }
    pub fn write(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec(&Package {
            format: FORMAT.into(),
            payload: self.clone(),
        })?;
        ensure!(bytes.len() < LIMIT as usize, tr("设置项过多"));
        ensure!(!path.is_symlink(), tr("文件路径已重定向"));
        file::atomic_write(path, &bytes)
    }
    pub fn read(path: &Path, part: Part) -> Result<Self> {
        let mut buf = vec![];
        File::open(path)?.take(LIMIT).read_to_end(&mut buf)?;
        ensure!(
            buf.len() < LIMIT as usize,
            tr("设置文件过大，请先备份并检查设置")
        );
        let err = tr("文件不是对应的墨页配置");
        let package: Package = serde_json::from_slice(&buf).context(err)?;
        ensure!(
            package.format == FORMAT && package.payload.part() == part,
            err
        );
        if part == Part::All {
            let value: serde_json::Value = serde_json::from_slice(&buf)?;
            let obj = value["payload"]["data"]["config"]
                .as_object()
                .context(err)?;
            let required = serde_json::to_value(Settings::default())?;
            ensure!(
                required
                    .as_object()
                    .context(err)?
                    .keys()
                    .all(|key| obj.contains_key(key)),
                err
            );
        }
        Ok(package.payload)
    }
    pub fn prepare(&self, current: &Settings, target: usize) -> Result<Settings> {
        ensure!(target < 2, tr("配置内容无效"));
        if let Some(links) = self.links() {
            ensure!(
                links.iter().all(|e| EXTENSIONS.contains(&e.as_str()))
                    && links.iter().collect::<HashSet<_>>().len() == links.len(),
                tr("请选择支持的文件类型")
            );
        }
        if let Some(l) = self.locations() {
            ensure!(
                valid_path(&l.folder) && valid_path(&l.root),
                tr("文件位置无效")
            );
        }
        let mut next = current.clone();
        match self {
            Self::All { config, .. } => {
                next = (**config).clone();
                next.startup_owner = None;
                next.recent.clone_from(&current.recent);
                next.pinned_notes.clone_from(&current.pinned_notes);
                next.places.clone_from(&current.places);
            }
            &Self::General {
                language,
                views,
                startup,
                auto_save,
                auto_hide,
                grip,
                minimize_to_tray,
                single_click_open,
                typeface,
                motion_mode,
                smart_pairs,
                allow_remote,
                index_mode,
                search,
            } => {
                next.language = language;
                for (p, view) in next.profiles.iter_mut().zip(views) {
                    p.view = view;
                }
                next.startup = startup;
                next.auto_save = auto_save;
                next.auto_hide = auto_hide;
                next.grip = grip;
                next.minimize_to_tray = minimize_to_tray;
                next.single_click_open = single_click_open;
                next.typeface = typeface;
                next.motion_mode = motion_mode;
                next.smart_pairs = smart_pairs;
                next.allow_remote = allow_remote;
                next.index_mode = index_mode;
                next.search = search;
            }
            Self::Keys { bindings, modifier } => {
                next.keys = bindings.clone();
                next.browser.modifier = *modifier;
            }
            Self::Files {
                view,
                copy_by_default,
                manual_drag,
                sort,
                descending,
                manual,
                sidebar_width,
                sidebar_open,
            } => {
                next.browser.view = *view;
                next.browser.copy_by_default = *copy_by_default;
                next.browser.manual_drag = *manual_drag;
                next.sort = *sort;
                next.descending = *descending;
                next.manual = manual.clone();
                next.sidebar_width = *sidebar_width;
                next.sidebar_open = *sidebar_open;
            }
            Self::Space(t) => next.change_profile(target, |p| p.typography = t.clone()),
            Self::Callouts(list) => next.change_profile(target, |p| p.callouts = list.clone()),
            Self::Callout(item) => next.change_profile(target, |p| {
                if let Some(existing) = p
                    .callouts
                    .iter_mut()
                    .find(|c| c.key.eq_ignore_ascii_case(&item.key))
                {
                    *existing = item.clone();
                } else {
                    p.callouts.push(item.clone());
                }
            }),
            Self::Code(library) => next.change_profile(target, |p| p.code = library.clone()),
            Self::CodeTheme(theme) => {
                let mut library = next.profiles[target].code.clone();
                library.import(theme.clone())?;
                next.change_profile(target, |p| p.code = library);
            }
            Self::Links(_) | Self::Locations(_) => {}
        }
        validate(&next)?;
        Ok(next)
    }
}
fn valid_path(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|p| matches!(p, std::path::Component::ParentDir))
        && path
            .to_str()
            .is_some_and(|path| !path.chars().any(char::is_control))
}
fn valid_paint(p: Paint) -> bool {
    p.bg <= 0xffffff && p.fg <= 0xffffff
}
fn validate(next: &Settings) -> Result<()> {
    next.keys.validate_all()?;
    let mut cleaned = next.clone();
    cleaned.normalize();
    let err = tr("配置内容无效");
    ensure!(
        cleaned.profiles == next.profiles
            && cleaned.grip == next.grip
            && cleaned.sidebar_width == next.sidebar_width,
        err
    );
    for p in &next.profiles {
        ensure!(
            p.callouts
                .iter()
                .all(|c| (1..=24).contains(&c.label.chars().count())
                    && c.label.trim() == c.label
                    && !c.label.chars().any(char::is_control)
                    && c.colors.iter().copied().all(valid_paint)),
            err
        );
    }
    let valid = |paths: &[PathBuf]| {
        paths.iter().all(|p| valid_path(p))
            && paths.iter().collect::<HashSet<_>>().len() == paths.len()
    };
    let mut seen = HashSet::new();
    seen.insert(&next.directory);
    ensure!(
        valid(&next.manual)
            && next.directory.as_deref().is_none_or(valid_path)
            && next.orders.iter().all(|order| seen.insert(&order.folder)
                && order.folder.as_deref().is_none_or(valid_path)
                && valid(&order.manual)),
        err
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backup_roundtrips_each_section_without_local_state() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let locations = Locations {
            root: temp.path().into(),
            folder: temp.path().join("Notes"),
        };
        let file = temp.path().join("test.json");
        let mut prefs = Settings {
            sync: false,
            allow_remote: true,
            single_click_open: true,
            typeface: crate::domain::typeface::Typeface::MochiMono,
            motion_mode: MotionMode::Off,
            startup_owner: Some("local owner".into()),
            index_mode: super::super::IndexMode::Off,
            ..Settings::default()
        };
        prefs.recent.push(temp.path().join("private-note.md"));
        prefs.profiles[1].code.save(
            "",
            CodeTheme {
                name: "Graphite".into(),
                styles: Default::default(),
            },
        )?;
        prefs.profiles[1].typography.size = 32;
        for part in [
            Part::All,
            Part::General,
            Part::Space,
            Part::Callouts,
            Part::Code,
            Part::Keys,
            Part::Links,
            Part::Files,
            Part::Locations,
        ] {
            let item = Payload::from_config(&prefs, part, 1, locations.clone(), vec!["md".into()]);
            item.write(&file)?;
            let raw = std::fs::read_to_string(&file)?;
            assert!(
                !raw.contains("local owner")
                    && !raw.contains("private-note.md")
                    && !raw.replace("index_mode", "").contains("index")
            );
            assert!(
                Payload::read(
                    &file,
                    if part == Part::All {
                        Part::Keys
                    } else {
                        Part::All
                    }
                )
                .is_err()
            );
            let decoded = Payload::read(&file, part)?;
            let next = decoded.prepare(&Settings::default(), 1)?;
            if part == Part::All {
                assert_eq!(next.profiles, prefs.profiles);
            }
            if part == Part::Space {
                assert_eq!(next.profiles[0].typography.size, 32);
            }
            if part == Part::Code {
                assert_eq!(next.profiles[0].code.active().name, "Graphite");
            }
            assert_eq!(next.allow_remote, matches!(part, Part::All | Part::General));
            assert_eq!(
                next.single_click_open,
                matches!(part, Part::All | Part::General)
            );
            assert_eq!(
                next.motion_mode,
                if matches!(part, Part::All | Part::General) {
                    MotionMode::Off
                } else {
                    MotionMode::On
                }
            );
            assert_eq!(
                next.index_mode == super::super::IndexMode::Off,
                next.allow_remote
            );
        }
        Ok(())
    }
    #[test]
    fn single_import_checks_both_modes_and_preserves_other_items() -> Result<()> {
        let cfg = Settings::default();
        let mut item = cfg.profiles[0].callouts[0].clone();
        item.colors[1].fg = 0xaabbcc;
        let after = Payload::Callout(item.clone()).prepare(&cfg, 1)?;
        assert_eq!(after.profiles[0].callouts[0], item);
        assert_eq!(
            after.profiles[0].callouts[1..],
            cfg.profiles[0].callouts[1..]
        );
        item.colors[0].bg = u32::MAX;
        assert!(Payload::Callout(item).prepare(&cfg, 1).is_err());
        assert!(Payload::Links(vec!["exe".into()]).prepare(&cfg, 0).is_err());
        assert!(
            Payload::Space(Typography {
                size: 99,
                ..Default::default()
            })
            .prepare(&cfg, 0)
            .is_err()
        );
        Ok(())
    }
}
