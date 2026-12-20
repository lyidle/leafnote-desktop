use super::{
    color::{Hsb, Tuning},
    presets::{Library, Preset},
};
use crate::i18n::tr;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}
impl Mode {
    pub fn dark(self, system: bool) -> bool {
        self == Self::Dark || (self == Self::System && system)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    Edit,
    #[default]
    Live,
    Preview,
}
impl View {
    pub const ALL: [(Self, &'static str, &'static str); 3] = [
        (Self::Edit, "编辑", "pencil"),
        (Self::Live, "实时预览", "columns-2"),
        (Self::Preview, "预览", "eye"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Padding {
    /// Top, right, bottom, left in logical pixels.
    pub sides: [u8; 4],
    pub linked: bool,
}
impl Padding {
    pub fn all(n: u8) -> Self {
        Self {
            sides: [n; 4],
            linked: true,
        }
    }
    pub fn pair(y: u8, x: u8) -> Self {
        Self {
            sides: [y, x, y, x],
            linked: false,
        }
    }
    pub fn set(&mut self, at: usize, value: u8) {
        if self.linked {
            self.sides.fill(value);
        } else {
            self.sides[at] = value;
        }
    }
    pub fn toggle(&mut self) {
        self.linked = !self.linked;
        if self.linked {
            self.sides = [self.sides[0]; 4];
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Typography {
    pub size: u8,
    pub leading: u8,
    pub gap: u8,
    pub page: Padding,
    pub callout: Padding,
    pub inline: Padding,
}
impl Default for Typography {
    fn default() -> Self {
        Self {
            size: 18,
            leading: 10,
            gap: 9,
            page: Padding::all(28),
            callout: Padding::pair(12, 16),
            inline: Padding::pair(2, 5),
        }
    }
}
impl Typography {
    pub fn line_height(&self) -> f32 {
        f32::from(self.size) + f32::from(self.leading)
    }
    fn normalize(&mut self) {
        self.size = self.size.clamp(12, 42);
        self.leading = self.leading.min(36);
        self.gap = self.gap.min(48);
        for (inset, max) in [
            (&mut self.page, 96),
            (&mut self.callout, 64),
            (&mut self.inline, 24),
        ] {
            for n in &mut inset.sides {
                *n = (*n).min(max);
            }
            inset.set(0, inset.sides[0]);
        }
    }
}

pub use super::color::blend;

pub fn luminance(c: u32) -> f32 {
    let f = |n: u32| {
        let v = ((c >> n) & 255) as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0)
}

fn ratio(x: f32, y: f32) -> f32 {
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

pub fn on_color(c: u32) -> u32 {
    let l = luminance(c);
    if ratio(l, luminance(0x10131a)) >= 4.5 {
        0x10131a
    } else if ratio(l, 1.) >= 4.5 {
        0xffffff
    } else {
        0
    }
}

fn adjust(fg: u32, bg: u32, target: u32, minimum: f32) -> u32 {
    let b = luminance(bg);
    for n in (0..100).step_by(5) {
        let c = blend(fg, target, n);
        if ratio(luminance(c), b) >= minimum {
            return c;
        }
    }
    target
}

pub fn readable(fg: u32, bg: u32) -> u32 {
    adjust(fg, bg, on_color(bg), 4.5)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub accent: u32,
    pub bg: u32,
    pub paper: u32,
    pub text: u32,
    pub sub: u32,
    pub border: u32,
    pub(crate) tint: u32,
    pub(crate) highlight: u32,
    pub(crate) code: Code,
}

impl Ink {
    pub fn from(p: Preset, dark: bool) -> Self {
        Self::seed(p.seed, Tuning::default(), Some(p), dark)
    }

    /// Use the same seed, dark preset samples and tone curves as Waveleaf.
    /// The stored seed stays exact even for white, black or pastel colors.
    pub fn seed(color: u32, tune: Tuning, reference: Option<Preset>, dark: bool) -> Self {
        let sample = reference.filter(|p| p.seed == color);
        let origin = if dark {
            sample.map_or(color, |p| p.sample[1])
        } else {
            color
        };
        let color = Hsb::from_rgb(origin).themed(tune).rgb();
        let neutral = if dark { 0xffffff } else { 0 };
        let paper = if dark { 0x1d202a } else { 0xffffff };
        let accent = adjust(color, paper, neutral, 4.6);
        let mut tint = blend(paper, color, if dark { 20 } else { 10 });
        let mut bg = blend(
            if dark { 0x11141c } else { 0xf7f8fb },
            color,
            if dark { 3 } else { 1 },
        );
        if let Some(p) = sample
            && tune.tone == 0
            && !tune.flip
        {
            let [base, _, secondary] = p.sample;
            tint = blend(tint, secondary, if dark { 12 } else { 6 });
            bg = blend(bg, base, if dark { 26 } else { 1 });
        }
        let mut text = if dark { 0xe8eaf1 } else { 0x192236 };
        let mut sub = if dark { 0xa5adbf } else { 0x657188 };
        let mut border = if dark { 0x323744 } else { 0xe4e8ef };
        let amount = u32::from(tune.contrast.unsigned_abs().min(100));
        if tune.contrast >= 0 {
            text = blend(text, neutral, amount);
            sub = blend(sub, text, amount * 55 / 100);
            border = blend(border, text, amount / 3);
            bg = blend(bg, if dark { 0 } else { 0xdce2ec }, amount * 2 / 3);
            tint = blend(tint, accent, amount / 10);
        } else {
            text = blend(text, paper, amount / 5);
            sub = blend(sub, paper, amount / 10);
            border = blend(border, paper, amount / 2);
            bg = blend(bg, paper, amount / 2);
            tint = blend(tint, paper, amount / 4);
        }
        // A neutral seed can be identical to the paper. Keep selected items
        // distinguishable even when the shade has no chroma.
        if ratio(luminance(tint), luminance(paper)) < 1.08 {
            tint = blend(paper, accent, if dark { 19 } else { 10 });
        }
        let highlight = adjust(accent, tint, neutral, 4.5);
        let sub = adjust(sub, paper, neutral, 4.5);
        let mut code = Code::preset(0, dark);
        code.area.bg = blend(code.area.bg, accent, 4);
        code.area.fg = text;
        code.keyword = readable(highlight, code.area.bg);
        code.string = readable(code.string, code.area.bg);
        code.number = readable(code.number, code.area.bg);
        code.comment = readable(code.comment, code.area.bg);
        Self {
            accent,
            bg,
            paper,
            text,
            sub,
            border,
            tint,
            highlight,
            code,
        }
    }
    pub fn tint(self) -> u32 {
        self.tint
    }
    pub fn highlight(self) -> u32 {
        self.highlight
    }
    pub fn inverse(self) -> u32 {
        on_color(self.accent)
    }
    pub fn hover(self) -> u32 {
        blend(self.paper, self.accent, 8)
    }
    pub fn danger(self) -> u32 {
        readable(
            if self.paper == 0xffffff {
                0xc1424d
            } else {
                0xff858b
            },
            self.paper,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paint {
    pub fg: u32,
    pub bg: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Code {
    pub area: Paint,
    pub keyword: u32,
    pub string: u32,
    pub number: u32,
    pub comment: u32,
}
impl Code {
    pub const STYLES: [&str; 4] = ["随明暗", "墨蓝", "森林", "纸白"];
    pub fn preset(index: usize, dark: bool) -> Self {
        let [fg, bg, keyword, string, number, comment] = match index {
            1 => [0xe1e8fa, 0x1b263b, 0xc5a9ff, 0x8fdfc4, 0xffb38e, 0x94a3bf],
            2 => [0xd3e8db, 0x192e29, 0xf1c798, 0xacf1a3, 0x9ecaf8, 0x8bb5a8],
            3 => [0x433c34, 0xf7f4ec, 0x8c4288, 0x266846, 0xb65522, 0x716954],
            _ if dark => [0xdbddef, 0x121520, 0xc4a9ff, 0xa4d8a5, 0xffb088, 0x8d99b3],
            _ => [0x354063, 0xf1f4fb, 0x714cbb, 0x167657, 0xae4817, 0x637292],
        };
        Self {
            area: Paint { fg, bg },
            keyword,
            string,
            number,
            comment,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Callout {
    pub key: String,
    pub label: String,
    pub colors: [Paint; 2],
}
impl Callout {
    pub fn new(key: &str, label: &str, light: u32, dark: u32) -> Self {
        Self {
            key: key.to_ascii_lowercase(),
            label: label.into(),
            colors: [
                Paint {
                    fg: light,
                    bg: blend(0xffffff, light, 8),
                },
                Paint {
                    fg: dark,
                    bg: blend(0x171a24, dark, 11),
                },
            ],
        }
    }
    pub fn valid_key(key: &str) -> bool {
        (1..=28).contains(&key.len())
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    }
    /// Only the original built-in key and title pairs are translation keys.
    /// Keep the serialized label and any custom names independent of the locale.
    pub fn display_label(&self) -> &str {
        for &(key, label, ..) in &BUILTIN_CALLOUTS {
            if self.key.eq_ignore_ascii_case(key) && self.label == label {
                return tr(label);
            }
        }
        &self.label
    }
}
const BUILTIN_CALLOUTS: [(&str, &str, u32, u32); 8] = [
    ("note", "笔记", 0x3e63c2, 0x87b2ff),
    ("tip", "提示", 0x138366, 0x60d7ae),
    ("important", "重要", 0x8851ca, 0xc2a0ff),
    ("warning", "警告", 0xa06112, 0xf8c575),
    ("caution", "注意", 0xc44150, 0xff9ba6),
    ("info", "信息", 0x167896, 0x7bcee3),
    ("success", "成功", 0x288146, 0x92d9a7),
    ("question", "问题", 0xcd6321, 0xffb285),
];
fn callouts() -> Vec<Callout> {
    BUILTIN_CALLOUTS
        .into_iter()
        .map(|(k, t, a, b)| Callout::new(k, t, a, b))
        .collect()
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Syntax {
    pub code: Option<Code>,
    pub inline: Option<Paint>,
}

impl Syntax {
    pub fn code(&self, i: Ink) -> Code {
        self.code.unwrap_or(i.code)
    }

    pub fn inline(&self, i: Ink) -> Paint {
        self.inline.unwrap_or_else(|| Paint {
            fg: i.highlight(),
            bg: i.tint(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub mode: Mode,
    pub view: View,
    pub typography: Typography,
    pub colors: Library,
    pub syntax: [Syntax; 2],
    pub callouts: Vec<Callout>,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            mode: Mode::System,
            view: View::Live,
            typography: Typography::default(),
            colors: Library::default(),
            syntax: Default::default(),
            callouts: callouts(),
        }
    }
}
impl Profile {
    pub fn sticky() -> Self {
        let mut p = Self::default();
        p.typography.page = Padding::all(16);
        p.typography.size = 17;
        p
    }
    pub fn add_callout(&mut self, key: &str, label: &str) -> Result<()> {
        let (key, label) = (key.trim(), label.trim());
        ensure!(
            Callout::valid_key(key),
            "{}",
            tr("类型请使用 1–28 个英文字母、数字、下划线或短横线")
        );
        ensure!(
            !self
                .callouts
                .iter()
                .any(|c| c.key.eq_ignore_ascii_case(key)),
            "{}",
            tr("此类型已经存在")
        );
        ensure!(
            (1..=24).contains(&label.chars().count()),
            "{}",
            tr("请输入 1–24 字的显示名称")
        );
        ensure!(self.callouts.len() < 100, "{}", tr("最多支持 100 种提示块"));
        self.callouts
            .push(Callout::new(key, label, 0x5264dc, 0xb4c5ff));
        Ok(())
    }
    pub fn normalize(&mut self) {
        self.typography.normalize();
        let mut seen = HashSet::new();
        self.callouts
            .retain(|c| Callout::valid_key(&c.key) && seen.insert(c.key.to_ascii_lowercase()));
        self.callouts.truncate(100);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::presets::PRESETS;

    #[test]
    fn generated_surfaces_remain_legible_for_extreme_seeds_and_tuning() {
        let check = |i: Ink| {
            let code = i.code;
            for (fg, bg) in [
                (i.text, i.paper),
                (i.text, i.bg),
                (i.text, i.tint()),
                (i.sub, i.paper),
                (i.accent, i.paper),
                (i.inverse(), i.accent),
                (i.highlight(), i.tint()),
                (i.highlight(), i.paper),
                (code.area.fg, code.area.bg),
                (code.keyword, code.area.bg),
                (code.string, code.area.bg),
                (code.number, code.area.bg),
                (code.comment, code.area.bg),
            ] {
                let contrast = ratio(luminance(fg), luminance(bg));
                assert!(contrast >= 4.5, "#{fg:06X} on #{bg:06X}: {contrast} {i:?}");
            }
            assert!(ratio(luminance(i.paper), luminance(i.tint())) >= 1.05);
        };
        for dark in [false, true] {
            for p in PRESETS {
                check(Ink::from(p, dark));
            }
            for color in [
                0, 0xffffff, 0x777777, 0xffff00, 0xd9fff4, 0x080c16, 0x0000ff, 0xff2244, 0x00ff00,
            ] {
                for tone in 0..=3 {
                    for contrast in [-100, -50, 0, 50, 100] {
                        for flip in [false, true] {
                            check(Ink::seed(
                                color,
                                Tuning {
                                    tone,
                                    flip,
                                    contrast,
                                    format: 0,
                                },
                                None,
                                dark,
                            ));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn presets_and_window_variants_are_independent() {
        let mut p = Profile::default();
        assert_eq!(PRESETS.len(), 17);
        assert_eq!(p.colors, Profile::sticky().colors);
        assert_eq!(p.mode, Profile::sticky().mode);
        for seed in PRESETS {
            p.colors.select(seed.name).unwrap();
            for dark in [false, true] {
                assert_eq!(p.colors.ink(dark), Ink::from(seed, dark));
            }
        }
        assert!(p.add_callout("NOTE", "重复").is_err());
        assert!(p.add_callout("????", "标记").is_err());
        assert!(p.add_callout("todo", "待办").is_ok());
    }
    #[test]
    fn linked_and_separate_insets() {
        let mut p = Padding::all(2);
        p.set(2, 9);
        assert_eq!(p.sides, [9; 4]);
        p.toggle();
        p.set(1, 4);
        assert_eq!(p.sides, [9, 4, 9, 9]);
        p.toggle();
        assert_eq!(p.sides, [9; 4]);
    }
}
