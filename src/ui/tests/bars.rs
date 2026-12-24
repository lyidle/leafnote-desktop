use super::*;

#[gpui_kit::test]
fn platform_caption_and_ordered_window_controls(cx: &mut TestAppContext) {
    for (sticky, width, height) in [
        (false, 1180., 745.),
        (false, 800., 544.),
        (true, 604., 514.),
        (true, 426., 286.),
    ] {
        let mut desk = Desk::sized(cx, sticky, width, height);
        let caption = desk.bounds("window-caption");
        if sticky || cfg!(target_os = "macos") {
            let midpoint: f32 = caption.center().x.into();
            assert!(
                (midpoint - width / 2.).abs() <= 1.,
                "{caption:?} at {width}"
            );
            assert!(desk.position("sticky-divider").is_none());
        }
        if sticky {
            let pin = desk.bounds("pin");
            assert!(desk.bounds("main-window").right() < pin.left());
            assert!(pin.right() < caption.left());
            assert!(desk.position("new-sticky").is_none());
            for id in ["title-language", "select-language", "settings"] {
                assert!(
                    desk.position(id).is_none(),
                    "{id} should stay in the main window"
                );
            }
            let theme = desk.bounds("theme");
            assert!(caption.right() <= theme.left());
            #[cfg(windows)]
            assert!(theme.right() < desk.bounds("caption-divider").left());
            continue;
        } else {
            desk.bounds("new-sticky");
        }
        let lang = desk.bounds("title-language");
        let mode = desk.bounds("theme");
        let settings = desk.bounds("settings");
        assert!(caption.right() < lang.left() && lang.right() <= mode.left());
        assert!(mode.right() <= settings.left());
        assert_eq!(
            lang.size,
            size(
                px(if cfg!(windows) && width < 550. {
                    24.
                } else {
                    30.
                }),
                px(30.)
            )
        );
        #[cfg(windows)]
        {
            let divider = desk.bounds("caption-divider");
            assert!(divider.left() > settings.right());
            assert!(divider.right() <= px(width - 102.));
            if !sticky {
                let line = desk.bounds("sticky-divider");
                let new = desk.bounds("new-sticky");
                assert_eq!(caption.left(), px(10.));
                assert!(caption.size.width > px(45.));
                assert_eq!(line.size, size(px(1.), px(16.)));
                assert_eq!(line.left() - caption.right(), px(10.));
                assert_eq!(new.left() - line.right(), px(10.));
                assert_eq!(new.size, size(px(30.), px(30.)));
                assert!(lang.left() - new.right() > px(300.));
                desk.click("settings");
                assert_eq!(desk.bounds("window-caption"), caption);
                assert_eq!(desk.bounds("sticky-divider"), line);
                assert_eq!(desk.bounds("new-sticky"), new);
                assert_eq!(desk.bounds("title-language"), lang);
                assert_eq!(desk.bounds("settings"), settings);
            }
        }
    }
}

#[cfg(windows)]
#[gpui_kit::test]
fn new_sticky_only_responds_inside_its_button(cx: &mut TestAppContext) {
    use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent, PlatformInput};
    let mut desk = Desk::sized(cx, false, 800., 544.);
    let windows = |_: &Room, cx: &App| cx.windows().len();
    for settings in [false, true] {
        if settings {
            desk.click("settings");
        }
        let initial = desk.get(windows);
        let button = desk.bounds("new-sticky").center();
        let mut blank = button;
        blank.x = px(400.);
        for position in [
            desk.bounds("window-caption").center(),
            desk.bounds("sticky-divider").center(),
            blank,
            button,
        ] {
            let hit = position == button;
            let press = desk.window.update(|w, cx| {
                w.simulate_mouse_move(position, cx);
                w.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        position,
                        button: MouseButton::Left,
                        click_count: 1,
                        ..Default::default()
                    }),
                    cx,
                )
            });
            // Empty areas bubble through TitleBar before Room takes focus.
            // Taking focus also sets default_prevented, so only test it on the button.
            assert_eq!(press.propagate, !hit, "at {position:?}");
            let mut release = position;
            if hit {
                assert!(press.default_prevented);
                release.x += px(1.);
                desk.window.simulate_event(MouseMoveEvent {
                    position: release,
                    pressed_button: Some(MouseButton::Left),
                    ..Default::default()
                });
            }
            desk.window
                .simulate_mouse_up(release, MouseButton::Left, Default::default());
            desk.draw();
            assert_eq!(desk.get(windows), initial + usize::from(hit));
        }
    }
    assert!(desk.get(|room, _| room.preferences.is_some()));
}

