//! Data validation and subscriptions shared with the native ArkUI host.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const BUNDLED: &str = include_str!("../../../plugins/catalog.tsv");
pub const LIMIT: usize = 128 * 1024;
const HEADER: &str = "id\tversion\tauthor\tname\tdescription\tkind\tcontent";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plugin {
    pub id: String,
    pub version: i32,
    pub author: String,
    pub name: String,
    pub description: String,
    pub(super) kind: String,
    pub(super) content: String,
    pub local: bool,
}

fn field(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.encode_utf16().count() <= max
        && !value
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

impl Plugin {
    pub(super) fn validate_action(&self) -> Result<()> {
        // Template text may format notes, but cannot embed local files, HTML or remote images.
        ensure!(self.kind == "template" && !self.content.contains(['!', '<']));
        Ok(())
    }
    pub(super) fn validate(&self) -> Result<()> {
        ensure!(
            self.id.len() <= 64
                && self.id.contains('.')
                && self.id.split('.').all(|s| !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
        );
        ensure!(
            self.version > 0
                && field(&self.author, 40)
                && field(&self.name, 48)
                && field(&self.description, 160)
        );
        ensure!(self.content.len() <= 8192 && field(&self.content, 8192));
        self.validate_action()
    }
    pub fn matches(&self, query: &str) -> bool {
        query.split_whitespace().all(|word| {
            [&self.name, &self.author, &self.description, &self.id]
                .iter()
                .any(|v| v.to_lowercase().contains(&word.to_lowercase()))
        })
    }
    fn same_source(&self, other: &Self) -> bool {
        self.id == other.id
            && self.author == other.author
            && self.kind == other.kind
            && self.local == other.local
    }
    pub fn updates(&self, old: &Self) -> bool {
        self.same_source(old) && self.version > old.version
    }
}

pub fn parse(text: &str, local: bool) -> Result<Vec<Plugin>> {
    ensure!(text.len() <= LIMIT);
    let mut rows = text.lines();
    ensure!(rows.next() == Some(HEADER));
    let mut seen = HashSet::new();
    let mut out = vec![];
    for row in rows {
        let mut fields = row.split('\t');
        let [id, version, author, name, description, kind, content] =
            std::array::from_fn(|_| fields.next().unwrap_or_default());
        ensure!(fields.next().is_none() && seen.insert(id) && seen.len() <= 64);
        ensure!(version.bytes().all(|c| c.is_ascii_digit()) && !version.starts_with('0'));
        let plugin = Plugin {
            id: id.into(),
            version: version.parse()?,
            author: author.into(),
            name: name.into(),
            description: description.into(),
            kind: kind.into(),
            content: content.into(),
            local,
        };
        plugin.validate()?;
        out.push(plugin);
    }
    ensure!(!out.is_empty());
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    pub plugin: Plugin,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(try_from = "Vec<Installed>")]
pub struct Registry(Vec<Installed>);

impl TryFrom<Vec<Installed>> for Registry {
    type Error = anyhow::Error;
    fn try_from(items: Vec<Installed>) -> Result<Self> {
        let mut seen = HashSet::new();
        ensure!(items.len() <= 64);
        for it in &items {
            it.plugin.validate()?;
            ensure!(seen.insert(&it.plugin.id));
        }
        Ok(Self(items))
    }
}

#[derive(Clone)]
pub enum Change {
    Subscribe(Plugin),
    Toggle(String),
    Remove(String),
}
impl Registry {
    pub fn entries(&self) -> &[Installed] {
        &self.0
    }
    pub fn get(&self, id: &str) -> Option<&Installed> {
        self.0.iter().find(|item| item.plugin.id == id)
    }
    pub fn conflicts(&self, candidate: &Plugin) -> bool {
        self.get(&candidate.id)
            .is_some_and(|item| !candidate.same_source(&item.plugin))
    }
    pub fn active(&self, id: &str) -> Option<&Plugin> {
        self.get(id)
            .filter(|item| item.enabled)
            .map(|item| &item.plugin)
    }
    pub fn change(&mut self, change: Change) -> Result<()> {
        match change {
            Change::Subscribe(plugin) => {
                plugin.validate()?;
                if let Some(old) = self.0.iter_mut().find(|it| it.plugin.id == plugin.id) {
                    ensure!(plugin.updates(&old.plugin));
                    old.plugin = plugin;
                } else {
                    ensure!(self.0.len() < 64);
                    self.0.push(Installed {
                        plugin,
                        enabled: false,
                    });
                }
            }
            Change::Toggle(id) => {
                let it = self
                    .0
                    .iter_mut()
                    .find(|item| item.plugin.id == id)
                    .ok_or_else(|| anyhow::anyhow!("id"))?;
                it.enabled = !it.enabled;
            }
            Change::Remove(id) => self.0.retain(|item| item.plugin.id != id),
        }
        Ok(())
    }
}
