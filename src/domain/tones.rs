//! A preset has two complete palettes. In order: backdrop, paper, action,
//! selected surface. The default keeps white paper and a cool neutral canvas.
//! Editing the seed generates a fresh tonal palette, without altering the seed.
use super::color::{Hsb, Tuning, blend};

pub const DEFAULT: &str = "默认";
#[derive(Clone, Copy)]
pub struct Preset {
    pub group: usize,
    pub name: &'static str,
    pub seed: u32,
    pub sample: [u32; 3],
    surfaces: [[u32; 4]; 2],
}
const fn palette(group: usize, name: &'static str, light: [u32; 4], dark: [u32; 4]) -> Preset {
    Preset {
        group,
        name,
        seed: light[2],
        sample: [dark[1], light[2], light[3]],
        surfaces: [light, dark],
    }
}

#[rustfmt::skip]
pub const PRESETS:[Preset;17]=[
    palette(0,DEFAULT,              [0xf2f3f8,0xffffff,0x5264dc,0xebecfa],[0x191c26,0x1d202a,0xb4c5ff,0x4d4f67]),
    palette(0,"海洋蓝",             [0xcfe8ef,0xeaf7fb,0x00618b,0xbbe1ec],[0x081e2c,0x102f43,0x80d9f3,0x174961]),
    palette(0,"日落橙",             [0xf8e0ce,0xfff2e4,0xa63d1d,0xffd2b2],[0x271a1c,0x392528,0xffb483,0x58342a]),
    palette(0,"森林绿",             [0xd6e8da,0xedf6ec,0x226441,0xc4e0c9],[0x0e1c18,0x192f26,0x93d7ab,0x254737]),
    palette(0,"科技紫",             [0xe5def6,0xf4f0ff,0x6837b7,0xded0fb],[0x17132b,0x27213f,0xcab1ff,0x3e3262]),
    palette(0,"黑曼巴",             [0xe0dcd5,0xf2eee6,0x6b4221,0xe9cf9e],[0x101011,0x212022,0xf4ca6d,0x463822]),
    palette(0,"小黑紫",             [0xdedbe7,0xf1edf7,0x593e78,0xdacbe7],[0x121117,0x201f2a,0xc3acd9,0x3b304d]),
    palette(1,"莫奈·睡莲",          [0xd2e5e4,0xe9f4ed,0x1e6168,0xded7ee],[0x14232d,0x23383e,0xabe2dc,0x473b56]),
    palette(1,"莫奈·日出·印象",     [0xdbe5e8,0xf9f2e8,0xad4128,0xf4d2b8],[0x152434,0x223849,0xffb493,0x54383a]),
    palette(1,"莫奈·日本桥",        [0xdce4c9,0xf1f4e3,0x48602b,0xccddae],[0x17231b,0x25382c,0xbcd999,0x3e4b31]),
    palette(1,"莫奈·干草堆",        [0xefe0be,0xfaf1dc,0x8a4e16,0xecd29c],[0x281e23,0x392b2a,0xf2cd88,0x554032]),
    palette(1,"莫奈·鲁昂大教堂",    [0xeadbdb,0xf9efeb,0x8b405a,0xe8ced5],[0x251d29,0x352837,0xf5bbce,0x503647]),
    palette(1,"莫奈·议会大厦·雾",   [0xdedbec,0xf2eff9,0x624991,0xe2cede],[0x211f35,0x312f49,0xdec5fc,0x4f3b55]),
    palette(2,"Catppuccin Latte",  [0xdce0e8,0xeff1f5,0x1e66f5,0xccd8f4],[0x242634,0x303446,0x8caaee,0x414968]),
    palette(2,"Catppuccin Frappé", [0xd7e3e8,0xeaf2f4,0x287470,0xbddee2],[0x232634,0x303446,0x81c8be,0x374d58]),
    palette(2,"Catppuccin Macchiato",[0xe2dceb,0xf4eef8,0x834ca6,0xe1cdeb],[0x181926,0x24273a,0xc6a0f6,0x403657]),
    palette(2,"Catppuccin Mocha",  [0xe9dbde,0xf6ecf1,0x914468,0xeccbdc],[0x11111b,0x1e1e2e,0xf5c2e7,0x473148]),
];

