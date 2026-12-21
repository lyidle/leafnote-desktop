//! Brief feedback is presented by the root overlay, so it neither takes
//! focus nor changes the size or scroll position of the underlying view.
use gpui_kit::{
    Anchor, App, Styled, Window,
    component::{WindowExt, notification::Notification},
    px,
};

pub(super) enum Message {
    Done(String),
    Warning(String),
    Error(String),
}

impl Message {
    pub(super) fn display(self, w: &mut Window, cx: &mut App) {
        fn summary(text: String) -> String {
            let mut short = text.chars().take(140).collect::<String>();
            if short.len() < text.len() {
                short.push('…');
            }
            short
        }
        let (slot, note) = match self {
            Self::Done(text) => ("done", Notification::success(summary(text))),
            Self::Warning(text) => ("warning", Notification::warning(summary(text))),
            Self::Error(text) => ("error", Notification::error(summary(text))),
        };
        // One slot per severity allows an error and a later success to
        // coexist without stacking duplicate reports from the same job.
        let note = note
            .id1::<Message>(slot)
            .placement(Anchor::TopCenter)
            .autohide(true)
            .rounded(px(10.))
            .px(px(14.))
            .py(px(10.));
        w.defer(cx, move |w, cx| w.push_notification(note, cx));
    }
}
