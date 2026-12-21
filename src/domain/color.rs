//! Opaque theme seeds. Tone and hue adjustments always start from the unmodified seed.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tuning {
    pub tone: u8,
    pub flip: bool,
    pub contrast: i16,
    pub format: u8,
    /// Text, accent, muted text, selection, backdrop, paper, in light and dark mode.
    pub overrides: [[Option<u32>; 6]; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsb {
    pub hue: f32,
    pub saturation: f32,
    pub brightness: f32,
}

impl Hsb {
    pub fn pure(hue: f32) -> Self {
        Self {
            hue,
            saturation: 1.,
            brightness: 1.,
        }
    }

    pub fn from_rgb(rgb: u32) -> Self {
        let [r, g, b] = [16, 8, 0].map(|shift| ((rgb >> shift) & 255) as f32 / 255.);
        let high = r.max(g).max(b);
        let delta = high - r.min(g).min(b);
        let sector = if delta == 0. {
            0.
        } else if high == r {
            ((g - b) / delta).rem_euclid(6.)
        } else if high == g {
            (b - r) / delta + 2.
        } else {
            (r - g) / delta + 4.
        };
        Self {
            hue: sector * 60.,
            saturation: if high == 0. { 0. } else { delta / high },
            brightness: high,
        }
    }

    pub fn rgb(self) -> u32 {
        let channel = |offset: f32| {
            let k = (offset + self.hue / 60.).rem_euclid(6.);
            let intensity = self.brightness * (1. - self.saturation * k.min(4. - k).clamp(0., 1.));
            (intensity * 255.).round() as u32
        };
        (channel(5.) << 16) | (channel(3.) << 8) | channel(1.)
    }

    pub fn themed(mut self, tune: Tuning) -> Self {
        if tune.flip {
            self.hue = (self.hue + 180.) % 360.;
        }
        match tune.tone {
            1 => {
                self.saturation *= 0.50;
                self.brightness = 0.25 + self.brightness * 0.74;
            }
            2 => {
                self.saturation = (self.saturation * 1.26 + 0.08).min(1.);
                self.brightness = self.brightness.max(0.73);
            }
            3 => {
                self.saturation = 0.;
                self.brightness = 0.20 + self.brightness * 0.55;
            }
            _ => {}
        }
        self
    }
}

pub fn blend(a: u32, b: u32, weight: u32) -> u32 {
    [0, 8, 16]
        .into_iter()
        .map(|n| ((((a >> n) & 255) * (100 - weight) + ((b >> n) & 255) * weight) / 100) << n)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjustments_never_compound_or_modify_the_seed() {
        let seed = Hsb::pure(0.);
        assert_eq!(
            seed.themed(Tuning {
                flip: true,
                ..Default::default()
            })
            .rgb(),
            0x00ffff
        );
        assert_eq!(
            seed.themed(Tuning {
                tone: 3,
                ..Default::default()
            })
            .saturation,
            0.
        );
        assert_eq!(
            seed.themed(Tuning {
                tone: 1,
                ..Default::default()
            })
            .saturation,
            0.5
        );
        assert_eq!(
            seed.themed(Tuning {
                tone: 2,
                ..Default::default()
            })
            .saturation,
            1.
        );
        assert_eq!(seed.rgb(), 0xff0000);
    }
}
