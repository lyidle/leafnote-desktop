use super::*;
use gpui_kit::{MouseButton, Point, point};

fn thumb(d: &mut Desk, id: &'static str, ratio: f32) -> Point<Pixels> {
    let r = d.bounds(id);
    let length = crate::ui::style::MIN_THUMB;
    point(
        r.right() - px(6.),
        r.top() + px(length / 2.) + (r.size.height - px(length)) * ratio,
    )
}
fn press(d: &mut Desk, id: &'static str) {
    let at = thumb(d, id, 0.);
    d.window
        .simulate_mouse_down(at, MouseButton::Left, Default::default());
    d.draw();
}
fn drag(d: &mut Desk, id: &'static str, ratio: f32) {
    let at = thumb(d, id, ratio);
    d.window
        .simulate_mouse_move(at, MouseButton::Left, Default::default());
    d.draw();
}
fn release(d: &mut Desk, id: &'static str, ratio: f32) {
    let at = thumb(d, id, ratio);
    d.window
        .simulate_mouse_up(at, MouseButton::Left, Default::default());
    d.draw();
}
fn status(d: &mut Desk) -> (usize, bool, bool) {
    d.get(|s, cx| s.current().unwrap().editor.read(cx).scroll_status())
}
const MD: &str = "markdown-scroll";

#[gpui_kit::test]
fn checkboxes_toggle_repeatedly_on_first_and_distant_rows_without_moving_the_view(
    cx: &mut TestAppContext,
) {
    let mut d = Desk::new(cx, false);
    let path = d.get(|s, cx| s.book.read(cx).folder.join("任务.md"));
    let original = format!("- [X] 第一项\n{}", "  * [ ] 待处理的事项\n".repeat(750));
    fs::write(&path, &original).unwrap();
    d.act(|s, w, cx| s.open(path.clone(), w, cx));
    let tasks = |d: &mut Desk| d.get(|s, cx| s.current().unwrap().editor.read(cx).visible_tasks());
    let click = |d: &mut Desk, at| {
        d.window.simulate_click(at, Default::default());
        d.draw();
    };
    let (first, box1) = tasks(&mut d)[0];
    assert_eq!(first, 3);
    let near = point(box1.left() + px(1.), box1.center().y);
    click(&mut d, near);
    assert!(d.text().starts_with("- [ ] 第一项"));
    click(&mut d, near);
    assert!(d.text().starts_with("- [x] 第一项"));
    d.key("ctrl-z");
    assert!(d.text().starts_with("- [ ] 第一项"));
    d.key("ctrl-z");
    assert_eq!(d.text(), original);
    let mut sticky = d.float_current(cx);
    for desk in [&mut d, &mut sticky] {
        let middle = thumb(desk, MD, 0.58);
        click(desk, middle);
        let before = status(desk).0;
        assert!(before > 350);
        let (pos, area) = tasks(desk)[3];
        let caret = desk.get(|s, cx| s.current().unwrap().editor.read(cx).sel);
        for expected in *b"x x " {
            click(desk, area.center());
            assert_eq!(desk.text().as_bytes()[pos], expected);
            assert_eq!(status(desk).0, before);
            assert_eq!(
                desk.get(|s, cx| s.current().unwrap().editor.read(cx).sel),
                caret
            );
        }
        let unchanged = desk.text();
        desk.click("mode-Preview");
        let target = tasks(desk)[0].1.center();
        click(desk, target);
        assert_eq!(desk.text(), unchanged);
        desk.click("mode-Live");
    }
    let (pos, area) = tasks(&mut sticky)[3];
    click(&mut sticky, area.center());
    d.draw();
    assert_eq!(d.text(), sticky.text());
    d.key("ctrl-s");
    assert_eq!(fs::read(&path).unwrap()[pos], b'x');
}

