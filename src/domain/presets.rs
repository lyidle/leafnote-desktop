//! The persisted catalogue contains only seeds, never the generated UI colors.
use super::{
    appearance::Ink,
    color::{Hsb, Tuning, blend},
};
use crate::i18n::tr;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io::Read, path::Path};

pub const GROUPS: [&str; 4] = ["经典", "莫奈", "Catppuccin", "自定义"];
pub const DEFAULT: &str = "默认";
#[derive(Clone, Copy)]
pub struct Preset {
    pub group: usize,
    pub name: &'static str,
    pub seed: u32,
    pub sample: [u32; 3],
}
const fn preset(
    group: usize,
    name: &'static str,
    seed: u32,
    surface: u32,
    main: u32,
    secondary: u32,
) -> Preset {
    Preset {
        group,
        name,
        seed,
        sample: [surface, main, secondary],
    }
}
pub const PRESETS: [Preset; 17] = [
    preset(0, DEFAULT, 0x5264dc, 0x262735, 0xb4c5ff, 0xd2bdf5),
    preset(0, "海洋蓝", 0x1677ed, 0x29292f, 0x90caf9, 0xb1ebf2),
    preset(0, "日落橙", 0xe35c32, 0x29292f, 0xffab91, 0xffe082),
    preset(0, "森林绿", 0x278456, 0x29292f, 0xa5d6a7, 0xa5d6a7),
    preset(0, "科技紫", 0x9944b5, 0x29292f, 0xce93d8, 0xe1bee7),
    preset(0, "黑曼巴", 0x7547a8, 0x29292f, 0x8a60bd, 0x474747),
    preset(0, "小黑紫", 0x596175, 0x29292f, 0x9e9e9e, 0x546e7a),
    preset(1, "莫奈·睡莲", 0x317c7e, 0x183431, 0xa4cfd0, 0xf4b5d1),
    preset(1, "莫奈·日出·印象", 0xe26950, 0x203244, 0xffb49e, 0xeabc87),
    preset(1, "莫奈·日本桥", 0x628342, 0x2a3317, 0xb2d092, 0xe8c294),
    preset(1, "莫奈·干草堆", 0xb06d22, 0x402e14, 0xf1be79, 0xd6beda),
    preset(1, "莫奈·鲁昂大教堂", 0xb25178, 0x422932, 0xf0b6ca, 0xe7be9f),
    preset(
        1,
        "莫奈·议会大厦·雾",
        0x8761b8,
        0x352e47,
        0xd2bbee,
        0xf3b9a9,
    ),
    preset(
        2,
        "Catppuccin Latte",
        0x596ddd,
        0x29293a,
        0xbdc1ff,
        0xe2bebe,
    ),
    preset(
        2,
        "Catppuccin Frappé",
        0x7271c8,
        0x292b40,
        0xc1c1f9,
        0xfab2ce,
    ),
    preset(
        2,
        "Catppuccin Macchiato",
        0x646ccb,
        0x24283d,
        0xbcc1fb,
        0xe3bdbf,
    ),
    preset(
        2,
        "Catppuccin Mocha",
        0x8a52ce,
        0x242439,
        0xd9bbff,
        0xe2bfbf,
    ),
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Scheme {
    pub name: String,
    pub color: u32,
    #[serde(default)]
    pub tune: Tuning,
}
pub fn original(name: &str) -> Option<Preset> {
    PRESETS.iter().find(|p| p.name == name).copied()
}
impl Preset {
    pub fn scheme(self) -> Scheme {
        Scheme {
            name: self.name.into(),
            color: self.seed,
            tune: Default::default(),
        }
    }
}
impl Scheme {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.name.is_empty()
                && self.name == self.name.trim()
                && self.name.chars().count() <= 36
                && !self.name.chars().any(char::is_control),
            tr("请输入 1–36 个字符的配色名称")
        );
        ensure!(
            self.color <= 0xffffff
                && self.tune.tone <= 3
                && self.tune.format <= 2
                && (-100..=100).contains(&self.tune.contrast),
            tr("颜色或调色参数无效")
        );
        Ok(())
    }
    pub fn ink(&self, dark: bool) -> Ink {
        Ink::seed(self.color, self.tune, original(&self.name), dark)
    }
    pub fn sample(&self) -> [u32; 3] {
        if let Some(p) = original(&self.name)
            && p.seed == self.color
            && self.tune.tone == 0
            && !self.tune.flip
        {
            return p.sample;
        }
        let color = Hsb::from_rgb(self.color).themed(self.tune).rgb();
        [
            blend(0x1b202b, color, 14),
            color,
            blend(color, 0xffffff, 60),
        ]
    }
}

