//! Color field formatting shared by the theme editor and syntax swatches.
pub(super) use crate::domain::color::Hsb;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Format {
    #[default]
    Hex,
    Hsb,
    Rgb,
}

impl Format {
    pub const ALL: [Self; 3] = [Self::Hex, Self::Hsb, Self::Rgb];

    pub fn name(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Rgb => "RGB",
            Self::Hsb => "HSB",
        }
    }

    pub fn channels(self) -> &'static [&'static str] {
        match self {
            Self::Hex => &[""],
            Self::Rgb => &["R", "G", "B"],
            Self::Hsb => &["H", "S", "B"],
        }
    }
}

impl Hsb {
    pub(super) fn fields(self, format: Format) -> [String; 3] {
        match format {
            Format::Hex => [format!("#{:06X}", self.rgb()), String::new(), String::new()],
            Format::Rgb => {
                let rgb = self.rgb();
                [16, 8, 0].map(|shift| ((rgb >> shift) & 255).to_string())
            }
            Format::Hsb => [self.hue, self.saturation * 100., self.brightness * 100.]
                .map(|value| format!("{value:.1}").trim_end_matches(".0").to_owned()),
        }
    }

    pub(super) fn formatted(self, format: Format) -> String {
        let [a, b, c] = self.fields(format);
        match format {
            Format::Hex => a,
            Format::Hsb => format!("hsb({a}, {b}%, {c}%)"),
            Format::Rgb => format!("rgb({a}, {b}, {c})"),
        }
    }

    // Edit only the requested channel. Re-parsing rounded HSB labels would
    // change the two untouched channels whenever the user edits the third.
    pub(super) fn edit(mut self, format: Format, index: usize, text: &str) -> Option<Self> {
        let text = text.trim();
        let rgb = match format {
            Format::Hex => {
                let digits = text.strip_prefix('#').unwrap_or(text);
                if digits.len() != 6 || !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
                    return None;
                }
                u32::from_str_radix(digits, 16).ok()?
            }
            Format::Hsb => {
                let suffix = if index == 0 { '°' } else { '%' };
                let text = text.strip_suffix(suffix).unwrap_or(text);
                if !text.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
                    return None;
                }
                let value = text.parse::<f32>().ok()?;
                match index {
                    0 if (0.0..=360.).contains(&value) => self.hue = value,
                    1 if (0.0..=100.).contains(&value) => self.saturation = value / 100.,
                    2 if (0.0..=100.).contains(&value) => self.brightness = value / 100.,
                    _ => return None,
                }
                return Some(self);
            }
            Format::Rgb => {
                if !text.bytes().all(|c| c.is_ascii_digit()) || text.len() > 3 {
                    return None;
                }
                let value = text.parse::<u32>().ok()?;
                if value > 255 {
                    return None;
                }
                let shift = [16, 8, 0][index];
                (self.rgb() & !(255 << shift)) | (value << shift)
            }
        };
        let mut next = Self::from_rgb(rgb);
        // Gray and black don't encode the hue. Keep the thumb where the user
        // put it until more saturation or brightness makes that hue visible.
        if next.saturation == 0. {
            next.hue = self.hue;
        }
        if next.brightness == 0. {
            next.saturation = self.saturation;
        }
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spectrum_stops_and_opaque_rgb_are_exact() {
        for (i, expected) in [
            0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(Hsb::pure(i as f32 * 60.).rgb(), expected);
        }
        for color in [
            0, 1, 0x1677ff, 0x5264dc, 0xffffff, 0xf2f4fa, 0x808080, 0xff00fe,
        ] {
            let seed = Hsb::from_rgb(color);
            assert_eq!(seed.rgb(), color);
            assert_eq!(
                seed.edit(Format::Hex, 0, &seed.fields(Format::Hex)[0])
                    .unwrap()
                    .rgb(),
                color
            );
        }
    }

    #[test]
    fn edits_keep_hue_and_do_not_accept_alpha_or_out_of_range_channels() {
        let blue = Hsb::pure(240.);
        let black = blue.edit(Format::Hex, 0, "000000").unwrap();
        assert_eq!(black.edit(Format::Hsb, 2, "100").unwrap().rgb(), 0x0000ff);
        assert_eq!(
            blue.edit(Format::Hex, 0, "#aBcDef").unwrap().rgb(),
            0xabcdef
        );
        assert_eq!(blue.edit(Format::Rgb, 0, "255").unwrap().rgb(), 0xff00ff);
        for s in [
            "",
            "fff",
            "#abcdef00",
            "12345678",
            "0xABCDEF",
            "#+12345",
            "FFFFFF00",
        ] {
            assert!(blue.edit(Format::Hex, 0, s).is_none());
        }
        for (format, index, text) in [
            (Format::Rgb, 2, "256"),
            (Format::Hsb, 0, "361"),
            (Format::Hsb, 1, "101"),
            (Format::Hsb, 2, "-1"),
            (Format::Hsb, 0, "NaN"),
        ] {
            assert!(blue.edit(format, index, text).is_none());
        }
    }
}
