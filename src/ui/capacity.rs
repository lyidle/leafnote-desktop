//! Only persistent application data, rebuildable files and logs belong in
//! this bar. Memory and user documents are measured separately.
use super::style::{col, row};
use crate::domain::appearance::Ink;
use gpui_kit::*;

pub(super) fn capacity(
    i: Ink,
    names: [&'static str; 3],
    bytes: [u64; 3],
    format: fn(u64) -> String,
) -> Div {
    let fills = [
        i.accent,
        crate::domain::color::blend(0x13b494, i.accent, 17),
        crate::domain::color::blend(0xf69844, i.accent, 12),
    ];
    let total = bytes.iter().copied().fold(0u64, u64::saturating_add).max(1);
    let mut bar = row()
        .w_full()
        .h(px(9.))
        .rounded(px(5.))
        .overflow_hidden()
        .bg(rgb(i.border));
    let mut legend = row().w_full().flex_wrap().gap(px(17.));
    for ((name, count), fill) in names.into_iter().zip(bytes).zip(fills) {
        if count > 0 {
            bar = bar.child(
                div()
                    .h_full()
                    .w(relative(count as f32 / total as f32))
                    .bg(rgb(fill)),
            );
        }
        legend = legend.child(
            row()
                .gap(px(6.))
                .text_size(px(13.))
                .text_color(rgb(i.sub))
                .child(div().size(px(8.)).rounded_full().bg(rgb(fill)))
                .child(name)
                .child(format(count)),
        );
    }
    col().w_full().gap(px(11.)).child(bar).child(legend)
}
