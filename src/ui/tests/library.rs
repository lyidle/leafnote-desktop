//! User-facing checks for the shared folder list. All data lives under Desk's
//! fresh temporary profile, including any delete and rename candidates.
use super::*;
use gpui_kit::MouseButton;
mod batch;
mod dragging;
mod pins;
impl Desk {
    fn double_click(&mut self, id: &'static str) {
        self.click(id);
        let position = self.bounds(id).center();
        self.window.simulate_event(gpui_kit::MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count: 2,
            ..Default::default()
        });
        self.window.simulate_event(gpui_kit::MouseUpEvent {
            position,
            button: MouseButton::Left,
            click_count: 2,
            ..Default::default()
        });
        self.draw();
    }
}
use crate::storage::index::Sort;
use std::path::{Path, PathBuf};

fn root(d: &mut Desk) -> PathBuf {
    d.get(|s, cx| s.book.read(cx).folder.clone())
}
fn current(d: &mut Desk) -> PathBuf {
    d.get(|s, _| s.current_path().unwrap())
}
fn folder(d: &mut Desk) -> PathBuf {
    d.get(|s, cx| s.sidebar_folder(cx))
}
fn name(d: &mut Desk, new: &str) {
    d.act(|s, w, cx| {
        let Some(Dialog::Rename(_, field) | Dialog::Folder(_, field)) = &s.dialog else {
            panic!("missing filename dialog")
        };
        field.update(cx, |f, cx| f.set_value(new.to_string(), w, cx));
    });
    d.click("confirm");
}
fn row_action(d: &mut Desk, at: &'static str, action: &'static str) {
    d.hover(at);
    d.click(action);
}

#[gpui_kit::test]
fn library_opens_with_double_click_or_enter_and_honours_the_single_click_setting(
    cx: &mut TestAppContext,
) {
    let mut d = Desk::new(cx, false);
    let library = root(&mut d);
    let dir = library.join("收集");
    let note = dir.join("笔记.md");
    fs::create_dir(&dir).unwrap();
    fs::write(&note, "打开方式").unwrap();
    d.click("side-refresh");
    d.click("file-0");
    assert_eq!(folder(&mut d), library);
    assert_eq!(
        d.get(|s, _| s.sidebar.selected().cloned()),
        Some(dir.clone())
    );
    d.key("enter");
    assert_eq!(folder(&mut d), dir);
    d.click("file-0");
    assert_ne!(d.get(|s, _| s.current_path()), Some(note.clone()));
    d.double_click("file-0");
    assert_eq!(current(&mut d), note);
    d.click("change-folder");
    d.click("sidebar-settings");
    d.click("open-single");
    assert!(d.get(|s, cx| s.book.read(cx).config.single_click_open));
    d.key("escape");
    d.click("file-0");
    assert_eq!(folder(&mut d), dir);
    d.click("sidebar-settings");
    d.click("open-double");
    assert!(!d.get(|s, cx| s.book.read(cx).config.single_click_open));
}