#[gpui_kit::test]
fn sticky_grip_controls_are_live_bounded_and_resettable(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("settings");
    let size = |d: &mut Desk| {
        d.get(|s, cx| {
            let g = s.book.read(cx).config.grip;
            (g.length, g.thickness)
        })
    };
    assert_eq!(size(&mut d), (68, 14));
    // Scroll to the edge controls, including on shorter displays.
    press(&mut d, "settings-scroll");
    drag(&mut d, "settings-scroll", 0.35);
    release(&mut d, "settings-scroll", 0.35);
    d.click("step-minus-length");
    d.click("step-plus-thickness");
    assert_eq!(size(&mut d), (67, 15));
    d.click("step-value-length");
    d.key("ctrl-a 1 6 2 enter");
    assert_eq!(size(&mut d), (162, 15));
    d.click("step-value-length");
    d.key("ctrl-a 9 escape");
    assert_eq!(size(&mut d), (162, 15));
    d.click("step-value-thickness");
    d.key("ctrl-a 9 9");
    d.click("step-value-length");
    assert_eq!(size(&mut d), (162, 24));
    d.act(|s, _, cx| {
        s.config(
            |c| {
                c.grip.length = 199;
                c.grip.thickness = 9;
            },
            cx,
        )
    });
    d.click("step-plus-length");
    d.click("step-minus-thickness");
    d.click("step-plus-length");
    d.click("step-minus-thickness");
    assert_eq!(size(&mut d), (200, 8));
    d.click("auto-hide");
    assert!(d.position("step-plus-length").is_none());
    d.click("auto-hide");
    assert_eq!(size(&mut d), (200, 8));
    d.click("grip-default");
    assert_eq!(size(&mut d), (68, 14));
}

#[gpui_kit::test]
fn main_and_picker_follow_the_pointer_before_release_without_resizing(cx: &mut TestAppContext) {
    let mut main = Desk::new(cx, false);
    let root = main.get(|s, cx| s.book.read(cx).folder.clone());
    for k in 0..120 {
        fs::write(root.join(format!("文件{k:03}.md")), "内容").unwrap();
    }
    main.click("side-refresh");
    main.act(|s, w, cx| s.open(root.join("文件000.md"), w, cx));
    let mut sticky = main.float_current(cx);
    sticky.click("sticky-open");
    let width = main.bounds("sidebar-grip");
    for d in [&mut main, &mut sticky] {
        let id = "sidebar-scroll";
        assert!(d.position("file-0").is_some());
        press(d, id);
        drag(d, id, 0.55);
        assert!(d.position("file-0").is_none(), "still at top");
        assert!(
            (50..85).any(|k| d.position(&format!("file-{k}")).is_some()),
            "did not follow"
        );
        drag(d, id, 1.);
        assert!(d.position("file-119").is_some(), "did not reach end");
        release(d, id, 1.);
        let at = thumb(d, id, 0.);
        d.window.simulate_click(at, Default::default());
        d.draw();
        assert!(d.position("file-0").is_some());
        assert_eq!(d.text(), "内容");
    }
    assert_eq!(width, main.bounds("sidebar-grip"));
}

#[gpui_kit::test]
fn editor_drag_and_track_click_work_in_three_modes_and_sticky(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.write("很短");
    assert_eq!(status(&mut d), (0, false, false));
    d.write(&"\n湖畔周记".repeat(840));
    d.key("ctrl-home");
    let mut sticky = d.float_current(cx);
    for desk in [&mut d, &mut sticky] {
        for mode in ["mode-Edit", "mode-Live", "mode-Preview"] {
            desk.click(mode);
            let cursor =
                |d: &mut Desk| d.get(|s, cx| s.current().unwrap().editor.read(cx).sel.head);
            let original = cursor(desk);
            assert_eq!(status(desk), (0, false, true), "{mode}");
            press(desk, MD);
            assert!(status(desk).1, "{mode} failed to grab thumb");
            drag(desk, MD, 0.5);
            assert!(
                (350..500).contains(&status(desk).0),
                "{mode} {:?}",
                status(desk)
            );
            drag(desk, MD, 1.);
            assert!(status(desk).0 > 800);
            release(desk, MD, 1.);
            assert!(!status(desk).1);
            let at = thumb(desk, MD, 0.);
            desk.window.simulate_click(at, Default::default());
            desk.draw();
            assert_eq!(status(desk).0, 0);
            assert_eq!(cursor(desk), original);
        }
    }
}

