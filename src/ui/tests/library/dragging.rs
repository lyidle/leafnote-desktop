//! Drive GPUI's real pointer/drop dispatch, including a modifier changed at
//! release. The desktop, user's keyboard focus and actual notebooks are untouched.
use super::*;
use crate::domain::settings::{BrowserOptions, DragModifier, LibraryView};
use gpui_kit::{Modifiers, MouseButton, Point, point};

fn alternate() -> Modifiers {
    Modifiers {
        control: cfg!(not(target_os = "macos")),
        alt: cfg!(target_os = "macos"),
        ..Default::default()
    }
}
fn drag(d: &mut Desk, from: &'static str, to: Point<Pixels>, start: Modifiers, finish: Modifiers) {
    let pos = d.bounds(from).center();
    d.window.simulate_mouse_down(pos, MouseButton::Left, start);
    d.draw();
    d.window
        .simulate_mouse_move(point(pos.x + px(9.), pos.y), MouseButton::Left, start);
    d.draw();
    d.window.simulate_mouse_move(to, MouseButton::Left, start);
    d.draw();
    d.window.simulate_mouse_up(to, MouseButton::Left, finish);
    d.draw();
}
fn options(d: &mut Desk) -> BrowserOptions {
    d.get(|s, cx| s.book.read(cx).config.browser)
}
fn ordered(d: &mut Desk) -> Vec<PathBuf> {
    d.get(|s, cx| s.book.read(cx).config.manual.clone())
}

#[gpui_kit::test]
fn files_travel_between_folder_and_header_in_every_sort_and_layout(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = root(&mut d);
    let folder = root.join("旅行");
    fs::create_dir(&folder).unwrap();
    let file = root.join("水边.md");
    let moved = folder.join("水边.md");
    fs::write(&file, "湖岸").unwrap();
    d.click("side-refresh");
    for (sort, _) in Sort::ALL {
        d.act(|s, _, cx| s.sort_by(sort, false, cx));
        for view in ["show-details", "show-tiles"] {
            d.click(view);
            let to = d.bounds("file-0").center();
            drag(&mut d, "file-1", to, alternate(), Modifiers::default());
            assert!(moved.is_file() && !file.exists(), "{sort:?}/{view}");
            assert_eq!(d.get(|s, _| s.tabs.len()), 0);
            d.click("file-0");
            let back = d.bounds("change-folder").center();
            drag(
                &mut d,
                "file-0",
                back,
                Modifiers::default(),
                Modifiers::default(),
            );
            assert!(file.is_file() && !moved.exists(), "{sort:?}/{view}");
            d.click("change-folder");
            assert_eq!(fs::read_to_string(&file).unwrap(), "湖岸");
        }
    }
}

#[gpui_kit::test]
fn copy_modifier_checked_on_release_and_conflicts_preserve_existing_files(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = root(&mut d);
    let folder = root.join("旅行");
    fs::create_dir(&folder).unwrap();
    let file = root.join("雨.md");
    let dest = folder.join("雨.md");
    fs::write(&file, "雨天").unwrap();
    d.click("side-refresh");
    let to = d.bounds("file-0").center();
    drag(&mut d, "file-1", to, Modifiers::default(), alternate());
    assert_eq!(fs::read_to_string(&dest).unwrap(), "雨天");
    assert!(file.is_file());
    fs::write(&dest, "留着").unwrap();
    drag(&mut d, "file-1", to, alternate(), alternate());
    assert_eq!(
        fs::read_to_string(folder.join("雨 - 副本.md")).unwrap(),
        "雨天"
    );
    drag(
        &mut d,
        "file-1",
        to,
        Modifiers::default(),
        Modifiers::default(),
    );
    assert_eq!(fs::read_to_string(&dest).unwrap(), "留着");
    assert_eq!(fs::read_to_string(file).unwrap(), "雨天");
    assert!(!d.get(|s, cx| s.book.read(cx).copying));
}