#[gpui_kit::test]
fn sticky_picker_takes_whole_page_and_returns_to_same_editor(cx: &mut TestAppContext) {
    let mut sticky = Desk::new(cx, true);
    let start = current(&mut sticky);
    let library = root(&mut sticky);
    let trip = library.join("周末");
    fs::create_dir(&trip).unwrap();
    let photo = trip.join("晨光.md");
    fs::write(&photo, "山里的风景").unwrap();
    sticky.write("今天的计划");
    let document = sticky.get(|s, _| s.doc().unwrap());
    let open = sticky.get(|s, cx| s.book.read(cx).config.sidebar_open);
    for (width, height) in [(604., 514.), (426., 286.), (940., 690.)] {
        sticky.window.simulate_resize(size(px(width), px(height)));
        sticky.draw();
        sticky.click("sticky-open");
        let list = sticky.bounds("library-pane");
        assert_eq!(list.left(), px(0.));
        assert_eq!(list.size.width, px(width));
        assert_eq!(list.bottom(), px(height));
        assert!(sticky.position("sidebar-grip").is_none() && sticky.position("markdown").is_none());
        assert!(sticky.bounds("file-0").bottom() <= sticky.bounds("picker-external").top());
        let sort = sticky.bounds("sort-trigger");
        let refresh = sticky.bounds("side-refresh");
        let views = sticky.bounds("show-details");
        let grid = sticky.bounds("show-tiles");
        assert!(views.right() <= grid.left() && grid.right() <= refresh.left());
        assert!(refresh.right() <= list.right() && sort.right() <= list.right());
        if height < 335. {
            assert!(sort.bottom() <= views.top());
            assert!(sticky.bounds("side-folder").right() <= sort.left());
        } else {
            assert!(sort.right() <= views.left());
        }
        assert!(!sticky.get(|s, cx| s.book.read(cx).listed));
        sticky.click("picker-close");
        assert_eq!(current(&mut sticky), start);
        assert_eq!(sticky.get(|s, _| s.doc()), Some(document.clone()));
        assert_eq!(sticky.text(), "今天的计划");
    }
    sticky.key("ctrl-o");
    sticky.double_click("file-0");
    assert_eq!(folder(&mut sticky), trip);
    sticky.key("escape");
    assert!(!sticky.get(|s, _| s.sidebar.open));
    sticky.key("ctrl-o");
    sticky.double_click("file-0");
    sticky.answer(cx, "escape");
    assert_eq!(sticky.text(), "今天的计划");
    sticky.key("ctrl-s");
    sticky.click("sticky-open");
    sticky.double_click("file-0");
    assert_eq!(current(&mut sticky), photo);
    assert_eq!(sticky.text(), "山里的风景");
    assert_eq!(fs::read_to_string(start).unwrap(), "今天的计划");
    assert!(sticky.get(|s, cx| !s.sidebar.open
        && s.sidebar.search.is_none()
        && s.tabs.len() == 1
        && s.book.read(cx).config.sidebar_open == open));
}

#[gpui_kit::test]
fn rename_folder_rebases_cold_hot_and_sticky_without_losing_dirty_text(cx: &mut TestAppContext) {
    let mut main = Desk::new(cx, false);
    let library = root(&mut main);
    let original = library.join("旧相册");
    let after = library.join("旅行照片");
    fs::create_dir(&original).unwrap();
    let a = original.join("路线.txt");
    let b = original.join("日落.md");
    fs::write(&a, "路线").unwrap();
    fs::write(&b, "日落").unwrap();
    main.click("side-refresh");
    main.act(|s, w, cx| {
        s.open_many(vec![a.clone(), b.clone()], w, cx);
        s.config(|cfg| cfg.manual = vec![a.clone(), b.clone()], cx);
    });
    let mut sticky = main.float_current(cx);
    sticky.click("sticky-open");
    sticky.double_click("file-0");
    assert_eq!(folder(&mut sticky), original);
    assert_eq!(folder(&mut main), library);
    main.write("明天的");
    row_action(&mut main, "file-0", "rename-0");
    name(&mut main, "旅行照片");
    sticky.draw();
    assert!(!original.exists());
    assert_eq!(folder(&mut sticky), after);
    assert_eq!(current(&mut sticky), after.join("日落.md"));
    assert_eq!(current(&mut main), after.join("日落.md"));
    assert!(main.get(|s, cx| s.tabs.len() == 2
        && s.tabs[0].live.is_none()
        && s.tabs[0].path == after.join("路线.txt")
        && s.book.read(cx).config.manual == [after.join("路线.txt"), after.join("日落.md")]
        && s.book.read(cx).config.recent.first() == Some(&after.join("日落.md"))));
    sticky.click("picker-close");
    assert_eq!(main.text(), sticky.text());
    sticky.key("ctrl-s");
    assert_eq!(
        fs::read_to_string(after.join("日落.md")).unwrap(),
        "明天的日落"
    );
    assert!(!original.exists());
    main.click("tab-0");
    assert_eq!(main.text(), "路线");
    main.key("f2");
    name(&mut main, "旅程");
    assert_eq!(current(&mut main), after.join("旅程.txt"));
    assert!(after.join("旅程.txt").is_file());
}