#[gpui_kit::test]
fn settings_offer_independent_locations_and_rollback_on_cancel(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx, false);
    let base = crate::storage::normal_path(desk._tmp.path()).unwrap();
    let library = base.join("Writing");
    fs::create_dir(&library).unwrap();
    desk.click("settings");
    let group = desk.bounds("startup-choices");
    row_inside(
        &mut desk,
        group,
        &["boot-Off", "boot-Standard", "boot-Early"],
    );
    let gap = px(1.);
    let inset = px(3.);
    assert_eq!(
        group.size,
        size(
            px(50. + 72. + 104.) + gap * 2. + inset * 2.,
            px(30.) + inset * 2.
        )
    );
    desk.window.simulate_resize(size(px(800.), px(544.)));
    desk.draw();
    let narrow = desk.bounds("startup-choices");
    assert_eq!(narrow.size, group.size);
    assert!(narrow.right() < px(800.) && narrow.left() > px(181.));
    let mut left = narrow.left() + inset;
    for (id, width) in [
        ("boot-Off", 50.),
        ("boot-Standard", 72.),
        ("boot-Early", 104.),
    ] {
        let button = desk.bounds(id);
        assert_eq!(button.left(), left);
        assert_eq!(button.top(), narrow.top() + inset);
        assert_eq!(button.size, size(px(width), px(30.)));
        left = button.right() + gap;
    }
    desk.click("prefs-Storage");
    desk.bounds("export-settings");
    desk.click("storage-location");
    desk.bounds("change-home");
    desk.bounds("change-prefs");
    desk.act(|s, w, cx| s.switch_folder(library.clone(), w, cx));
    let previous = desk.get(|s, cx| s.book.read(cx).store.root.clone());
    let show = |s: &mut Room, _: &mut Window, cx: &mut super::super::Cx| {
        s.dialog = Some(Dialog::ChangeData(base.clone()));
        cx.notify();
    };
    desk.act(show);
    desk.click("cancel");
    assert_eq!(
        desk.get(|s, cx| s.book.read(cx).store.root.clone()),
        previous
    );
    assert!(!base.join("LeafNote Data").exists());
    desk.act(show);
    desk.click("confirm");
    assert_eq!(
        desk.get(|s, cx| s.book.read(cx).store.root.clone()),
        base.join("LeafNote Data")
    );
    assert_eq!(desk.get(|s, cx| s.book.read(cx).folder.clone()), library);
    assert!(base.join("LeafNote Data/leafnote.db").is_file());
}

