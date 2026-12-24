pub(crate) mod chrome;
mod decision;
mod dialogs;
mod docking;
mod editor;
mod failure;
mod message;
use message::Message;
mod capacity;
mod files;
mod find;
mod flip;
pub(crate) mod font;
mod gallery;
mod images;
mod import;
mod lifecycle;
mod motion;
mod native_keys;
pub(crate) mod path_field;
pub(crate) mod picker;
pub(crate) mod popup;
#[cfg(any(test, all(feature = "qa", debug_assertions)))]
#[path = "qa/positions.rs"]
mod positions;
#[cfg(all(feature = "qa", debug_assertions))]
pub mod qa;
mod reveal;
mod session;
mod settings;
mod shortcuts;
mod sidebar;
pub(crate) mod style;
mod swatch;
mod tabs;
#[cfg(test)]
mod tests;
#[cfg_attr(target_os = "linux", path = "tray/linux.rs")]
mod tray;
mod workspace;
use crate::{
    domain::{
        appearance::{Ink, View},
        settings::Settings,
        shortcuts::Cmd,
    },
    i18n, platform,
    storage::{self, Store, index, manage},
};
use anyhow::Result;
use dialogs::Dialog;
use editor::Editor;
use gallery::Gallery;
use gpui_kit::{
    component::{
        TitleBar,
        input::{Input, InputEvent, InputState},
    },
    *,
};
use images::Images;
use session::{Change, Direction, Note, Session};
use settings::Preferences;
use sidebar::Sidebar;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use style::*;
use tabs::{Live, Tab};

type Cx<'a> = Context<'a, Room>;
pub const NAME: &str = "墨页";

fn validated_field(field: &Entity<InputState>, error: Option<&str>, i: Ink) -> Div {
    validated_input(
        crate::i18n::tr("名称"),
        popup::field(field),
        error,
        "field-error",
        i,
    )
}

fn validated_input(
    name: &'static str,
    input: Input,
    error: Option<&str>,
    id: &'static str,
    i: Ink,
) -> Div {
    let marked = row()
        .gap(px(6.))
        .child(label("*", 15., i.danger()))
        .child(label(name, 14., i.text).flex_shrink_0());
    let mut wrap = col().gap(px(4.)).min_w_0().w_full();
    if let Some(note) = error {
        wrap = wrap
            .child(
                marked.child(
                    grow()
                        .border_1()
                        .border_color(rgb(i.danger()))
                        .rounded(px(6.))
                        .child(input.bordered(false).focus_bordered(false)),
                ),
            )
            .child(label(note.to_owned(), 12., i.danger()).control_id(id));
    } else {
        wrap = wrap.child(marked.child(grow().child(input)));
    }
    wrap
}

struct Room {
    #[cfg(windows)]
    window_icon: tray::badge::WindowIcon,
    book: Entity<Session>,
    sticky: bool,
    pinned: bool,
    dock: docking::Dock,
    tabs: Vec<Tab>,
    active: Option<usize>,
    clock: u64,
    tab_scroll: component::VirtualListScrollHandle,
    tab_sizes: std::cell::OnceCell<std::rc::Rc<Vec<Size<Pixels>>>>,
    sidebar: Sidebar,
    jump: Option<sidebar::Jump>,
    import_job: Option<index::Cancel>,
    preferences: Option<Preferences>,
    gallery: Option<Gallery>,
    images: Entity<Images>,
    cache_generation: u64,
    finder: Option<Entity<InputState>>,
    find_open: bool,
    find_controls: find::Controls,
    find_status: find::Status,
    find_work: find::Work,
    notice: Option<Message>,
    field_error: Option<String>,
    dialog: Option<Dialog>,
    activity: Option<String>,
    pending_close: Option<tabs::Closing>,
    focus: FocusHandle,
    theme: Option<(Ink, bool)>,
    reveal: Option<reveal::Reveal>,
    fade: Option<(Instant, u32)>,
    transition: chrome::Transition<(Option<settings::Page>, bool, Option<usize>, View)>,
    _interceptor: Subscription,
}

