use super::positions::Positions;
use super::{Cmd, Dialog, Room, Session, Store, View};
use gpui_kit::{
    App, AppContext, Bounds, Entity, EntityInputHandler, Pixels, TestAppContext, VisualTestContext,
    Window, base::Root, px, size, test::TestWindowExt,
};
use std::fs;
mod associations;
mod bars;
mod callout;
mod caret;
mod color;
mod exit;
mod languages;
mod library;
mod scroll;

struct Desk {
    view: Entity<Room>,
    window: VisualTestContext,
    _tmp: std::rc::Rc<tempfile::TempDir>,
}
impl Desk {
    fn new(cx: &mut TestAppContext, sticky: bool) -> Self {
        let (width, height) = if sticky { (604., 514.) } else { (1180., 745.) };
        Self::sized(cx, sticky, width, height)
    }

    fn sized(cx: &mut TestAppContext, sticky: bool, width: f32, height: f32) -> Self {
        cx.update(gpui_kit::init);
        let tmp = tempfile::tempdir().unwrap();
        let (store, mut cfg) = Store::open(tmp.path().join("data")).unwrap();
        cfg.auto_save = [false; 2];
        let mut view = None;
        let size = size(px(width), px(height));
        let handle = cx.open_window(size, |w, cx| {
            let book = cx.new(|_| Session::new(store, cfg));
            let v = cx.new(|cx| Room::new(book, sticky, vec![], w, cx));
            view = Some(v.clone());
            Root::new(v, w, cx)
        });
        let mut d = Self {
            view: view.unwrap(),
            window: VisualTestContext::from_window(handle.into(), cx),
            _tmp: std::rc::Rc::new(tmp),
        };
        d.window.update(|w, cx| {
            cx.set_reduce_motion(true);
            w.activate_window();
        });
        d.draw();
        d
    }
    fn float_current(&mut self, cx: &mut TestAppContext) -> Self {
        let (book, path) = self.get(|s, _| (s.book.clone(), s.current_path().unwrap()));
        let mut view = None;
        let handle = cx.open_window(size(px(604.), px(514.)), |w, cx| {
            let room = cx.new(|cx| Room::new(book, true, vec![path], w, cx));
            view = Some(room.clone());
            Root::new(room, w, cx)
        });
        let mut sticky = Self {
            view: view.unwrap(),
            window: VisualTestContext::from_window(handle.into(), cx),
            _tmp: self._tmp.clone(),
        };
        sticky.window.update(|w, _| w.activate_window());
        sticky.draw();
        sticky
    }
    fn draw(&mut self) {
        for _ in 0..3 {
            self.window.run_until_parked();
            self.window.update(|w, cx| {
                cx.default_global::<Positions>()
                    .0
                    .remove(&w.window_handle().window_id());
                w.simulate_next_frame(cx);
                w.render_frame(cx);
            });
        }
    }
    fn position(&mut self, id: &str) -> Option<Bounds<Pixels>> {
        self.window.update(|w, cx| {
            cx.global::<Positions>()
                .0
                .get(&w.window_handle().window_id())?
                .get(id)
                .copied()
        })
    }
    fn bounds(&mut self, id: &'static str) -> Bounds<Pixels> {
        self.position(id).unwrap_or_else(|| panic!("missing {id}"))
    }
    fn hover(&mut self, id: &'static str) {
        let at = self.bounds(id).center();
        self.window.simulate_event(gpui_kit::MouseMoveEvent {
            position: at,
            ..Default::default()
        });
        self.draw();
    }
    fn click(&mut self, id: &'static str) {
        let at = self.bounds(id).center();
        self.window.simulate_click(at, Default::default());
        self.draw();
    }
    fn answer(&mut self, cx: &mut TestAppContext, key: &str) {
        let prompt = self.window.update(|w, cx| {
            let dialog = super::decision::current(cx);
            assert_eq!(super::decision::inline(w, cx), w.window_handle() == dialog);
            dialog
        });
        cx.simulate_keystrokes(prompt, key);
        cx.run_until_parked();
        self.draw();
    }
    fn get<R>(&mut self, f: impl FnOnce(&Room, &App) -> R) -> R {
        self.window.update(|_, cx| f(self.view.read(cx), cx))
    }
    fn act(&mut self, f: impl FnOnce(&mut Room, &mut Window, &mut super::Cx)) {
        self.window
            .update(|w, cx| self.view.update(cx, |s, cx| f(s, w, cx)));
        self.draw();
    }
    fn text(&mut self) -> String {
        self.get(|s, cx| {
            s.doc()
                .unwrap()
                .read(cx)
                .data
                .as_ref()
                .unwrap()
                .text
                .clone()
        })
    }
    fn write(&mut self, value: &str) {
        self.act(|s, w, cx| {
            s.current()
                .unwrap()
                .editor
                .update(cx, |e, cx| e.replace_text_in_range(None, value, w, cx))
        });
    }
    fn key(&mut self, shortcut: &str) {
        let k = if cfg!(target_os = "macos") {
            shortcut.replace("ctrl-", "cmd-")
        } else {
            shortcut.to_owned()
        };
        self.window.simulate_keystrokes(&k);
        self.draw();
    }
}

#[gpui_kit::test]
fn closing_asks_once_and_cancel_keeps_the_decision_open(cx: &mut TestAppContext) {
    use gpui_kit::component::WindowExt;
    let mut d = Desk::new(cx, false);
    d.act(|s, w, cx| {
        assert_eq!(s.book.read(cx).config.minimize_to_tray, None);
        s.close_requested(w, cx);
        assert!(!w.has_active_dialog(cx));
    });
    d.answer(cx, "escape");
    d.act(|s, _, cx| {
        assert!(!super::decision::raise(cx));
        assert_eq!(s.book.read(cx).config.minimize_to_tray, None);
        for choice in [true, false] {
            assert!(s.remember_close(choice, cx));
            let cfg = s.book.read(cx);
            assert_eq!(cfg.config.minimize_to_tray, Some(choice));
            let saved: crate::domain::settings::Settings =
                crate::storage::profile::load(&cfg.store.root.join(crate::storage::database::NAME))
                    .unwrap()
                    .unwrap();
            assert_eq!(saved.minimize_to_tray, Some(choice));
        }
    });
}

