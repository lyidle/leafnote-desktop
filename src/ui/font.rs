//! Native UI and code faces avoid a bundled font or a startup decompression pass.
use gpui_kit::{App, component::Theme};

pub const FAMILY: &str = if cfg!(windows) {
    "Microsoft YaHei UI"
} else if cfg!(target_os = "macos") {
    "PingFang SC"
} else {
    "Noto Sans CJK SC"
};
pub const MONO: &str = if cfg!(windows) {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "monospace"
};

pub fn init(cx: &mut App) {
    gpui_kit::init(cx);
    gpui_kit::component::set_locale(crate::i18n::tag());
    Theme::update(cx, |theme| {
        theme.font_family = FAMILY.into();
        theme.mono_font_family = MONO.into();
    });
}