pub fn run(store: Store, cfg: Settings, files: Vec<PathBuf>, sticky: bool, early: bool) {
    use storage::dispatch::{self, Event, Request};
    cfg.language.activate();
    let interrupted = store.mark_running();
    if interrupted {
        storage::maintenance::record(&store.root, storage::maintenance::Event::Interrupted);
    }
    let (tx, rx) = async_channel::bounded(64);
    let urls = tx.clone();
    let reopen = tx.clone();
    #[cfg(not(target_os = "linux"))]
    let _instance = crate::installer::running::register();
    let app = gpui_kit::application().with_assets(Icons);
    app.on_open_urls(move |list| {
        let files: Vec<_> = list
            .into_iter()
            .filter_map(|s| url::Url::parse(&s).ok()?.to_file_path().ok())
            .collect();
        if !files.is_empty() {
            let _ = urls.try_send(Event::Open(
                Request {
                    files,
                    sticky: false,
                }
                .local(),
            ));
        }
    });
    app.on_reopen(move |_| {
        let _ = reopen.try_send(Event::Open(Request::default()));
    });
    app.run(move |cx| {
        font::init(cx, cfg.typeface);
        cfg.motion_mode.apply(cx);
        let book = cx.new(|_| Session::new(store, cfg));
        let closing = book.clone();
        cx.on_app_quit(move |cx| {
            // GPUI is exiting. A deferred application window would never render.
            if let Err(err) = closing.update(cx, |s, _| s.save_pending())
                && !crate::incident::silent()
            {
                crate::native_report::show(i18n::tr(NAME), &err.to_string(), i18n::tr("关闭窗口"));
            }
            crate::incident::finish();
            async {}
        })
        .detach();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        lifecycle::install(book.clone(), cx);
        if activate_on_open() {
            let keys = book.read(cx).config.keys.clone();
            let session = book.clone();
            native_keys::install(&keys, cx, move |cmd, cx| {
                shortcuts::global(&session, cmd, cx)
            });
        }
        launch(book.clone(), sticky, files, None, cx);
        if interrupted {
            failure::interrupted(cx);
        }
        let root = book.read(cx).store.anchor.clone();
        let watcher = dispatch::listen(&root, tx);
        if watcher.is_err() {
            storage::maintenance::record(&root, storage::maintenance::Event::OpenQueueFailed);
        }
        cx.spawn(async move |cx| {
            let _watcher = watcher;
            while let Ok(event) = rx.recv().await {
                let requests = match event {
                    Event::Mailbox => dispatch::receive(&root).unwrap_or_default(),
                    Event::Open(request) => vec![request],
                };
                for request in requests {
                    cx.update(|cx| launch(book.clone(), request.sticky, request.files, None, cx));
                }
            }
        })
        .detach();
        if early {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                platform::startup::normal_priority();
            })
            .detach();
        }
    });
}
// A native smoke run may open additional windows via the single-instance mailbox.
// Leave the user's focus alone for that entire process, including reused windows.
pub(crate) fn activate_on_open() -> bool {
    std::env::var_os("LEAFNOTE_NO_ACTIVATE").as_deref() != Some(std::ffi::OsStr::new("1"))
}

pub(crate) fn window_options() -> WindowOptions {
    let mut opts = TitleBar::window_options();
    #[cfg(target_os = "linux")]
    {
        opts.window_decorations = Some(WindowDecorations::Client);
        opts.app_id = Some("leafnote".into());
    }
    opts.focus &= activate_on_open();
    #[cfg(all(feature = "qa", debug_assertions))]
    if std::env::args_os().any(|arg| arg == "--snapshots" || arg == "--snap-setup") {
        opts.focus = false;
        opts.show = false;
    }
    opts
}

fn fit_sticky([x, y, width, height]: [i32; 4], work: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
    let origin = point(px(x as f32), px(y as f32));
    // Require the title bar to be reachable after disconnecting a display.
    if !work.contains(&origin) || work.size.width < px(426.) || work.size.height < px(286.) {
        return None;
    }
    let size = size(
        px(width.max(426) as f32).min(work.size.width),
        px(height.max(286) as f32).min(work.size.height),
    );
    Some(Bounds::new(
        point(
            origin.x.min(work.right() - size.width),
            origin.y.min(work.bottom() - size.height),
        ),
        size,
    ))
}