#[gpui_kit::test]
fn live_text_ime_markdown_and_save(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.bounds("markdown");
    assert_eq!(d.get(|s, _| s.view()), View::Live);
    d.key("h i");
    assert_eq!(d.text(), "hi");
    d.act(|s, w, cx| {
        s.current().unwrap().editor.update(cx, |e, cx| {
            e.replace_and_mark_text_in_range(None, "zh", None, w, cx);
            e.replace_and_mark_text_in_range(None, "zhong", None, w, cx);
            e.replace_text_in_range(None, "中", w, cx);
        })
    });
    assert_eq!(d.text(), "hi中");
    d.key("ctrl-z");
    assert_eq!(d.text(), "hi");
    d.key("ctrl-y");
    assert_eq!(d.text(), "hi中");
    d.key("ctrl-a ctrl-b");
    assert_eq!(d.text(), "**hi中**");
    d.key("ctrl-end enter");
    d.write("- [x] 记笔记");
    d.key("enter");
    assert!(d.text().ends_with("- [x] 记笔记\n- [ ] "));
    d.key("enter");
    let text = d.text();
    d.click("mode-Preview");
    assert_eq!(d.get(|s, _| s.view()), View::Preview);
    d.write("不应写入");
    d.key("backspace");
    assert_eq!(d.text(), text);
    d.click("mode-Edit");
    d.key("ctrl-s");
    let path = d.get(|s, _| s.current_path().unwrap());
    assert_eq!(fs::read_to_string(path).unwrap(), text);
    d.key("ctrl-w");
    d.bounds("welcome-create");
}

#[gpui_kit::test]
fn clear_shortcuts_requires_confirmation_and_restores_both_scopes(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("settings");
    d.click("prefs-Keys");
    let modifier = d.get(|s, cx| s.book.read(cx).config.browser.modifier);
    d.click("test-New");
    d.key(if cfg!(target_os = "macos") {
        "cmd-n"
    } else {
        "ctrl-n"
    });
    assert_eq!(
        d.get(|s, _| s.preferences.as_ref().unwrap().matched),
        Some((Cmd::New, true))
    );
    d.click("test-New");
    d.key(if cfg!(target_os = "macos") {
        "cmd-o"
    } else {
        "ctrl-o"
    });
    assert_eq!(
        d.get(|s, _| s.preferences.as_ref().unwrap().matched),
        Some((Cmd::New, false))
    );
    d.click("bind-New");
    d.click("clear-keys");
    d.click("cancel");
    assert!(d.get(|s, cx| s.book.read(cx).config.keys == Default::default()));
    d.click("scope-true");
    d.click("clear-keys");
    d.click("confirm");
    assert!(d.get(|s, cx| {
        let cfg = &s.book.read(cx).config;
        cfg.browser.modifier == modifier && Cmd::ALL.iter().all(|&c| cfg.keys.key(c).is_empty())
    }));
    let root = d.get(|s, cx| s.book.read(cx).store.root.clone());
    // The live session owns an exclusive instance lock. Exercise normal
    // startup on an isolated copy of exactly what that session persisted.
    let reload = || {
        let copy = tempfile::tempdir().unwrap();
        fs::copy(root.join("leafnote.db"), copy.path().join("leafnote.db")).unwrap();
        Store::open(copy.path().to_owned()).unwrap().1
    };
    let persisted = reload();
    assert!(Cmd::ALL.iter().all(|&c| persisted.keys.key(c).is_empty()));
    d.click("restore-all");
    d.key("escape");
    assert!(d.get(|s, _| s.dialog.is_none()));
    d.click("scope-false");
    d.click("restore-New");
    assert!(d.get(|s, cx| {
        let keys = &s.book.read(cx).config.keys;
        keys.key(Cmd::New) == Cmd::New.default_key() && keys.key(Cmd::ToggleMain).is_empty()
    }));
    d.click("restore-all");
    d.click("confirm");
    assert_eq!(reload().keys, Default::default());
    assert!(d.get(|s, cx| s.book.read(cx).config.keys == Default::default()));
}

#[gpui_kit::test]
fn shortcuts_detect_conflicts_reset_and_reassign(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("settings");
    d.click("prefs-Keys");
    d.click("bind-New");
    d.key("ctrl-o");
    assert_eq!(
        d.get(|s, cx| s.book.read(cx).config.keys.key(Cmd::New).to_owned()),
        Cmd::New.default_key()
    );
    d.click("clear-New");
    assert!(d.get(|s, cx| s.book.read(cx).config.keys.key(Cmd::New).is_empty()));
    d.click("bind-New");
    d.key("f8");
    assert_eq!(
        d.get(|s, cx| s.book.read(cx).config.keys.key(Cmd::New).to_owned()),
        "F8"
    );
    d.click("bind-New");
    d.key("escape");
    assert!(d.get(|s, _| s.tabs.is_empty()));
    d.click("leave-settings");
    d.key("ctrl-n");
    assert!(d.get(|s, _| s.tabs.is_empty()));
    d.key("f8");
    assert_eq!(d.get(|s, _| s.tabs.len()), 1);
}

#[gpui_kit::test]
fn switches_tabs_without_losing_dirty_text(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.key("ctrl-n");
    d.write("第一篇");
    d.click("tab-new");
    d.write("第二篇");
    d.click("tab-0");
    assert_eq!(d.text(), "第一篇");
    d.click("close-1");
    d.answer(cx, "escape");
    assert_eq!(d.get(|s, _| s.tabs.len()), 2);
    d.click("close-1");
    d.answer(cx, "enter");
    assert_eq!(d.get(|s, _| s.tabs.len()), 1);
    assert_eq!(d.text(), "第一篇");
    d.click("sidebar-toggle");
    assert!(!d.get(|s, _| s.sidebar.open));
}

#[gpui_kit::test]
fn indent_selected_list_as_one_undo_step(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.key("ctrl-n");
    let before = "- [ ] 测试\n- [x] 多行\n\n- 结束";
    let after = "  - [ ] 测试\n  - [x] 多行\n\n  - 结束";
    d.write(before);
    d.key("ctrl-a tab");
    assert_eq!(d.text(), after);
    d.key("ctrl-z");
    assert_eq!(d.text(), before);
    d.key("ctrl-y shift-tab");
    assert_eq!(d.text(), before);
}

#[gpui_kit::test]
fn gallery_cycles_thumbnails_and_closes(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.write("![甲](1.png)\n![乙](2.png)\n![丙](3.png)");
    d.click("gallery");
    d.bounds("thumb-0");
    d.click("thumb-2");
    assert_eq!(d.get(|s, cx| s.gallery.as_ref().unwrap().index(cx)), 2);
    d.key("right");
    assert_eq!(d.get(|s, cx| s.gallery.as_ref().unwrap().index(cx)), 0);
    d.key("escape");
    assert!(d.get(|s, _| s.gallery.is_none()));
    d.click("mode-Preview");
    d.click("embed-0");
    assert!(d.get(|s, _| s.gallery.is_some()));
}