#[gpui_kit::test]
fn grid_reorder_uses_edges_of_folders_and_preserves_order_across_switches(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = root(&mut d);
    let folder = root.join("收集");
    fs::create_dir(&folder).unwrap();
    let paths = ["1.md", "2.md", "3.md"].map(|name| root.join(name));
    for p in &paths {
        fs::write(p, "笔记").unwrap();
    }
    d.click("side-refresh");
    d.act(|s, _, cx| s.sort_by(Sort::Name, false, cx));
    d.click("sort-trigger");
    d.click("sort-choice-grip-vertical");
    d.click("show-tiles");
    assert_eq!(d.get(|s, _| s.sidebar.columns()), 2);
    let cell = d.bounds("file-0");
    let other = d.bounds("file-1");
    assert_eq!(cell.top(), other.top());
    assert!(other.left() > cell.right() && cell.size.width > px(95.));
    let before = point(cell.left() + px(6.), cell.center().y);
    drag(
        &mut d,
        "file-3",
        before,
        Default::default(),
        Default::default(),
    );
    assert_eq!(
        ordered(&mut d),
        [
            paths[2].clone(),
            folder.clone(),
            paths[0].clone(),
            paths[1].clone()
        ]
    );
    assert!(paths[2].is_file());
    d.click("show-details");
    let last = d.bounds("file-3");
    let after = point(last.center().x, last.bottom() - px(5.));
    drag(
        &mut d,
        "file-0",
        after,
        Default::default(),
        Default::default(),
    );
    let expected = [
        folder.clone(),
        paths[0].clone(),
        paths[1].clone(),
        paths[2].clone(),
    ];
    assert_eq!(ordered(&mut d), expected);
    d.act(|s, _, cx| s.config(|c| c.browser.manual_drag = false, cx));
    drag(
        &mut d,
        "file-1",
        after,
        Default::default(),
        Default::default(),
    );
    assert_eq!(ordered(&mut d), expected);
    d.act(|s, _, cx| s.sort_by(Sort::Size, true, cx));
    d.act(|s, _, cx| s.sort_by(Sort::Manual, false, cx));
    assert_eq!(ordered(&mut d), expected);
    d.key("ctrl-shift-e ctrl-p down right down");
    assert_eq!(
        d.get(|s, _| s.sidebar.selected().cloned()),
        Some(paths[2].clone())
    );
}