#[gpui_kit::test]
fn untouched_item_can_be_renamed_and_deleted_without_activating_a_tab(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, true);
    let dir = root(&mut d);
    let active = current(&mut d);
    let before = dir.join("图一.md");
    let after = dir.join("风景.md");
    fs::write(&before, b"fixture").unwrap();
    fs::write(dir.join("参考.png"), b"original").unwrap();
    fs::write(dir.join("原文.txt"), "plain text").unwrap();
    d.click("sticky-open");
    set_first(&mut d, &active);
    assert!(d.position("file-2").is_none());
    let menu_action = |d: &mut Desk, id: &'static str| {
        d.hover("file-1");
        assert!(d.position("rename-1").is_none() && d.position("remove-1").is_none());
        let at = d.bounds("file-1").center();
        d.window
            .simulate_mouse_down(at, MouseButton::Right, Default::default());
        d.window
            .simulate_mouse_up(at, MouseButton::Right, Default::default());
        d.draw();
        d.click(id);
    };
    menu_action(&mut d, "path-name");
    name(&mut d, "风景");
    assert!(after.is_file() && !before.exists());
    assert_eq!(current(&mut d), active);
    menu_action(&mut d, "path-delete");
    d.click("cancel");
    assert!(after.is_file());
    menu_action(&mut d, "path-delete");
    d.click("confirm");
    assert!(!after.exists());
    assert!(d.get(|s, _| s.sidebar.open && s.tabs.len() == 1));
    assert_eq!(current(&mut d), active);
    d.click("picker-close");
    d.write("继续写");
    assert_eq!(d.text(), "继续写");
}

#[gpui_kit::test]
fn sidebar_navigation_keys_and_per_folder_manual_order(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let library = root(&mut d);
    d.click("side-folder");
    name(&mut d, "收集");
    let collect = library.join("收集");
    assert!(collect.is_dir());
    d.double_click("file-0");
    assert_eq!(folder(&mut d), collect);
    d.click("side-new");
    let first = current(&mut d);
    assert_eq!(first.parent(), Some(collect.as_path()));
    let other = collect.join("日程.md");
    fs::write(&other, "日程").unwrap();
    d.click("side-refresh");
    set_first(&mut d, &first);
    d.click("change-folder");
    assert_eq!(folder(&mut d), library);
    let ordering = d.get(|s, cx| s.book.read(cx).config.manual.clone());
    assert_eq!(ordering, [first.clone(), other.clone()]);
    d.click("side-new");
    let root_note = current(&mut d);
    set_first(&mut d, &root_note);
    assert!(d.get(|s, cx| s.book.read(cx).config.manual.starts_with(&ordering)));
    d.key("ctrl-p down down enter");
    assert_eq!(folder(&mut d), collect);
    d.key("down f2");
    name(&mut d, "新名称");
    assert!(!first.exists() && collect.join("新名称.md").is_file());
    assert_eq!(current(&mut d), root_note);
    d.key("ctrl-p down");
    let selected = d.get(|s, _| s.sidebar.selected().cloned()).unwrap();
    d.key(if cfg!(target_os = "macos") {
        "cmd-backspace"
    } else {
        "delete"
    });
    assert!(d.get(|s, _| matches!(&s.dialog,Some(Dialog::Delete(p)) if p.targets() == std::slice::from_ref(&selected))));
    d.click("cancel");
    assert!(selected.is_file());
}
fn set_first(d: &mut Desk, path: &Path) {
    d.act(|s, _, cx| {
        s.sort_by(Sort::Name, false, cx);
    });
    d.act(|s, _, cx| {
        s.sort_by(Sort::Manual, false, cx);
    });
    d.act(|s, _, cx| s.move_item(path, true, cx));
}