#[gpui_kit::test]
fn appearance_link_and_custom_insets(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("settings");
    d.click("prefs-Theme");
    assert!(d.get(|s, cx| s.book.read(cx).config.sync));
    d.click("sync");
    d.click("target-1");
    d.click("swatch-3");
    assert_eq!(
        d.get(|s, cx| s.book.read(cx).config.profiles[1].colors.active().name),
        "森林绿"
    );
    assert_eq!(
        d.get(|s, cx| s.book.read(cx).config.profiles[0].colors.active().name),
        "默认"
    );
    d.click("sync");
    d.click("confirm");
    d.click("prefs-Space");
    d.click("link-Page");
    d.click("step-plus-Inset(Page, 1)");
    let profiles = d.get(|s, cx| s.book.read(cx).config.profiles.clone());
    assert_eq!(profiles[0], profiles[1]);
    assert_eq!(profiles[0].typography.page.sides, [28, 29, 28, 28]);
    d.click("prefs-Callouts");
    d.bounds("add-callout");
    d.click("prefs-Code");
    d.click("swatch-1");
    let profiles = d.get(|s, cx| s.book.read(cx).config.profiles.clone());
    assert!(profiles.iter().all(|p| p.code.active().name == "墨蓝"));
    d.click("prefs-Storage");
    d.click("storage-space");
    d.click("show-cache");
    d.click("show-cache");
    d.click("show-log");
    d.click("purge-logs");
    d.click("confirm");
    assert_eq!(
        d.get(|s, cx| crate::storage::maintenance::usage(&s.book.read(cx).store.root, true)),
        0
    );
}

#[gpui_kit::test]
fn sticky_source_and_primary_window_have_same_editing_behavior(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, true);
    d.write("便签正文");
    d.click("mode-Preview");
    assert_eq!(d.get(|s, _| s.view()), View::Preview);
    d.click("mode-Live");
    d.key("ctrl-s");
    assert_eq!(d.text(), "便签正文");
    d.click("sticky-new");
    assert_eq!(d.text(), "");
    d.window.simulate_resize(size(px(426.), px(286.)));
    d.draw();
    let mut primary = Desk::new(cx, false);
    for id in ["title-language", "settings"] {
        assert!(d.position(id).is_none());
        assert!(primary.position(id).is_some());
    }
    for id in [
        "pin",
        "sticky-open",
        "sticky-new",
        "mode-Live",
        "mode-Preview",
    ] {
        assert!(d.bounds(id).right() <= px(427.));
    }
}

#[gpui_kit::test]
fn many_lazy_tabs_restore_the_current_page(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = d.get(|s, cx| s.book.read(cx).folder.clone());
    let mut files = Vec::new();
    for k in 0..14 {
        let path = root.join(format!("sample-{k}.md"));
        fs::write(
            &path,
            if k == 0 {
                "甲乙\n\n".repeat(38000)
            } else {
                format!("note {k}")
            },
        )
        .unwrap();
        files.push(path);
    }
    d.act(|s, w, cx| s.open_many(files, w, cx));
    assert_eq!(d.get(|s, _| s.tabs.len()), 14);
    let strip = d.bounds("tab-strip");
    let last = d.bounds("tab-13");
    assert!(last.right() <= strip.right() + px(1.) && last.left() >= strip.left());
    assert!(d.position("tab-1").is_none());
    d.window.simulate_event(gpui_kit::ScrollEvent {
        position: strip.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(4800.))),
        ..Default::default()
    });
    d.draw();
    assert!(d.bounds("tab-0").left() >= strip.left() - px(1.));
    assert!(d.position("tab-13").is_none());
    assert_eq!(
        d.get(|s, _| s.tabs.iter().filter(|t| t.live.is_some()).count()),
        1
    );
    d.act(|s, w, cx| s.activate(0, w, cx));
    d.click("next-page");
    d.key("right right");
    assert_eq!(
        d.get(|s, cx| s.current().unwrap().editor.read(cx).sel.head),
        6,
        "caret before eviction"
    );
    let spot = d.get(|s, cx| {
        s.doc()
            .unwrap()
            .read(cx)
            .slice
            .as_ref()
            .unwrap()
            .start
            .clone()
    });
    assert!(spot.byte > 0);
    for k in 1..=5 {
        d.act(|s, w, cx| s.activate(k, w, cx));
    }
    assert!(d.get(|s, _| s.tabs[0].live.is_none()));
    assert_eq!(
        d.get(|s, _| s.tabs.iter().filter(|t| t.live.is_some()).count()),
        4
    );
    d.act(|s, w, cx| s.activate(0, w, cx));
    assert_eq!(
        d.get(|s, cx| s
            .doc()
            .unwrap()
            .read(cx)
            .slice
            .as_ref()
            .unwrap()
            .start
            .clone()),
        spot
    );
    assert_eq!(
        d.get(|s, cx| s.current().unwrap().editor.read(cx).sel.head),
        6
    );
    d.click("prev-page");
    assert!(d.get(|s, cx| s.doc().unwrap().read(cx).trail.is_empty()));
}

#[gpui_kit::test]
fn deleting_folder_purges_tabs_and_index_after_confirmation(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = d.get(|s, cx| s.book.read(cx).folder.clone());
    let folder = root.join("子目录");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("说明.md");
    fs::write(&file, "小路").unwrap();
    fs::write(folder.join("附件.txt"), "data").unwrap();
    d.act(|s, w, cx| {
        s.command(Cmd::Refresh, w, cx);
        s.open(file.clone(), w, cx);
    });
    d.click("search-body");
    assert_eq!(d.get(|s, cx| s.book.read(cx).hints.count()), 1);
    d.hover("file-0");
    d.click("remove-0");
    assert!(d.get(|s, _| matches!(s.dialog, Some(Dialog::Delete(_)))));
    d.click("cancel");
    assert!(file.is_file());
    d.write("未保存的");
    d.hover("file-0");
    d.click("remove-0");
    assert!(d.get(|s, _| s.dialog.is_none()));
    d.key("ctrl-s");
    d.hover("file-0");
    d.click("remove-0");
    d.click("confirm");
    assert!(!folder.exists());
    assert!(d.get(|s, cx| s.book.read(cx).config.recent.is_empty() && s.tabs.is_empty()));
    assert_eq!(d.get(|s, cx| s.book.read(cx).hints.count()), 0);
}

#[gpui_kit::test]
fn sidebar_drags_and_name_search_activates_result(cx: &mut TestAppContext) {
    use gpui_kit::{MouseButton, point};
    let mut d = Desk::new(cx, false);
    let root = d.get(|s, cx| s.book.read(cx).folder.clone());
    fs::write(root.join("first.md"), "one").unwrap();
    fs::write(root.join("second.md"), "two").unwrap();
    d.click("side-refresh");
    let pos = d.bounds("sidebar-grip").center();
    let end = pos + point(px(89.), px(1.));
    d.window
        .simulate_mouse_down(pos, MouseButton::Left, Default::default());
    d.window
        .simulate_mouse_move(end, MouseButton::Left, Default::default());
    d.window
        .simulate_mouse_up(end, MouseButton::Left, Default::default());
    d.draw();
    assert!(d.get(|s, cx| s.book.read(cx).config.sidebar_width) > 330.);
    d.key("ctrl-p s e c enter");
    assert_eq!(d.text(), "two");
}

#[gpui_kit::test]
fn callout_continues_and_task_toggles(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.write("> [!TIP]");
    d.key("enter");
    assert_eq!(d.text(), "> [!TIP]\n> ");
    d.key("ctrl-a");
    d.write("- [ ] 完成");
    let bounds = d.bounds("markdown");
    let at = bounds.origin + gpui_kit::point(px(36.), px(42.));
    d.window.simulate_click(at, Default::default());
    d.draw();
    assert_eq!(d.text(), "- [x] 完成");
    d.click("mode-Preview");
    d.window.simulate_click(at, Default::default());
    d.draw();
    assert_eq!(d.text(), "- [x] 完成");
}