const MAX_SAVED: usize = 200;
const MAX_FILE: u64 = 512 * 1024;
const SCHEMA: &str = "leafnote.colors/1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    active: String,
    saved: Vec<Scheme>,
}

/// Resolve both appearances once on load, save or selection. Repainting a
/// document never scans the library, formats a name or computes contrast.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Catalog")]
pub struct Library {
    #[serde(flatten)]
    catalog: Catalog,
    #[serde(skip)]
    inks: [Ink; 2],
}

impl Default for Library {
    fn default() -> Self {
        Self {
            catalog: Catalog {
                active: DEFAULT.into(),
                saved: vec![],
            },
            inks: [false, true].map(|dark| Ink::from(PRESETS[0], dark)),
        }
    }
}

impl TryFrom<Catalog> for Library {
    type Error = anyhow::Error;

    fn try_from(catalog: Catalog) -> Result<Self> {
        ensure!(
            catalog.saved.len() <= MAX_SAVED,
            tr("最多可保存 200 项配色设置")
        );
        let mut names = HashSet::new();
        for scheme in &catalog.saved {
            scheme.validate()?;
            let key = scheme.name.to_lowercase();
            ensure!(
                !PRESETS
                    .iter()
                    .any(|p| p.name != scheme.name && p.name.to_lowercase() == key)
                    && names.insert(key),
                tr("配色名称重复")
            );
        }
        let active = catalog.get(&catalog.active).context(tr("找不到当前配色"))?;
        Ok(Self {
            catalog,
            inks: [false, true].map(|dark| active.ink(dark)),
        })
    }
}

impl Catalog {
    fn get(&self, name: &str) -> Option<Scheme> {
        self.saved
            .iter()
            .find(|s| s.name == name)
            .cloned()
            .or_else(|| original(name).map(Preset::scheme))
    }

    fn unique(&self, name: &str) -> String {
        let names: HashSet<_> = PRESETS
            .iter()
            .map(|p| p.name.to_lowercase())
            .chain(self.saved.iter().map(|s| s.name.to_lowercase()))
            .collect();
        if !names.contains(&name.to_lowercase()) {
            return name.to_owned();
        }
        let prefix = name.chars().take(30).collect::<String>();
        (2..)
            .map(|k| format!("{prefix} {k}"))
            .find(|n| !names.contains(&n.to_lowercase()))
            .unwrap()
    }
}

