use super::*;
use gpui_kit::{MouseButton, MouseDownEvent, Point};

fn point_at(d: &mut Desk, range: std::ops::Range<usize>) -> Point<Pixels> {
    let bounds = d.bounds("markdown");
    let editor = d.get(|s, _| s.current().unwrap().editor.clone());
    d.window.update(|w, cx| {
        editor.update(cx, |e, cx| {
            e.bounds_for_range(range, bounds, w, cx).unwrap().center()
        })
    })
}

fn double_click(d: &mut Desk, position: Point<Pixels>) {
    d.window.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    d.window
        .simulate_mouse_up(position, MouseButton::Left, Default::default());
    d.draw();
}

#[gpui_kit::test]
fn double_click_selects_only_key_and_live_colors_follow_edits_in_both_windows(
    cx: &mut TestAppContext,
) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.act(|s, _, cx| {
        s.config(
            |cfg| {
                for p in &mut cfg.profiles {
                    p.add_callout("test-case", "自定义").unwrap();
                }
            },
            cx,
        )
    });
    let text = "> [!TEST-CASE]- 自己的标题\n> 保留 **正文**\n> 第三行\n普通段落";
    d.write(text);
    let mut sticky = d.float_current(cx);
    let title = point_at(&mut d, 5..8);
    double_click(&mut d, title);
    assert_eq!(
        d.get(|s, cx| s.current().unwrap().editor.read(cx).sel.range()),
        4..13
    );
    d.write("WARNING");
    let changed = text.replace("TEST-CASE", "WARNING");
    assert_eq!(d.text(), changed);
    sticky.draw();
    assert_eq!(sticky.text(), changed);
    for desk in [&mut d, &mut sticky] {
        assert_eq!(
            desk.get(|s, cx| s.current().unwrap().editor.read(cx).painted_colors(0)),
            Some((0xf7f2ec, 0xa06112))
        );
        let colors = desk.get(|s, cx| {
            let e = s.current().unwrap().editor.read(cx);
            (
                e.painted_colors(0),
                e.painted_colors(1),
                e.painted_colors(2),
                e.painted_colors(3),
            )
        });
        assert_eq!(colors.0, colors.1);
        assert_eq!(colors.1, colors.2);
        assert_eq!(colors.3, None);
    }
    d.key("ctrl-z");
    assert_eq!(d.text(), text);
    assert_eq!(
        d.get(|s, cx| s
            .current()
            .unwrap()
            .editor
            .read(cx)
            .painted_colors(0)
            .unwrap()
            .1),
        0x5264dc
    );
}

#[gpui_kit::test]
fn right_click_body_changes_only_the_type_then_one_undo_restores_it(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    let text = "> [!TIP]+ 早晨\n> 这里是正文\n> 继续\n\n> [!INFO] 相邻块";
    d.write(text);
    let at = point_at(&mut d, 15..17);
    d.window
        .simulate_mouse_down(at, MouseButton::Right, Default::default());
    d.window
        .simulate_mouse_up(at, MouseButton::Right, Default::default());
    d.draw();
    d.key("down");
    d.key("right");
    d.key("down down down enter");
    assert_eq!(d.text(), text.replace("TIP", "WARNING"));
    d.key("ctrl-z");
    assert_eq!(d.text(), text);
}

#[gpui_kit::test]
fn changing_inner_type_does_not_affect_ancestors_or_nested_tasks(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, true);
    let text = "> [!TIP] 早晨\n>> [!NOTE]- 清单\n>>   - [ ] **一** 与 ==二==\n>>> [!CAUTION]\n>>> 记录\n> 父层正文";
    d.write(text);
    let tasks = |d: &mut Desk| d.get(|s, cx| s.current().unwrap().editor.read(cx).visible_tasks());
    let (pos, target) = tasks(&mut d)[0];
    d.window.simulate_click(target.center(), Default::default());
    d.draw();
    assert_eq!(d.text().as_bytes()[pos], b'x');
    let n = text[..text.find("NOTE").unwrap()].encode_utf16().count();
    let point = point_at(&mut d, n..n + 4);
    double_click(&mut d, point);
    d.write("WARNING");
    assert_eq!(
        d.text(),
        text.replace("[ ]", "[x]").replace("NOTE", "WARNING")
    );
    let color = |d: &mut Desk, k| {
        d.get(|s, cx| {
            s.current()
                .unwrap()
                .editor
                .read(cx)
                .painted_colors(k)
                .unwrap()
                .1
        })
    };
    assert_eq!(color(&mut d, 0), 0x138366);
    assert_eq!(color(&mut d, 2), 0xa06112);
    assert_eq!(color(&mut d, 4), 0xc44150);
    assert_eq!(color(&mut d, 5), 0x138366);
    d.key("ctrl-z");
    d.key("ctrl-z");
    assert_eq!(d.text(), text);
}
#[gpui_kit::test]
fn deep_task_stays_clickable_in_a_narrow_sticky(cx: &mut TestAppContext) {
    let mut d = Desk::sized(cx, true, 365., 430.);
    let marks = ">".repeat(768);
    let text = format!("{marks} [!TIP]\n{marks} {}- [ ] 清单", "  ".repeat(800));
    d.write(&text);
    let (pos, bounds) = d.get(|s, cx| s.current().unwrap().editor.read(cx).visible_tasks())[0];
    let viewport = d.bounds("markdown");
    assert!(bounds.left() > viewport.left() && bounds.right() + px(120.) < viewport.right());
    d.window.simulate_click(bounds.center(), Default::default());
    d.draw();
    assert_eq!(d.text().as_bytes()[pos], b'x');
    d.key("ctrl-z");
    assert_eq!(d.text(), text);
}