#[gpui_kit::test]
fn folder_listing_and_body_index_are_shared_only_when_requested(cx: &mut TestAppContext) {
    let mut main = Desk::new(cx, false);
    main.key("ctrl-n");
    let mut memo = main.float_current(cx);
    let dir = root(&mut main).join("文稿");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("Deep.md"), "简短正文").unwrap();
    main.click("side-refresh");
    assert!(main.get(|s, cx| !s.book.read(cx).listed && s.book.read(cx).entries.is_empty()));
    memo.click("sticky-open");
    memo.click("search-body");
    assert!(main.get(|s, cx| s.book.read(cx).indexed && s.book.read(cx).entries.len() == 2));
    main.click("search-body");
    memo.click("picker-close");
    assert!(main.get(|s, cx| s.book.read(cx).indexed));
    main.click("search-body");
    assert!(!main.get(|s, cx| s.book.read(cx).indexed));
    memo.key("ctrl-p d e e p enter");
    assert_eq!(memo.text(), "简短正文");
    main.key("ctrl-shift-b");
    assert!(main.get(|s, cx| !s.book.read(cx).listed && s.book.read(cx).entries.is_empty()));
}

#[gpui_kit::test]
fn sorting_menu_works_in_both_windows_and_directions_are_explicit(cx: &mut TestAppContext) {
    let mut main = Desk::new(cx, false);
    main.key("ctrl-n");
    let mut memo = main.float_current(cx);
    memo.click("sticky-open");
    for d in [&mut main, &mut memo] {
        d.click("sort-trigger");
        d.click("sort-choice-arrow-down-wide-narrow");
        assert!(
            d.get(|s, cx| s.book.read(cx).config.sort == Sort::Size
                && s.book.read(cx).config.descending)
        );
        d.click("sort-trigger");
        d.click("sort-choice-arrow-up");
        assert!(!d.get(|s, cx| s.book.read(cx).config.descending));
        d.click("sort-trigger");
        d.click("sort-choice-grip-vertical");
        assert_eq!(d.get(|s, cx| s.book.read(cx).config.sort), Sort::Manual);
        d.click("sort-trigger");
        assert!(d.position("sort-choice-arrow-up").is_none());
        d.click("sort-choice-file-clock");
        assert_eq!(d.get(|s, cx| s.book.read(cx).config.sort), Sort::Modified);
    }
}

#[gpui_kit::test]
fn compact_picker_keeps_sort_trigger_and_both_directions_in_view(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, true, 426., 286.);
    d.click("sticky-open");
    for (width, height) in [(426., 286.), (604., 514.), (426., 334.), (426., 335.)] {
        d.window.simulate_resize(size(px(width), px(height)));
        d.draw();
        d.click("sort-trigger");
        let trigger = d.bounds("sort-trigger");
        let first = d.bounds("sort-choice-file-clock");
        let last = d.bounds("sort-choice-arrow-up");
        assert!(
            first.top() >= trigger.bottom() - px(1.),
            "trigger: {trigger:?}, top: {first:?}"
        );
        assert!(last.bottom() <= px(height) && first.left() >= px(0.) && last.right() <= px(width));
        d.click("sort-choice-arrow-up");
        assert!(!d.get(|s, cx| s.book.read(cx).config.descending));
        d.click("sort-trigger");
        d.click("sort-choice-arrow-down");
        assert!(d.get(|s, cx| s.book.read(cx).config.descending));
    }
}

fn search_notes(d: &mut Desk, word: &str) {
    d.window.update(|_, cx| {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(word.to_owned()))
    });
    d.key("ctrl-a ctrl-v");
    d.window
        .executor()
        .advance_clock(std::time::Duration::from_millis(160));
    d.draw();
}
#[gpui_kit::test]
fn full_search_finds_short_chinese_words_and_lands_in_a_saved_segment(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let p = root(&mut d).join("日记.md");
    fs::write(
        &p,
        format!(
            "\u{feff}{}下过一场雨\r\n万里晴空",
            "年轮里的故事\r\n\r\n".repeat(14000)
        ),
    )
    .unwrap();
    d.key("ctrl-shift-f");
    assert!(d.get(|s, _| s.sidebar.full_search()));
    search_notes(&mut d, "晴");
    d.bounds("result-0");
    d.key("enter");
    assert_eq!(current(&mut d), p);
    assert!(!d.get(|s, _| s.sidebar.full_search()));
    assert_eq!(
        d.get(|s, cx| {
            let live = s.current().unwrap();
            let n = live.doc.read(cx);
            assert!(n.slice.as_ref().unwrap().start.byte > 0);
            n.data.as_ref().unwrap().text[live.editor.read(cx).sel.range()].to_owned()
        }),
        "晴"
    );
    d.write("彩");
    d.key("ctrl-shift-f");
    search_notes(&mut d, "晴空");
    d.double_click("result-0");
    assert!(d.text().contains("彩空"));
    assert!(fs::read_to_string(&p).unwrap().contains("晴空"));
}

