//! Native GPUI visual regression tour. Enabled only in debug builds with --features qa.
//! All files, including generated notes and settings, live in a private temp tree.
mod documents;
mod edges;
pub(crate) mod idle;
mod scene;
use super::*;
#[cfg(not(target_os = "linux"))]
pub(crate) use scene::tap;
use settings::Page;
use std::fs;

pub(crate) fn dest() -> PathBuf {
    // Keep a tour in its starting language's folder even when the tour
    // exercises a live change of language in Settings.
    static DEST: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DEST.get_or_init(|| {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/qa");
        let base = match std::env::var("LEAFNOTE_QA_RUN") {
            Ok(run)
                if !run.is_empty()
                    && run.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') =>
            {
                base.join(run)
            }
            _ => base,
        };
        match crate::i18n::tag() {
            "zh-CN" => base,
            tag => base.join(tag),
        }
    })
    .clone()
}
pub fn is_enabled() -> bool {
    std::env::args().any(|arg| arg == "--snapshots")
}
pub fn screens() -> Result<()> {
    fs::create_dir_all(dest())?;
    let tmp = tempfile::tempdir_in(dest())?;
    let (store, mut cfg) = Store::open(tmp.path().join("state"))?;
    cfg.profiles[0].mode = crate::domain::appearance::Mode::Light;
    cfg.profiles[1].mode = crate::domain::appearance::Mode::Light;
    if let Ok(case) = std::env::var("LEAFNOTE_QA_IDLE") {
        let paths = idle::sample(&case, &store.notes)?;
        run(
            store,
            cfg,
            paths,
            matches!(case.as_str(), "sticky" | "pictures" | "folded" | "restored"),
            false,
        );
        return Ok(());
    }
    let sample = documents::example();
    let nested = store.notes.join(sample.folder);
    fs::create_dir_all(&nested)?;
    for (n, name) in sample.names.iter().take(3).enumerate() {
        let folder = if n == 0 { &nested } else { &store.notes };
        fs::write(
            folder.join(name),
            format!("## {}\n", name.trim_end_matches(".md")),
        )?;
    }
    scene::samples(&store.notes)?;
    fs::write(store.notes.join(sample.names[3]), sample.page)?;
    run(store, cfg, vec![], false, false);
    drop(tmp);
    Ok(())
}
// Hidden Win32 windows defer their requested placement until first show.
// Size the client explicitly without making the window visible or active.
#[cfg(windows)]
pub(crate) fn size_hidden(w: &mut Window, target: Size<Pixels>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::*,
    };
    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(w).unwrap().as_raw() else {
        unreachable!()
    };
    let hwnd = handle.hwnd.get() as HWND;
    let device = |p: Pixels| (f32::from(p) * w.scale_factor()).round() as i32;
    let mut frame = RECT::default();
    let mut client = RECT::default();
    // Only the hidden test window owned by this process is touched.
    unsafe {
        assert_eq!(IsWindowVisible(hwnd), 0);
        assert_ne!(GetWindowRect(hwnd, &mut frame), 0);
        assert_ne!(GetClientRect(hwnd, &mut client), 0);
        assert_ne!(
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                device(target.width) + frame.right - frame.left - client.right,
                device(target.height) + frame.bottom - frame.top - client.bottom,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE
            ),
            0
        );
    }
}

#[cfg(not(windows))]
pub(crate) fn size_hidden(w: &mut Window, target: Size<Pixels>) {
    w.resize(target);
}

