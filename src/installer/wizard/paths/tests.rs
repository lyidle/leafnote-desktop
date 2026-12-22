use super::{
    Data, Draft, Install, Library, Path, PathBuf, Program, Step, Wizard, discovery, fs, storage,
};
use gpui_kit::{
    AppContext, ClipboardItem, Entity, TestAppContext, VisualTestContext, base::Root, point, px,
    size, test::TestWindowExt,
};

fn draw(window: &mut VisualTestContext) {
    for _ in 0..3 {
        window.run_until_parked();
        window.update(|w, cx| {
            w.simulate_next_frame(cx);
            w.render_frame(cx);
        });
    }
}

fn click(window: &mut VisualTestContext, id: &'static str) {
    let at = window
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .center();
    window.simulate_click(at, Default::default());
    draw(window);
}

fn keys(window: &mut VisualTestContext, sequence: &str) {
    let sequence = if cfg!(target_os = "macos") {
        sequence.replace("ctrl-", "cmd-")
    } else {
        sequence.to_owned()
    };
    window.simulate_keystrokes(&sequence);
    draw(window);
}

fn fixture(cx: &mut TestAppContext, base: &Path) -> (Entity<Wizard>, VisualTestContext) {
    cx.update(gpui_kit::init);
    let initial = base.join("Apps/LeafNote/data");
    let program = base.join("Apps").join("LeafNote");
    let spec = Install {
        dir: program.clone(),
        ..Install::suggested().unwrap()
    };
    let mut view = None;
    let handle = cx.open_window(size(px(714.), px(539.)), |w, cx| {
        let wizard = cx.new(|cx| Wizard {
            paths: Some(Draft::new(&spec, program.clone(), initial.clone(), w, cx)),
            spec,
            profile: None,
            choices: Default::default(),
            messages: Default::default(),
            checking: None,
            existing: Vec::new(),
            remove: false,
            selection: Default::default(),
            #[cfg(target_os = "macos")]
            release: Default::default(),
            force_delay: None,
            instance: None,
            step: Step::Options,
            saving_language: false,
            error: None,
            bytes: 0,
            transition: Default::default(),
        });
        view = Some(wizard.clone());
        Root::new(wizard, w, cx)
    });
    let view = view.unwrap();
    let mut window = VisualTestContext::from_window(handle.into(), cx);
    window.update(|w, cx| {
        cx.set_reduce_motion(true);
        w.activate_window();
    });
    window.simulate_scale_factor_change(1.5);
    draw(&mut window);
    (view, window)
}

#[gpui_kit::test]
fn detection_lists_distinct_copies_without_selecting_or_overwriting_them(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let base = storage::normal_path(temp.path()).unwrap();
    let (view, mut window) = fixture(cx, &base);
    let paths = [
        base.join("已安装 A").join("LeafNote"),
        base.join("別の場所").join("LeafNote"),
    ];
    window.update(|_, cx| {
        view.update(cx, |s, cx| {
            s.step = Step::Welcome;
            s.existing = paths
                .iter()
                .enumerate()
                .map(|(index, dir)| discovery::Existing {
                    dir: dir.clone(),
                    version: format!("1.0.{index}"),
                })
                .collect();
            cx.notify();
        });
    });
    draw(&mut window);
    for (id, expected) in ["open-installed-0", "open-installed-1"]
        .into_iter()
        .zip(paths)
    {
        let button = window.debug_bounds(id).unwrap();
        window.simulate_click(
            point(button.left() - px(35.), button.center().y),
            Default::default(),
        );
        keys(&mut window, "ctrl-a backspace ctrl-a ctrl-c");
        let copied = window.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
        assert_eq!(copied, expected.to_string_lossy());
        assert!(!expected.exists());
    }
    assert!(window.debug_bounds("proceed").is_none());
    assert!(window.debug_bounds("rescan").is_some());
    assert!(window.debug_bounds("upgrade").is_none());
    window.update(|w, cx| {
        view.update(cx, |s, cx| {
            s.submit(w, cx);
            assert!(s.step == Step::Welcome);
            s.existing.clear();
            s.step = Step::Scanning;
            s.submit(w, cx);
            assert!(s.step == Step::Scanning);
            cx.notify();
        });
    });
    draw(&mut window);
    assert!(window.debug_bounds("proceed").is_none());
    assert!(window.debug_bounds("upgrade").is_none());
    window.update(|_, cx| {
        view.update(cx, |s, cx| {
            s.step = Step::Welcome;
            cx.notify();
        });
    });
    draw(&mut window);
    click(&mut window, "proceed");
    let program = base.join("Apps").join("LeafNote");
    assert_eq!(
        window.update(|_, cx| view.read(cx).spec.dir.clone()),
        program
    );
    // An ordinary occupied directory is protected without claiming ownership.
    fs::create_dir_all(&program).unwrap();
    let marker = program.join("keep.txt");
    fs::write(&marker, b"untouched").unwrap();
    click(&mut window, "proceed");
    window.update(|_, cx| {
        let s = view.read(cx);
        assert!(s.step == Step::Options);
        assert!(s.error.is_some() && s.existing.is_empty());
    });
    assert_eq!(fs::read(marker).unwrap(), b"untouched");
}

