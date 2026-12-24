//! Single-line paths shared by setup and the two location settings.
use super::*;
use crate::i18n::tr;
use crate::ui::popup::MenuHint as _;
use anyhow::{Context as _, ensure};
use std::path::Component;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Location {
    #[cfg(not(target_os = "linux"))]
    Program,
    Library,
    Data,
}

impl Location {
    pub fn title(self) -> &'static str {
        match self {
            #[cfg(not(target_os = "linux"))]
            Self::Program => tr("程序位置"),
            Self::Library => tr("当前笔记库"),
            Self::Data => tr("应用数据与设置"),
        }
    }

    /// Only lexical work while editing. The caller verifies the filesystem at
    /// submission. A system, portable or development data root has its own name.
    pub fn target(self, text: &str, data_root: &Path) -> Result<PathBuf> {
        let text = text
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(text);
        #[cfg(windows)]
        let text = text.replace('/', "\\");
        #[cfg(windows)]
        let text = text.as_str();
        let path = Path::new(text);
        ensure!(
            path.is_absolute()
                && !text.contains(['\0', '\n', '\r'])
                && !path.components().any(|part| part == Component::ParentDir),
            tr("请输入有效的绝对路径")
        );
        let mut path: PathBuf = path.components().collect();
        let folder = match self {
            Self::Library => return Ok(path),
            Self::Data if same(&path, data_root) => return Ok(data_root.to_owned()),
            Self::Data => storage::location::FOLDER,
            #[cfg(not(target_os = "linux"))]
            Self::Program => "LeafNote",
        };
        if path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(folder))
        {
            path.set_file_name(folder);
        } else {
            path.push(folder);
        }
        Ok(path)
    }

    pub fn picker(self, current: &Path) -> super::picker::Picker {
        let title = match self {
            #[cfg(not(target_os = "linux"))]
            Self::Program => tr("选择父文件夹，将创建 LeafNote"),
            Self::Library => tr("选择笔记文件夹"),
            Self::Data => tr("选择父文件夹，将创建 LeafNote Data"),
        };
        super::picker::Picker::folder(title).at(current)
    }
    pub fn picked(self, path: PathBuf, data_root: &Path) -> Result<PathBuf> {
        let path = storage::normal_path(&path)?;
        self.target(
            path.to_str().context(tr("请输入有效的绝对路径"))?,
            data_root,
        )
    }
}

pub fn same(path: &Path, other: &Path) -> bool {
    path == other || cfg!(windows) && path.as_os_str().eq_ignore_ascii_case(other.as_os_str())
}

// A long prefix can otherwise hide the only difference between the data
// directory and its Notes child. GPUI clamps this to the measured overflow,
// keeping short values left aligned. Never change the text for display.
fn show_folder(s: &mut InputState, cx: &mut Context<InputState>) {
    let width = px(16.) * s.text().len() as f32;
    s.set_scroll_offset(point(-width, px(0.)), cx);
}

pub fn state(path: &Path, w: &mut Window, cx: &mut Context<InputState>) -> InputState {
    let mut input = InputState::new(w, cx).default_value(path.display().to_string());
    let end = input.text().len();
    input.set_selected_range(end..end, cx);
    show_folder(&mut input, cx);
    input
}

pub fn new(path: &Path, w: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| state(path, w, cx))
}

/// Keep the caret, IME and undo history intact when the text already matches.
pub fn set(field: &Entity<InputState>, path: &Path, w: &mut Window, cx: &mut App) -> bool {
    let text = path.display().to_string();
    if field.read(cx).value().as_ref() == text {
        return false;
    }
    field.update(cx, |s, cx| {
        s.set_value(text, w, cx);
        show_folder(s, cx);
    });
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    ReadOnly,
    Editing,
    Invalid,
}
impl Mode {
    pub fn edit(valid: bool) -> Self {
        if valid { Self::Editing } else { Self::Invalid }
    }
}

pub fn input(
    id: &'static str,
    field: &Entity<InputState>,
    title: &'static str,
    mode: Mode,
    i: Ink,
    cx: &App,
) -> Stateful<Div> {
    let readonly = mode == Mode::ReadOnly;
    let text = field.read(cx).value();
    row()
        .control_id(id)
        .flex_1()
        .min_w_0()
        .h(px(35.))
        .menu_hint(move |w, cx| {
            component::tooltip::Tooltip::new(text.clone())
                .max_w((w.viewport_size().width - px(48.)).min(px(580.)))
                .build(w, cx)
        })
        .child(
            crate::ui::popup::field(field)
                .aria_label(title)
                .accessibility_id(id)
                .readonly(readonly)
                .w_full()
                .min_w_0()
                .h(px(35.))
                .min_h(px(35.))
                .rounded(px(7.))
                .bg(rgb(if readonly { i.bg } else { i.paper }))
                .border_color(rgb(if mode == Mode::Invalid {
                    i.danger()
                } else {
                    i.border
                }))
                .focus_bordered(mode != Mode::Invalid)
                .text_color(rgb(i.text))
                .text_size(px(14.)),
        )
}

pub fn keyboard(control: Stateful<Div>, i: Ink) -> Stateful<Div> {
    control
        .tab_index(0)
        .focus_visible(move |s| s.border_1().border_color(rgb(i.highlight())))
}

pub fn folder_button(id: impl Into<SharedString>, title: &'static str, i: Ink) -> Stateful<Div> {
    keyboard(button(id, title, "folder-open", i, false).h(px(35.)), i)
}