impl Library {
    pub fn ink(&self, dark: bool) -> Ink {
        self.inks[usize::from(dark)]
    }
    pub fn get(&self, name: &str) -> Option<Scheme> {
        self.catalog.get(name)
    }
    pub fn active_name(&self) -> &str {
        &self.catalog.active
    }
    pub fn active(&self) -> Scheme {
        self.get(self.active_name()).expect("validated scheme")
    }
    pub fn custom(&self) -> impl Iterator<Item = &Scheme> {
        self.catalog
            .saved
            .iter()
            .filter(|s| original(&s.name).is_none())
    }
    pub fn items(&self) -> Vec<Scheme> {
        PRESETS
            .iter()
            .map(|p| self.get(p.name).unwrap())
            .chain(self.custom().cloned())
            .collect()
    }
    pub fn select(&mut self, name: &str) -> Result<()> {
        let active = self.get(name).context(tr("配色已移除"))?;
        self.inks = [false, true].map(|dark| active.ink(dark));
        self.catalog.active = active.name;
        Ok(())
    }
    pub fn save(&mut self, previous: &str, value: Scheme) -> Result<()> {
        value.validate()?;
        ensure!(
            previous.is_empty() || self.get(previous).is_some(),
            tr("配色已移除")
        );
        ensure!(
            original(previous).is_none() || previous == value.name,
            tr("预设配色不能改名")
        );
        ensure!(
            previous == value.name || self.get(&value.name).is_none(),
            tr("名称已被使用，请更换名称")
        );
        let mut next = self.catalog.clone();
        next.active = value.name.clone();
        if original(&value.name).is_some_and(|p| p.scheme() == value) {
            next.saved.retain(|s| s.name != previous);
        } else if let Some(item) = next.saved.iter_mut().find(|s| s.name == previous) {
            *item = value;
        } else {
            next.saved.push(value);
        }
        *self = next.try_into()?;
        Ok(())
    }
    pub fn remove(&mut self, name: &str) -> Result<()> {
        ensure!(original(name).is_none(), tr("预设配色只能重置"));
        ensure!(self.get(name).is_some(), tr("配色已移除"));
        if self.active_name() == name {
            self.select(DEFAULT)?;
        }
        self.catalog.saved.retain(|s| s.name != name);
        Ok(())
    }
    pub fn unique(&self, name: &str) -> String {
        self.catalog.unique(name)
    }
    pub fn import(&mut self, src: &Path) -> Result<usize> {
        let input = fs::File::open(src)?;
        let meta = input.metadata()?;
        ensure!(meta.is_file(), tr("不支持的配色文件"));
        ensure!(meta.len() <= MAX_FILE, tr("配色文件不能超过 512 KB"));
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        input.take(MAX_FILE + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= MAX_FILE,
            tr("配色文件不能超过 512 KB")
        );
        let file: Exchange =
            serde_json::from_slice(&bytes).context(tr("请选择墨页配色 JSON 文件"))?;
        ensure!(
            matches!(file.schema.as_str(), SCHEMA | "waveleaf.colors/1")
                && (1..=MAX_SAVED + PRESETS.len()).contains(&file.schemes.len()),
            tr("不支持的配色文件")
        );
        let mut next = self.catalog.clone();
        let mut count = 0;
        for mut s in file.schemes {
            s.validate()?;
            if next.get(&s.name).as_ref() == Some(&s) {
                continue;
            }
            ensure!(
                next.saved.len() < MAX_SAVED,
                tr("最多可保存 200 项配色设置")
            );
            s.name = next.unique(&s.name);
            next.saved.push(s);
            count += 1;
        }
        *self = next.try_into()?;
        Ok(count)
    }
    pub fn export(&self, name: Option<&str>, dest: &Path) -> Result<()> {
        ensure!(
            dest.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json")),
            tr("请选择墨页配色 JSON 文件")
        );
        let schemes = match name {
            None => self.items(),
            Some(n) => vec![self.get(n).context(tr("配色已不存在"))?],
        };
        let file = Exchange {
            schema: SCHEMA.into(),
            schemes,
        };
        crate::storage::file::atomic_write(dest, &serde_json::to_vec_pretty(&file)?)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Exchange {
    schema: String,
    schemes: Vec<Scheme>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_state_contains_only_the_selection_and_adjusted_seeds() -> Result<()> {
        let mut lib = Library::default();
        let mut edited = PRESETS[8].scheme();
        edited.tune.contrast = 63;
        edited.tune.flip = true;
        lib.save(PRESETS[8].name, edited.clone())?;
        let json = serde_json::to_value(&lib)?;
        assert_eq!(
            json,
            serde_json::json!({ "active": edited.name, "saved": [edited] })
        );
        assert_eq!(serde_json::from_value::<Library>(json)?, lib);
        for invalid in [
            serde_json::json!({"active":"missing", "saved":[]}),
            serde_json::json!({"active":DEFAULT, "saved":[{"name":"A","color":-1}]}),
            serde_json::json!({"active":DEFAULT, "saved":[{"name":"A","color":0,"tune":{"contrast":101}}]}),
            serde_json::json!({"active":DEFAULT, "saved":[{"name":"a","color":0},{"name":"A","color":1}]}),
            serde_json::json!({"active":DEFAULT, "saved":[{"name":"catppuccin latte","color":1}]}),
            serde_json::json!({"active":DEFAULT, "saved":[], "paper":0}),
        ] {
            assert!(serde_json::from_value::<Library>(invalid).is_err());
        }
        Ok(())
    }

    #[test]
    fn incoming_colors_are_bounded_validated_and_never_overwrite_existing_names() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("colors.json");
        let mut lib = Library::default();
        fs::write(
            &file,
            r#"{"schema":"waveleaf.colors/1","schemes":[{"name":"雾","color":3407801}]}"#,
        )?;
        assert_eq!(lib.import(&file)?, 1);
        assert_eq!(lib.get("雾").unwrap().color, 3407801);
        let before = lib.clone();
        for data in [
            r#"{"schema":"unknown","schemes":[{"name":"a","color":0}]}"#,
            r#"{"schema":"leafnote.colors/1","schemes":[]}"#,
            r#"{"schema":"leafnote.colors/1","schemes":[{"name":"ok","color":2},{"name":" ","color":4}]}"#,
            r#"{"schema":"leafnote.colors/1","schemes":[{"name":"a","color":2,"tune":{"format":3}}]}"#,
            r#"{"schema":"leafnote.colors/1","schemes":[{"name":"a","color":2,"tune":{"tone":4}}]}"#,
            r#"{"schema":"leafnote.colors/1","schemes":[{"name":"a","color":2,"tune":{"unknown":true}}]}"#,
        ] {
            fs::write(&file, data)?;
            assert!(lib.import(&file).is_err());
            assert_eq!(lib, before);
        }
        fs::write(&file, vec![b' '; MAX_FILE as usize + 1])?;
        assert!(lib.import(&file).is_err());
        let note = tmp.path().join("private.md");
        fs::write(&note, "unchanged")?;
        assert!(lib.export(None, &note).is_err());
        assert_eq!(fs::read_to_string(note)?, "unchanged");
        assert_eq!(lib, before);
        Ok(())
    }

    #[test]
    fn presets_can_be_edited_reset_and_never_deleted() -> Result<()> {
        let mut lib = Library::default();
        let mut totals = [0; 3];
        for p in PRESETS {
            totals[p.group] += 1;
            let mut value = p.scheme();
            value.tune.flip = true;
            lib.save(p.name, value.clone())?;
            assert_eq!(lib.active(), value);
            assert!(lib.remove(p.name).is_err());
            lib.save(p.name, p.scheme())?;
            assert_eq!(lib.active().sample(), p.sample);
        }
        assert_eq!(totals, [7, 6, 4]);
        assert!(lib.catalog.saved.is_empty());
        Ok(())
    }
    #[test]
    fn file_merge_validates_and_does_not_replace_existing_schemes() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dest = tmp.path().join("one.json");
        let mut lib = Library::default();
        let mut custom = lib.active();
        custom.name = "苔绿".into();
        custom.color = 0x397d56;
        lib.save("", custom.clone())?;
        lib.export(Some("苔绿"), &dest)?;
        assert_eq!(lib.import(&dest)?, 0);
        custom.color = 0x111111;
        lib.save("苔绿", custom.clone())?;
        assert_eq!(lib.import(&dest)?, 1);
        assert_eq!(lib.active(), custom);
        assert_eq!(lib.get("苔绿 2").unwrap().color, 0x397d56);
        let before = lib.clone();
        fs::write(
            &dest,
            r#"{"schema":"leafnote.colors/1","schemes":[{"name":"X","color":16777216,"tune":{}}]}"#,
        )?;
        assert!(lib.import(&dest).is_err());
        assert_eq!(lib, before);
        custom.name = "松绿".into();
        lib.save("苔绿", custom)?;
        lib.remove("松绿")?;
        assert_eq!(lib.active_name(), DEFAULT);
        lib.export(None, &dest)?;
        assert_eq!(Library::default().import(&dest)?, 1);
        Ok(())
    }
}