fn launch(
    book: Entity<Session>,
    sticky: bool,
    files: Vec<PathBuf>,
    prefs: Option<usize>,
    cx: &mut App,
) {
    if !sticky
        && let Some((view, window)) = book.read(cx).main.clone()
        && view.upgrade().is_some()
    {
        let _ = window.update(cx, |_, w, cx| {
            if activate_on_open() {
                tray::show(w, cx);
            }
            let _ = view.update(cx, |s, cx| {
                if s.dialog.is_some() || s.activity.is_some() {
                    s.msg(i18n::tr("请先完成当前操作，再打开文件"), cx);
                    return;
                }
                if s.gallery.is_some() {
                    s.end_gallery(w, cx);
                }
                s.open_many(files, w, cx);
                if let Some(target) = prefs {
                    s.settings_for(target, w, cx);
                }
            });
        });
        return;
    }
    let (width, height, minw, minh) = if sticky {
        (604., 514., 426., 286.)
    } else {
        (1216., 782., 800., 544.)
    };
    let mut bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let mut display_id = None;
    if sticky
        && let Some(path) = files.first()
        && let Some(saved) = book
            .read(cx)
            .config
            .places
            .iter()
            .find(|p| &p.path == path)
            .and_then(|p| p.sticky)
        && let Some((id, rect)) = cx
            .displays()
            .into_iter()
            .find_map(|d| fit_sticky(saved, d.visible_bounds()).map(|r| (d.id(), r)))
    {
        display_id = Some(id);
        bounds = rect;
    } else if sticky {
        let offset = px((cx.windows().len() % 6) as f32 * 21.);
        bounds.origin += point(offset, offset);
    }
    let opts = WindowOptions {
        display_id,
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(minw), px(minh))),
        titlebar: Some(TitlebarOptions {
            title: Some(i18n::tr(if sticky { "墨页便签" } else { NAME }).into()),
            ..TitleBar::title_bar_options()
        }),
        ..window_options()
    };
    let activate = opts.focus && opts.show;
    let opening = gpui_kit::open_window(opts, cx, move |w, cx| {
        #[cfg(target_os = "linux")]
        crate::linux::use_app_title(w, true);
        #[cfg(windows)]
        if !activate_on_open() {
            platform::background_window(w);
        }
        let room = cx.new(|cx| Room::new(book.clone(), sticky, files, w, cx));
        if sticky {
            book.update(cx, |s, _| {
                s.stickies.retain(|(v, _)| v.upgrade().is_some());
                s.stickies.push((room.downgrade(), w.window_handle()));
            });
        } else {
            book.update(cx, |s, _| {
                s.main = Some((room.downgrade(), w.window_handle()))
            });
            if let Some(target) = prefs {
                room.update(cx, |s, cx| s.settings_for(target, w, cx));
            }
        }
        #[cfg(all(feature = "qa", debug_assertions))]
        if qa::is_enabled() {
            room.update(cx, |s, cx| qa::capture(s, w, cx));
        }
        if activate {
            w.activate_window();
        }
        room
    });
    cx.spawn(async move |cx| {
        if let Err(error) = opening.await {
            let error = error.context(i18n::tr("无法创建应用窗口"));
            if cx.update(|cx| cx.windows().is_empty()) {
                crate::require_startup::<()>(Err(error));
            } else {
                // An additional window failing must not close unsaved notes.
                crate::report_error(&error);
            }
        }
    })
    .detach();
}

