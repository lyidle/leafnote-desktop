//! An application preference, independent of theme and language.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Typeface {
    #[default]
    WenKai,
    MochiMono,
}

impl Typeface {
    pub const ALL: [Self; 2] = [Self::WenKai, Self::MochiMono];

    pub const fn family(self) -> &'static str {
        match self {
            Self::WenKai => "LXGW WenKai",
            Self::MochiMono => "Mochi Mono",
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::WenKai => "wen-kai",
            Self::MochiMono => "mochi-mono",
        }
    }
}
