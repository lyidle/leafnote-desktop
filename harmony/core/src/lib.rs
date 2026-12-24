//! Synchronous requests from a single ArkUI instance. Keep state off the C heap.
mod ffi;
mod markdown;
mod product;
#[path = "../../../src/domain/plugins/registry.rs"]
pub mod registry;

use anyhow::{Result, anyhow, bail};
use product::Product;
use registry::{Change, Plugin, Registry};

// 64 maximum-size templates, including JSON escaping, fit below the 4 MiB bridge limit.
const SNAPSHOT_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Default)]
pub struct Portal {
    feed: Vec<Plugin>,
    installed: Registry,
    product: Product,
}

fn flag(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

fn cell(value: &str) -> String {
    value
        .replace('%', "%25")
        .replace('\t', "%09")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

impl Portal {
    fn list(&self, installed: bool, query: &str) -> String {
        let available: Vec<_> = if installed {
            self.installed
                .entries()
                .iter()
                .map(|it| &it.plugin)
                .collect()
        } else {
            self.feed.iter().collect()
        };
        available
            .into_iter()
            .filter(|p| p.matches(query))
            .map(|p| {
                let conflict = self.installed.conflicts(p);
                let old = self.installed.get(&p.id).filter(|_| !conflict);
                let update = old.is_some_and(|v| self.feed.iter().any(|p| p.updates(&v.plugin)));
                [
                    &p.id,
                    p.version.to_string().as_str(),
                    &p.author,
                    &p.name,
                    &p.description,
                    &p.kind,
                    &p.content,
                    flag(p.local),
                    flag(old.is_some()),
                    flag(old.is_some_and(|it| it.enabled)),
                    flag(update),
                    flag(conflict),
                ]
                .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn change(&mut self, op: &str, id: &str) -> Result<()> {
        let action = match op {
            "subscribe" => Change::Subscribe(
                self.feed
                    .iter()
                    .find(|it| it.id == id)
                    .ok_or_else(|| anyhow!("Unknown plugin"))?
                    .clone(),
            ),
            "toggle" => Change::Toggle(id.into()),
            "remove" if self.installed.get(id).is_some() => Change::Remove(id.into()),
            _ => bail!("Unknown change"),
        };
        self.installed.change(action)
    }

    pub fn request(&mut self, op: &str, a: &str, b: &str, n: i64) -> Result<String> {
        Ok(match op {
            "load" => match registry::parse(a, n == 1) {
                Ok(feed) => {
                    self.feed = feed;
                    "1".into()
                }
                Err(_) => "0".into(),
            },
            "snapshotLimit" => SNAPSHOT_LIMIT.to_string(),
            "restore" if a.len() > SNAPSHOT_LIMIT => "0".into(),
            "restore" => match serde_json::from_str(a) {
                Ok(state) => {
                    self.installed = state;
                    "1".into()
                }
                Err(_) if a.is_empty() => {
                    self.installed = Registry::default();
                    "1".into()
                }
                Err(_) => "0".into(),
            },
            "snapshot" => {
                let snapshot = serde_json::to_string(&self.installed)?;
                anyhow::ensure!(snapshot.len() <= SNAPSHOT_LIMIT);
                snapshot
            }
            "list" => self.list(n == 1, a),
            "subscribe" | "toggle" | "remove" => flag(self.change(op, a).is_ok()).into(),
            "apply" => self
                .installed
                .active(a)
                .map(|it| Product::apply(it, b))
                .unwrap_or_default(),
            _ => self.product.request(op, a, b, n)?,
        })
    }
}

#[cfg(test)]
mod tests;