impl Room {
    fn new(
        book: Entity<Session>,
        sticky: bool,
        files: Vec<PathBuf>,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        #[cfg(windows)]
        tray::badge::observe_pins(w, cx);
        let focus = cx.focus_handle();
        let session = book.read(cx);
        let width = session.config.sidebar_width;
        let open = session.config.sidebar_open;
        let search_scope = session.config.search;
        let cache_generation = session.cache_generation;
        let mut language = session.config.language;
        let images = cx.new(Images::new);
        cx.observe(&images, |s, _, cx| {
            if s.gallery.is_some() {
                cx.notify();
            }
        })
        .detach();
        let sidebar = Sidebar::new(width, open && !sticky, search_scope);
        cx.observe_in(&book, w, move |s, b, w, cx| {
            let session = b.read(cx);
            let serial = session.serial;
            let selected = session.config.language;
            let ready = !session.indexing && !session.scanning;
            if s.cache_generation != session.cache_generation {
                s.cache_generation = session.cache_generation;
                s.images.update(cx, |v, cx| {
                    v.invalidate(cx);
                    cx.notify()
                });
            }
            let changed = s.sidebar.serial != serial;
            if language != selected {
                language = selected;
                if let Some(k) = s.active {
                    w.set_window_title(&i18n::tf("{0} · 墨页", &[&s.tabs[k].title()]));
                } else {
                    w.set_window_title(i18n::tr(if s.sticky { "墨页便签" } else { NAME }));
                }
                if let Some(finder) = &s.finder {
                    finder.update(cx, |v, cx| {
                        v.set_placeholder(i18n::tr("在笔记中查找"), w, cx)
                    });
                }
                if let Some(field) = &s.find_controls.replacement {
                    field.update(cx, |v, cx| v.set_placeholder(i18n::tr("替换为"), w, cx));
                }
                s.notice = None;
            }
            if changed || (s.sidebar.waiting && ready) {
                s.update_search(w, cx);
            }
            s.update_theme(w, cx);
            s.dock_preference(w, cx);
            cx.notify();
        })
        .detach();
        let id = cx.entity_id();
        cx.on_release(move |s, cx| {
            s.book.update(cx, |b, cx| b.leave_sidebar(id, cx));
        })
        .detach();
        cx.subscribe(&book, |s, _, event: &session::Listing, cx| {
            s.update_listing(event, cx)
        })
        .detach();
        cx.subscribe_in(&book, w, |s, _, event: &session::Renamed, w, cx| {
            let (old, new) = (&event.old, &event.new);
            s.sidebar.relocate(old, new);
            let mut changed = false;
            for tab in &mut s.tabs {
                changed |= manage::relocate(&mut tab.path, old, new);
            }
            if let Some(tabs::Closing::Replace(path)) = &mut s.pending_close {
                manage::relocate(path, old, new);
            }
            if changed {
                s.tab_sizes.take();
                if let Some(k) = s.active {
                    w.set_window_title(&i18n::tf("{0} · 墨页", &[&s.tabs[k].title()]));
                }
            }
            if let Some(gallery) = &mut s.gallery {
                gallery.relocate(old, new);
            }
            s.images.update(cx, |images, cx| images.clear(cx));
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&book, w, |s, _, event: &session::Removed, w, cx| {
            s.purge(&event.0, w, cx);
        })
        .detach();
        cx.observe_window_activation(w, |_, w, cx| {
            if w.is_window_active() {
                motion::sync_system(cx);
            }
        })
        .detach();
        cx.observe_window_appearance(w, |s, w, cx| {
            s.update_theme(w, cx);
            cx.notify()
        })
        .detach();
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |w, cx| {
            weak.update(cx, |s, cx| s.close_requested(w, cx)).is_err()
        });
        let weak = cx.weak_entity();
        let window = w.window_handle().window_id();
        let interceptor = cx.intercept_keystrokes(move |event, w, cx| {
            if w.window_handle().window_id() == window {
                let _ = weak.update(cx, |s, cx| s.key_event(event, w, cx));
            }
        });
        let mut s = Self {
            book,
            sticky,
            pinned: false,
            dock: Default::default(),
            focus,
            images,
            cache_generation,
            sidebar,
            jump: None,
            import_job: None,
            preferences: None,
            gallery: None,
            dialog: None,
            finder: None,
            find_open: false,
            find_controls: Default::default(),
            find_status: Default::default(),
            find_work: Default::default(),
            theme: None,
            reveal: None,
            fade: None,
            transition: Default::default(),
            _interceptor: interceptor,
            activity: None,
            tabs: vec![],
            active: None,
            clock: 0,
            tab_scroll: component::VirtualListScrollHandle::new(),
            tab_sizes: Default::default(),
            #[cfg(windows)]
            window_icon: Default::default(),
            notice: None,
            field_error: None,
            pending_close: None,
        };
        s.update_theme(w, cx);
        if sticky {
            s.set_pin(true, w, cx);
            s.watch_dock(w, cx);
        }
        if !sticky && open {
            s.show_sidebar(w, cx);
        }
        s.update_search(w, cx);
        s.focus.focus(w, cx);
        if files.is_empty() && sticky {
            s.create(None, w, cx);
        } else {
            s.open_many(files, w, cx);
        }
        s
    }
    fn ink(&self, w: &Window, cx: &App) -> (Ink, bool) {
        if let Some(preview) = self
            .preferences
            .as_ref()
            .and_then(|p| p.preview(system_dark(w)))
        {
            return preview;
        }
        self.saved_ink(w, cx)
    }
    fn saved_ink(&self, w: &Window, cx: &App) -> (Ink, bool) {
        let p = &self.book.read(cx).config.profiles[self.sticky as usize];
        let dark = p.mode.dark(system_dark(w));
        (p.colors.ink(dark), dark)
    }
    fn set_pin(&mut self, pinned: bool, w: &mut Window, cx: &mut Cx) {
        if !cx.is_test()
            && let Err(e) = platform::pin(w, pinned)
        {
            self.failure(i18n::tf("无法更改置顶状态 · {0}", &[&e]), cx);
            return;
        }
        self.pinned = pinned;
        cx.notify();
    }
    fn update_theme(&mut self, w: &mut Window, cx: &mut Cx) {
        // GPUI's component theme is global. A color draft only paints this
        // window, so dragging a slider never invalidates every sticky note.
        let theme = self.saved_ink(w, cx);
        if self.theme != Some(theme) {
            if let Some((previous, dark)) = self.theme
                && dark != theme.1
            {
                self.clear_reveal(w);
                if w.is_visible() && !self.dock.hidden() && !cx.reduce_motion() {
                    self.fade = Some((Instant::now(), previous.paper));
                }
            }
            self.theme = Some(theme);
        }
        if !self.sticky || self.book.read(cx).main.is_none() {
            style::apply(theme.0, theme.1, cx);
        }
    }
    fn msg(&mut self, text: impl Into<String>, cx: &mut Cx) {
        self.notice = Some(Message::Warning(text.into()));
        cx.notify();
    }
    fn success(&mut self, text: impl Into<String>, cx: &mut Cx) {
        self.notice = Some(Message::Done(text.into()));
        cx.notify();
    }
    #[track_caller]
    fn failure(&mut self, detail: String, cx: &mut Cx) {
        storage::maintenance::record(
            &self.book.read(cx).store.root,
            storage::maintenance::Event::Error,
        );
        self.notice = Some(Message::Error(detail));
        cx.notify();
    }
    #[track_caller]
    fn result(&mut self, r: Result<()>, ok: &str, cx: &mut Cx) {
        match r {
            Ok(()) if !ok.is_empty() => self.success(ok, cx),
            Err(e) => self.failure(crate::i18n::user_error(&e), cx),
            _ => {}
        }
    }
    fn focus_document(&self, w: &mut Window, cx: &mut Cx) {
        if self.sticky && self.sidebar.open {
            self.focus_list(w, cx);
        } else if let Some(v) = self.current() {
            v.editor.read(cx).focus.clone().focus(w, cx);
        } else {
            self.focus.focus(w, cx);
        }
    }
    fn change_language(&self, language: i18n::Language, _w: &mut Window, cx: &mut Cx) {
        if language == self.book.read(cx).config.language {
            return;
        }
        language.activate();
        tray::translate(cx);
        component::set_locale(i18n::tag());
        self.config(|cfg| cfg.language = language, cx);
        cx.refresh_windows();
    }
    fn config(&self, edit: impl FnOnce(&mut Settings), cx: &mut Cx) {
        self.book.update(cx, |s, cx| s.update_config(edit, cx));
    }
    fn hint(&self, c: Cmd, cx: &App) -> String {
        let key = self.book.read(cx).config.keys.key(c);
        if key.is_empty() {
            c.label().to_string()
        } else {
            format!("{}   {}", c.label(), key)
        }
    }
    fn command_button(
        &self,
        id: &'static str,
        glyph: &str,
        c: Cmd,
        i: Ink,
        cx: &Cx,
    ) -> Stateful<Div> {
        tool(id, glyph, self.hint(c, cx), i).on_click(cx.listener(move |s, _, w, cx| {
            cx.stop_propagation();
            s.command(c, w, cx);
        }))
    }
}
