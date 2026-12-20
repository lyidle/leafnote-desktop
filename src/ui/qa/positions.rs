use gpui_kit::{Bounds, Div, Global, Pixels, SharedString, Stateful, WindowId, base::ElementExt};
use std::collections::HashMap;

// GPUI's debug selectors are compiled out of optimized builds. Observe the
// actual layout at prepaint in both test profiles, scoped to the current frame
// and window. The production binary has neither this map nor the observers.
#[derive(Default)]
pub(super) struct Positions(pub(super) HashMap<WindowId, HashMap<String, Bounds<Pixels>>>);
impl Global for Positions {}
pub(super) fn measure(control: Stateful<Div>, id: SharedString) -> Stateful<Div> {
    control.on_prepaint(move |bounds, window, cx| {
        cx.default_global::<Positions>()
            .0
            .entry(window.window_handle().window_id())
            .or_default()
            .insert(id.to_string(), bounds);
    })
}
