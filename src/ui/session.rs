mod library;
mod transfer;
use super::Room;
use crate::{
    domain::settings::{IndexMode, Settings},
    i18n::Message,
    markdown::buffer::Buffer,
    storage::{
        Store,
        file::{self, Page, Slice, Start},
        index::{self, Cancel, Entry},
        maintenance,
        search::Index,
        watch::{Library, Snapshot},
    },
};
use anyhow::Result;
use gpui_kit::*;
pub(super) use library::Listing;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

/// Windows share document identity and the settings store. Neither this registry
/// nor a closed tab owns an editor, a rendered page or its image resources.
pub struct Removed(pub Vec<PathBuf>);
pub struct Renamed {
    pub old: PathBuf,
    pub new: PathBuf,
}
impl EventEmitter<Renamed> for Session {}
pub struct Bookmark {
    pub slice: Slice,
    pub trail: Vec<Start>,
}
impl EventEmitter<Removed> for Session {}

pub struct Session {
    pub store: Store,
    pub config: Settings,
    pub folder: PathBuf,
    pub entries: Arc<Vec<Entry>>,
    pub listed: bool,
    sidebars: HashMap<EntityId, bool>,
    pub scanning: bool,
    pub deleting: Option<(Vec<PathBuf>, Cancel)>,
    pub copying: bool,
    pub stickies: Vec<(WeakEntity<Room>, AnyWindowHandle)>,
    pub main: Option<(WeakEntity<Room>, AnyWindowHandle)>,
    pub serial: u64,
    pub hints: Arc<Index>,
    pub indexing: bool,
    pub indexed_files: usize,
    index_job: Cancel,
    cache_flush: Option<Task<()>>,
    watcher: Option<(Library, Task<()>)>,
    pub cache_generation: u64,
    pub indexed: bool,
    registry: HashMap<PathBuf, WeakEntity<Note>>,
    scan: Cancel,
    settings_dirty: bool,
    flush: Option<Task<()>>,
}
impl Session {
    fn report(&self, message: String, cx: &mut App) {
        super::failure::show(super::lifecycle::exit::report_owner(self, cx), message, cx);
    }