#[gpui_kit::test]
fn find_crosses_saved_pages_and_never_loses_changes(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = d.get(|s, cx| s.book.read(cx).folder.clone());
    let path = root.join("跨页查找.md");
    let text = format!("叶片\n\n{}第二次的叶片\n", "纪事与记录\n\n".repeat(18500));
    fs::write(&path, &text).unwrap();
    d.act(|s, w, cx| {
        s.open(path.clone(), w, cx);
        s.command(Cmd::Find, w, cx);
        s.finder
            .as_ref()
            .unwrap()
            .update(cx, |f, cx| f.set_value("叶片", w, cx));
    });
    d.click("find-next");
    assert_eq!(d.get(|s, _| s.find_status.text()), "1 / 2");
    d.click("find-next");
    assert_eq!(d.get(|s, _| s.find_status.text()), "2 / 2");
    assert!(d.get(|s, cx| !s.doc().unwrap().read(cx).trail.is_empty()));
    assert_eq!(
        d.get(|s, cx| {
            let a = s.current().unwrap();
            a.doc.read(cx).data.as_ref().unwrap().text[a.editor.read(cx).sel.range()].to_string()
        }),
        "叶片"
    );
    d.click("find-prev");
    assert!(d.get(|s, cx| s.doc().unwrap().read(cx).trail.is_empty()));
    d.write("修改后的标题");
    d.click("find-next");
    assert!(d.text().starts_with("修改后的标题"));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
}

#[gpui_kit::test]
fn smart_input_multiline_blocks_and_cancel_binding(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.write("[");
    assert_eq!(d.text(), "[]");
    d.key("backspace");
    assert_eq!(d.text(), "");
    d.write("上午\n下午");
    d.key("ctrl-a");
    d.click("task");
    assert_eq!(d.text(), "- [ ] 上午\n- [ ] 下午");
    d.key("ctrl-z");
    assert_eq!(d.text(), "上午\n下午");
    d.act(|s, w, cx| s.command(Cmd::Heading2, w, cx));
    assert_eq!(d.text(), "## 上午\n## 下午");
    d.key("ctrl-a");
    d.write("“");
    assert_eq!(d.text(), "“## 上午\n## 下午”");
    d.act(|s, _, cx| {
        s.config(
            |cfg| cfg.keys.set(Cmd::Dismiss, "F8".to_owned()).unwrap(),
            cx,
        )
    });
    d.key("ctrl-f");
    assert!(d.get(|s, _| s.find_open));
    d.key("escape");
    assert!(d.get(|s, _| s.find_open));
    d.key("f8");
    assert!(!d.get(|s, _| s.find_open));
}

#[gpui_kit::test]
fn deletion_retains_images_referenced_only_in_unsaved_text(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = d.get(|s, cx| s.book.read(cx).folder.clone());
    let a = root.join("a.md");
    let b = root.join("b.md");
    let shared = crate::markdown::media::persist_image(&a, b"shared", "png").unwrap();
    let exclusive = crate::markdown::media::persist_image(&a, b"exclusive", "png").unwrap();
    let example = crate::markdown::media::persist_image(&a, b"example", "png").unwrap();
    fs::write(
        &a,
        format!("{shared}\n\n{exclusive}\n\n```md\n{example}\n```\n"),
    )
    .unwrap();
    fs::write(&b, "").unwrap();
    d.act(|s, w, cx| s.open(b, w, cx));
    d.write(&shared);
    d.act(|s, w, cx| s.request_removal(a.clone(), w, cx));
    assert_eq!(
        d.get(|s, _| match &s.dialog {
            Some(Dialog::Delete(plan)) => plan.attachments(),
            _ => 999,
        }),
        1
    );
    d.click("remove-images");
    assert!(d.get(|s, _| matches!(&s.dialog,Some(Dialog::Delete(plan)) if !plan.remove_images && plan.count()==1)));
    d.click("remove-images");
    d.click("confirm");
    assert!(!a.exists());
    assert_eq!(d.text(), shared);
    let file = |md: &str| root.join(md.split_once('(').unwrap().1.trim_end_matches(')'));
    assert!(file(&shared).is_file() && file(&example).is_file());
    assert!(!file(&exclusive).exists());
}

#[gpui_kit::test]
fn long_document_wheel_moves_only_at_edges(cx: &mut TestAppContext) {
    use gpui_kit::{ScrollDelta, ScrollEvent, point};
    let mut d = Desk::new(cx, false);
    let path = d.get(|s, cx| s.book.read(cx).folder.join("wheel.md"));
    fs::write(&path, "小路上的车\n\n".repeat(20000)).unwrap();
    d.act(|s, w, cx| s.open(path, w, cx));
    let turn = |d: &mut Desk, amount: f32| {
        let position = d.bounds("markdown").center();
        d.window.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.), px(amount))),
            ..Default::default()
        });
        d.draw();
    };
    let page = |d: &mut Desk| d.get(|s, cx| s.doc().unwrap().read(cx).trail.len());
    turn(&mut d, -40.);
    assert_eq!(page(&mut d), 0);
    d.key("ctrl-end");
    let len = d.text().len();
    turn(&mut d, -80.);
    assert_eq!(page(&mut d), 1);
    turn(&mut d, 80.);
    assert_eq!(page(&mut d), 0);
    assert_eq!(
        d.get(|s, cx| s.current().unwrap().editor.read(cx).sel.head),
        len
    );
    d.key("right");
    assert_eq!(page(&mut d), 1);
    d.key("left");
    assert_eq!(page(&mut d), 0);
    d.write("保留编辑");
    d.key("ctrl-end");
    turn(&mut d, -80.);
    assert_eq!(page(&mut d), 0);
    assert!(d.text().ends_with("保留编辑"));
}

#[gpui_kit::test]
fn burst_edits_defer_disk_index_and_clear_cancels_flush(cx: &mut TestAppContext) {
    use crate::storage::{maintenance, search::Index};
    use std::time::Duration;
    let mut d = Desk::new(cx, false);
    let (note, cache) = d.get(|s, cx| {
        let b = s.book.read(cx);
        (
            b.folder.join("索引测试.md"),
            maintenance::index_path(&b.store.root).unwrap(),
        )
    });
    fs::write(&note, "初版").unwrap();
    d.act(|s, _, cx| s.book.update(cx, |b, cx| b.rebuild(true, cx)));
    let first = Index::load(&cache).unwrap();
    assert_eq!(first.count(), 1);
    for updated in ["修改一次", "第二次追加内容"] {
        fs::write(&note, updated).unwrap();
        d.act(|s, _, cx| s.book.update(cx, |b, cx| b.scan(cx)));
        assert!(!d.get(|s, cx| s.book.read(cx).hints.matches(&first)));
        d.window.executor().advance_clock(Duration::from_secs(14));
        d.draw();
        assert!(Index::load(&cache).unwrap().matches(&first));
    }
    d.window.executor().advance_clock(Duration::from_secs(2));
    d.draw();
    let flushed = Index::load(&cache).unwrap();
    assert!(d.get(|s, cx| s.book.read(cx).hints.matches(&flushed)));
    fs::write(note, "本次不写入磁盘缓存").unwrap();
    d.act(|s, _, cx| s.book.update(cx, |b, cx| b.scan(cx)));
    d.act(|s, _, cx| s.book.update(cx, |b, cx| b.clean(false, cx).unwrap()));
    d.window.executor().advance_clock(Duration::from_secs(30));
    d.draw();
    assert!(!cache.exists());
    assert_eq!(d.get(|s, cx| s.book.read(cx).hints.count()), 0);
}

