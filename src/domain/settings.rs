mod library;
pub mod transfer;

use super::{
    appearance::{Mode, Profile},
    shortcuts::Bindings,
};
use crate::storage::index::Sort;
pub use library::{BrowserOptions, DragModifier, LibraryView};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Startup {
    #[default]
    Off,
    Standard,
    Early,
}

impl Startup {
    pub const CHOICES: [(Self, &'static str); 3] = [
        (Self::Off, "关闭"),
        (Self::Standard, "常规"),
        (Self::Early, "高优先级"),
    ];
    pub const DESCRIPTION: &'static str = if cfg!(target_os = "linux") {
        "支持提前启动的桌面会优先启动应用，其他桌面按常规方式启动。"
    } else if cfg!(windows) {
        "高优先级使用当前用户的登录任务，启动两秒后恢复普通优先级。"
    } else {
        "高优先级使用当前用户的交互式 LaunchAgent，下次登录生效。"
    };
}

/// Logical pixels. Rotating a grip between edges preserves both dimensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GripSize {
    pub length: i32,
    pub thickness: i32,
}
impl Default for GripSize {
    fn default() -> Self {
        Self {
            length: 68,
            thickness: 14,
        }
    }
}
impl GripSize {
    pub const LENGTH: (i32, i32) = (40, 200);
    pub const THICKNESS: (i32, i32) = (8, 24);

    fn normalize(&mut self) {
        self.length = self.length.clamp(Self::LENGTH.0, Self::LENGTH.1);
        self.thickness = self.thickness.clamp(Self::THICKNESS.0, Self::THICKNESS.1);
    }
}

/// Keep custom positions per notebook, including the portable default
/// notebook, whose identity stays None across a drive or directory move.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Order {
    pub folder: Option<PathBuf>,
    pub sort: Sort,
    pub descending: bool,
    pub manual: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default, Serialize, Deserialize)]
pub enum IndexMode {
    Off,
    #[default]
    Demand,
    Auto,
}

