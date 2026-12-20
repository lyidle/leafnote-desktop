use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LibraryView {
    #[default]
    Details,
    Tiles,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DragModifier {
    #[cfg_attr(not(target_os = "macos"), default)]
    Control,
    #[cfg_attr(target_os = "macos", default)]
    Alt,
    Shift,
    #[cfg(target_os = "macos")]
    Command,
}

impl DragModifier {
    pub const ALL: &'static [Self] = &[
        Self::Control,
        Self::Alt,
        Self::Shift,
        #[cfg(target_os = "macos")]
        Self::Command,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Control if cfg!(target_os = "macos") => "Control",
            Self::Control => "Ctrl",
            Self::Alt if cfg!(target_os = "macos") => "Option",
            Self::Alt => "Alt",
            Self::Shift => "Shift",
            #[cfg(target_os = "macos")]
            Self::Command => "Command",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserOptions {
    pub view: LibraryView,
    pub copy_by_default: bool,
    pub modifier: DragModifier,
    pub manual_drag: bool,
}

impl Default for BrowserOptions {
    fn default() -> Self {
        Self {
            view: LibraryView::default(),
            copy_by_default: false,
            modifier: DragModifier::default(),
            manual_drag: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::settings::Settings;

    #[test]
    fn browser_defaults_and_modifier_labels_follow_the_platform() {
        let browser = Settings::default().browser;
        assert_eq!(browser.view, LibraryView::Details);
        assert!(!browser.copy_by_default && browser.manual_drag);
        let labels: Vec<_> = DragModifier::ALL.iter().map(|key| key.label()).collect();
        if cfg!(target_os = "macos") {
            assert_eq!(browser.modifier, DragModifier::Alt);
            assert_eq!(labels, ["Control", "Option", "Shift", "Command"]);
        } else {
            assert_eq!(browser.modifier, DragModifier::Control);
            assert_eq!(labels, ["Ctrl", "Alt", "Shift"]);
        }
    }

    #[test]
    fn browser_options_round_trip_and_follow_library_switches() {
        for &modifier in DragModifier::ALL {
            let browser = BrowserOptions {
                view: LibraryView::Tiles,
                copy_by_default: true,
                modifier,
                manual_drag: false,
            };
            let cfg = Settings {
                browser,
                ..Settings::default()
            };
            let mut saved: Settings =
                serde_json::from_value(serde_json::to_value(cfg).unwrap()).unwrap();
            saved.normalize();
            saved.switch_library(Some("other".into()));
            assert_eq!(saved.browser, browser);
        }
    }
}