#[gpui_kit::test]
fn dense_image_row_loads_only_visible_tiles_and_scrolls_into_gallery(cx: &mut TestAppContext) {
    use gpui_kit::{ScrollDelta, ScrollEvent, point};
    let mut d = Desk::new(cx, true);
    let dir = d.get(|s, _| s.current_path().unwrap().parent().unwrap().to_path_buf());
    let mut text = String::from("图文便签\n");
    let mut ids = Vec::new();
    for n in 0..16 {
        let name = format!("photo-{n}.svg");
        fs::write(
            dir.join(&name),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="960"><rect width="960" height="960" fill="blue"/></svg>"#,
        )
        .unwrap();
        ids.push(format!("embed-{}", text.len()));
        text.push_str(&format!("![图{n}]({name}) "));
    }
    d.write(&text);
    d.key("ctrl-home");
    let first = d.position(&ids[0]).expect("visible first picture");
    assert!(d.position(&ids[2]).is_none());
    let bytes = d.get(|s, cx| s.images.read(cx).usage());
    assert!(bytes > 0 && bytes <= 2 * 960 * 960 * 4, "{bytes}");
    assert_eq!(first.size.height, px(300.));
    // A stationary view must neither refetch the other fourteen sources
    // nor displace the visible picture from its bounded cache.
    let first_pixels = d.get(|s, cx| s.images.read(cx).first_pixels().unwrap());
    d.draw();
    assert_eq!(bytes, d.get(|s, cx| s.images.read(cx).usage()));
    assert!(std::sync::Arc::ptr_eq(
        &first_pixels,
        &d.get(|s, cx| s.images.read(cx).first_pixels().unwrap())
    ));
    let position = d.bounds("markdown").center();
    d.window.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-308. * 5.))),
        ..Default::default()
    });
    d.draw();
    assert!(d.position(&ids[0]).is_none());
    let at = d.position(&ids[5]).expect("newly visible picture").center();
    d.window.simulate_click(at, Default::default());
    d.draw();
    assert_eq!(d.get(|s, cx| s.gallery.as_ref().unwrap().index(cx)), 5);
    d.key("escape");
    assert_eq!(d.text(), text);
    assert!(d.position(&ids[5]).is_some());
    d.act(|s, _, cx| s.images.update(cx, |images, cx| images.clear(cx)));
    d.draw();
    assert!(d.position(&ids[5]).is_some());
    assert_eq!(d.text(), text);
}

#[gpui_kit::test]
fn sticky_insert_picture_rotate_return_and_free_cache(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, true);
    let pic = d.get(|s, cx| s.book.read(cx).folder.join("画廊 #2 (副本).png"));
    image::RgbaImage::from_pixel(122, 70, image::Rgba([36, 87, 145, 255]))
        .save(&pic)
        .unwrap();
    let size = 122 * 70 * 4;
    d.act(|s, w, cx| s.insert_images(std::slice::from_ref(&pic), w, cx));
    assert!(d.text().contains("画廊%20%232%20%28副本%29.png"));
    assert_eq!(d.get(|s, cx| s.images.read(cx).usage()), size);
    d.click("embed-0");
    d.bounds("thumb-0");
    assert_eq!(d.get(|s, cx| s.images.read(cx).usage()), size);
    d.key("r");
    assert_eq!(d.get(|s, cx| s.images.read(cx).usage()), size * 2);
    d.key("r");
    assert_eq!(d.get(|s, cx| s.images.read(cx).usage()), size * 2);
    d.key("escape");
    assert_eq!(d.get(|s, cx| s.images.read(cx).usage()), size);
    d.key("ctrl-z");
    assert!(d.text().is_empty() && pic.exists());
    d.act(|s, _, cx| s.book.update(cx, |b, cx| b.clean(false, cx).unwrap()));
    assert_eq!(d.get(|s, cx| s.images.read(cx).usage()), 0);
}

#[gpui_kit::test]
fn narrow_sticky_controls_are_reachable(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, true, 426., 286.);
    for key in [
        "sticky-open",
        "sticky-new",
        "pin",
        "mode-Edit",
        "mode-Live",
        "mode-Preview",
        "gallery",
        "save",
        "find",
    ] {
        let bounds = d.bounds(key);
        assert!(
            bounds.left() >= px(0.) && bounds.right() <= px(426.),
            "{key} {bounds:?}"
        );
    }
    assert!(d.bounds("sticky-open").right() <= d.bounds("mode-Edit").left());
    assert!(d.bounds("markdown").size.height > px(100.));
    d.click("mode-Preview");
    assert_eq!(d.get(|s, _| s.view()), View::Preview);
}

#[gpui_kit::test]
fn small_workspace_controls_are_reachable(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, false, 800., 544.);
    d.key("ctrl-n");
    d.act(|s, _, cx| {
        s.sidebar.width = 620.;
        cx.notify();
    });
    for key in [
        "sidebar-toggle",
        "tab-open",
        "mode-Edit",
        "mode-Preview",
        "gallery",
    ] {
        let bounds = d.bounds(key);
        assert!(
            bounds.left() >= px(0.) && bounds.right() <= px(800.),
            "{key} {bounds:?}"
        );
    }
    d.bounds("side-folder");
    d.click("side-folder");
    d.click("cancel");
    d.click("settings");
    d.click("prefs-Theme");
    assert!(d.position("copy-to-other").is_none());
    d.click("sync");
    for key in ["sync", "target-1", "copy-to-other", "swatch-0"] {
        assert!(d.bounds(key).right() <= px(800.), "{key}");
    }
    d.click("prefs-Keys");
    for key in [
        "clear-keys",
        "restore-all",
        "clear-New",
        "bind-New",
        "restore-New",
    ] {
        assert!(d.bounds(key).right() <= px(800.), "{key}");
    }
}

