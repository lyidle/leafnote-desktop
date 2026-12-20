//! Live validity of a directory snapshot. No timer runs while the library is
//! idle. Unwatched paths and invalidated snapshots use the metadata fallback.
use super::index;
use async_channel::Receiver;
use notify::{RecursiveMode, Watcher};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[derive(Clone)]
pub struct Snapshot {
    clock: Arc<AtomicU64>,
    version: u64,
}
impl Snapshot {
    pub fn current(&self) -> bool {
        self.clock.load(Ordering::Acquire) == self.version
    }
}

pub struct Library {
    _watcher: notify::RecommendedWatcher,
    clock: Arc<AtomicU64>,
}

impl Library {
    fn relevant(event: &notify::Event) -> bool {
        use notify::event::{CreateKind, EventKind, ModifyKind, RemoveKind};
        if event.need_rescan() {
            return true;
        }
        match event.kind {
            EventKind::Access(_) => false,
            // Removed paths can no longer be queried with is_dir(). A folder
            // called e.g. "2026.12" can contain any number of indexed files.
            EventKind::Remove(RemoveKind::Folder | RemoveKind::Any)
            | EventKind::Modify(ModifyKind::Name(_))
            | EventKind::Create(CreateKind::Folder) => true,
            _ => {
                event.paths.is_empty()
                    || event
                        .paths
                        .iter()
                        .any(|p| index::supported(p) || p.extension().is_none() || p.is_dir())
            }
        }
    }
    pub fn open(path: &Path) -> notify::Result<(Self, Receiver<()>)> {
        let (sender, receiver) = async_channel::bounded(1);
        let clock = Arc::new(AtomicU64::new(0));
        let counter = clock.clone();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if event.as_ref().is_ok_and(|event| !Self::relevant(event)) {
                    return;
                }
                counter.fetch_add(1, Ordering::AcqRel);
                let _ = sender.try_send(());
            })?;
        watcher.watch(path, RecursiveMode::Recursive)?;
        Ok((
            Self {
                _watcher: watcher,
                clock,
            },
            receiver,
        ))
    }
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            clock: self.clock.clone(),
            version: self.clock.load(Ordering::Acquire),
        }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        self.clock.fetch_add(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disappearance_of_a_dotted_directory_invalidates_the_list() {
        use notify::event::{EventKind, RemoveKind};
        let event =
            notify::Event::new(EventKind::Remove(RemoveKind::Any)).add_path("notes/2026.12".into());
        assert!(Library::relevant(&event));
    }
    #[test]
    fn external_edits_invalidate_a_snapshot() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("外部文件.md");
        std::fs::write(&path, "one")?;
        let (watcher, events) = Library::open(dir.path())?;
        let snapshot = watcher.snapshot();
        assert!(snapshot.current());
        std::fs::write(path, "two")?;
        let start = std::time::Instant::now();
        while events.is_empty() && start.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!snapshot.current());
        let next = watcher.snapshot();
        drop(watcher);
        assert!(!next.current());
        Ok(())
    }
}