pub(super) fn capture(room: &mut Room, w: &mut Window, cx: &mut Cx) {
    use Page::*;
    let sticky = room.sticky;
    let target = if sticky {
        size(px(604.), px(514.))
    } else {
        size(px(1216.), px(782.))
    };
    size_hidden(w, target);
    match std::env::var("LEAFNOTE_QA_IDLE").as_deref() {
        #[cfg(windows)]
        Ok(case @ ("folded" | "restored")) => {
            let restore = case == "restored";
            idle::capture(w, cx, move |n, room, w, cx| match n {
                1 => room.park_for_sample(w, cx),
                2 if restore => room.unfold(w, cx),
                3 => assert_ne!(room.dock.hidden(), restore),
                _ => {}
            });
            return;
        }
        Ok(_) => return idle::capture(w, cx, |_, _, _, _| {}),
        Err(_) => {}
    }
    let names: &[&str] = if sticky {
        &[
            "sticky",
            "sticky-text",
            "sticky-picker",
            "sticky-tiles",
            "sticky-sort",
            "sticky-compact",
            "sticky-compact-sort",
            "sticky-dark",
        ]
    } else {
        &[
            "welcome",
            "title-languages",
            "title-language-selected",
            "live",
            "tiles",
            "wide-tiles",
            "sorting",
            "preview",
            "editor",
            "gallery",
            "missing",
            "files",
            "replace",
            "search",
            "import",
            "general",
            "language-switch",
            "theme",
            "color-picker",
            "color-formats",
            "color-rgb",
            "color-dark",
            "color-compact",
            "color-custom",
            "space",
            "callouts",
            "code",
            "keys",
            "data",
            "paths",
            "storage-space",
            "associations",
            "library-settings",
            "plugins",
            "about",
            "dark",
            "nested",
            "scrollbars",
            "code-auto",
            "code-languages",
            "code-suggest",
            "message-success",
            "paste-ready",
            "paste-html",
            "inline-unsaved",
            "undo-html",
        ]
    };
    cx.spawn_in(w, async move |this, cx| {
        #[cfg(not(target_os = "linux"))]
        if !sticky {
            cx.update(|_, cx| super::tray::capture(dest(), cx))
                .unwrap()
                .await;
        }
        use crate::i18n::Language;
        let original = i18n::tag();
        let picked = if original == "en" {
            Language::Japanese
        } else {
            Language::English
        };
        for &name in names {
            // Drive the real palette controls inside this hidden window.
            let _ = cx.update(|w, cx| match name {
                "title-languages" => tap_control("title-language", w, cx),
                "title-language-selected" => {
                    tap_control(&format!("lang-{}", picked as usize), w, cx);
                }
                "color-picker" => {
                    w.draw(cx).clear(cx);
                    tap_control("color-action-0-0", w, cx);
                }
                "color-formats" => {
                    tap_control("preview-color-1", w, cx);
                    w.draw(cx).clear(cx);
                    w.render_to_image()
                        .unwrap()
                        .save(dest().join("theme-swatch.png"))
                        .unwrap();
                    tap_control("preview-color-1", w, cx);
                    w.draw(cx).clear(cx);
                    tap_control("fmt-1", w, cx);
                }
                "color-rgb" => tap_control("fmt-2", w, cx),
                "color-dark" => tap_control("mode-Dark", w, cx),
                "color-compact" => {
                    tap_control("cancel-look", w, cx);
                    size_hidden(w, size(px(800.), px(544.)));
                    w.bounds_changed(cx);
                }
                "color-custom" => tap_control("new-color", w, cx),
                "code-languages" => tap_control("language-2", w, cx),

                "sorting" => scene::tap(w, cx, 59., 147.),
                "sticky-sort" => scene::tap(w, cx, f32::from(w.viewport_size().width) - 155., 98.),
                "sticky-compact-sort" => {
                    scene::tap(w, cx, f32::from(w.viewport_size().width) - 59., 54.)
                }
                "preview" => scene::tap(w, cx, 4., 59.),
                "sticky-compact" | "sticky-dark" => {
                    scene::tap(w, cx, 4., 61.);
                    size_hidden(
                        w,
                        if name == "sticky-compact" {
                            size(px(426.), px(286.))
                        } else {
                            target
                        },
                    );
                }
                _ => {}
            });
            let wait = match name {
                "gallery" => 2750,
                "sticky-picker" => 1000,
                "live" | "dark" | "color-dark" | "sticky-dark" => 840,
                "scrollbars" => 1350,
                _ => 410,
            };
            // A hidden verification window may not receive display callbacks.
            // Draw through GPUI before capture, including a pass for lazy assets.
            for delay in [wait / 3, wait - wait / 3] {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                if cx
                    .update(|w, cx| {
                        if name == names[0] || matches!(name, "sticky-compact" | "sticky-dark") {
                            w.bounds_changed(cx);
                        }
                        w.draw(cx).clear(cx);
                    })
                    .is_err()
                {
                    return;
                }
            }
            if name == "message-success" {
                // The root measures and animates a toast after receiving it on
                // a deferred frame. Hidden windows have no display callbacks.
                for _ in 0..10 {
                    cx.background_executor()
                        .timer(Duration::from_millis(45))
                        .await;
                    cx.update(|w, cx| w.draw(cx).clear(cx)).unwrap();
                }
            }
            if name == "welcome" {
                cx.update(|w, cx| {
                    super::reveal::samples::rapid_switch(
                        &this.upgrade().unwrap(),
                        &dest(),
                        w,
                        cx,
                        |w, cx| tap_control("theme", w, cx),
                    );
                })
                .unwrap();
            }
            if matches!(name, "live" | "sticky-picker") {
                let sort = this
                    .update(cx, |s, cx| {
                        let cfg = &s.book.read(cx).config;
                        let old = (cfg.sort, cfg.descending);
                        s.sort_by(crate::storage::index::Sort::Manual, false, cx);
                        old
                    })
                    .unwrap();
                cx.update(|w, cx| {
                    w.draw(cx).clear(cx);
                    let bounds = cx.global::<positions::Positions>().0
                        [&w.window_handle().window_id()]["file-1"];
                    w.simulate_mouse_move(bounds.center(), cx);
                    w.draw(cx).clear(cx);
                    w.draw(cx).clear(cx);
                    let file = if sticky {
                        "sticky-file-hover.png"
                    } else {
                        "file-hover.png"
                    };
                    w.render_to_image()
                        .unwrap()
                        .save(dest().join(file))
                        .unwrap();
                    w.simulate_mouse_move(point(px(12.), px(10.)), cx);
                    if !sticky {
                        tap_control("batch-start", w, cx);
                        w.draw(cx).clear(cx);
                        tap_control("batch-all", w, cx);
                        w.draw(cx).clear(cx);
                        w.render_to_image()
                            .unwrap()
                            .save(dest().join("library-batch.png"))
                            .unwrap();
                        tap_control("batch-end", w, cx);
                        w.draw(cx).clear(cx);
                    }
                })
                .unwrap();
                this.update(cx, |s, cx| s.sort_by(sort.0, sort.1, cx))
                    .unwrap();
                cx.update(|w, cx| w.draw(cx).clear(cx)).unwrap();
            }
            if name == "general" {
                use crate::domain::settings::MotionMode;
                use crate::ui::font::{Typeface, family};
                cx.update(|w, cx| {
                    assert_eq!(family(cx), "LXGW WenKai");
                    let before = cx.text_system().resolve_font(&gpui_kit::font(family(cx)));
                    tap_control("interface-mochi-mono", w, cx);
                    w.draw(cx).clear(cx);
                    assert_eq!(family(cx), "Mochi Mono");
                    assert_ne!(
                        before,
                        cx.text_system().resolve_font(&gpui_kit::font(family(cx)))
                    );
                    w.render_to_image()
                        .unwrap()
                        .save(dest().join("font-mochi.png"))
                        .unwrap();
                })
                .unwrap();
                this.update(cx, |s, cx| {
                    assert_eq!(s.book.read(cx).config.typeface, Typeface::MochiMono);
                })
                .unwrap();
                cx.update(|w, cx| {
                    tap_control("interface-wen-kai", w, cx);
                    w.draw(cx).clear(cx);
                    assert_eq!(family(cx), "LXGW WenKai");
                })
                .unwrap();
                for (id, mode) in [
                    ("motion-off", MotionMode::Off),
                    ("motion-system", MotionMode::System),
                    ("motion-on", MotionMode::On),
                ] {
                    cx.update(|w, cx| {
                        tap_control(id, w, cx);
                        w.draw(cx).clear(cx);
                        if mode != MotionMode::System {
                            assert_eq!(cx.reduce_motion(), mode == MotionMode::Off);
                        }
                    })
                    .unwrap();
                    this.update(cx, |s, cx| {
                        assert_eq!(s.book.read(cx).config.motion_mode, mode)
                    })
                    .unwrap();
                }
            }
            if matches!(name, "code" | "keys" | "data" | "paths") {
                cx.update(|w, cx| {
                    size_hidden(w, size(px(800.), px(544.)));
                    w.bounds_changed(cx);
                    w.draw(cx).clear(cx);
                    if name == "code" {
                        tap_control("new-code", w, cx);
                        w.draw(cx).clear(cx);
                    }
                    w.render_to_image()
                        .unwrap()
                        .save(dest().join(format!("{name}-compact.png")))
                        .unwrap();
                    if name == "code" {
                        tap_control("mode-Dark", w, cx);
                        w.draw(cx).clear(cx);
                        w.render_to_image()
                            .unwrap()
                            .save(dest().join("code-dark.png"))
                            .unwrap();
                        tap_control("cancel-code", w, cx);
                        w.draw(cx).clear(cx);
                        tap_control("mode-Light", w, cx);
                    }
                    size_hidden(w, target);
                    w.bounds_changed(cx);
                    w.draw(cx).clear(cx);
                    if name == "code" {
                        tap_control("color-action-0-0", w, cx);
                        w.draw(cx).clear(cx);
                        w.render_to_image()
                            .unwrap()
                            .save(dest().join("code-editor.png"))
                            .unwrap();
                        tap_control("color-Keyword", w, cx);
                        w.draw(cx).clear(cx);
                        w.render_to_image()
                            .unwrap()
                            .save(dest().join("code-swatch.png"))
                            .unwrap();
                        tap_control("color-Keyword", w, cx);
                        w.draw(cx).clear(cx);
                        tap_control("cancel-code", w, cx);
                        w.draw(cx).clear(cx);
                    }
                })
                .unwrap();
            }
            let step = this.update_in(cx, move |s, w, cx| {
                let frame = w.render_to_image().expect("render a window");
                frame
                    .save(dest().join(format!("{name}.png")))
                    .expect("write sample");
                eprintln!("rendered {name} / {} x {}", frame.width(), frame.height());
                if matches!(
                    name,
                    "files"
                        | "live"
                        | "preview"
                        | "dark"
                        | "sticky-text"
                        | "sticky-dark"
                        | "nested"
                        | "scrollbars"
                ) {
                    let (_, dark) = s.ink(w, cx);
                    let p = &s.book.read(cx).config.profiles[usize::from(sticky)];
                    let color =
                        p.callouts.iter().find(|c| c.key == "tip").unwrap().colors[dark as usize];
                    scene::check_callout(&frame, color);
                }
                match name {
                    "title-languages" => {
                        assert_eq!(s.book.read(cx).config.language, Language::System);
                    }
                    "title-language-selected" => {
                        assert_eq!(s.book.read(cx).config.language, picked);
                        assert_ne!(i18n::tag(), original);
                        assert_eq!(&*component::locale(), i18n::tag());
                        s.change_language(Language::System, w, cx);
                        assert_eq!(i18n::tag(), original);
                    }
                    "welcome" => {
                        let folder = s.book.read(cx).folder.clone();
                        let demo = documents::example();
                        s.open(folder.join(demo.names[2]), w, cx);
                        s.open(folder.join(demo.folder).join(demo.names[0]), w, cx);
                        s.open(folder.join(demo.names[3]), w, cx);
                    }
                    "live" | "sticky-picker" => s.command(Cmd::Layout, w, cx),
                    "tiles" => s.sidebar.width = 470.,
                    "sticky-tiles" | "wide-tiles" => {
                        if !sticky {
                            s.sidebar.width = 264.;
                        }
                        s.command(Cmd::Layout, w, cx);
                    }
                    "sticky-sort" | "sticky-compact" => (),
                    "sorting" => s.command(Cmd::Preview, w, cx),
                    "preview" => s.command(Cmd::Edit, w, cx),
                    "editor" => s.command(Cmd::Gallery, w, cx),
                    "gallery" => s.command(Cmd::EarlierImage, w, cx),
                    "missing" => {
                        s.end_gallery(w, cx);
                        s.command(Cmd::Live, w, cx);
                        let sub = s.book.read(cx).folder.join(documents::example().folder);
                        s.enter_folder(sub, w, cx);
                    }
                    "files" => {
                        s.parent_folder(w, cx);
                        s.show_find(Cmd::Replace, w, cx);
                        let q = match i18n::tag() {
                            "en" => "camera",
                            "ja" => "カメラ",
                            _ => "相机",
                        };
                        s.finder
                            .as_ref()
                            .unwrap()
                            .update(cx, |field, cx| field.set_value(q, w, cx));
                        s.preview_find(w, cx);
                    }
                    "replace" => {
                        s.close_find(w, cx);
                        s.full_search(w, cx);
                        let q = match i18n::tag() {
                            "en" => "camera",
                            "ja" => "カメラ",
                            _ => "相机",
                        };
                        s.sidebar
                            .search
                            .as_ref()
                            .unwrap()
                            .update(cx, |field, cx| field.set_value(q, w, cx));
                        s.update_search(w, cx);
                    }
                    "search" => {
                        s.end_search(w, cx);
                        let dir = dest().join(documents::example().folder);
                        fs::create_dir_all(&dir).unwrap();
                        for title in documents::example().names {
                            fs::write(dir.join(title), documents::example().page).unwrap();
                        }
                        s.preview_import(
                            storage::manage::incoming::SourceSet::Directory(dir),
                            w,
                            cx,
                        );
                    }
                    "import" => {
                        assert!(matches!(s.dialog, Some(Dialog::Import(_))));
                        s.dismiss(w, cx);
                        s.book.update(cx, |b, cx| b.rebuild(false, cx));
                        s.settings_for(0, w, cx);
                    }
                    "general" => {
                        use crate::i18n::Language;
                        let next = match i18n::tag() {
                            "en" => Language::Japanese,
                            "ja" => Language::Chinese,
                            _ => Language::English,
                        };
                        use crate::{domain::appearance::Callout, i18n::Message};
                        let builtin = Callout::new("tip", "提示", 0, 0);
                        let custom = Callout::new("private", "提示", 0, 0);
                        let problem = Message::new("仅支持 UTF-8 文本，请先转换文件编码");
                        let hit = find::Status::Result {
                            hit: Some((1, 3)),
                            local: true,
                        };
                        let previous = (
                            problem.to_string(),
                            hit.text(),
                            builtin.display_label().to_owned(),
                        );
                        let extensions = || platform::associations::label(index::EXTENSIONS);
                        let original_types = extensions();
                        let path = s.current_path();
                        s.change_language(next, w, cx);
                        assert_eq!(s.current_path(), path);
                        assert_eq!(extensions(), original_types);
                        assert_eq!(custom.display_label(), "提示");
                        assert_ne!(previous.0, problem.to_string());
                        assert_ne!(previous.1, hit.text());
                        assert_ne!(previous.2, builtin.display_label());
                        assert_eq!(s.book.read(cx).config.language, next);
                        assert_eq!(&*component::locale(), i18n::tag());
                    }
                    "language-switch" => {
                        use crate::i18n::Language;
                        s.book.update(cx, |b, cx| b.persist(cx));
                        let book = s.book.read(cx);
                        let saved =
                            storage::profile::load(&book.store.root.join(storage::database::NAME))
                                .unwrap()
                                .unwrap();
                        assert_eq!(saved.language, book.config.language);
                        assert_ne!(saved.language, Language::System);
                        let before = i18n::tag();
                        s.change_language(Language::System, w, cx);
                        assert_ne!(before, i18n::tag());
                        assert_eq!(&*component::locale(), i18n::tag());
                        eprintln!(
                            "language {} -> {before} -> {} persisted",
                            i18n::tag(),
                            i18n::tag()
                        );
                        s.preferences.as_mut().unwrap().page = Theme;
                    }
                    "theme" | "color-picker" | "color-formats" | "color-rgb" => (),
                    "color-dark" => {
                        assert!(s.ink(w, cx).1);
                        assert!(!s.saved_ink(w, cx).1);
                    }
                    "color-compact" => assert!(!s.ink(w, cx).1),
                    "about" => {
                        s.command(Cmd::Settings, w, cx);
                        s.command(Cmd::Theme, w, cx);
                    }
                    "dark" => {
                        s.set_mode(0, crate::domain::appearance::Mode::Light, w, cx);
                        let folder = s.book.read(cx).folder.clone();
                        let path = folder.join("山间路线.md");
                        let text = include_str!("../../docs/nesting.md");
                        fs::write(&path, &text[text.find("## 清晨的路").unwrap()..]).unwrap();
                        s.open(path, w, cx);
                    }
                    "nested" => {
                        let folder = s.book.read(cx).folder.clone();
                        let path = scene::library(&folder).expect("write scrolling samples");
                        s.book.update(cx, |b, cx| b.rebuild(false, cx));
                        s.open(path, w, cx);
                    }
                    "scrollbars" => {
                        let folder = s.book.read(cx).folder.clone();
                        let path = folder.join("网页片段.md");
                        fs::write(
                            &path,
                            concat!(
                                "# 网页片段\n",
                                "查看 `lang` 属性和标题文字。\n",
                                "```\n",
                                "<!DOCTYPE html>\n",
                                "<html lang=\"zh-CN\">\n",
                                "  <head>\n",
                                "    <meta charset=\"UTF-8\">\n",
                                "    <title>山间日记</title>\n",
                                "  </head>\n",
                                "  <body>\n",
                                "    <h1>Hello!</h1>\n",
                                "  </body>\n",
                                "</html>\n",
                                "```\n",
                                "\n"
                            ),
                        )
                        .unwrap();
                        s.open(path, w, cx);
                        s.command(Cmd::Live, w, cx);
                    }
                    "code-auto" => {
                        let note = s.current().unwrap().doc.read(cx);
                        assert!(!note.dirty);
                        let b = note.data.as_ref().unwrap();
                        assert_eq!(b.outline.language(0, &b.text), "html");
                    }
                    "code-languages" => {
                        let tab = s.current().unwrap();
                        let end = tab.doc.read(cx).data.as_ref().unwrap().text.len();
                        tab.editor.update(cx, |e, cx| {
                            assert!(e.choosing_language());
                            e.focus.focus(w, cx);
                            e.restore(crate::markdown::buffer::Sel::point(end), w, cx);
                            e.insert("```", w, cx);
                            e.replace_text_in_range(None, "h", w, cx);
                        });
                    }
                    "code-suggest" => {
                        let tab = s.current().unwrap();
                        tab.editor.update(cx, |e, cx| {
                            assert!(e.choosing_language());
                            e.command(Cmd::Undo, w, cx);
                            e.command(Cmd::Undo, w, cx);
                        });
                        s.command(Cmd::Save, w, cx);
                        edges::save(cx);
                    }
                    "message-success" => {
                        use gpui_kit::component::WindowExt;
                        assert_eq!(w.notifications(cx).len(), 1);
                        w.clear_notifications(cx);
                        let folder = s.book.read(cx).folder.clone();
                        let path = folder.join("页面示例.md");
                        fs::write(&path, "").unwrap();
                        s.book.update(cx, |b, _| b.config.auto_save = [false; 2]);
                        s.open(path, w, cx);
                        s.command(Cmd::Live, w, cx);
                    }
                    "paste-ready" => {
                        // Same text path as Ctrl+V, without using the desktop clipboard.
                        let snippet = concat!(
                            "<!DOCTYPE html>\r\n<html lang=\"zh-CN\">\r\n",
                            "  <head>\r\n    <meta charset=\"UTF-8\">\r\n",
                            "    <title>标题</title>\r\n  </head>\r\n",
                            "  <body>\r\n    <h1>Hello</h1>\r\n  </body>\r\n</html>"
                        );
                        s.current()
                            .unwrap()
                            .editor
                            .update(cx, |e, cx| e.paste_text(snippet, w, cx));
                    }
                    "paste-html" => {
                        let note = s.current().unwrap().doc.read(cx);
                        let data = note.data.as_ref().unwrap();
                        assert!(note.dirty);
                        assert_eq!(data.outline.language(0, &data.text), "html");
                        s.close_tab(s.active.unwrap(), w, cx);
                    }
                    "inline-unsaved" => {
                        assert_eq!(decision::current(cx), w.window_handle());
                    }
                    "undo-html" => {
                        let note = s.current().unwrap().doc.read(cx);
                        assert!(!note.dirty && note.data.as_ref().unwrap().text.is_empty());
                        s.command(Cmd::NewSticky, w, cx);
                    }
                    "sticky" => {
                        let controls =
                            &cx.global::<positions::Positions>().0[&w.window_handle().window_id()];
                        for id in ["title-language", "settings"] {
                            assert!(!controls.contains_key(id));
                        }
                        assert!(
                            controls.contains_key("sticky-new")
                                && controls.contains_key("sticky-open")
                        );
                        if let Some(active) = s.current() {
                            let sample = documents::example().sticky;
                            active.editor.update(cx, |e, cx| e.insert(sample, w, cx));
                        }
                    }
                    "sticky-text" => s.command(Cmd::Open, w, cx),
                    "sticky-compact-sort" => {
                        s.toggle_sidebar(w, cx);
                        s.command(Cmd::Theme, w, cx);
                    }
                    "sticky-dark" => {
                        // Request exit from the real tray handler with both workspaces hidden.
                        let book = s.book.clone();
                        book.update(cx, |b, _| b.config.auto_save = [false; 2]);
                        s.current().unwrap().editor.update(cx, |e, cx| {
                            e.insert(" *", w, cx);
                        });
                        cx.defer(move |cx| {
                            lifecycle::tray_action(&book, lifecycle::Action::Exit, cx)
                        });
                    }
                    _ => {
                        if name == "color-custom" {
                            assert!(s.cancel_scheme(w, cx));
                            size_hidden(w, target);
                            w.bounds_changed(cx);
                            s.settings_for(0, w, cx);
                            let b = s.book.read(cx);
                            assert_eq!(b.hints.count(), 4);
                            fs::write(b.folder.join("外部编辑.md"), "新增的一段正文").unwrap();
                        }
                        if name == "keys" {
                            let b = s.book.read(cx);
                            assert_eq!(b.hints.count(), 5);
                            let hits = crate::storage::index::search(
                                &b.entries,
                                "新增的一段",
                                true,
                                &Default::default(),
                                &b.hints,
                            );
                            assert_eq!(hits.len(), 1);
                            eprintln!("external edit -> automatic index update verified");
                        }
                        let p = s.preferences.as_mut().unwrap();
                        p.page = match name {
                            "color-custom" => Space,
                            "space" => Callouts,
                            "callouts" => Code,
                            "code" => Keys,
                            "keys" => Storage,
                            "data" => {
                                p.storage_tab = 1;
                                Storage
                            }
                            "paths" => {
                                p.storage_tab = 2;
                                Storage
                            }
                            "storage-space" => Associations,
                            "associations" => Library,
                            "library-settings" => Plugins,
                            _ => About,
                        };
                        p.invalidate();
                        if name == "storage-space" {
                            s.refresh_links(cx);
                        }
                    }
                }
                cx.notify();
            });
            if step.is_err() {
                break;
            }
            if name == "inline-unsaved" {
                cx.update(|w, cx| {
                    w.dispatch_event(
                        PlatformInput::KeyDown(KeyDownEvent {
                            keystroke: Keystroke::parse("escape").unwrap(),
                            is_held: false,
                            prefer_character_input: false,
                        }),
                        cx,
                    );
                })
                .unwrap();
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                this.update_in(cx, |s, w, cx| {
                    assert!(!decision::raise(cx));
                    s.current()
                        .unwrap()
                        .editor
                        .update(cx, |e, cx| e.command(Cmd::Undo, w, cx));
                })
                .unwrap();
            }
            if name == "sticky-dark" {
                let book = this.update(cx, |s, _| s.book.clone()).unwrap();
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
                let (prompt, main) = cx
                    .update(|w, cx| {
                        assert!(!tray::shown(w));
                        (
                            decision::current(cx),
                            book.read(cx).main.as_ref().unwrap().1,
                        )
                    })
                    .unwrap();
                main.update(cx, |_, w, _| assert!(!tray::shown(w))).unwrap();
                prompt
                    .update(cx, |_, w, cx| {
                        size_hidden(w, decision::preferred(cx));
                        w.bounds_changed(cx);
                        w.draw(cx).clear(cx);
                        w.render_to_image()
                            .unwrap()
                            .save(dest().join("unsaved.png"))
                            .unwrap();
                        w.dispatch_event(
                            PlatformInput::KeyDown(KeyDownEvent {
                                keystroke: Keystroke::parse("escape").unwrap(),
                                is_held: false,
                                prefer_character_input: false,
                            }),
                            cx,
                        );
                    })
                    .unwrap();
                cx.background_executor()
                    .timer(Duration::from_millis(130))
                    .await;
                main.update(cx, |_, w, _| assert!(!tray::shown(w))).unwrap();
                this.update_in(cx, |s, w, cx| {
                    assert!(!tray::shown(w));
                    assert!(s.current().unwrap().doc.read(cx).dirty);
                    assert_eq!(cx.windows().len(), 2);
                    eprintln!("tray prompt cancelled, both windows still hidden, edits preserved");
                    cx.quit();
                })
                .unwrap();
            }
        }
    })
    .detach();
}

pub(crate) fn tap_control(id: &str, w: &mut Window, cx: &mut App) {
    let at = cx.global::<positions::Positions>().0[&w.window_handle().window_id()][id].center();
    scene::tap(w, cx, f32::from(at.x), f32::from(at.y));
}
