//! A single language is shared by all windows and background errors.
//! Translations are static data. No catalog I/O or allocation during painting.
mod common;
mod message;
pub use message::Message;
use std::{
    fmt::{Display, Write},
    sync::atomic::{AtomicUsize, Ordering},
};

include!(concat!(env!("OUT_DIR"), "/languages.rs"));
include!(concat!(env!("OUT_DIR"), "/catalog.rs"));

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

impl Language {
    fn column(self) -> usize {
        if self == Self::System {
            common::preferred()
        } else {
            self as usize - 1
        }
    }

    pub fn label(self) -> &'static str {
        if self == Self::System {
            tr("跟随系统")
        } else {
            NAMES[self.column()]
        }
    }

    pub fn activate(self) {
        ACTIVE.store(self.column(), Ordering::Relaxed);
    }
}

pub fn active_name() -> &'static str {
    NAMES[ACTIVE.load(Ordering::Relaxed)]
}

#[cfg(windows)]
pub(crate) fn is_app_name(name: &str) -> bool {
    (0..NAMES.len()).any(|column| common::lookup(crate::ui::NAME, column) == name)
}

pub fn tag() -> &'static str {
    TAGS[ACTIVE.load(Ordering::Relaxed)]
}

/// Keep low-level decoder and OS diagnostics out of translated notices.
/// The full anyhow chain remains available to the original caller.
pub fn user_error(error: &anyhow::Error) -> String {
    if error.chain().nth(1).is_none()
        && let Some(io) = error.downcast_ref::<std::io::Error>()
    {
        return Message::from_io(io).to_string();
    }
    error.to_string()
}

/// Use only for UI literals or built-in labels, never names supplied by users.
pub fn tr(key: &'static str) -> &'static str {
    common::lookup(key, ACTIVE.load(Ordering::Relaxed))
}

pub fn tf(key: &'static str, args: &[&dyn Display]) -> String {
    interpolate(tr(key), args)
}

// Read the template exactly once. A literal "{0}" in a path or note title
// must survive even if a later placeholder would otherwise match it.
fn interpolate(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + args.len() * 8);
    let mut parts = template.split('{');
    out.push_str(parts.next().unwrap_or_default());
    for field in parts {
        if let Some((slot, tail)) = field.split_once('}')
            && let Ok(index) = slot.parse::<usize>()
            && let Some(value) = args.get(index)
        {
            let _ = write!(&mut out, "{value}");
            out.push_str(tail);
        } else {
            debug_assert!(false, "missing format argument for {template}");
            out.push('{');
            out.push_str(field);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_language_uses_ui_tag_and_regional_variants() {
        for (tag, lang) in [
            ("en-US", Language::English),
            ("EN_gb.UTF-8", Language::English),
            ("ja", Language::Japanese),
            ("ja-JP", Language::Japanese),
            ("zh-Hans-CN", Language::Chinese),
            ("zh_TW", Language::Chinese),
            ("", Language::Chinese),
            ("unsupported", Language::Chinese),
            ("english", Language::Chinese),
        ] {
            assert_eq!(common::resolve(tag), lang.column(), "{tag}");
        }
        assert_eq!(Language::System.column(), common::preferred());
        assert_eq!(Language::ALL.len(), TAGS.len() + 1);
    }

    #[test]
    fn labels_and_language_settings_round_trip() {
        use crate::domain::settings::Settings;
        assert_eq!(Settings::default().language, Language::System);
        for language in Language::ALL {
            let cfg = Settings {
                language,
                ..Default::default()
            };
            let mut loaded =
                serde_json::from_slice::<Settings>(&serde_json::to_vec(&cfg).unwrap()).unwrap();
            loaded.normalize();
            assert_eq!(loaded.language, language);
            assert!(!language.label().is_empty());
        }
        for row in MESSAGES {
            for (i, value) in row.iter().enumerate() {
                assert_eq!(common::lookup(row[0], i), *value);
            }
        }
        assert_eq!(common::lookup("编辑", Language::English.column()), "Edit");
        assert_eq!(
            common::lookup("预览", Language::Japanese.column()),
            "プレビュー"
        );
        assert_eq!(common::lookup("user-label", 1), "user-label");
    }

    #[test]
    fn localized_arguments_can_move_without_changing_user_text() {
        assert_eq!(
            interpolate("{1} / {0}", &[&"文書 {1}.md", &"notes {0}"]),
            "notes {0} / 文書 {1}.md"
        );
    }
}