#[gpui_kit::test]
fn only_one_older_copy_offers_upgrade_and_cancel_keeps_it(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let base = storage::normal_path(temp.path()).unwrap();
    let (view, mut window) = fixture(cx, &base);
    let dir = base.join("別の場所").join("LeafNote");
    for (version, can_upgrade) in [
        (super::VERSION, false),
        ("65535.0.0", false),
        ("0.0.1-rc", false),
        ("0.0.1", true),
    ] {
        window.update(|_, cx| {
            view.update(cx, |s, cx| {
                s.step = Step::Welcome;
                s.existing = vec![discovery::Existing {
                    dir: dir.clone(),
                    version: version.to_owned(),
                }];
                cx.notify();
            });
        });
        draw(&mut window);
        assert!(window.debug_bounds("proceed").is_none());
        assert_eq!(window.debug_bounds("upgrade").is_some(), can_upgrade);
        assert_eq!(window.debug_bounds("rescan").is_some(), !can_upgrade);
    }
    // Render only. Never invoke discovery, upgrade, or the process APIs.
    window.update(|_, cx| view.update(cx, |s, cx| s.enter_running(cx)));
    draw(&mut window);
    assert!(window.debug_bounds("force-running").is_some());
    assert!(window.debug_bounds("path-program").is_none());
    click(&mut window, "cancel-running");
    window.update(|_, cx| {
        let s = view.read(cx);
        assert!(s.step == Step::Welcome && s.force_delay.is_none());
        assert_eq!(s.upgrade_target().unwrap().dir, dir);
    });
    assert!(window.debug_bounds("upgrade").is_some());
    window.update(|_, cx| {
        view.update(cx, |s, cx| {
            s.step = Step::Upgraded;
            s.spec.data = Some(base.join("profile"));
            s.profile = s.spec.data.clone();
            cx.notify();
        });
    });
    draw(&mut window);
    assert!(window.debug_bounds("setup-language").is_some());
    assert!(window.debug_bounds("path-program").is_some());
    assert!(window.debug_bounds("path-data").is_some());
    assert!(window.debug_bounds("back").is_none());
    assert_eq!(fs::read_dir(base).unwrap().count(), 0);
}