#[gpui_kit::test]
fn auto_save_follows_the_edit_source_and_keeps_shared_manual_edits(cx: &mut TestAppContext) {
    fn wait(d: &mut Desk) {
        d.window
            .executor()
            .advance_clock(std::time::Duration::from_millis(1100));
        d.draw();
    }
    let mut main = Desk::new(cx, false);
    let defaults = crate::domain::settings::Settings::default().auto_save;
    assert_eq!(defaults, [false, true]);
    main.act(|s, _, cx| s.config(|cfg| cfg.auto_save = defaults, cx));
    main.key("ctrl-n");
    let path = main.get(|s, _| s.current_path().unwrap());
    let mut memo = main.float_current(cx);
    memo.write("先写便签");
    wait(&mut memo);
    assert_eq!(fs::read_to_string(&path).unwrap(), "先写便签");
    memo.write("，自动保存待处理");
    main.draw();
    main.write("手动编辑");
    wait(&mut main);
    assert_eq!(fs::read_to_string(&path).unwrap(), "先写便签");
    memo.write("便签追加");
    wait(&mut memo);
    assert_eq!(fs::read_to_string(&path).unwrap(), "先写便签");
    main.click("settings");
    main.click("auto-save-main");
    main.click("auto-save-main");
    wait(&mut main);
    assert_eq!(fs::read_to_string(&path).unwrap(), "先写便签");
    main.click("auto-save-main");
    wait(&mut main);
    assert_eq!(fs::read_to_string(&path).unwrap(), memo.text());
    main.click("auto-save-sticky");
    let saved = memo.text();
    memo.write("仅手动保存");
    wait(&mut memo);
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    memo.key("ctrl-s");
    assert_eq!(fs::read_to_string(&path).unwrap(), memo.text());
    let root = main.get(|s, cx| s.book.read(cx).store.root.clone());
    let settings: crate::domain::settings::Settings =
        crate::storage::profile::load(&root.join(crate::storage::database::NAME))
            .unwrap()
            .unwrap();
    assert_eq!(settings.auto_save, [true, false]);
}

#[gpui_kit::test]
fn main_and_floating_view_share_edits_and_save_once(cx: &mut TestAppContext) {
    let mut main = Desk::new(cx, false);
    main.key("ctrl-n");
    main.write("第一页");
    let path = main.get(|s, _| s.current_path().unwrap());
    let mut memo = main.float_current(cx);
    assert_eq!(main.get(|s, _| s.doc()), memo.get(|s, _| s.doc()));
    assert_eq!(memo.text(), "第一页");
    memo.key("ctrl-end shift-enter");
    memo.write("来自便签");
    main.draw();
    assert_eq!(main.text(), "第一页  \n来自便签");
    memo.click("mode-Preview");
    assert_eq!(main.get(|s, _| s.view()), View::Live);
    main.act(|s, _, cx| {
        s.book.update(cx, |b, cx| {
            b.set_auto_save(true, true, cx);
            b.set_auto_save(false, true, cx);
        })
    });
    main.window
        .executor()
        .advance_clock(std::time::Duration::from_millis(800));
    main.draw();
    assert_eq!(fs::read_to_string(&path).unwrap(), "");
    main.window
        .executor()
        .advance_clock(std::time::Duration::from_millis(200));
    main.draw();
    assert_eq!(fs::read_to_string(&path).unwrap(), memo.text());
    assert!(!memo.get(|s, cx| s.doc().unwrap().read(cx).dirty));
}

#[gpui_kit::test]
fn disabled_soft_break_has_no_old_shortcut(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.key("ctrl-n");
    d.act(|s, _, cx| {
        s.config(
            |cfg| {
                cfg.keys.set(Cmd::SoftBreak, "F9".to_owned()).unwrap();
            },
            cx,
        )
    });
    d.write("墨页");
    d.key("shift-enter");
    assert_eq!(d.text(), "墨页\n");
    d.key("f9");
    assert_eq!(d.text(), "墨页\n  \n");
}

#[gpui_kit::test]
fn same_size_external_edit_survives_save_close_and_cancel(cx: &mut TestAppContext) {
    use crate::storage::file::Stamp;
    let mut d = Desk::new(cx, false);
    let path = d.get(|s, cx| s.book.read(cx).folder.join("同步.md"));
    fs::write(&path, "原稿").unwrap();
    let original = Stamp::read(&path).unwrap();
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    d.act(|s, w, cx| s.open(path.clone(), w, cx));
    d.key("ctrl-a");
    d.write("新稿");
    fs::write(&path, "外部").unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert_eq!(Stamp::read(&path).unwrap(), original);
    d.key("ctrl-s");
    assert_eq!(d.text(), "新稿");
    assert!(d.get(|s, cx| {
        let doc = s.current().unwrap().doc.read(cx);
        doc.dirty && doc.error.is_some() && !doc.saving
    }));
    d.key("ctrl-w");
    d.answer(cx, "enter");
    assert!(d.get(|s, _| s.pending_close.is_none() && s.tabs.len() == 1));
    assert_eq!(d.text(), "新稿");
    assert_eq!(fs::read_to_string(&path).unwrap(), "外部");
    d.act(|s, w, cx| s.command(Cmd::Reload, w, cx));
    d.click("cancel");
    assert_eq!(d.text(), "新稿");
    d.act(|s, w, cx| s.command(Cmd::Reload, w, cx));
    d.click("confirm");
    assert_eq!(d.text(), "外部");
    assert!(d.get(|s, cx| {
        let doc = s.current().unwrap().doc.read(cx);
        !doc.dirty && doc.error.is_none()
    }));
}

#[gpui_kit::test]
fn changed_folder_cancels_confirmation_and_keeps_its_tab(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let dir = d.get(|s, cx| s.book.read(cx).folder.join("相册"));
    fs::create_dir(&dir).unwrap();
    let original = dir.join("笔记.md");
    let extra = dir.join("新照片.jpg");
    fs::write(&original, "海边").unwrap();
    d.act(|s, w, cx| s.open(original.clone(), w, cx));
    d.act(|s, w, cx| s.request_removal(dir.clone(), w, cx));
    assert!(d.get(|s, _| matches!(&s.dialog, Some(Dialog::Delete(plan)) if plan.count() == 1)));
    fs::write(&extra, b"new image").unwrap();
    d.click("confirm");
    assert_eq!(fs::read_to_string(&original).unwrap(), "海边");
    assert_eq!(fs::read(&extra).unwrap(), b"new image");
    assert_eq!(d.get(|s, _| s.current_path().unwrap()), original);
    assert_eq!(d.text(), "海边");
    assert!(d.get(|s, cx| s.book.read(cx).deleting.is_none()));
}

#[gpui_kit::test]
fn sticky_does_not_start_a_library_and_finder_is_lazy(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, true);
    d.write("只显示便签");
    d.key("ctrl-s");
    assert!(d.get(|s, cx| {
        let b = s.book.read(cx);
        !b.listed
            && !b.indexed
            && !b.scanning
            && b.entries.is_empty()
            && s.sidebar.search.is_none()
            && s.finder.is_none()
    }));
    d.key("ctrl-f");
    assert!(d.get(|s, _| s.find_open && s.finder.is_some()));
    assert_eq!(d.text(), "只显示便签");
}

