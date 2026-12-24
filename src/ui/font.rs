//! Font registration belongs to this GPUI app. Its windows, including
//! popovers and secondary windows, share one copy of each active face.
mod glyphs;
mod resources;
pub(crate) use crate::domain::typeface::Typeface;
use gpui_kit::{App, Global, component::Theme};
use std::borrow::Cow;

#[derive(Default)]
struct Fonts {
    current: Typeface,
    loaded: [bool; 2],
}
impl Global for Fonts {}

pub(crate) fn init(cx: &mut App, face: Typeface) {
    gpui_kit::init(cx);
    gpui_kit::component::set_locale(crate::i18n::tag());
    cx.set_global(Fonts::default());
    activate(cx, face);
}

pub(crate) fn family(cx: &App) -> &'static str {
    cx.try_global::<Fonts>()
        .map(|set| set.current)
        .unwrap_or_default()
        .family()
}

pub(crate) fn activate(cx: &mut App, face: Typeface) {
    if !registered(cx, face) {
        return;
    }
    cx.global_mut::<Fonts>().current = face;
    Theme::update(cx, |theme| {
        theme.font_family = face.family().into();
        theme.mono_font_family = face.family().into();
    });
    cx.refresh_windows();
}

fn registered(cx: &mut App, face: Typeface) -> bool {
    let Some(set) = cx.try_global::<Fonts>() else {
        // A test window can use the headless text system without installing fonts.
        return false;
    };
    if set.loaded[face as usize] {
        return true;
    }
    let result = resources::expand(face)
        .map_err(anyhow::Error::from)
        .and_then(|bytes| cx.text_system().add_fonts(vec![Cow::Owned(bytes)]));
    if let Err(error) = result {
        eprintln!("{}: {error}", face.family());
        return false;
    }
    cx.global_mut::<Fonts>().loaded[face as usize] = true;
    true
}