#[gpui_kit::test]
fn big_document_scrubs_across_pages_before_mouse_up(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    let path = d.get(|s, cx| s.book.read(cx).folder.join("长文.md"));
    let body = (0..24000)
        .map(|k| format!("第 {k:05} 行 · 湖畔的旅行手册\r\n"))
        .collect::<String>();
    fs::write(&path, &body).unwrap();
    d.act(|s, w, cx| s.open(path.clone(), w, cx));
    let page = |d: &mut Desk| {
        d.get(|s, cx| {
            let doc = s.doc().unwrap();
            let note = doc.read(cx);
            assert!(note.error.is_none(), "{:?}", note.error);
            let slice = note.slice.as_ref().unwrap();
            (slice.start.byte, slice.next.byte, note.trail.len())
        })
    };
    press(&mut d, MD);
    for ratio in [0.32, 0.74, 0.18, 1., 0.0] {
        drag(&mut d, MD, ratio);
        let (start, end, k) = page(&mut d);
        let expected = body.len() as f32 * ratio;
        assert!(
            expected >= start as f32 - 24000. && expected <= end as f32 + 24000.,
            "target {ratio}: {start}..{end} section {k}"
        );
        assert!(status(&mut d).1, "lost grip in section {k}");
        if ratio == 1. {
            assert_eq!(end, body.len() as u64);
        }
        if ratio == 0. {
            assert_eq!(start, 0);
        }
    }
    release(&mut d, MD, 0.);
    assert!(!status(&mut d).1);
    d.write("保留新增");
    let at = thumb(&mut d, MD, 1.);
    d.window.simulate_click(at, Default::default());
    d.draw();
    assert_eq!(page(&mut d).0, 0);
    assert!(
        d.text().starts_with("保留新增"),
        "position {:?}, inserted at {:?}",
        status(&mut d),
        d.text().find("保留新增")
    );
    d.act(|s, _, cx| {
        s.book
            .update(cx, |b, cx| b.set_auto_save(s.sticky, true, cx))
    });
    d.window.simulate_click(at, Default::default());
    d.draw();
    assert!(page(&mut d).2 > 0);
    assert_eq!(fs::read_to_string(path).unwrap(), format!("保留新增{body}"));
}