#[gpui_kit::test]
fn collapsing_releases_index_and_reopening_rechecks_disk(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = d.get(|s, cx| s.book.read(cx).folder.clone());
    fs::write(root.join("first.md"), "海岸").unwrap();
    d.click("search-body");
    assert_eq!(d.get(|s, cx| s.book.read(cx).hints.count()), 1);
    d.act(|s, w, cx| s.command(Cmd::Sidebar, w, cx));
    assert!(d.get(|s, cx| {
        let b = s.book.read(cx);
        !b.listed && !b.indexed && b.entries.is_empty() && b.hints.count() == 0
    }));
    fs::write(root.join("second.md"), "树叶").unwrap();
    d.act(|s, w, cx| s.command(Cmd::Search, w, cx));
    assert_eq!(d.get(|s, cx| s.book.read(cx).hints.count()), 2);
    d.click("search-body");
    assert!(d.get(|s, cx| {
        let b = s.book.read(cx);
        b.entries.len() == 2 && !b.indexed && b.hints.count() == 0
    }));
    d.act(|s, w, cx| s.command(Cmd::Refresh, w, cx));
    assert!(!d.get(|s, cx| s.book.read(cx).indexed));
}

#[gpui_kit::test]
fn windows_share_an_image_and_release_it_independently(cx: &mut TestAppContext) {
    use std::sync::Arc;
    let mut main = Desk::new(cx, false);
    main.click("welcome-create");
    let pic = main.get(|s, cx| s.book.read(cx).folder.join("shared.png"));
    image::RgbaImage::from_pixel(256, 160, image::Rgba([22, 54, 212, 255]))
        .save(&pic)
        .unwrap();
    main.act(|s, w, cx| s.insert_images(std::slice::from_ref(&pic), w, cx));
    let a = main.get(|s, cx| s.images.read(cx).first_pixels().unwrap());
    let mut sticky = main.float_current(cx);
    let b = sticky.get(|s, cx| s.images.read(cx).first_pixels().unwrap());
    assert!(Arc::ptr_eq(&a, &b));
    main.click("mode-Edit");
    assert_eq!(main.get(|s, cx| s.images.read(cx).usage()), 0);
    assert_eq!(sticky.get(|s, cx| s.images.read(cx).usage()), 256 * 160 * 4);
    sticky.click("mode-Edit");
    assert_eq!(sticky.get(|s, cx| s.images.read(cx).usage()), 0);
    image::RgbaImage::from_pixel(260, 120, image::Rgba([40, 85, 30, 255]))
        .save(&pic)
        .unwrap();
    main.click("mode-Preview");
    let c = main.get(|s, cx| s.images.read(cx).first_pixels().unwrap());
    assert!(!Arc::ptr_eq(&a, &c));
    assert_eq!(c.size(0).width.0, 260);
}

#[gpui_kit::test]
fn unused_cache_and_unchanged_settings_do_not_write(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = d.get(|s, cx| s.book.read(cx).store.root.clone());
    let cache = crate::storage::maintenance::cache(&root);
    let settings = root.join("leafnote.db");
    d.act(|s, _, cx| s.book.update(cx, |book, cx| book.persist(cx)));
    assert!(!cache.exists() && !settings.exists());
    d.act(|s, _, cx| {
        s.book.update(cx, |book, cx| {
            book.update_config(|cfg| cfg.allow_remote = true, cx);
            book.persist(cx);
        })
    });
    assert!(settings.exists());
    assert!(
        crate::storage::profile::load(&settings)
            .unwrap()
            .unwrap()
            .allow_remote
    );
    // A no-op close must not replace an unchanged file written by another tool.
    fs::write(&settings, b"{}").unwrap();
    d.act(|s, _, cx| {
        s.book.update(cx, |book, cx| {
            book.persist(cx);
            book.clean(false, cx).unwrap();
        })
    });
    assert_eq!(fs::read(&settings).unwrap(), b"{}");
    assert!(!cache.exists());
}

#[gpui_kit::test]
fn sticky_pin_is_per_window_and_theme_is_shared_by_default(cx: &mut TestAppContext) {
    use crate::domain::appearance::Mode;
    let mut main = Desk::new(cx, false);
    main.click("welcome-create");
    let mut first = main.float_current(cx);
    let mut second = main.float_current(cx);
    assert!(!main.get(|s, _| s.pinned));
    assert!(first.get(|s, _| s.pinned));
    assert!(second.get(|s, _| s.pinned));
    first.click("pin");
    assert!(!first.get(|s, _| s.pinned));
    assert!(second.get(|s, _| s.pinned));
    main.act(|s, w, cx| s.set_mode(0, Mode::Light, w, cx));
    let before = main.get(|s, cx| s.book.read(cx).config.profiles.clone());
    first.click("theme");
    main.draw();
    second.draw();
    for view in [&mut main, &mut first, &mut second] {
        assert!(view.get(|s, _| s.theme.unwrap().1));
        assert!(view.get(|s, _| s.reveal.is_none() && s.fade.is_none()));
    }
    assert!(!first.get(|s, _| s.pinned));
    main.key("ctrl-shift-l");
    first.draw();
    second.draw();
    assert!(!second.get(|s, _| s.theme.unwrap().1));
    assert_eq!(
        first.get(|s, cx| s.book.read(cx).config.profiles.clone()),
        before
    );
    first.key("ctrl-shift-p");
    assert!(first.get(|s, _| s.pinned));
    second.click("pin");
    assert!(!second.get(|s, _| s.pinned));
    assert!(first.get(|s, _| s.pinned));
}

#[gpui_kit::test]
fn selecting_a_swatch_does_not_change_mode_and_sync_has_its_own_switch(cx: &mut TestAppContext) {
    use crate::domain::appearance::Mode;
    let mut main = Desk::new(cx, false);
    main.click("welcome-create");
    let mut memo = main.float_current(cx);
    main.click("settings");
    main.click("auto-hide");
    assert!(!memo.get(|s, cx| s.book.read(cx).config.auto_hide));
    main.click("auto-hide");
    main.click("prefs-Theme");
    main.click("mode-Light");
    main.click("swatch-1");
    assert!(!main.get(|s, _| s.theme.unwrap().1));
    main.click("sync-mode");
    main.click("target-1");
    main.click("mode-Dark");
    memo.draw();
    assert!(memo.get(|s, _| s.theme.unwrap().1));
    assert!(!main.get(|s, _| s.theme.unwrap().1));
    main.click("sync-mode");
    assert!(main.get(|s, _| s.theme.unwrap().1));
    main.click("mode-System");
    assert!(main.get(|s, cx| {
        s.book
            .read(cx)
            .config
            .profiles
            .iter()
            .all(|p| p.mode == Mode::System)
    }));
    assert!(main.get(|s, cx| s.book.read(cx).config.sync));
    assert!(memo.get(|s, cx| s.book.read(cx).config.auto_hide));
}