#[gpui_kit::test]
fn sidebar_remembers_scope_and_restores_the_directory_on_escape(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let dir = root(&mut d).join("旅行");
    fs::create_dir_all(dir.join("夏日")).unwrap();
    fs::write(dir.join("夏日/夜.md"), "西湖").unwrap();
    fs::write(dir.join("西湖.md"), "日记").unwrap();
    fs::write(root(&mut d).join("夏天.md"), "西湖").unwrap();
    d.act(|s, w, cx| s.enter_folder(dir.clone(), w, cx));
    d.click("search-options");
    d.click("search-body-only");
    d.click("search-options");
    d.click("search-here");
    search_notes(&mut d, "西湖");
    d.bounds("file-0");
    assert!(d.position("file-1").is_none());
    d.key("escape");
    assert_eq!(folder(&mut d), dir);
    assert!(d.get(|s, cx| {
        let cfg = s.book.read(cx).config.search;
        cfg.scope == crate::storage::index::Scope::Text && cfg.folder && !s.sidebar.has_results()
    }));
    d.key("ctrl-p");
    search_notes(&mut d, "西湖");
    d.key("down enter");
    assert_eq!(current(&mut d), dir.join("夏日/夜.md"));
}

#[gpui_kit::test]
fn import_review_is_selective_and_keeps_the_source(cx: &mut TestAppContext) {
    use crate::storage::manage::incoming::SourceSet;
    let mut d = Desk::sized(cx, false, 800., 544.);
    let target = root(&mut d);
    let src = tempfile::tempdir().unwrap();
    let p = src.path().join("读书");
    fs::create_dir(&p).unwrap();
    fs::write(p.join("甲.md"), "春分").unwrap();
    fs::write(p.join("乙.md"), "初夏").unwrap();
    d.click("change-folder");
    d.bounds("import-folder");
    d.bounds("import-notes");
    d.key("escape");
    d.act(|s, w, cx| s.preview_import(SourceSet::Directory(p.clone()), w, cx));
    d.click("import-none");
    d.click("confirm");
    assert!(d.get(|s, _| s.field_error.is_some() && matches!(s.dialog, Some(Dialog::Import(_)))));
    d.click("import-select");
    d.click("import-choice-0");
    d.click("confirm");
    assert!(d.get(|s, cx| s.dialog.is_none() && !s.book.read(cx).copying));
    assert_eq!(fs::read_dir(&p).unwrap().count(), 2);
    assert_eq!(fs::read_dir(target.join("读书")).unwrap().count(), 1);
    assert_eq!(folder(&mut d), target.join("读书"));
}

#[gpui_kit::test]
fn full_search_keeps_a_match_across_a_hard_page_boundary(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let p = root(&mut d).join("长行.md");
    let filler = "a".repeat(crate::storage::file::PAGE_BYTES - 3);
    fs::write(&p, format!("{filler}枫叶{filler}")).unwrap();
    d.key("ctrl-shift-f");
    search_notes(&mut d, "枫叶");
    d.key("enter");
    assert_eq!(current(&mut d), p);
    assert_eq!(
        d.get(|s, cx| {
            let t = s.current().unwrap();
            t.doc.read(cx).data.as_ref().unwrap().text[t.editor.read(cx).sel.range()].to_owned()
        }),
        "枫叶"
    );
}
