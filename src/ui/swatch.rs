use super::*;
use crate::ui::popup::MenuHint as _;
use gpui_kit::base::Button;

/// A theme swatch and its trigger occupy the same slot, including when
/// the card and the selected fill have identical colors.
pub(super) fn band(n: usize, name: &'static str, color: u32, paper: u32) -> Button {
    let on = crate::domain::tones::on_color(color);
    let faint = crate::domain::tones::contrast(color, paper) < 1.4;
    let edge = crate::domain::color::blend(color, on, if faint { 18 } else { 4 });
    let id = SharedString::from(format!("preview-color-{n}"));
    Button::new(SharedString::from(format!("trigger-{id}")))
        .size_full()
        .accessibility_label(format!("{name} #{color:06X}"))
        .child(
            div()
                .control_id(id.clone())
                .size_full()
                .bg(rgb(color))
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(rgb(edge))
                .rounded(px(6.))
                .cursor_pointer()
                .group(id.clone())
                .hover(move |s| s.border_color(rgb(on)))
                .child(
                    svg()
                        .path("icons/pencil.svg")
                        .size(px(14.))
                        .text_color(rgb(on))
                        .invisible()
                        .group_hover(id, |v| v.visible()),
                )
                .menu_hint(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(format!("{name}  #{color:06X}"))
                        .build(w, cx)
                }),
        )
}