/// Last location in an unchanged note. File data never enters the profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: PathBuf,
    pub size: u64,
    pub modified_ms: u64,
    pub caret: u64,
    pub top: u64,
    pub sticky: Option<[i32; 4]>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionMode {
    System,
    #[default]
    On,
    Off,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub plugins: std::sync::Arc<super::plugins::Registry>,
    pub language: crate::i18n::Language,
    pub profiles: [Profile; 2],
    pub sync: bool,
    pub sync_mode: bool,
    pub auto_hide: bool,
    pub grip: GripSize,
    pub keys: Bindings,
    pub startup: Startup,
    pub startup_owner: Option<String>,
    /// None until the main window is closed or the user sets a preference.
    pub minimize_to_tray: Option<bool>,
    pub single_click_open: bool,
    #[serde(default)]
    pub typeface: super::typeface::Typeface,
    pub motion_mode: MotionMode,
    /// Main window and sticky note. Independent of theme and layout linking.
    pub auto_save: [bool; 2],
    pub smart_pairs: bool,
    pub sidebar_width: f32,
    pub sidebar_open: bool,
    pub browser: BrowserOptions,
    // The local profile stores library state in separate relational tables.
    pub directory: Option<PathBuf>,
    #[serde(default)]
    pub sort: Sort,
    #[serde(default)]
    pub descending: bool,
    #[serde(default)]
    pub manual: Vec<PathBuf>,
    #[serde(default)]
    pub(crate) orders: Vec<Order>,
    #[serde(skip)]
    pub places: Vec<Place>,
    #[serde(default)]
    pub recent: Vec<PathBuf>,
    /// Local file identities, independent of the floating-window pin.
    #[serde(default)]
    pub pinned_notes: Vec<PathBuf>,
    pub allow_remote: bool,
    pub index_mode: IndexMode,
    pub search: crate::storage::index::Search,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            plugins: Default::default(),
            language: Default::default(),
            profiles: Default::default(),
            sync: true,
            sync_mode: true,
            auto_hide: true,
            grip: GripSize::default(),
            keys: Default::default(),
            startup: Startup::Off,
            startup_owner: None,
            minimize_to_tray: None,
            single_click_open: false,
            typeface: Default::default(),
            motion_mode: MotionMode::default(),
            auto_save: [false, true],
            smart_pairs: true,
            sidebar_width: 264.,
            sidebar_open: true,
            browser: BrowserOptions::default(),
            directory: None,
            sort: Sort::Modified,
            descending: true,
            manual: vec![],
            orders: vec![],
            places: vec![],
            recent: vec![],
            pinned_notes: vec![],
            allow_remote: false,
            index_mode: IndexMode::default(),
            search: Default::default(),
        }
    }
}
impl Settings {
    pub fn normalize(&mut self) {
        self.grip.normalize();
        self.sidebar_width = self.sidebar_width.clamp(200., 620.);
        self.recent.truncate(14);
        for p in &mut self.profiles {
            p.normalize();
        }
        if self.sync {
            self.copy_from(0);
        } else if self.sync_mode {
            self.profiles[1].mode = self.profiles[0].mode;
        }
    }
    pub fn switch_library(&mut self, next: Option<PathBuf>) {
        if next == self.directory {
            return;
        }
        let previous = Order {
            folder: self.directory.take(),
            sort: self.sort,
            descending: self.descending,
            manual: std::mem::take(&mut self.manual),
        };
        if let Some(k) = self.orders.iter().position(|o| o.folder == next) {
            let saved = self.orders.remove(k);
            self.sort = saved.sort;
            self.descending = saved.descending;
            self.manual = saved.manual;
        } else {
            self.sort = Sort::Modified;
            self.descending = true;
        }
        // Keep a library even if the user has never changed its sort.
        self.orders.insert(0, previous);
        self.directory = next;
    }
    pub fn file_paths_mut(&mut self) -> impl Iterator<Item = &mut PathBuf> {
        self.manual
            .iter_mut()
            .chain(&mut self.recent)
            .chain(&mut self.pinned_notes)
            .chain(self.places.iter_mut().map(|place| &mut place.path))
            .chain(self.orders.iter_mut().flat_map(|o| &mut o.manual))
    }
    pub fn renamed(&mut self, old: &Path, new: &Path) {
        for path in self.file_paths_mut() {
            crate::storage::manage::relocate(path, old, new);
        }
        for folder in self.orders.iter_mut().filter_map(|o| o.folder.as_mut()) {
            crate::storage::manage::relocate(folder, old, new);
        }
    }
    pub fn forget_files(&mut self, gone: &std::collections::HashSet<&PathBuf>) {
        self.recent.retain(|p| !gone.contains(p));
        self.pinned_notes.retain(|p| !gone.contains(p));
        self.places.retain(|p| !gone.contains(&p.path));
        self.manual.retain(|p| !gone.contains(p));
        self.orders.retain_mut(|order| {
            order.manual.retain(|p| !gone.contains(p));
            order.folder.as_ref().is_none_or(|p| !gone.contains(p))
        });
    }
    pub fn remember(&mut self, path: PathBuf) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(14);
    }
    pub fn set_mode(&mut self, target: usize, mode: Mode) {
        self.profiles[target].mode = mode;
        if self.sync_mode {
            self.profiles[1 - target].mode = mode;
        }
    }
    pub fn set_sync_mode(&mut self, source: usize, enabled: bool) {
        self.sync_mode = enabled;
        self.set_mode(source, self.profiles[source].mode);
    }
    pub fn change_profile(&mut self, target: usize, edit: impl FnOnce(&mut Profile)) {
        edit(&mut self.profiles[target]);
        if self.sync {
            self.copy_from(target);
        } else if self.sync_mode {
            self.profiles[1 - target].mode = self.profiles[target].mode;
        }
    }
    pub fn copy_from(&mut self, target: usize) {
        let mut copy = self.profiles[target].clone();
        // A document can open in a different view even with linked styling.
        copy.view = self.profiles[1 - target].view;
        if !self.sync_mode {
            copy.mode = self.profiles[1 - target].mode;
        }
        self.profiles[1 - target] = copy;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modes_sync_in_both_directions_without_copying_styles() {
        let mut cfg = Settings::default();
        let styles = cfg.profiles.clone();
        cfg.set_mode(1, Mode::Dark);
        assert!(cfg.profiles.iter().all(|p| p.mode == Mode::Dark));
        cfg.set_mode(0, Mode::Light);
        assert!(cfg.profiles.iter().all(|p| p.mode == Mode::Light));
        cfg.set_mode(1, Mode::System);
        assert_eq!(cfg.profiles, styles);
        cfg.set_sync_mode(0, false);
        cfg.sync = true;
        cfg.set_mode(1, Mode::Dark);
        cfg.change_profile(0, |p| p.typography.size = 23);
        assert_eq!(cfg.profiles[1].mode, Mode::Dark);
        assert_eq!(cfg.profiles[0].mode, Mode::System);
        assert_eq!(cfg.profiles[1].typography.size, 23);
        cfg.set_sync_mode(1, true);
        assert_eq!(cfg.profiles[0].mode, Mode::Dark);
    }
    #[test]
    fn sticky_size_and_independent_preferences_round_trip() {
        let mut cfg = Settings::default();
        cfg.set_mode(0, Mode::Dark);
        assert!(cfg.sync_mode && cfg.auto_hide);
        assert_eq!(
            cfg.grip,
            GripSize {
                length: 68,
                thickness: 14
            }
        );
        assert_eq!(cfg.profiles[1].mode, Mode::Dark);
        cfg.set_sync_mode(0, false);
        cfg.set_mode(1, Mode::System);
        cfg.auto_hide = false;
        cfg.grip = GripSize {
            length: 113,
            thickness: 19,
        };
        let mut saved: Settings =
            serde_json::from_value(serde_json::to_value(cfg).unwrap()).unwrap();
        saved.normalize();
        assert!(!saved.sync_mode && !saved.auto_hide);
        assert_eq!(
            saved.grip,
            GripSize {
                length: 113,
                thickness: 19
            }
        );
        assert_eq!(saved.profiles[0].mode, Mode::Dark);
        assert_eq!(saved.profiles[1].mode, Mode::System);
    }
    #[test]
    fn grip_clamps_each_dimension() {
        for (a, b, length, thickness) in [(-8, 1000, 40, 24), (201, 0, 200, 8)] {
            let mut cfg = Settings {
                grip: GripSize {
                    length: a,
                    thickness: b,
                },
                ..Settings::default()
            };
            cfg.normalize();
            assert_eq!(cfg.grip, GripSize { length, thickness });
        }
    }
    #[test]
    fn linked_styles_leave_open_modes_independent() {
        let mut s = Settings::default();
        assert!(s.sync && s.sync_mode);
        let t = &s.profiles[0].typography;
        assert!(t.page.linked && t.callout.linked && t.inline.linked);
        s.change_profile(1, |p| p.view = crate::domain::appearance::View::Edit);
        s.change_profile(0, |p| p.typography.size = 22);
        s.normalize();
        assert_ne!(s.profiles[0].view, s.profiles[1].view);
        assert_eq!(s.profiles[1].typography.size, 22);
    }
    #[test]
    fn independent_copy_and_live_sync() {
        let mut s = Settings {
            sync: false,
            ..Default::default()
        };
        s.change_profile(1, |p| p.typography.size = 25);
        assert_ne!(s.profiles[0].typography.size, 25);
        s.copy_from(1);
        assert_eq!(s.profiles[0].typography.size, 25);
        s.sync = true;
        s.change_profile(0, |p| p.typography.gap = 1);
        assert_eq!(s.profiles[1].typography.gap, 1);
        s.change_profile(1, |p| p.typography.size = 33);
        assert_eq!(s.profiles[0].typography.size, 33);
    }
}