#[gpui_kit::test]
fn path_drafts_only_apply_on_request(cx: &mut TestAppContext) {
    use gpui_kit::ClipboardItem;
    let mut d = Desk::sized(cx, false, 800., 544.);
    let base = crate::storage::normal_path(d._tmp.path()).unwrap();
    let library = base.join("个人 笔记");
    fs::create_dir(&library).unwrap();
    let original = d.get(|s, cx| s.book.read(cx).folder.clone());
    let paste = |d: &mut Desk, id, path: &std::path::Path| {
        d.click(id);
        d.window.update(|_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()))
        });
        d.key("ctrl-a ctrl-v");
    };
    d.click("settings");
    assert!(d.position("path-home").is_none());
    d.click("prefs-Storage");
    d.click("storage-location");
    for (id, choose, apply) in [
        ("path-home", "change-home", "apply-home"),
        ("path-prefs", "change-prefs", "apply-prefs"),
    ] {
        let input = d.bounds(id);
        let pick = d.bounds(choose);
        assert!(input.size.width > px(160.) && input.right() < pick.left());
        assert_eq!(input.center().y, pick.center().y);
        assert!(pick.right() < d.bounds(apply).left() && d.bounds(apply).right() < px(800.));
    }
    paste(&mut d, "path-home", std::path::Path::new("relative"));
    assert!(d.position("error-home").is_some());
    paste(&mut d, "path-home", &library);
    assert!(d.position("error-home").is_none());
    d.key("tab");
    assert_eq!(d.get(|s, cx| s.book.read(cx).folder.clone()), original);
    d.click("prefs-Basics");
    assert!(d.position("reset-home").is_none());
    d.click("prefs-Storage");
    d.bounds("reset-home");
    d.click("apply-home");
    assert_eq!(d.get(|s, cx| s.book.read(cx).folder.clone()), library);
    paste(&mut d, "path-prefs", &base);
    d.key("enter");
    let target = base.join(crate::storage::location::FOLDER);
    assert!(!target.exists() && d.get(|s, _| s.dialog.is_none()));
    d.key("ctrl-a ctrl-c");
    let text = d
        .window
        .update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
    assert_eq!(text, target.to_string_lossy());
    d.click("apply-prefs");
    assert!(d.get(|s, _| matches!(&s.dialog, Some(Dialog::ChangeData(p)) if p == &base)));
    let activate = |d: &mut Desk| {
        // GPUI click handlers activate on key-up. simulate_keystrokes only sends key-down.
        let keystroke = d.window.update(|_, cx| {
            gpui_kit::Keystroke::parse_with_os("enter", cx.platform_info().os).unwrap()
        });
        d.window.simulate_keystrokes("enter");
        d.window.simulate_event(gpui_kit::KeyUpEvent { keystroke });
        d.draw();
    };
    d.key("tab tab tab");
    activate(&mut d);
    assert!(d.get(|s, _| s.dialog.is_none()));
    assert!(!target.exists());
    d.click("apply-prefs");
    d.key("shift-tab");
    activate(&mut d);
    assert_eq!(d.get(|s, cx| s.book.read(cx).store.root.clone()), target);
    assert_eq!(d.get(|s, cx| s.book.read(cx).folder.clone()), library);
    assert!(d.position("reset-prefs").is_none());
}