#[derive(Debug, Clone, Copy)]
pub struct Surface {
    pub bg: u32,
    pub paper: u32,
    pub accent: u32,
    pub tint: u32,
    pub text: u32,
    pub sub: u32,
    pub border: u32,
}
pub fn luminance(c: u32) -> f32 {
    let f = |shift: u32| {
        let v = ((c >> shift) & 255) as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0)
}
pub fn contrast(a: u32, b: u32) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
pub fn on_color(c: u32) -> u32 {
    if contrast(c, 0x10131a) >= 4.5 {
        0x10131a
    } else if contrast(c, 0xffffff) >= 4.5 {
        0xffffff
    } else {
        0
    }
}
fn readable(c: u32, limit: u32, neutral: u32, threshold: f32) -> u32 {
    let target = luminance(limit);
    for n in (0..100).step_by(3) {
        let color = blend(c, neutral, n);
        let value = luminance(color);
        if (value.max(target) + 0.05) / (value.min(target) + 0.05) >= threshold {
            return color;
        }
    }
    neutral
}
impl Surface {
    pub fn new(seed: u32, tune: Tuning, preset: Option<Preset>, dark: bool) -> Self {
        let mode = usize::from(dark);
        let native = preset.filter(|p| p.seed == seed).map(|p| p.surfaces[mode]);
        let base = native.map_or(seed, |p| p[2]);
        let hue = Hsb::from_rgb(base).themed(tune).rgb();
        let neutral = if dark { 0xffffff } else { 0x000000 };
        let [mut bg, mut paper, action, mut tint] = native
            .filter(|_| tune.tone == 0 && !tune.flip)
            .unwrap_or_else(|| {
                let bg = blend(
                    if dark { 0x11131b } else { 0xeef0f4 },
                    hue,
                    if dark { 8 } else { 10 },
                );
                let card = blend(
                    if dark { 0x1d212c } else { 0xfafafd },
                    hue,
                    if dark { 11 } else { 5 },
                );
                let action = readable(hue, card, neutral, 4.6);
                [
                    bg,
                    card,
                    action,
                    blend(card, action, if dark { 20 } else { 14 }),
                ]
            });
        let classic = preset.is_some_and(|p| p.name == DEFAULT && seed == p.seed)
            && tune.tone == 0
            && !tune.flip;
        let mut text = blend(if dark { 0xf5f6fd } else { 0x101521 }, action, 14);
        let mut sub = blend(text, paper, if dark { 32 } else { 35 });
        let mut border = blend(bg, text, if dark { 20 } else { 12 });
        if classic {
            (text, sub, border) = if dark {
                (0xe8eaf1, 0xa5adbf, 0x323744)
            } else {
                (0x192236, 0x657188, 0xe4e8ef)
            };
        }
        let amount = u32::from(tune.contrast.unsigned_abs().min(100));
        if tune.contrast >= 0 {
            text = blend(text, neutral, amount * 3 / 4);
            sub = blend(sub, text, amount / 2);
            border = blend(border, text, amount / 3);
            bg = blend(
                bg,
                if dark { 0 } else { action },
                if dark { amount / 2 } else { amount / 12 },
            );
            paper = blend(paper, if dark { 0x111111 } else { 0xffffff }, amount / 4);
            tint = blend(tint, action, amount / 16);
        } else {
            text = blend(text, paper, amount / 5);
            sub = blend(sub, paper, amount / 12);
            border = blend(border, paper, amount / 2);
            bg = blend(bg, paper, amount / 2);
            tint = blend(tint, paper, amount / 4);
        }
        if contrast(tint, paper) < 1.08 {
            tint = blend(paper, action, if dark { 20 } else { 14 });
        }
        let limit = [bg, paper, tint]
            .into_iter()
            .min_by(|a, b| contrast(*a, neutral).total_cmp(&contrast(*b, neutral)))
            .unwrap();
        let [fg, primary, secondary, selected, background, card] = tune.overrides[mode];
        Self {
            text: fg.unwrap_or_else(|| readable(text, limit, neutral, 5.5)),
            accent: primary.unwrap_or_else(|| readable(action, limit, neutral, 4.56)),
            sub: secondary.unwrap_or_else(|| readable(sub, limit, neutral, 4.5)),
            bg: background.unwrap_or(bg),
            paper: card.unwrap_or(paper),
            border,
            tint: selected.unwrap_or(tint),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_preset_separates_the_paper_from_the_page() {
        let p = PRESETS[0];
        let light = Surface::new(p.seed, Tuning::default(), Some(p), false);
        assert_eq!(p.seed, 0x5264dc);
        assert_eq!(
            (light.bg, light.paper, light.tint, light.text, light.border),
            (0xf2f3f8, 0xffffff, 0xebecfa, 0x192236, 0xe4e8ef)
        );
        let dark = Surface::new(p.seed, Tuning::default(), Some(p), true);
        assert_eq!(
            (dark.bg, dark.paper, dark.accent),
            (0x191c26, 0x1d202a, 0xb4c5ff)
        );
    }
    #[test]
    fn palettes_separate_the_paper_and_keep_text_readable() {
        for p in PRESETS {
            for dark in [true, false] {
                for contrast_level in [-100, 0, 100] {
                    let t = Tuning {
                        contrast: contrast_level,
                        ..Default::default()
                    };
                    let theme = Surface::new(p.seed, t, Some(p), dark);
                    if p.name != DEFAULT {
                        assert_ne!(theme.paper, 0xffffff);
                    }
                    assert_ne!(theme.bg, theme.paper);
                    assert!(contrast(theme.accent, on_color(theme.accent)) >= 4.5);
                    for fg in [theme.text, theme.sub, theme.accent] {
                        for bg in [theme.bg, theme.paper, theme.tint] {
                            assert!(contrast(fg, bg) >= 4.5, "{}: {fg:x} / {bg:x}", p.name);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn overrides_are_mode_specific() {
        let p = PRESETS[1];
        let mut t = Tuning::default();
        t.overrides[1][5] = Some(0x172732);
        assert_eq!(Surface::new(p.seed, t, Some(p), true).paper, 0x172732);
        assert_eq!(
            Surface::new(p.seed, t, Some(p), false).paper,
            p.surfaces[0][1]
        );
    }
}
