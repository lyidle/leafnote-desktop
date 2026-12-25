//! Constrain only the content. The wheel, track and drag target span the pane,
//! including the space beside a centred form on a maximised window.
use super::*;

pub(super) fn lane(page: Page) -> Div {
    let limit = if page == Page::Storage { 1024. } else { 886. };
    col()
        .mx_auto()
        .w_full()
        .max_w(px(limit))
        .px(px(26.))
        .min_w_0()
        .flex_shrink_0()
}

pub(super) fn strip(item: impl IntoElement) -> Div {
    lane(Page::Basics).child(item)
}