fn row_inside(desk: &mut Desk, parent: Bounds<Pixels>, ids: &[&'static str]) {
    let mut left = parent.left();
    for &id in ids {
        let rect = desk.bounds(id);
        assert!(
            rect.left() >= left && rect.right() <= parent.right() && rect.size.width > px(0.),
            "{id} {rect:?}, left {left:?}, in {parent:?}"
        );
        assert!(
            rect.top() >= parent.top() && rect.bottom() <= parent.bottom(),
            "{id} {rect:?} in {parent:?}"
        );
        left = rect.right();
    }
}

fn check_short(desk: &mut Desk) -> (Bounds<Pixels>, Pixels) {
    let bar = desk.bounds("document-status");
    // GPUI reports the content box, excluding the 1 px top rule.
    assert_eq!(bar.size.height, px(32.));
    assert_eq!(desk.bounds("markdown").bottom() + px(1.), bar.top());
    row_inside(desk, bar, &["save-state", "word-count", "file-format"]);
    let count = desk.bounds("word-count");
    let format = desk.bounds("file-format");
    assert_eq!(count.size.height, format.size.height);
    assert_eq!(count.top(), format.top());
    assert_eq!(bar.right() - format.right(), px(14.));
    assert_eq!(desk.bounds("save-state").left() - bar.left(), px(27.));
    (bar, count.size.width)
}

#[gpui_kit::test]
fn shared_note_uses_the_same_status_row_through_edit_save_and_view_changes(
    cx: &mut TestAppContext,
) {
    let mut main = Desk::new(cx, false);
    main.key("ctrl-n");
    let mut sticky = main.float_current(cx);
    let (a, initial) = check_short(&mut main);
    let (b, _) = check_short(&mut sticky);
    sticky.write(&"行囊".repeat(85));
    main.draw();
    let (a2, count_a) = check_short(&mut main);
    let (b2, count_b) = check_short(&mut sticky);
    assert_eq!((a, b), (a2, b2));
    assert!(count_a > initial);
    assert_eq!(count_a, count_b);
    for desk in [&mut main, &mut sticky] {
        assert!(desk.get(|s, cx| s.doc().unwrap().read(cx).dirty));
    }
    sticky.click("save");
    main.draw();
    for (desk, bounds) in [(&mut main, a), (&mut sticky, b)] {
        assert!(!desk.get(|s, cx| s.doc().unwrap().read(cx).dirty));
        for mode in ["mode-Preview", "mode-Edit", "mode-Live"] {
            desk.click(mode);
            assert_eq!(check_short(desk), (bounds, count_a));
        }
    }
}

#[gpui_kit::test]
fn sticky_actions_match_the_workspace_and_stay_on_one_line(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, true);
    for width in [426., 509., 510., 604., 824., 825.] {
        d.window.simulate_resize(size(px(width), px(286.)));
        d.draw();
        let (bar, _) = check_short(&mut d);
        let toolbar = Bounds::new(
            gpui_kit::point(bar.left(), d.bounds("markdown").top() - px(52.)),
            size(bar.size.width, px(52.)),
        );
        row_inside(
            &mut d,
            toolbar,
            &[
                "sticky-new",
                "sticky-open",
                "save",
                "find",
                "gallery",
                "mode-Edit",
                "mode-Live",
                "mode-Preview",
            ],
        );
        for id in ["sticky-new", "sticky-open"] {
            assert_eq!(d.bounds(id).size, size(px(30.), px(30.)));
        }
        assert_eq!(
            d.bounds("mode-Live").size.height,
            d.bounds("save").size.height
        );
        d.click("find");
        d.bounds("find-close");
        d.click("find-close");
        assert_eq!(check_short(&mut d).0, bar);
    }
}

#[cfg(windows)]
#[gpui_kit::test]
fn narrow_sticky_uses_free_space_for_long_titles(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, true, 426., 286.);
    let file = d.get(|s, cx| {
        s.book
            .read(cx)
            .folder
            .join("New sticky note with a long name.md")
    });
    fs::write(&file, "text").unwrap();
    d.act(|s, w, cx| s.open(file, w, cx));
    let caption = d.bounds("window-caption");
    assert!(caption.size.width > px(120.), "{caption:?}");
    assert!(d.bounds("pin").right() < caption.left());
    assert!(caption.right() <= d.bounds("theme").left());
}

#[gpui_kit::test]
fn narrow_status_prioritizes_save_progress_and_word_count(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, true, 426., 286.);
    let file = d.get(|s, cx| s.book.read(cx).folder.join("长篇.md"));
    fs::write(&file, "- [ ] 准备登山的清单和地图\n".repeat(16_000)).unwrap();
    d.act(|s, w, cx| s.open(file, w, cx));
    d.click("next-page");
    for width in [426., 551., 552., 604.] {
        d.window.simulate_resize(size(px(width), px(286.)));
        d.draw();
        let bar = d.bounds("document-status");
        assert_eq!(bar.size.height, px(32.));
        row_inside(
            &mut d,
            bar,
            &[
                "save-state",
                "prev-page",
                "page-position",
                "next-page",
                "word-count",
            ],
        );
        assert!(d.bounds("page-position").size.width > px(45.));
        assert_eq!(d.position("file-format").is_some(), width >= 552.);
    }
    d.click("prev-page");
    assert!(d.position("prev-page").is_none());
}
