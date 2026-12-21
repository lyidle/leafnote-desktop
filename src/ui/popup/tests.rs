use super::{active, field, input, layer};
use gpui_kit::{
    AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, Styled, TestAppContext, Window, div, px,
};
use gpui_kit::{base::Root, component::WindowExt};

struct Fields(Entity<input::InputState>);
impl Render for Fields {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p(px(40.))
            .child(
                div()
                    .w(px(215.))
                    .debug_selector(|| "base-field".into())
                    .child(field(&self.0)),
            )
            .child(layer(w, cx))
    }
}

#[gpui_kit::test]
fn menu_above_dialog_restores_selection_and_respects_mask(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let mut subject = None;
    let (_, cx) = cx.add_window_view(|w, cx| {
        let first = cx.new(|cx| input::InputState::new(w, cx).default_value("original"));
        let second = cx.new(|cx| input::InputState::new(w, cx).default_value("dialog"));
        let container = cx.new(|_| Fields(first.clone()));
        subject = Some((first, second));
        Root::new(container, w, cx)
    });
    cx.update(|w, _| w.activate_window());
    let (first, second) = subject.unwrap();
    for (name, input, text) in [
        ("base-field", first, "original"),
        ("dialog-field", second, "dialog"),
    ] {
        if name == "dialog-field" {
            let input = input.clone();
            cx.update(move |w, cx| {
                w.open_dialog(cx, move |d, _, _| {
                    d.title("Menu").width(px(380.)).child(
                        div()
                            .w_full()
                            .debug_selector(|| "dialog-field".into())
                            .child(field(&input)),
                    )
                });
            });
        }
        cx.run_until_parked();
        let p = cx.debug_bounds(name).expect("input").center();
        cx.simulate_click(p, Default::default());
        cx.simulate_mouse_move(p, None, Default::default());
        cx.simulate_mouse_down(p, MouseButton::Right, Default::default());
        cx.simulate_mouse_up(p, MouseButton::Right, Default::default());
        cx.run_until_parked();
        cx.update(|w, cx| assert!(active(w, cx), "no context menu for {name}"));
        let item = cx.debug_bounds("field-all").expect("select all").center();
        cx.simulate_mouse_move(item, None, Default::default());
        cx.simulate_click(item, Default::default());
        cx.run_until_parked();
        cx.update(|w, cx| {
            assert!(!active(w, cx));
            assert!(input.focus_handle(cx).is_focused(w), "{name} lost focus");
            assert_eq!(input.read(cx).selected_text().to_string(), text, "{name}");
            assert_eq!(w.has_active_dialog(cx), name == "dialog-field");
            input.update(cx, |v, cx| v.set_masked(true, w, cx));
        });
        cx.simulate_mouse_move(p, None, Default::default());
        cx.simulate_mouse_down(p, MouseButton::Right, Default::default());
        cx.simulate_mouse_up(p, MouseButton::Right, Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("field-all").is_some());
        assert!(cx.debug_bounds("field-copy").is_none());
        assert!(cx.debug_bounds("field-cut").is_none());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.update(|w, cx| {
            assert!(!active(w, cx));
            assert_eq!(w.has_active_dialog(cx), name == "dialog-field");
        });
    }
}

#[test]
fn menu_uses_control_edges_flips_and_scrolls_in_tight_spaces() {
    use super::{Anchor, placement};
    use gpui_kit::{Bounds, point, size};
    let screen = size(px(716.), px(540.));
    let button = Bounds::new(point(px(580.), px(70.)), size(px(96.), px(32.)));
    let menu = size(px(206.), px(154.));
    let (r, above) = placement(Anchor::Control(button, true), screen, menu);
    assert!(!above);
    assert_eq!(r.right(), button.right());
    assert_eq!(r.top(), button.bottom() + px(5.));
    let low = Bounds::new(point(px(17.), px(480.)), button.size);
    let (r, above) = placement(
        Anchor::Control(low, true),
        screen,
        size(px(260.), px(1160.)),
    );
    assert!(above);
    assert_eq!(r.left(), low.left());
    assert_eq!(r.bottom(), low.top() - px(5.));
    assert_eq!(r.top(), px(8.));
    let (r, _) = placement(Anchor::Pointer(point(px(703.), px(530.))), screen, menu);
    assert_eq!(r.right(), px(703.));
    assert_eq!(r.bottom(), px(530.));
}
