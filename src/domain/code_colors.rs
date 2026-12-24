//! Named code palettes follow the same select/edit/reset model as window
//! colors. Store only overrides and user palettes, not a second copy of
//! the selected colors. A repaint simply reads the resolved pair.
use super::appearance::{Code, CodeTheme, Paint, Syntax};
use crate::i18n::tr;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    active: String,
    saved: Vec<CodeTheme>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Catalog")]
pub struct CodeLibrary {
    #[serde(flatten)]
    catalog: Catalog,
    #[serde(skip)]
    styles: [Syntax; 2],
}

impl CodeTheme {
    pub fn original(name: &str) -> Option<Self> {
        let index = Code::STYLES.iter().position(|s| *s == name)?;
        Some(Self {
            name: name.into(),
            styles: Syntax::preset(index),
        })
    }
    pub fn caption(&self) -> &str {
        Code::STYLES
            .iter()
            .find(|s| **s == self.name)
            .map_or(self.name.as_str(), |s| tr(s))
    }
    fn validate(&self) -> Result<()> {
        ensure!(Self::valid_name(&self.name), tr("请输入 1–32 字的主题名称"));
        for variant in &self.styles {
            let valid = |p: Paint| p.bg <= 0xffffff && p.fg <= 0xffffff;
            ensure!(
                variant.inline.is_none_or(valid)
                    && variant.code.is_none_or(|c| valid(c.area)
                        && [c.keyword, c.comment, c.number, c.string]
                            .iter()
                            .all(|&v| v <= 0xffffff)),
                tr("配置内容无效")
            );
        }
        Ok(())
    }
}

impl Catalog {
    fn get(&self, name: &str) -> Option<CodeTheme> {
        self.saved
            .iter()
            .find(|t| t.name == name)
            .cloned()
            .or_else(|| CodeTheme::original(name))
    }
}

impl TryFrom<Catalog> for CodeLibrary {
    type Error = anyhow::Error;
    fn try_from(mut catalog: Catalog) -> Result<Self> {
        let mut names = HashSet::new();
        let mut custom = 0;
        for theme in &catalog.saved {
            theme.validate()?;
            ensure!(
                names.insert(theme.name.to_lowercase()),
                tr("主题名称已存在")
            );
            if !Code::STYLES.contains(&theme.name.as_str()) {
                custom += 1;
            }
        }
        ensure!(custom <= 100, tr("最多支持 100 个代码主题"));
        // Restoring or importing a built-in palette drops its override.
        catalog
            .saved
            .retain(|t| CodeTheme::original(&t.name).as_ref() != Some(t));
        let styles = catalog
            .get(&catalog.active)
            .context(tr("找不到当前配色"))?
            .styles;
        Ok(Self { catalog, styles })
    }
}
impl Default for CodeLibrary {
    fn default() -> Self {
        Self {
            catalog: Catalog {
                active: Code::STYLES[0].into(),
                saved: Vec::new(),
            },
            styles: Syntax::preset(0),
        }
    }
}
impl CodeLibrary {
    pub fn get(&self, name: &str) -> Option<CodeTheme> {
        self.catalog.get(name)
    }
    pub fn styles(&self) -> &[Syntax; 2] {
        &self.styles
    }
    pub fn active(&self) -> CodeTheme {
        CodeTheme {
            name: self.catalog.active.clone(),
            styles: self.styles.clone(),
        }
    }
    pub fn items(&self) -> Vec<CodeTheme> {
        Code::STYLES
            .iter()
            .map(|name| self.catalog.get(name).unwrap())
            .chain(
                self.catalog
                    .saved
                    .iter()
                    .filter(|t| !Code::STYLES.contains(&t.name.as_str()))
                    .cloned(),
            )
            .collect()
    }
    pub fn select(&mut self, name: &str) -> Result<()> {
        let theme = self.catalog.get(name).context(tr("配色已移除"))?;
        self.catalog.active = theme.name;
        self.styles = theme.styles;
        Ok(())
    }

    pub fn save(&mut self, previous: &str, theme: CodeTheme) -> Result<()> {
        theme.validate()?;
        ensure!(
            previous.is_empty() || self.catalog.get(previous).is_some(),
            tr("配色已移除")
        );
        ensure!(
            !Code::STYLES.contains(&previous) || previous == theme.name,
            tr("预设配色不能改名")
        );
        if previous != theme.name {
            ensure!(
                self.catalog.get(&theme.name).is_none()
                    && !Code::STYLES
                        .iter()
                        .any(|s| tr(s).eq_ignore_ascii_case(&theme.name)),
                tr("主题名称已存在")
            );
        }
        let mut next = self.catalog.clone();
        next.active = theme.name.clone();
        if let Some(item) = next.saved.iter_mut().find(|s| s.name == previous) {
            *item = theme;
        } else {
            next.saved.push(theme);
        }
        *self = next.try_into()?;
        Ok(())
    }

    pub fn import(&mut self, theme: CodeTheme) -> Result<()> {
        let mut next = self.catalog.clone();
        if let Some(existing) = next
            .saved
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case(&theme.name))
        {
            if next.active == existing.name {
                next.active = theme.name.clone();
            }
            *existing = theme;
        } else {
            next.saved.push(theme);
        }
        *self = next.try_into()?;
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> Result<()> {
        ensure!(!Code::STYLES.contains(&name), tr("预设配色只能重置"));
        ensure!(self.catalog.get(name).is_some(), tr("配色已移除"));
        if self.catalog.active == name {
            self.select(Code::STYLES[0])?;
        }
        self.catalog.saved.retain(|s| s.name != name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restoring_an_imported_preset_removes_only_its_override() {
        let mut library = CodeLibrary::default();
        let original = library.items()[1].clone();
        let mut edited = original.clone();
        edited.styles[1].inline = None;
        assert_ne!(edited, original);
        library.import(edited.clone()).unwrap();
        assert_eq!(library.active(), CodeLibrary::default().active());
        library.select(&original.name).unwrap();
        assert_eq!(library.active(), edited);
        library.import(original.clone()).unwrap();
        assert_eq!(library.active(), original);
        assert!(library.catalog.saved.is_empty());
    }

    #[test]
    fn identical_palettes_keep_their_names_across_rename_export_and_delete() {
        let mut library = CodeLibrary::default();
        let mut theme = library.active();
        theme.name = "Graphite".into();
        library.save("", theme.clone()).unwrap();
        let serialized = serde_json::to_string(&library).unwrap();
        let mut copy: CodeLibrary = serde_json::from_str(&serialized).unwrap();
        assert_eq!(copy.active(), theme);
        theme.name = "Graphite blue".into();
        copy.save("Graphite", theme.clone()).unwrap();
        assert_eq!(copy.active(), theme);
        assert_eq!(copy.items().len(), Code::STYLES.len() + 1);
        copy.remove(&theme.name).unwrap();
        assert_eq!(copy, CodeLibrary::default());
        assert!(copy.remove(Code::STYLES[1]).is_err());
        assert!(serde_json::from_str::<CodeLibrary>(r#"{"active":"unknown","saved":[]}"#).is_err());
        theme.styles[1].inline = Some(Paint {
            fg: 0x1000000,
            bg: 0,
        });
        assert!(copy.import(theme).is_err());
        assert_eq!(copy, CodeLibrary::default());
    }
}
