use super::*;

impl Hub {
    pub(super) fn card(&self, p: &Plugin, registry: &Registry, i: Ink, cx: &Cx) -> Div {
        let id = &p.id;
        let old = registry.get(id);
        let expanded = self.detail.as_ref() == Some(id);
        let author = if p.local {
            format!("{} · {}", tr("本地"), p.author)
        } else {
            p.author.clone()
        };
        let mut card = panel(i)
            .gap(px(8.))
            .child(
                row()
                    .gap(px(9.))
                    .child(strong(p.name.clone(), 16., i.text).truncate().min_w_0())
                    .child(label(format!("v{}", p.version), 12., i.sub))
                    .child(grow())
                    .child(label(author, 13., i.sub).truncate().min_w_0()),
            )
            .child(label(p.description.clone(), 14., i.sub));
        let key = id.clone();
        let mut bar = row()
            .gap(px(8.))
            .flex_wrap()
            .child(
                action(
                    format!("plugin-info-{id}"),
                    if expanded { tr("收起") } else { tr("详情") },
                    "",
                    i.sub,
                    i.accent,
                )
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.edit_hub(
                        |h| {
                            h.detail = (!expanded).then(|| key.clone());
                            h.removing = None;
                        },
                        cx,
                    )
                })),
            )
            .child(grow());
        if expanded {
            card = card
                .child(label(id.clone(), 12., i.sub))
                .child(preview(p, i));
        }
        let op = |key: &'static str, name: &'static str, change: Change, primary| {
            button(format!("plugin-{key}-{id}"), name, "", i, primary)
                .on_click(cx.listener(move |s, _, _, cx| s.plugin_change(change.clone(), cx)))
        };
        if registry.conflicts(p) {
            return card
                .child(label(
                    tr("编号相同，来源或作者不同。请先在已安装中核对并卸载原插件。"),
                    13.,
                    i.sub,
                ))
                .child(
                    bar.child(
                        action(
                            format!("plugin-conflict-{id}"),
                            tr("查看已安装"),
                            "",
                            i.sub,
                            i.accent,
                        )
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.edit_hub(
                                |h| {
                                    h.installed = true;
                                    h.detail = None;
                                    h.removing = None;
                                },
                                cx,
                            );
                            s.clear_plugin_search(w, cx);
                        })),
                    ),
                );
        }
        if let Some(entry) = old {
            if self.installed {
                if self.removing.as_ref() == Some(id) {
                    bar = bar.child(op(
                        "confirm",
                        tr("确认卸载"),
                        Change::Remove(id.clone()),
                        false,
                    ));
                } else {
                    let key = id.clone();
                    bar = bar.child(
                        action(
                            format!("plugin-remove-{id}"),
                            tr("卸载"),
                            "",
                            i.sub,
                            i.accent,
                        )
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.edit_hub(|h| h.removing = Some(key.clone()), cx)
                        })),
                    );
                }
                bar = bar.child(op(
                    "toggle",
                    if entry.enabled {
                        tr("停用")
                    } else {
                        tr("启用")
                    },
                    Change::Toggle(id.clone()),
                    !entry.enabled,
                ));
                if entry.enabled {
                    let key = id.clone();
                    bar = bar.child(
                        button(format!("plugin-use-{id}"), tr("用模板新建"), "", i, true)
                            .on_click(cx.listener(move |s, _, w, cx| s.use_plugin(&key, w, cx))),
                    );
                }
            }
            if let Some(next) = self.feed.iter().find(|v| v.updates(&entry.plugin)) {
                bar = bar.child(op(
                    "update",
                    tr("更新"),
                    Change::Subscribe(next.clone()),
                    true,
                ));
            } else if !self.installed {
                bar = bar.child(
                    action(
                        format!("plugin-open-{id}"),
                        tr("已安装"),
                        "",
                        i.accent,
                        i.accent,
                    )
                    .on_click(cx.listener(|s, _, _, cx| s.edit_hub(|h| h.installed = true, cx))),
                );
            }
        } else {
            bar = bar.child(op(
                "subscribe",
                tr("订阅"),
                Change::Subscribe(p.clone()),
                true,
            ));
        }
        card.child(bar)
    }
}

fn preview(p: &Plugin, i: Ink) -> Div {
    label(p.preview(), 13., i.text)
        .line_height(px(20.))
        .line_clamp(8)
        .p(px(12.))
        .rounded(px(7.))
        .bg(rgb(i.bg))
}