    pub fn new(store: Store, mut config: Settings) -> Self {
        let missing = config.directory.as_ref().is_some_and(|p| !p.is_dir());
        if missing {
            config.switch_library(None);
        }
        let folder = config
            .directory
            .clone()
            .unwrap_or_else(|| store.notes.clone());
        // A sticky or a collapsed workspace can read and save a single note
        // without ever enumerating the library or mapping its search cache.
        maintenance::record(&store.root, maintenance::Event::Started);
        Self {
            store,
            config,
            folder,
            stickies: vec![],
            main: None,
            entries: Default::default(),
            listed: false,
            sidebars: Default::default(),
            scanning: false,
            deleting: None,
            copying: false,
            serial: 0,
            cache_generation: 0,
            hints: Default::default(),
            indexing: false,
            indexed_files: 0,
            index_job: Default::default(),
            cache_flush: None,
            watcher: None,
            indexed: false,
            registry: HashMap::new(),
            scan: Default::default(),
            settings_dirty: missing,
            flush: None,
        }
    }
    pub fn update_config(&mut self, edit: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let face = self.config.typeface;
        let motion = self.config.motion_mode;
        edit(&mut self.config);
        if face != self.config.typeface {
            super::font::activate(cx, self.config.typeface);
        }
        if motion != self.config.motion_mode {
            self.config.motion_mode.apply(cx);
        }
        self.changed(cx);
    }
    pub fn set_auto_save(&mut self, sticky: bool, on: bool, cx: &mut Context<Self>) {
        let index = usize::from(sticky);
        self.update_config(|cfg| cfg.auto_save[index] = on, cx);
        self.schedule_docs(cx);
    }
    fn schedule_docs(&self, cx: &mut Context<Self>) {
        let docs = self.registry.values().cloned().collect::<Vec<_>>();
        cx.defer(move |cx| {
            for doc in docs {
                let _ = doc.update(cx, |doc, cx| doc.schedule(cx));
            }
        });
    }
    /// The caller has validated, reserved global shortcuts and saved the
    /// exact candidate. Cancel older debounced saves before notifying views.
    pub(in crate::ui) fn installed(&mut self, next: Settings, cx: &mut Context<Self>) {
        let reorder = self.config.sort != next.sort
            || self.config.descending != next.descending
            || self.config.manual != next.manual
            || self.config.pinned_notes != next.pinned_notes;
        let auto = self.config.auto_save != next.auto_save;
        if self.config.allow_remote != next.allow_remote {
            self.cache_generation += 1;
        }
        let changed_mode = self.config.index_mode != next.index_mode;
        next.motion_mode.apply(cx);
        super::font::activate(cx, next.typeface);
        self.config = next;
        if changed_mode {
            self.apply_index_mode(cx);
        }
        self.flush = None;
        self.settings_dirty = false;
        if auto {
            self.schedule_docs(cx);
        }
        if reorder {
            self.resort(cx);
            cx.emit(Listing::Sort);
        }
        cx.notify();
    }
    pub(super) fn save_pending(&mut self) -> Result<(), Message> {
        if self.settings_dirty {
            self.store.save(&self.config).map_err(|e| {
                maintenance::record(&self.store.root, maintenance::Event::Error);
                Message::from_error(&e).context("无法保存设置 · {0}")
            })?;
            self.settings_dirty = false;
        }
        Ok(())
    }
    pub fn persist(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = self.save_pending() {
            self.report(err.to_string(), cx);
        }
    }
    pub fn changed(&mut self, cx: &mut Context<Self>) {
        self.settings_dirty = true;
        // Many steps of a single resize or picker drag collapse into one write.
        self.flush = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let Ok(Some(save)) = this.update(cx, |s, _| {
                s.settings_dirty.then(|| s.store.deferred_save(&s.config))
            }) else {
                return;
            };
            let result = cx.background_executor().spawn(async move { save() }).await;
            let _ = this.update(cx, |s, cx| match result {
                Ok(true) => s.settings_dirty = false,
                Ok(false) => {}
                Err(e) => {
                    maintenance::record(&s.store.root, maintenance::Event::Error);
                    s.report(
                        Message::from_error(&e)
                            .context("无法保存设置 · {0}")
                            .to_string(),
                        cx,
                    );
                }
            });
        }));
        cx.notify();
    }
    pub fn change_data(&mut self, parent: &Path, cx: &mut Context<Self>) -> Result<()> {
        anyhow::ensure!(
            !self.copying && self.deleting.is_none(),
            Message::new("文件操作尚未完成，请稍后重试")
        );
        self.store.change_data(parent, &self.folder, &self.config)?;
        self.flush = None;
        self.settings_dirty = false;
        if self.indexed {
            self.release_index();
            self.rebuild(true, cx);
        }
        cx.notify();
        Ok(())
    }
    pub fn switch_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if path != self.folder {
            self.watcher = None;
            self.cache_flush = None;
            self.hints = Default::default();
            self.folder = path.clone();
            self.config
                .switch_library((path != self.store.notes).then_some(path));
            self.entries = Default::default();
            self.changed(cx);
        }
        self.refresh_if_listed(cx);
    }
    pub fn refresh_if_listed(&mut self, cx: &mut Context<Self>) {
        if self.listed {
            self.scan(cx);
        } else {
            cx.emit(Listing::Reload);
            self.serial += 1;
            cx.notify();
        }
    }
    pub fn apply_index_mode(&mut self, cx: &mut Context<Self>) {
        self.release_index();
        if self.config.index_mode == IndexMode::Auto
            || (self.config.index_mode == IndexMode::Demand && self.sidebars.values().any(|v| *v))
        {
            self.rebuild(false, cx);
        }
        cx.notify();
    }

    pub fn release_index(&mut self) {
        index::cancel(&self.index_job);
        self.watcher = None;
        self.cache_flush = None;
        self.hints = Default::default();
        self.indexing = false;
        self.indexed = false;
    }
    pub fn release_listing(&mut self, cx: &mut Context<Self>) {
        if !self.listed {
            return;
        }
        self.release_index();
        index::cancel(&self.scan);
        self.entries = Default::default();
        self.scanning = false;
        self.listed = false;
        self.serial += 1;
        cx.notify();
    }
    pub fn scan(&mut self, cx: &mut Context<Self>) {
        self.refresh_library(false, cx);
    }
    pub fn rebuild(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.config.index_mode == IndexMode::Off {
            return;
        }
        self.indexed = true;
        self.indexed_files = 0;
        self.refresh_library(force, cx);
    }
    fn refresh_library(&mut self, force: bool, cx: &mut Context<Self>) {
        self.listed = true;
        index::cancel(&self.index_job);
        index::cancel(&self.scan);
        self.scan = Default::default();
        let token = self.scan.clone();
        let root = self.folder.clone();
        let mut snapshot = self.watcher.as_ref().map(|(w, _)| w.snapshot());
        // A simulated GPUI scheduler cannot be woken from an OS thread.
        // Exercise the real watcher in the native QA tour and storage tests.
        let open = self.indexed && snapshot.is_none() && !cx.is_test();
        self.scanning = true;
        self.indexing = self.indexed;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let check = token.clone();
            let (result, watcher, snapshot) = cx
                .background_executor()
                .spawn(async move {
                    let watcher = if open {
                        Library::open(&root).ok()
                    } else {
                        None
                    };
                    if let Some((library, _)) = &watcher {
                        snapshot = Some(library.snapshot());
                    }
                    (index::scan(&root, &check), watcher, snapshot)
                })
                .await;
            if index::cancelled(&token) {
                return;
            }
            let _ = this.update(cx, |s, cx| {
                s.scanning = false;
                s.indexing = false;
                match result {
                    Ok(data) => {
                        s.entries = Arc::new(data);
                        s.resort(cx);
                        cx.emit(Listing::Reload);
                        if s.indexed {
                            if let Some((library, events)) = watcher {
                                // Coalesce bursts from saving a note or moving a folder.
                                let task = cx.spawn(async move |this, cx| {
                                    while events.recv().await.is_ok() {
                                        cx.background_executor()
                                            .timer(Duration::from_millis(450))
                                            .await;
                                        while events.try_recv().is_ok() {}
                                        if this.update(cx, |s, cx| s.scan(cx)).is_err() {
                                            break;
                                        }
                                    }
                                });
                                s.watcher = Some((library, task));
                            }
                            s.update_index(force, snapshot, cx);
                        }
                    }
                    Err(e) => {
                        maintenance::record(&s.store.root, maintenance::Event::ScanFailed);
                        s.report(crate::i18n::user_error(&e), cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
    fn update_index(&mut self, force: bool, snapshot: Option<Snapshot>, cx: &mut Context<Self>) {
        index::cancel(&self.index_job);
        self.index_job = Default::default();
        let token = self.index_job.clone();
        self.indexed_files = 0;
        let (tx, rx) = async_channel::bounded::<usize>(1);
        let progress_token = token.clone();
        cx.spawn(async move |this, cx| {
            while let Ok(n) = rx.recv().await {
                if index::cancelled(&progress_token)
                    || this
                        .update(cx, |s, cx| {
                            if s.indexing {
                                s.indexed_files = n;
                                cx.notify();
                            }
                        })
                        .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let entries = self.entries.clone();
        let old = self.hints.clone();
        let root = self.store.root.clone();
        self.indexing = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let abort = token.clone();
            let built = cx
                .background_executor()
                .spawn(async move {
                    let path = maintenance::index_path(&root)?;
                    let mut rewrite = force || !path.is_file();
                    let live_update = old.count() > 0;
                    let prev = if force {
                        Arc::default()
                    } else if old.count() > 0 {
                        old
                    } else {
                        match Index::load(&path) {
                            Ok(index) => Arc::new(index),
                            Err(_) => {
                                rewrite = true;
                                Arc::default()
                            }
                        }
                    };
                    let mut index = Index::build_with_progress(&prev, &entries, &abort, |n| {
                        let _ = tx.try_send(n);
                    });
                    index.track(snapshot);
                    let changed = rewrite || !index.matches(&prev);
                    let delay = live_update && !rewrite && changed;
                    let stage = if !index::cancelled(&abort) && changed && !delay {
                        Some(index.stage(&path)?)
                    } else {
                        None
                    };
                    Ok::<_, anyhow::Error>((index, stage, delay))
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                if index::cancelled(&token) {
                    return;
                }
                s.indexing = false;
                let result = built.and_then(|(index, stage, delay)| {
                    if let Some(file) = stage {
                        s.cache_flush = None;
                        file.persist(maintenance::index_path(&s.store.root)?)?;
                        maintenance::record(&s.store.root, maintenance::Event::IndexUpdated);
                    }
                    s.hints = Arc::new(index);
                    if delay {
                        s.defer_index_write(cx);
                    }
                    Ok(())
                });
                if let Err(e) = result {
                    maintenance::record(&s.store.root, maintenance::Event::IndexFailed);
                    let error = Message::from_error(&e).context("无法更新索引 · {0}");
                    s.report(error.to_string(), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
    /// The current process can search the new maps immediately. Group edits
    /// into one idle write. An early exit only leaves a disposable older
    /// cache, whose records are checked against the next directory scan.
    fn defer_index_write(&mut self, cx: &mut Context<Self>) {
        let index = self.hints.clone();
        let root = self.store.root.clone();
        self.cache_flush = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(15))
                .await;
            let write = cx
                .background_executor()
                .spawn(async move {
                    let path = maintenance::index_path(&root)?;
                    index.stage(&path)
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                if !s.indexed {
                    return;
                }
                let result = write.and_then(|file| {
                    file.persist(maintenance::index_path(&s.store.root)?)?;
                    Ok(())
                });
                if let Err(err) = result {
                    maintenance::record(&s.store.root, maintenance::Event::CacheFailed);
                    let error = Message::from_error(&err).context("无法写入索引 · {0}");
                    s.report(error.to_string(), cx);
                    cx.notify();
                }
            });
        }));
    }
    pub fn clean(&mut self, is_log: bool, cx: &mut Context<Self>) -> Result<()> {
        if !is_log {
            self.release_index();
            self.cache_generation += 1;
        }
        maintenance::clean(&self.store.root, is_log)?;
        cx.notify();
        Ok(())
    }
    pub fn resort(&mut self, cx: &mut Context<Self>) {
        index::sort(
            Arc::make_mut(&mut self.entries).as_mut_slice(),
            self.config.sort,
            self.config.descending,
            &self.config.manual,
            &self.config.pinned_notes,
        );
        self.serial += 1;
        cx.notify();
    }
    pub fn refresh_entry(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !path.starts_with(&self.folder) || !index::markdown(path) {
            return;
        }
        if self.scanning {
            self.scan(cx);
            return;
        }
        let Ok(entry) = Entry::read(path.to_path_buf(), &self.folder) else {
            self.refresh_if_listed(cx);
            return;
        };
        if !self.sidebars.is_empty() {
            cx.emit(Listing::Written(entry.clone()));
        }
        if self.listed {
            let v = Arc::make_mut(&mut self.entries);
            v.retain(|e| e.path != path);
            v.push(entry);
            self.resort(cx);
        }
    }
    pub fn protected(&self, target: &Path, cx: &App) -> bool {
        self.registry.iter().any(|(path, n)| {
            path.starts_with(target)
                && n.upgrade().is_some_and(|n| {
                    let n = n.read(cx);
                    n.busy() || n.dirty || n.composing.is_some()
                })
        })
    }
    pub fn preserve_open_media(&self, plan: &mut crate::storage::manage::Deletion, cx: &App) {
        for (path, weak) in &self.registry {
            if plan.attachments() == 0 {
                break;
            }
            if !plan.targets().iter().any(|target| path.starts_with(target))
                && let Some(doc) = weak.upgrade()
                && (doc.read(cx).dirty || !path.starts_with(&plan.root))
                && let Some(b) = &doc.read(cx).data
            {
                plan.preserve_references(path, &b.text);
            }
        }
    }
    pub fn removed(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let gone = paths.iter().collect::<std::collections::HashSet<_>>();
        self.registry.retain(|p, _| !gone.contains(p));
        self.config.forget_files(&gone);
        self.settings_dirty = true;
        index::cancel(&self.index_job);
        self.indexing = false;
        self.cache_flush = None;
        Arc::make_mut(&mut self.hints).forget(&paths);
        if let Err(e) = maintenance::clean(&self.store.root, false) {
            maintenance::record(&self.store.root, maintenance::Event::CacheFailed);
            self.report(crate::i18n::user_error(&e), cx);
        }
        maintenance::record(&self.store.root, maintenance::Event::Removed);
        self.persist(cx);
        self.refresh_if_listed(cx);
        cx.emit(Removed(paths));
    }
    pub fn get(
        &mut self,
        path: PathBuf,
        bookmark: Option<Bookmark>,
        cx: &mut Context<Self>,
    ) -> Entity<Note> {
        self.registry.retain(|_, note| note.upgrade().is_some());
        if let Some(note) = self.registry.get(&path).and_then(|n| n.upgrade()) {
            return note;
        }
        let session = cx.entity();
        let place = self.config.places.iter().find(|p| p.path == path).cloned();
        let doc = cx.new(|cx| Note::new(path.clone(), session, bookmark, place, cx));
        self.registry.insert(path, doc.downgrade());
        doc
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Next,
    Previous,
    Seek(u64),
    Reload,
    Resume,
}
#[derive(Clone, Debug)]
pub enum Change {
    Loaded,
    Edited(EntityId, std::ops::Range<usize>, usize),
    Saved,
    State,
}
pub struct Note {
    pub path: PathBuf,
    session: Entity<Session>,
    pub data: Option<Buffer>,
    pub slice: Option<Slice>,
    pub trail: Vec<Start>,
    pub loading: bool,
    pub saving: bool,
    pub error: Option<Message>,
    pub dirty: bool,
    pub composing: Option<EntityId>,
    pending: Option<Direction>,
    pages: Option<file::PageMap>,
    seek_target: Option<Arc<AtomicU64>>,
    save_again: bool,
    // A shared document can contain pending edits from both windows.
    edited_in: [bool; 2],
    debounce: Option<Task<()>>,
}
impl EventEmitter<Change> for Note {}
impl Note {
    fn new(
        path: PathBuf,
        session: Entity<Session>,
        bookmark: Option<Bookmark>,
        place: Option<crate::domain::settings::Place>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut s = Self {
            path,
            session,
            data: None,
            slice: None,
            trail: vec![],
            loading: false,
            saving: false,
            error: None,
            dirty: false,
            composing: None,
            pending: None,
            pages: None,
            seek_target: None,
            save_again: false,
            edited_in: [false; 2],
            debounce: None,
        };
        if let Some(pos) = bookmark
            && file::Stamp::read(&s.path).ok() == Some(pos.slice.stamp)
        {
            s.slice = Some(pos.slice);
            s.trail = pos.trail;
            s.load(Direction::Resume, cx);
        } else {
            s.load_page(Direction::Reload, place, cx);
        }
        s
    }
    pub fn busy(&self) -> bool {
        self.loading || self.saving
    }
    pub fn display_match(&mut self, page: Page, trail: Vec<Start>, cx: &mut Context<Self>) {
        self.pages = None;
        self.data = Some(Buffer::new(page.text, Some(page.slice.start.clone())));
        self.dirty = false;
        self.edited_in = [false; 2];
        self.slice = Some(page.slice);
        self.trail = trail;
        self.error = None;
        self.debounce = None;
        cx.emit(Change::Loaded);
    }
    pub fn retarget_seek(&self, byte: u64) {
        if let Some(t) = &self.seek_target {
            t.store(byte, Ordering::Relaxed);
        }
    }
    pub fn load(&mut self, dir: Direction, cx: &mut Context<Self>) {
        self.load_page(dir, None, cx);
    }
    fn load_page(
        &mut self,
        dir: Direction,
        resume: Option<crate::domain::settings::Place>,
        cx: &mut Context<Self>,
    ) {
        if self.loading || self.composing.is_some() {
            return;
        }
        if self.saving || (self.dirty && dir != Direction::Reload) {
            self.pending = Some(dir);
            self.save(cx);
            return;
        }
        enum Fetch {
            Page(Start, Option<u64>, Option<file::Stamp>),
            Seek(file::PageMap, std::sync::Weak<AtomicU64>),
        }
        let fetch = match (dir, self.slice.as_ref()) {
            (Direction::Seek(byte), Some(s)) => {
                let target = Arc::new(AtomicU64::new(byte));
                let weak = Arc::downgrade(&target);
                self.seek_target = Some(target);
                Fetch::Seek(
                    self.pages
                        .take()
                        .unwrap_or_else(|| file::PageMap::new(s, &self.trail)),
                    weak,
                )
            }
            (Direction::Next, Some(s)) if s.has_next() => {
                Fetch::Page(s.next.clone(), None, Some(s.stamp))
            }
            (Direction::Previous, Some(s)) if !self.trail.is_empty() => Fetch::Page(
                self.trail.last().unwrap().clone(),
                Some(s.start.byte),
                Some(s.stamp),
            ),
            (Direction::Resume, Some(s)) => {
                Fetch::Page(s.start.clone(), Some(s.next.byte), Some(s.stamp))
            }
            (Direction::Reload, _) => Fetch::Page(Start::default(), None, None),
            _ => return,
        };
        // Only the first load may return to a remembered page. A manual
        // reload, scrollbar seek or explicit search always takes precedence.
        let path = self.path.clone();
        self.loading = true;
        self.debounce = None;
        self.error = None;
        cx.emit(Change::State);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let result = match fetch {
                        Fetch::Page(start, end, stamp) => file::read(&path, start, end, stamp)
                            .and_then(|page| {
                                if let Some(pos) = resume
                                    && pos.size == page.slice.stamp.len
                                    && pos.modified_ms == page.slice.stamp.modified_ms()
                                    && pos.top >= page.slice.next.byte
                                    && pos.top < pos.size
                                {
                                    let mut map = file::PageMap::new(&page.slice, &[]);
                                    return map
                                        .read_near(&path, || Some(pos.top))
                                        .map(|(page, trail)| (page, Some((map, trail))));
                                }
                                Ok((page, None))
                            }),
                        Fetch::Seek(mut pages, target) => pages
                            .read_near(&path, || Some(target.upgrade()?.load(Ordering::Relaxed)))
                            .map(|(page, trail)| (page, Some((pages, trail)))),
                    };
                    result.map(|(Page { text, slice }, trail)| {
                        (Buffer::new(text, Some(slice.start.clone())), slice, trail)
                    })
                })
                .await;
            let _ = this.update(cx, move |s, cx| {
                s.loading = false;
                s.seek_target = None;
                match result {
                    Ok((buffer, slice, trail)) => {
                        s.pages = None;
                        match dir {
                            Direction::Next => {
                                let previous = &s.slice.as_ref().unwrap().start;
                                if previous.byte < slice.start.byte {
                                    s.trail.push(previous.clone());
                                }
                            }
                            Direction::Previous => {
                                s.trail.pop();
                            }
                            Direction::Reload | Direction::Seek(_) => {
                                s.trail.clear();
                                if let Some((pages, visited)) = trail {
                                    s.pages = Some(pages);
                                    s.trail = visited;
                                }
                            }
                            Direction::Resume => {}
                        }
                        s.data = Some(buffer);
                        s.slice = Some(slice);
                        s.dirty = false;
                        s.edited_in = [false; 2];
                        s.debounce = None;
                        cx.emit(Change::Loaded);
                    }
                    Err(e) => {
                        maintenance::record(
                            &s.session.read(cx).store.root,
                            maintenance::Event::LoadFailed,
                        );
                        super::failure::show(
                            super::lifecycle::exit::report_owner(s.session.read(cx), cx),
                            crate::i18n::user_error(&e),
                            cx,
                        );
                        s.error = Some(Message::from_error(&e));
                        cx.emit(Change::State);
                    }
                }
            });
        })
        .detach();
    }
    pub fn changed(
        &mut self,
        source: EntityId,
        sticky: bool,
        range: std::ops::Range<usize>,
        n: usize,
        cx: &mut Context<Self>,
    ) {
        self.pages = None;
        self.dirty = self.data.as_ref().is_some_and(Buffer::modified);
        if let Some((_, cancel)) = &self.session.read(cx).deleting {
            index::cancel(cancel);
        }
        if self.dirty || self.saving {
            self.edited_in[usize::from(sticky)] = true;
        } else {
            self.edited_in = [false; 2];
        }
        self.schedule(cx);
        cx.emit(Change::Edited(source, range, n));
    }
    /// Saving writes the entire buffer. A sticky must not silently commit a
    /// manual edit from the main window (or vice versa).
    pub fn can_auto_save(&self, cx: &App) -> bool {
        let enabled = self.session.read(cx).config.auto_save;
        self.edited_in
            .iter()
            .zip(enabled)
            .all(|(edited, on)| !edited || on)
    }
    pub fn schedule(&mut self, cx: &mut Context<Self>) {
        self.debounce = None;
        if self.dirty
            && !self.saving
            && self.composing.is_none()
            && self.error.is_none()
            && self.can_auto_save(cx)
        {
            self.debounce = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(900))
                    .await;
                let _ = this.update(cx, |s, cx| {
                    if s.can_auto_save(cx) && s.error.is_none() && !s.saving {
                        s.save(cx)
                    }
                });
            }));
        }
    }
    pub fn save(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.composing.is_some() {
            return;
        }
        if self.saving {
            self.save_again = true;
            return;
        }
        if !self.dirty {
            return;
        }
        let (Some(data), Some(slice)) = (&mut self.data, self.slice.clone()) else {
            return;
        };
        let (path, text) = (self.path.clone(), data.snapshot_for_save());
        let origins = std::mem::take(&mut self.edited_in);
        self.saving = true;
        self.error = None;
        self.debounce = None;
        cx.emit(Change::State);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    file::write(&path, &path, &slice, &text).map(|slice| (slice, text))
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.saving = false;
                let repeat = std::mem::take(&mut s.save_again);
                match result {
                    Ok((slice, written)) => {
                        s.slice = Some(slice);
                        s.dirty = s.data.as_mut().is_some_and(|data| {
                            data.saved(written);
                            data.modified()
                        });
                        if !s.dirty {
                            s.edited_in = [false; 2];
                        }
                        s.session
                            .update(cx, |book, cx| book.refresh_entry(&s.path, cx));
                        if s.dirty && (repeat || s.pending.is_some()) {
                            s.save(cx);
                        } else if let Some(dir) = s.pending.take() {
                            s.load(dir, cx);
                        } else {
                            if s.dirty {
                                s.schedule(cx);
                            }
                            cx.emit(Change::Saved);
                        }
                    }
                    Err(e) => {
                        maintenance::record(
                            &s.session.read(cx).store.root,
                            maintenance::Event::SaveFailed,
                        );
                        for (pending, writing) in s.edited_in.iter_mut().zip(origins) {
                            *pending |= writing;
                        }
                        s.pending = None;
                        super::failure::show(
                            super::lifecycle::exit::report_owner(s.session.read(cx), cx),
                            crate::i18n::user_error(&e),
                            cx,
                        );
                        s.error = Some(Message::from_error(&e));
                        cx.emit(Change::State);
                    }
                }
            });
        })
        .detach();
    }
}
