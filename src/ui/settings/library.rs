use super::*;
use crate::domain::settings::{DragModifier, LibraryView};

impl Room {
    pub(super) fn library_settings(&self, i: Ink, cx: &Cx) -> Div {
        let browser = self.book.read(cx).config.browser;
        let mut views = row().gap(px(3.));
        for (view, name) in [
            (LibraryView::Details, tr("详细列表")),
            (LibraryView::Tiles, tr("平铺")),
        ] {
            views = views.child(
                choice(
                    format!("library-view-{view:?}"),
                    name,
                    i,
                    browser.view == view,
                )
                .on_click(cx.listener(move |s, _, _, cx| s.set_library_view(view, cx))),
            );
        }
        let layout = panel(i)
            .child(line(tr("文件布局"), tr("主窗口和便签共用本页设置。"), i).child(views))
            .child(rule(i))
            .child(
                line(tr("排序方式"), tr("为当前笔记库选择排序类型和方向。"), i)
                    .child(self.sort_picker(i, true, cx)),
            )
            .child(rule(i))
            .child(
                line(
                    tr("自定义排序时允许拖动"),
                    tr("在笔记库中拖到项目边缘，即可插入该项之前或之后。"),
                    i,
                )
                .child(
                    hit("manual-drag", i)
                        .role(Role::Switch)
                        .aria_label(tr("自定义排序时允许拖动"))
                        .aria_toggled(browser.manual_drag.into())
                        .h(px(30.))
                        .child(switch(browser.manual_drag, i))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.config(|c| c.browser.manual_drag = !c.browser.manual_drag, cx);
                        })),
                ),
            );

        let mut actions = row().gap(px(3.));
        for (copy, id, name) in [
            (false, "drag-move", tr("移动")),
            (true, "drag-copy", tr("复制")),
        ] {
            actions = actions.child(
                choice(id, name, i, browser.copy_by_default == copy).on_click(cx.listener(
                    move |s, _, _, cx| s.config(|c| c.browser.copy_by_default = copy, cx),
                )),
            );
        }
        let mut modifiers = row().gap(px(3.));
        for &key in DragModifier::ALL {
            modifiers = modifiers.child(
                choice(
                    format!("drag-modifier-{key:?}"),
                    key.label(),
                    i,
                    browser.modifier == key,
                )
                .on_click(
                    cx.listener(move |s, _, _, cx| s.config(|c| c.browser.modifier = key, cx)),
                ),
            );
        }
        let alternate = if browser.copy_by_default {
            tr("移动")
        } else {
            tr("复制")
        };
        let drag = panel(i)
            .child(
                line(
                    tr("默认拖动操作"),
                    tr("拖到文件夹中央可移入，拖到顶部路径可移出。"),
                    i,
                )
                .child(actions),
            )
            .child(rule(i))
            .child(
                line(
                    tr("切换操作的按键"),
                    tf(
                        "按住 {0} 拖动，临时改为{1}。",
                        &[&browser.modifier.label(), &alternate],
                    ),
                    i,
                )
                .child(modifiers),
            );
        col().gap(px(16.)).child(layout).child(drag)
    }
}
