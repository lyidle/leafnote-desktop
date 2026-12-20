//! Serialize full local decodes across windows. Remote I/O has its own lane
//! so a slow connection cannot block a local photo. Only weak references are
//! retained here. Closing the last view frees its decoded pixels.
use super::{Cancel, Picture, RenderImage, Request, Source, decoder, index};
use crate::{i18n::Message, storage::file::Stamp};
use anyhow::{Result, ensure};
use async_lock::Mutex;
use gpui_kit::Global;
use std::sync::{Arc, Weak};

struct Entry {
    key: Request,
    stamp: Option<Stamp>,
    data: Weak<RenderImage>,
    epoch: u64,
}
type Lane = Arc<Mutex<Vec<Entry>>>;

#[derive(Default)]
pub(super) struct Decoders {
    local: Lane,
    remote: Lane,
    epoch: u64,
}
impl Global for Decoders {}

pub(super) struct Job {
    lane: Lane,
    epoch: u64,
}

impl Decoders {
    pub fn invalidate(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }
    pub fn job(&self, request: &Request) -> Job {
        let lane = match request.from {
            Source::Remote(_) => self.remote.clone(),
            _ => self.local.clone(),
        };
        Job {
            lane,
            epoch: self.epoch,
        }
    }
}
impl Job {
    pub async fn load(self, key: Request, token: Cancel) -> Picture {
        match self.read(key, &token).await {
            Ok(image) => Picture::Ready(image),
            Err(err) => Picture::Error(Message::from_error(&err)),
        }
    }
    async fn read(self, key: Request, token: &Cancel) -> Result<Arc<RenderImage>> {
        let mut live = self.lane.lock().await;
        ensure!(!index::cancelled(token), Message::new("请求已取消"));
        let stamp = match &key.from {
            Source::Local(path) => Stamp::read(path).ok(),
            _ => None,
        };
        live.retain(|e| e.data.strong_count() > 0 && e.epoch == self.epoch);
        let reusable = stamp.is_some() || matches!(&key.from, Source::Remote(_));
        if reusable {
            for entry in live.iter().rev() {
                if entry.stamp == stamp
                    && entry.key.from == key.from
                    && entry.key.turns == key.turns
                    && let Some(pic) = entry.data.upgrade()
                    && entry.key.covers(&pic, &key)
                {
                    return Ok(pic);
                }
            }
        }
        let rotation = reusable
            .then(|| {
                live.iter().rev().find_map(|entry| {
                    if entry.stamp != stamp
                        || entry.key.from != key.from
                        || entry.key.turns == key.turns
                    {
                        return None;
                    }
                    let pic = entry.data.upgrade()?;
                    entry
                        .key
                        .covers(&pic, &key)
                        .then_some((pic, (key.turns + 4 - entry.key.turns) % 4))
                })
            })
            .flatten();
        let image = if let Some((pic, turns)) = rotation {
            decoder::rotate(&pic, turns)?
        } else {
            decoder::decode(&key, token)?
        };
        ensure!(!index::cancelled(token), Message::new("请求已取消"));
        if reusable {
            live.push(Entry {
                key,
                stamp,
                data: Arc::downgrade(&image),
                epoch: self.epoch,
            });
        }
        Ok(image)
    }
}
