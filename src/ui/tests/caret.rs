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
