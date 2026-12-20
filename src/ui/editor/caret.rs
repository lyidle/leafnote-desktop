//! Only the paint phase blinks. The text plan, hit map, IME rectangle and
//! Markdown delimiters always follow the actual selection.
use super::*;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Cursor {
    pub at: usize,
    pub editor: EntityId,
    pub rev: u64,
    pub view: View,
    pub steady: bool,
}

struct Blink {
    cursor: Cursor,
    lit: bool,
    timer: Option<Task<()>>,
    _visibility: Subscription,
    _activation: Subscription,
}

fn interval(cx: &App) -> Option<Duration> {
    let default = cx
        .try_global::<gpui_kit::base::Theme>()
        .map(|theme| theme.cursor_blink)
        .unwrap_or_default()
        .interval()?;
    #[cfg(all(windows, not(test)))]
    // SAFETY: no arguments or retained pointers. Respect a disabled Windows caret.
    match unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCaretBlinkTime() } {
        u32::MAX => return None,
        0 => (),
        ms => return Some(Duration::from_millis(ms.into())),
    }
    Some(default)
}

impl Blink {
    fn new(cursor: Cursor, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut blink = Self {
            cursor,
            lit: true,
            timer: None,
            _visibility: cx.observe_window_visibility(w, |s, _, w, cx| s.window_changed(w, cx)),
            _activation: cx.observe_window_activation(w, |s, w, cx| s.window_changed(w, cx)),
        };
        blink.reset(cursor, cx);
        blink
    }

    fn window_changed(&mut self, w: &Window, cx: &mut Context<Self>) {
        // Minimized and occluded windows may never paint a frame in which
        // use_state would be dropped, so cancel explicitly on that event.
        if w.is_visible() && w.is_window_active() && !cx.reduce_motion() {
            self.reset(self.cursor, cx);
        } else {
            self.timer = None;
            self.lit = true;
        }
        cx.notify();
    }

    fn reset(&mut self, cursor: Cursor, cx: &mut Context<Self>) {
        self.cursor = cursor;
        self.lit = true;
        self.timer = interval(cx).map(|period| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(period).await;
                    if this
                        .update(cx, |state, cx| {
                            state.lit = !state.lit;
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
        });
    }
}

impl Cursor {
    pub(super) fn paint(self, bounds: Bounds<Pixels>, color: u32, w: &mut Window, cx: &mut App) {
        if !w.is_window_active() || !w.is_visible() || !bounds.intersects(&w.content_mask().bounds)
        {
            return;
        }
        let mut lit = true;
        if !self.steady && !cx.reduce_motion() {
            // GPUI drops this state (and cancels the sole timer) on the first
            // frame without a visible editable caret. No global blink clock.
            let state = w.use_state(cx, |w, cx| Blink::new(self, w, cx));
            if state.read(cx).cursor != self {
                state.update(cx, |s, cx| s.reset(self, cx));
            }
            lit = state.read(cx).lit;
            #[cfg(test)]
            {
                cx.default_global::<Probe>().0 = Some(state.downgrade());
            }
        }
        if lit {
            w.paint_quad(fill(bounds, rgb(color)));
        }
    }
}

#[cfg(test)]
#[derive(Default)]
struct Probe(Option<WeakEntity<Blink>>);
#[cfg(test)]
impl Global for Probe {}

#[cfg(test)]
pub(in crate::ui) fn phase(cx: &App) -> Option<bool> {
    let state = cx.try_global::<Probe>()?.0.as_ref()?.upgrade()?;
    let blink = state.read(cx);
    blink.timer.as_ref().map(|_| blink.lit)
}
