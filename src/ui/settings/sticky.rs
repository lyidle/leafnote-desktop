use super::*;
use crate::domain::settings::GripSize;

pub(super) fn edge_panel(cfg: &Settings, i: Ink, w: &Window, cx: &Cx) -> Div {
    let mut card = panel(i).child(
        line(
            tr("便签贴边收起"),
            tr("拖到左侧、右侧或顶部，移开指针后收起。边条沿用便签底色，悬停即可展开。"),
            i,
        )
        .child(
            hit("auto-hide", i)
                .child(switch(cfg.auto_hide, i))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.config(|c| c.auto_hide = !c.auto_hide, cx);
                })),
        ),
    );
    if !cfg.auto_hide {
        return card;
    }
    let GripSize { length, thickness } = cfg.grip;
    card = card
        .child(rule(i))
        .child(
            line(
                tr("边条长度"),
                tf(
                    "{0}–{1} px，左右贴边时为高度，顶部贴边时为宽度。",
                    &[&GripSize::LENGTH.0, &GripSize::LENGTH.1],
                ),
                i,
            )
            .child(spacing::stepper(
                "length",
                length,
                GripSize::LENGTH,
                i,
                cx,
                |s, n, cx| s.config(|c| c.grip.length = n, cx),
            )),
        )
        .child(
            line(
                tr("边条厚度"),
                tf(
                    "{0}–{1} px，从屏幕边缘向内延伸的距离。",
                    &[&GripSize::THICKNESS.0, &GripSize::THICKNESS.1],
                ),
                i,
            )
            .child(spacing::stepper(
                "thickness",
                thickness,
                GripSize::THICKNESS,
                i,
                cx,
                |s, n, cx| s.config(|c| c.grip.thickness = n, cx),
            )),
        );
    let sticky = &cfg.profiles[1];
    let dark = sticky.mode.dark(system_dark(w));
    let colors = sticky.colors.ink(dark);
    let preview = col()
        .flex_1()
        .min_w_0()
        .items_center()
        .h(px(34.))
        .overflow_hidden()
        .border_t_1()
        .border_color(rgb(i.border))
        .child(crate::ui::docking::edge_strip(
            colors,
            platform::dock::Edge::Top,
            size(px(length as f32), px(thickness as f32)),
            px(thickness as f32 * 0.5),
        ));
    card.child(
        row().gap(px(14.)).child(preview).child(
            action(
                "grip-default",
                tr("恢复默认尺寸"),
                "rotate-ccw",
                i.text,
                i.highlight(),
            )
            .on_click(cx.listener(|s, _, _, cx| {
                s.config(|c| c.grip = GripSize::default(), cx);
            })),
        ),
    )
}