#[gpui_kit::test]
fn settings_persist_and_change_drag_actions_in_sticky_and_main(cx: &mut TestAppContext) {
    let mut main = Desk::new(cx, false);
    main.key("ctrl-n");
    let mut sticky = main.float_current(cx);
    let file = current(&mut main);
    let root = root(&mut main);
    let dir = root.join("随笔");
    fs::create_dir(&dir).unwrap();
    main.click("side-refresh");
    sticky.click("sticky-open");
    main.click("sidebar-settings");
    main.click("prefs-Library");
    main.click("library-view-Tiles");
    main.click("manual-drag");
    main.click("drag-copy");
    main.click("prefs-Keys");
    main.click("drag-modifier-Shift");
    main.click("prefs-Library");
    main.click("sort-trigger");
    main.click("sort-choice-type");
    main.click("leave-settings");
    sticky.draw();
    let cfg = BrowserOptions {
        view: LibraryView::Tiles,
        manual_drag: false,
        copy_by_default: true,
        modifier: DragModifier::Shift,
    };
    assert_eq!(options(&mut main), cfg);
    assert_eq!(options(&mut sticky), cfg);
    assert!(sticky.get(|s, _| s.sidebar.columns()) > 2);
    assert_eq!(main.get(|s, cx| s.book.read(cx).config.sort), Sort::Name);
    main.act(|s, _, cx| s.book.update(cx, |b, cx| b.persist(cx)));
    let profile = main.get(|s, cx| s.book.read(cx).store.root.clone());
    let saved: crate::domain::settings::Settings =
        crate::storage::profile::load(&profile.join(crate::storage::database::NAME))
            .unwrap()
            .unwrap();
    assert_eq!(saved.browser, cfg);
    let to = sticky.bounds("file-0").center();
    let other = dir.join(file.file_name().unwrap());
    drag(
        &mut sticky,
        "file-1",
        to,
        Default::default(),
        Default::default(),
    );
    assert!(other.is_file() && file.is_file());
    fs::remove_file(&other).unwrap();
    main.write("未保存的正文");
    drag(
        &mut sticky,
        "file-1",
        to,
        Default::default(),
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    main.draw();
    assert_eq!(current(&mut main), other);
    assert_eq!(current(&mut sticky), other);
    assert_eq!(main.text(), "未保存的正文");
    assert!(sticky.get(|s, _| s.sidebar.open));
    sticky.click("picker-close");
    sticky.key("ctrl-s");
    assert_eq!(fs::read_to_string(other).unwrap(), "未保存的正文");
    assert!(!file.exists());
}

#[gpui_kit::test]
fn about_licenses_can_be_opened_and_collapsed_offline(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("sidebar-settings");
    d.click("prefs-About");
    d.bounds("export-notices");
    d.click("project-license");
    d.draw();
    d.click("project-license");
    d.click("license");
    d.click("license");
    d.click("leave-settings");
    d.bounds("show-tiles");
}

#[gpui_kit::test]
fn dragging_at_list_edge_scrolls_until_release_and_reflow_keeps_place(cx: &mut TestAppContext) {
    let mut main = Desk::new(cx, false);
    let root = root(&mut main);
    for k in 0..120 {
        fs::write(root.join(format!("文件{k:03}.md")), "内容").unwrap();
    }
    main.click("side-refresh");
    main.act(|s, w, cx| s.open(root.join("文件000.md"), w, cx));
    let mut sticky = main.float_current(cx);
    sticky.click("sticky-open");
    for (d, view) in [(&mut main, "show-details"), (&mut sticky, "show-tiles")] {
        d.click(view);
        let pos = d.bounds("file-0").center();
        let area = d.bounds("sidebar-scroll");
        let dest = point(pos.x, area.bottom() - px(2.));
        d.window
            .simulate_mouse_down(pos, MouseButton::Left, Default::default());
        d.draw();
        d.window.simulate_mouse_move(
            point(pos.x + px(9.), pos.y),
            MouseButton::Left,
            Default::default(),
        );
        d.draw();
        d.window
            .simulate_mouse_move(dest, MouseButton::Left, Default::default());
        for _ in 0..14 {
            d.draw();
        }
        assert!(d.position("file-0").is_none(), "no edge scroll in {view}");
        let first = |desk: &mut Desk| {
            (0..120)
                .find(|k| desk.position(&format!("file-{k}")).is_some())
                .unwrap()
        };
        let during = first(d);
        d.window
            .simulate_mouse_up(dest, MouseButton::Left, Default::default());
        d.draw();
        assert_eq!(first(d), during);
        d.key("ctrl-shift-e");
        assert!(
            d.position(&format!("file-{during}")).is_some(),
            "first={during} disappeared in {view}"
        );
        assert_eq!(d.text(), "内容");
    }
}

#[gpui_kit::test]
fn directory_drag_copies_subtree_and_moves_loaded_note_as_a_unit(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = root(&mut d);
    let pictures = root.join("A");
    let archive = root.join("B");
    fs::create_dir_all(pictures.join("assets")).unwrap();
    fs::create_dir(&archive).unwrap();
    fs::write(pictures.join("assets/湖.png"), "PNG").unwrap();
    let note = pictures.join("湖.md");
    fs::write(&note, "![湖](assets/湖.png)").unwrap();
    d.act(|s, w, cx| s.open(note.clone(), w, cx));
    d.click("side-refresh");
    d.act(|s, _, cx| s.sort_by(Sort::Name, false, cx));
    d.click("show-tiles");
    let target = d.bounds("file-1").center();
    drag(&mut d, "file-0", target, alternate(), alternate());
    assert!(pictures.join("湖.md").exists());
    assert_eq!(
        fs::read_to_string(archive.join("A/assets/湖.png")).unwrap(),
        "PNG"
    );
    assert_eq!(current(&mut d), note);
    // Reverse the direction. B (including its copy of A) moves into A.
    let target = d.bounds("file-0").center();
    drag(
        &mut d,
        "file-1",
        target,
        Default::default(),
        Default::default(),
    );
    assert!(pictures.join("B/A/湖.md").is_file() && !archive.exists());
    d.click("file-0");
    let parent = d.bounds("change-folder").center();
    drag(
        &mut d,
        "file-0",
        parent,
        Default::default(),
        Default::default(),
    );
    assert!(archive.join("A/湖.md").is_file());
    assert_eq!(current(&mut d), note);
}

#[gpui_kit::test]
fn manual_sidebar_offsets_move_on_screen_and_reverse_without_a_jump(cx: &mut TestAppContext) {
    use crate::ui::flip::FRAME;
    let mut d = Desk::new(cx, false);
    let root = root(&mut d);
    for i in 0..6 {
        fs::write(root.join(format!("{i}.md")), "sample").unwrap();
    }
    d.click("side-refresh");
    d.act(|s, _, cx| s.sort_by(Sort::Manual, false, cx));
    let before = ordered(&mut d);
    let start = d.bounds("file-1").center();
    let origin = d.bounds("file-2").top();
    let low = d.bounds("file-4");
    let high = d.bounds("file-0");
    let dest = point(low.center().x, low.bottom() - px(6.));
    let back = point(high.center().x, high.top() + px(6.));
    let left = MouseButton::Left;
    let frame = std::time::Instant::now();
    // Most Desk tests disable motion so order checks settle at once.
    d.window.update(|_, cx| cx.set_reduce_motion(false));
    FRAME.set(Some(frame));
    d.window
        .simulate_mouse_down(start, left, Default::default());
    d.window
        .simulate_mouse_move(point(start.x + px(9.), start.y), left, Default::default());
    d.draw();
    d.window.simulate_mouse_move(dest, left, Default::default());
    d.draw();
    let y = d.bounds("file-2").top();
    assert!(
        (y - origin).abs() < px(1.),
        "jump on first frame {y:?} {origin:?}"
    );
    FRAME.set(Some(frame + std::time::Duration::from_millis(55)));
    d.draw();
    let mid = d.bounds("file-2").top();
    assert!(
        mid < origin - px(5.) && mid > origin - low.size.height + px(4.),
        "mid {origin:?} {mid:?}"
    );
    d.window.simulate_mouse_move(back, left, Default::default());
    d.draw();
    let y = d.bounds("file-2").top();
    assert!((y - mid).abs() < px(1.), "jump on reverse {y:?} {mid:?}");
    assert_eq!(ordered(&mut d), before);
    FRAME.set(None);
    d.window.update(|_, cx| cx.set_reduce_motion(true));
    d.window.simulate_mouse_up(back, left, Default::default());
    d.draw();
    let mut expected = before;
    expected.swap(0, 1);
    assert_eq!(ordered(&mut d), expected);
}

#[gpui_kit::test]
fn full_drag_preview_follows_the_grab_point_and_copy_keeps_the_source(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let root = root(&mut d);
    for name in ["one.md", "two.md", "three.md"] {
        fs::write(root.join(name), "note").unwrap();
    }
    d.click("side-refresh");
    d.act(|s, _, cx| s.sort_by(Sort::Manual, false, cx));
    for mode in ["show-details", "show-tiles"] {
        d.click(mode);
        for modifier in [Modifiers::default(), alternate()] {
            let from = d.bounds("file-0");
            let start = from.center();
            let grab = point(start.x + px(9.), start.y);
            let to = d.bounds("file-1").center();
            d.window
                .simulate_mouse_down(start, MouseButton::Left, modifier);
            d.draw();
            d.window
                .simulate_mouse_move(grab, MouseButton::Left, modifier);
            d.draw();
            d.window
                .simulate_mouse_move(to, MouseButton::Left, modifier);
            d.draw();
            let preview = d.bounds("drag-file-content");
            assert!(
                (preview.size.width - from.size.width).abs() < px(1.),
                "{mode} {preview:?} {from:?}"
            );
            assert!((preview.size.height - from.size.height).abs() < px(1.));
            let delta = preview.origin - from.origin - (to - grab);
            assert!(
                delta.x.abs() < px(1.) && delta.y.abs() < px(1.),
                "{delta:?}"
            );
            if modifier == Modifiers::default() {
                assert!(d.bounds("file-placeholder").contains(&to));
            } else {
                assert!(d.position("file-placeholder").is_none());
                assert_eq!(d.bounds("file-0"), from);
            }
            d.window
                .simulate_mouse_up(point(px(500.), px(40.)), MouseButton::Left, modifier);
            d.draw();
            assert!(
                d.position("file-placeholder").is_none() && d.position("file-preview").is_none()
            );
        }
    }
}