#[gpui_kit::test]
fn only_the_initiator_reveals_and_reversing_cancels_stale_motion(cx: &mut TestAppContext) {
    use crate::domain::appearance::Mode;
    let mut main = Desk::new(cx, false);
    main.click("welcome-create");
    let mut memo = main.float_current(cx);
    main.act(|s, w, cx| s.set_mode(0, Mode::Light, w, cx));
    main.window.update(|w, cx| {
        cx.set_reduce_motion(false);
        main.view
            .update(cx, |s, cx| s.set_mode(0, Mode::Dark, w, cx));
    });
    assert!(main.get(|s, _| s.reveal.is_some() && s.fade.is_none()));
    assert!(memo.get(|s, _| s.reveal.is_none() && s.fade.is_some()));
    memo.window.update(|w, cx| {
        memo.view
            .update(cx, |s, cx| s.set_mode(1, Mode::Light, w, cx));
    });
    assert!(main.get(|s, _| s.reveal.is_none() && s.fade.is_some()));
    assert!(memo.get(|s, _| s.reveal.is_some() && s.fade.is_none()));
    main.window.update(|_, cx| cx.set_reduce_motion(true));
    main.draw();
    memo.draw();
    assert!(main.get(|s, _| s.reveal.is_none() && s.fade.is_none()));
    assert!(memo.get(|s, _| s.reveal.is_none() && s.fade.is_none()));
}

#[test]
fn sticky_bounds_fit_negative_displays_and_reject_unreachable_origins() {
    let monitor = Bounds::new(
        gpui_kit::point(px(-1080.), px(0.)),
        size(px(1080.), px(692.)),
    );
    assert!(super::fit_sticky([500, 100, 500, 500], monitor).is_none());
    let b = super::fit_sticky([-30, 670, 400, 2000], monitor).unwrap();
    assert_eq!(b.size, size(px(426.), px(692.)));
    assert_eq!(b.right(), px(0.));
    assert_eq!(b.top(), px(0.));
}

#[gpui_kit::test]
fn reopen_restores_markdown_offsets_only_for_an_unchanged_note(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let p = d.get(|s, cx| s.book.read(cx).folder.join("旅途.md"));
    fs::write(
        &p,
        format!("\u{feff}{}\r\n尾页", "雨后\r\n\r\n".repeat(19840)),
    )
    .unwrap();
    d.act(|s, w, cx| s.open(p.clone(), w, cx));
    d.act(|s, _, cx| {
        s.doc()
            .unwrap()
            .update(cx, |doc, cx| doc.load(super::Direction::Next, cx))
    });
    d.key("right right");
    let offsets = |s: &Room, cx: &App| {
        s.current()
            .unwrap()
            .editor
            .read(cx)
            .reading_offsets(cx)
            .unwrap()
    };
    let (caret, top) = d.get(offsets);
    assert!(top > 80_000 && caret > top);
    d.act(|s, w, cx| s.close_tab(0, w, cx));
    d.act(|s, w, cx| s.open(p.clone(), w, cx));
    assert_eq!(d.get(offsets), (caret, top));
    d.act(|s, w, cx| s.close_tab(0, w, cx));
    fs::write(&p, "新内容").unwrap();
    d.act(|s, w, cx| s.open(p, w, cx));
    assert_eq!(d.get(offsets), (0, 0));
}

#[gpui_kit::test]
fn index_policy_and_cache_cleanup_do_not_remove_preferences_or_sources(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let path = d.get(|s, cx| s.book.read(cx).folder.join("本地.md"));
    fs::write(&path, "文字保留").unwrap();
    d.click("settings");
    d.click("prefs-Storage");
    d.click("storage-space");
    d.click("index-auto");
    assert!(d.get(|s, cx| s.book.read(cx).indexed && s.book.read(cx).hints.count() == 1));
    d.click("index-off");
    d.act(|s, _, cx| {
        s.book.update(cx, |b, cx| {
            b.rebuild(true, cx);
            b.persist(cx);
            b.clean(false, cx).unwrap();
        })
    });
    assert!(d.get(|s, cx| !s.book.read(cx).indexed && s.book.read(cx).hints.count() == 0));
    let root = d.get(|s, cx| s.book.read(cx).store.root.clone());
    assert!(crate::storage::database::check(&root).unwrap());
    let cfg = crate::storage::profile::load(&root.join(crate::storage::database::NAME))
        .unwrap()
        .unwrap();
    assert_eq!(cfg.index_mode, crate::domain::settings::IndexMode::Off);
    d.click("index-demand");
    assert!(!d.get(|s, cx| s.book.read(cx).indexed));
    assert_eq!(fs::read_to_string(path).unwrap(), "文字保留");
}

#[gpui_kit::test]
fn replace_uses_the_live_selection_and_one_undo_step(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.write("Rain 51 rain 63 raining");
    d.act(|s, w, cx| {
        s.current().unwrap().editor.update(cx, |e, cx| {
            e.restore(crate::markdown::buffer::Sel { anchor: 0, head: 4 }, w, cx)
        })
    });
    d.key("ctrl-h");
    assert_eq!(
        d.get(|s, cx| s.finder.as_ref().unwrap().read(cx).value().to_string()),
        "Rain"
    );
    d.click("find-word");
    d.window
        .executor()
        .advance_clock(std::time::Duration::from_millis(150));
    d.draw();
    assert_eq!(
        d.get(|s, cx| s.current().unwrap().editor.read(cx).match_count()),
        2
    );
    d.act(|s, w, cx| {
        s.find_controls
            .replacement
            .as_ref()
            .unwrap()
            .update(cx, |v, cx| v.set_value("Cloud", w, cx))
    });
    d.click("replace-all");
    assert_eq!(d.text(), "Cloud 51 Cloud 63 raining");
    d.click("find-close");
    assert_eq!(
        d.get(|s, cx| s.current().unwrap().editor.read(cx).match_count()),
        0
    );
    d.key("ctrl-z");
    assert_eq!(d.text(), "Rain 51 rain 63 raining");
    assert!(
        fs::read(d.get(|s, _| s.current_path().unwrap()))
            .unwrap()
            .is_empty()
    );
}

#[gpui_kit::test]
fn invalid_expression_stays_inline_without_mutating_the_sticky(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, true, 426., 286.);
    d.write("May 2");
    d.key("ctrl-h");
    d.click("find-pattern");
    d.act(|s, w, cx| {
        s.finder
            .as_ref()
            .unwrap()
            .update(cx, |v, cx| v.set_value("[", w, cx))
    });
    d.click("replace-all");
    assert_eq!(d.text(), "May 2");
    assert!(d.get(
        |s, _| matches!(s.find_status, super::find::Status::Invalid(_)) && s.dialog.is_none()
    ));
    assert!(d.bounds("find-close").right() <= px(426.));
    d.act(|s, w, cx| {
        s.finder
            .as_ref()
            .unwrap()
            .update(cx, |v, cx| v.set_value(r"May (\d)", w, cx));
        s.find_controls
            .replacement
            .as_ref()
            .unwrap()
            .update(cx, |v, cx| v.set_value("$1 May", w, cx));
    });
    d.click("find-next");
    d.click("replace-one");
    assert_eq!(d.text(), "2 May");
}