#[gpui_kit::test]
fn removal_is_text_only_and_force_close_waits_for_each_confirmation(cx: &mut TestAppContext) {
    use std::time::Duration;
    let temp = tempfile::tempdir().unwrap();
    let base = storage::normal_path(temp.path()).unwrap();
    let (view, mut window) = fixture(cx, &base);
    window.update(|_, cx| {
        view.update(cx, |s, cx| {
            s.step = Step::Remove;
            s.remove = true;
            s.paths = None;
            s.spec.data = Some(base.join("anchor"));
            s.profile = Some(base.join("moved"));
            cx.notify();
        });
    });
    draw(&mut window);
    for id in ["path-program", "path-data", "path-library", "open-program"] {
        assert!(window.debug_bounds(id).is_none());
    }
    click(&mut window, "remove-system-label");
    assert!(window.update(|_, cx| view.read(cx).selection.system));
    click(&mut window, "remove-program-label");
    click(&mut window, "remove-system-label");
    assert!(!window.update(|_, cx| view.read(cx).selection.valid()));
    click(&mut window, "remove-data-label");
    click(&mut window, "remove-program-label");
    let selection = window.update(|_, cx| view.read(cx).selection);
    assert!(selection.data && selection.program && selection.system);
    let enter = |window: &mut VisualTestContext| {
        window.update(|_, cx| view.update(cx, |s, cx| s.enter_running(cx)));
        draw(window);
    };
    let advance = |window: &mut VisualTestContext, ms| {
        window.executor().advance_clock(Duration::from_millis(ms));
        draw(window);
    };
    enter(&mut window);
    assert!(window.debug_bounds("proceed").is_none());
    let cancel = window.debug_bounds("cancel-running").unwrap();
    assert!(cancel.right() < window.debug_bounds("force-running").unwrap().left());
    assert!(window.debug_bounds("setup-language").is_some());
    assert!(window.debug_bounds("path-program").is_none());
    click(&mut window, "force-running");
    advance(&mut window, 250);
    assert!(window.update(|_, cx| view.read(cx).force_delay.is_some()));
    click(&mut window, "cancel-running");
    enter(&mut window);
    advance(&mut window, 449);
    assert!(window.update(|_, cx| view.read(cx).force_delay.is_some()));
    advance(&mut window, 1);
    assert!(window.update(|_, cx| view.read(cx).force_delay.is_none()));
    click(&mut window, "cancel-running");
    window.update(|_, cx| {
        view.update(cx, |s, cx| {
            assert!(s.step == Step::Remove && s.instance.is_none());
            assert_eq!(s.selection, selection);
            s.selection.set_program(false);
            s.step = Step::Finished;
            cx.notify();
        });
    });
    draw(&mut window);
    assert!(window.debug_bounds("path-program").is_none());
    assert!(window.debug_bounds("path-data").is_none());
    assert_eq!(fs::read_dir(base).unwrap().count(), 0);
}

