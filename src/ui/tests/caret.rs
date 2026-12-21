use super::*;
use crate::ui::editor::caret::phase;
use std::time::Duration;

fn check(d: &mut Desk, ms: u64, lit: Option<bool>) {
    d.window.executor().advance_clock(Duration::from_millis(ms));
    d.draw();
    assert_eq!(d.get(|_, cx| phase(cx)), lit, "after {ms} ms");
}

#[gpui_kit::test]
fn caret_blinks_only_in_focused_editable_frames(cx: &mut TestAppContext) {
    let mut main = Desk::new(cx, false);
    main.click("welcome-create");
    main.write("> [!TIP] 光标");
    let mut sticky = main.float_current(cx);
    for d in [&mut main, &mut sticky] {
        d.window.update(|w, cx| {
            w.activate_window();
            cx.set_reduce_motion(false);
        });
        for mode in ["mode-Live", "mode-Edit"] {
            d.click(mode);
            d.key("ctrl-end");
            let before = d.text();
            check(d, 0, Some(true));
            check(d, 510, Some(false));
            check(d, 510, Some(true));
            assert_eq!(d.text(), before);
            d.window
                .simulate_visibility_change(gpui_kit::WindowVisibility::Hidden);
            d.window.run_until_parked();
            // No draw is guaranteed when a window is minimized.
            assert_eq!(d.get(|_, cx| phase(cx)), None);
            d.window
                .simulate_visibility_change(gpui_kit::WindowVisibility::Visible);
            check(d, 0, Some(true));
            d.window.deactivate_window();
            check(d, 510, None);
            d.window.update(|w, _| w.activate_window());
            check(d, 0, Some(true));
            check(d, 510, Some(false));
            d.key("left");
            check(d, 190, Some(true));
            d.write("文");
            check(d, 360, Some(true));
            check(d, 150, Some(false));
            d.key("ctrl-a");
            check(d, 0, None);
            d.key("ctrl-end");
            check(d, 0, Some(true));
            d.click("mode-Preview");
            check(d, 510, None);
        }
        d.window.update(|_, cx| cx.set_reduce_motion(true));
        d.click("mode-Edit");
        check(d, 510, None);
    }
}

fn selected(d: &mut Desk) -> String {
    let sel = d.get(|s, cx| s.current().unwrap().editor.read(cx).sel);
    d.text()[sel.range()].to_owned()
}

#[gpui_kit::test]
fn code_body_selection_expands_and_down_exits_the_last_fence(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    d.click("mode-Live");
    d.write("上文\n```rust");
    d.key("enter");
    d.write("第一行\n\nlet x = 2;");
    let before = "上文\n```rust\n第一行\n\nlet x = 2;\n```";
    assert_eq!(d.text(), before);
    d.key("ctrl-a");
    assert_eq!(selected(&mut d), "第一行\n\nlet x = 2;");
    d.key("ctrl-a");
    assert_eq!(selected(&mut d), before);
    d.key("ctrl-end up end");
    d.key("down");
    d.write("下文");
    assert_eq!(d.text(), format!("{before}\n下文"));
    d.key("up up end down");
    d.write("后");
    assert_eq!(d.text(), format!("{before}\n后下文"));
    d.key("ctrl-home down down");
    d.key("ctrl-a");
    d.write("替换");
    assert_eq!(d.text(), "上文\n```rust\n替换\n```\n后下文");
    d.key("ctrl-z");
    assert_eq!(d.text(), format!("{before}\n后下文"));
}

#[gpui_kit::test]
fn blank_page_click_adds_at_most_one_undoable_paragraph(cx: &mut TestAppContext) {
    let mut d = Desk::new(cx, false);
    d.click("welcome-create");
    let blank = |d: &mut Desk| {
        let p = d.bounds("markdown").center();
        d.window.simulate_click(p, Default::default());
        d.draw();
    };
    blank(&mut d);
    assert_eq!(d.text(), "");
    d.write("~~~js\ncode\n~~~");
    d.key("enter");
    assert_eq!(d.text(), "~~~js\ncode\n~~~\n");
    d.key("ctrl-z");
    d.click("mode-Preview");
    blank(&mut d);
    assert_eq!(d.text(), "~~~js\ncode\n~~~");
    for mode in ["mode-Edit", "mode-Live"] {
        d.click(mode);
        d.key("ctrl-home");
        blank(&mut d);
        blank(&mut d);
        assert_eq!(d.text(), "~~~js\ncode\n~~~\n");
        d.write("段落");
        assert_eq!(d.text(), "~~~js\ncode\n~~~\n段落");
        d.key("ctrl-z ctrl-z");
        assert_eq!(d.text(), "~~~js\ncode\n~~~");
    }
}