#[gpui_kit::test]
fn rich_document_round_trip_and_long_scrub(cx: &mut TestAppContext) {
    use crate::markdown::{
        buffer::{Buffer, Sel},
        inline,
        model::Kind,
    };
    let mut desk = Desk::new(cx, false);
    let dir = desk.get(|s, cx| s.book.read(cx).folder.clone());
    let path = dir.join("混合排版.md");
    let text = crate::metrics::fixture();
    let data = Buffer::new(text.clone(), None);
    let rows = &data.outline.rows;
    let tasks: Vec<_> = rows.iter().filter_map(|r| r.task_at(&text)).collect();
    let alerts = rows.iter().filter(|r| r.kind == Kind::Callout).count();
    let depth = rows.iter().map(|r| r.layers().len()).max().unwrap_or(0);
    let mut marked = 0;
    for row in rows {
        let pieces = inline::runs(&text, row.content..row.range.end, View::Preview, None);
        marked += pieces.iter().filter(|p| p.face.mark).count();
        for part in pieces {
            assert!(text.get(part.range).is_some());
        }
    }
    assert!(alerts >= 4 && depth >= 4 && tasks.len() >= 6 && marked > 0);
    eprintln!(
        "fixture bytes={} lines={} tasks={} callouts={alerts} depth={depth} highlights={marked} images={}",
        text.len(),
        text.lines().count(),
        tasks.len(),
        data.images_on(0..text.len()).len()
    );
    fs::write(&path, &text).unwrap();
    desk.act(|s, w, cx| s.open(path.clone(), w, cx));
    let mut sticky = desk.float_current(cx);
    for d in [&mut desk, &mut sticky] {
        for mode in ["mode-Edit", "mode-Preview", "mode-Live"] {
            d.click(mode);
            for ratio in [0.21, 0.51, 0.79, 1., 0.] {
                let at = thumb(d, MD, ratio);
                d.window.simulate_click(at, Default::default());
                d.draw();
            }
        }
        for &at in &tasks {
            d.act(|s, w, cx| {
                s.current()
                    .unwrap()
                    .editor
                    .update(cx, |e, cx| e.restore(Sel::point(at), w, cx))
            });
            let visible = d.get(|s, cx| s.current().unwrap().editor.read(cx).visible_tasks());
            let target = visible
                .iter()
                .find(|(p, _)| *p == at)
                .unwrap_or_else(|| panic!("missing task at {at}, visible {visible:?}"))
                .1;
            let old = status(d).0;
            d.window.simulate_click(target.center(), Default::default());
            d.draw();
            let after = d.text();
            let expected = if text.as_bytes()[at] == b' ' {
                b'x'
            } else {
                b' '
            };
            assert_eq!(after.as_bytes()[at], expected);
            assert!(text[..at] == after[..at] && text[at + 1..] == after[at + 1..]);
            assert_eq!(status(d).0, old);
            d.key("ctrl-z");
            assert!(d.text() == text);
        }
    }
    desk.draw();
    desk.key("ctrl-s");
    assert!(fs::read_to_string(path).unwrap() == text);
    let path = dir.join("混合长文.md");
    let bytes = if std::env::var_os("LEAFNOTE_TEST_MARKDOWN").is_some() {
        32 * 1024 * 1024
    } else {
        720000
    };
    let expanded = crate::metrics::repeat_fixture(&text, bytes);
    fs::write(&path, &expanded).unwrap();
    desk.act(|s, w, cx| s.open(path.clone(), w, cx));
    let mut sticky = desk.float_current(cx);
    let mut jumps = 0;
    for d in [&mut desk, &mut sticky] {
        for mode in ["mode-Edit", "mode-Preview", "mode-Live"] {
            d.click(mode);
            press(d, MD);
            for ratio in [0.32, 0.82, 0.07, 0.63, 1., 0.] {
                drag(d, MD, ratio);
                let (a, b, progress) = d.get(|s, cx| {
                    let note = s.doc().unwrap().read(cx);
                    assert!(note.error.is_none());
                    let p = note.slice.as_ref().unwrap();
                    (
                        p.start.byte as usize,
                        p.next.byte as usize,
                        s.current().unwrap().editor.read(cx).reading_percent(),
                    )
                });
                assert!(status(d).1, "drag ended early");
                assert!(
                    d.text() == expanded[a..b],
                    "displayed page differs from file at {a}..{b}"
                );
                assert!(b - a <= 100_000 && b > a);
                let target = expanded.len() as f32 * ratio;
                assert!(
                    a as f32 <= target + expanded.len() as f32 * 0.02
                        && b as f32 >= target - expanded.len() as f32 * 0.02,
                    "unexpected page at {ratio} ({a}..{b})"
                );
                assert!(
                    (progress as f32 - ratio * 100.).abs() < 1.1,
                    "{mode} ratio {ratio}, percent {progress}, section {a}..{b}"
                );
                if ratio == 1. {
                    assert_eq!(b, expanded.len())
                }
                if ratio == 0. {
                    assert_eq!(a, 0)
                }
                jumps += 1;
            }
            release(d, MD, 0.);
        }
    }
    assert!(fs::read_to_string(path).unwrap() == expanded);
    eprintln!(
        "long fixture={} bytes, {jumps} in-drag comparisons, {} checkbox toggles and undo",
        expanded.len(),
        tasks.len() * 2
    );
}

#[gpui_kit::test]
fn settings_rail_stays_at_the_window_edge_across_pages_and_widths(cx: &mut TestAppContext) {
    for width in [920., 1280., 1880.] {
        let mut desk = Desk::sized(cx, false, width, 730.);
        desk.click("settings");
        for (tab, id) in [
            ("prefs-Basics", "settings-scroll"),
            ("prefs-Keys", "keys-scroll"),
            ("prefs-Theme", "colors-scroll"),
            ("prefs-Code", "colors-scroll"),
            ("prefs-Storage", "settings-scroll"),
            ("prefs-Plugins", "settings-scroll"),
        ] {
            desk.click(tab);
            let bounds = desk.bounds(id);
            let edge = px(width - crate::ui::style::SCROLL_EDGE);
            assert!(
                (bounds.right() - edge).abs() <= px(1.),
                "{tab}: {bounds:?} expected {edge:?}"
            );
            assert!(bounds.size.height > px(80.));
        }
    }
}