#[gpui_kit::test]
fn paths_follow_only_the_default_notebook_and_finish_readonly(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let base = storage::normal_path(temp.path()).unwrap();
    let (view, mut window) = fixture(cx, &base);
    // Turn off just the desktop link. Editing paths and revisiting this step
    // must preserve the choice, even after an unsuccessful validation.
    let links = |window: &mut VisualTestContext| {
        window.update(|_, cx| {
            let spec = &view.read(cx).spec;
            (spec.desktop, spec.menu)
        })
    };
    if cfg!(windows) {
        assert_eq!(links(&mut window), (true, true));
        for (id, expected) in [
            ("shortcut-true", (false, true)),
            ("shortcut-false", (false, false)),
            ("shortcut-true", (true, false)),
            ("shortcut-false", (true, true)),
            ("shortcut-true", (false, true)),
        ] {
            click(&mut window, id);
            assert_eq!(links(&mut window), expected);
        }
    } else {
        assert_eq!(links(&mut window), (true, false));
        assert!(window.debug_bounds("shortcut-false").is_none());
        click(&mut window, "shortcut-true");
        assert_eq!(links(&mut window), (false, false));
    }
    let initial = base.join("Apps/LeafNote/data");
    let program = base.join("Apps").join("LeafNote");
    let parent = base.join("文档 和 设置");
    let data = parent.join(storage::location::FOLDER);
    let library = base.join("外部 ノート");
    fs::create_dir(&library).unwrap();
    let read = |window: &mut VisualTestContext, kind| {
        window.update(|_, cx| {
            PathBuf::from(
                view.read(cx)
                    .paths
                    .as_ref()
                    .unwrap()
                    .entry(kind)
                    .input
                    .read(cx)
                    .value()
                    .as_ref(),
            )
        })
    };
    let paste = |window: &mut VisualTestContext, id, path: &Path| {
        click(window, id);
        window.update(|_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()))
        });
        keys(window, "ctrl-a ctrl-v tab");
    };
    assert_eq!(read(&mut window, Data), initial);
    assert_eq!(read(&mut window, Library), initial.join("Notes"));
    let other = base.join("另一目录");
    paste(&mut window, "path-program", &other);
    assert_eq!(read(&mut window, Data), other.join("LeafNote/data"));
    assert_eq!(
        read(&mut window, Library),
        other.join("LeafNote/data/Notes")
    );
    paste(&mut window, "path-program", program.parent().unwrap());
    assert_eq!(read(&mut window, Program), program);
    paste(&mut window, "path-data", &parent);
    assert_eq!(read(&mut window, Data), data);
    assert_eq!(read(&mut window, Library), data.join("Notes"));
    paste(&mut window, "path-library", &library);
    paste(&mut window, "path-program", &other);
    assert_eq!(read(&mut window, Data), data);
    assert_eq!(read(&mut window, Library), library);
    click(&mut window, "reset-program");
    click(&mut window, "reset-data");
    assert_eq!(read(&mut window, Data), initial);
    assert_eq!(read(&mut window, Library), library);
    paste(&mut window, "path-data", &data);
    assert_eq!(read(&mut window, Data), data);
    click(&mut window, "reset-library");
    assert_eq!(read(&mut window, Library), data.join("Notes"));
    paste(&mut window, "path-program", Path::new("relative"));
    click(&mut window, "proceed");
    window.update(|_, cx| {
        let s = view.read(cx);
        assert!(s.step == Step::Options && s.error.is_none());
        assert!(s.paths.as_ref().unwrap().target(Program, cx).is_err());
        assert!(s.spec.data.is_none());
    });
    assert!(window.debug_bounds("error-program").is_some());
    click(&mut window, "reset-program");
    assert!(window.debug_bounds("error-program").is_none());
    // A click straight from editing must leave the final folder visible.
    click(&mut window, "path-data");
    window.update(|_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(parent.display().to_string()))
    });
    keys(&mut window, "ctrl-a ctrl-v");
    click(&mut window, "proceed");
    assert!(window.update(|_, cx| view.read(cx).step == Step::Options));
    assert_eq!(read(&mut window, Data), data);
    click(&mut window, "proceed");
    window.update(|_, cx| {
        let s = view.read(cx);
        assert!(s.step == Step::Integration, "{:?}", s.error);
        assert_eq!(s.spec.data.as_ref(), Some(&data));
        assert!(s.choices.library.is_none());
    });
    click(&mut window, "back");
    assert_eq!(links(&mut window), (false, cfg!(windows)));
    assert_eq!(read(&mut window, Data), data);
    assert!(!program.exists() && !data.exists());

    // Preview the real completion controls without installing or revealing.
    window.update(|_, cx| {
        view.update(cx, |s, cx| {
            s.step = Step::Finished;
            cx.notify();
        })
    });
    draw(&mut window);
    for (id, open, path) in [
        ("path-program", "open-program", program.clone()),
        ("path-library", "open-library", data.join("Notes")),
        ("path-data", "open-data", data.clone()),
    ] {
        let field = window.debug_bounds(id).unwrap();
        let button = window.debug_bounds(open).unwrap();
        assert!(field.right() < button.left());
        assert_eq!(field.center().y, button.center().y);
        click(&mut window, id);
        keys(&mut window, "ctrl-a backspace ctrl-v ctrl-a ctrl-c");
        let copied = window.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
        assert_eq!(copied, path.to_string_lossy());
        assert!(window.update(|_, cx| view.read(cx).error.is_none()));
    }
    assert!(!program.exists() && !data.exists());

    // An existing installation may have moved its settings and changed its
    // notebook. Review those paths without re-rooting Notes or saving anything.
    let moved = base.join("已迁移");
    fs::create_dir(&moved).unwrap();
    let (mut store, mut config) = storage::Store::open(data.clone()).unwrap();
    config.switch_library(Some(library.clone()));
    store.change_data(&moved, &library, &config).unwrap();
    let active = store.root.clone();
    drop(store);
    let file = active.join("leafnote.db");
    let before = fs::read(&file).unwrap();
    window.update(|_, cx| {
        view.update(cx, |s, cx| {
            s.step = Step::Options;
            cx.notify();
        })
    });
    draw(&mut window);
    assert!(window.debug_bounds("choose-data").is_some());
    click(&mut window, "proceed");
    assert!(window.update(|_, cx| view.read(cx).step == Step::Options));
    assert_eq!(read(&mut window, Data), active);
    assert_eq!(read(&mut window, Library), library);
    click(&mut window, "reset-library");
    click(&mut window, "proceed");
    window.update(|_, cx| {
        let s = view.read(cx);
        assert!(s.step == Step::Integration, "{:?}", s.error);
        assert_eq!(s.spec.data.as_ref(), Some(&data));
        assert_eq!(s.profile.as_ref(), Some(&active));
        assert_eq!(s.choices.library, Some(data.join("Notes")));
    });
    assert_eq!(fs::read(file).unwrap(), before);
    assert!(!program.exists());
}
