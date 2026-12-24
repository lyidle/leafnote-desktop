mod card;
use super::*;
use crate::domain::plugins::{self, Change, Plugin, Registry};
use crate::ui::picker::Picker;
use std::path::PathBuf;

pub(in crate::ui) struct Hub {
    query: Entity<InputState>,
    feed: Vec<Plugin>,
    external: bool,
    installed: bool,
    detail: Option<String>,
    removing: Option<String>,
    request: Option<Task<()>>,
}

impl Hub {
    fn new(w: &mut Window, cx: &mut Cx) -> Self {
        let query = cx.new(|cx| InputState::new(w, cx).clean_on_escape());
        cx.subscribe(&query, |s, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                s.edit_hub(|h| h.removing = None, cx);
            }
        })
        .detach();
        Self {
            query,
            feed: plugins::parse(plugins::BUNDLED, false).expect("tested bundled catalog"),
            external: false,
            installed: false,
            detail: None,
            removing: None,
            request: None,
        }
    }

    fn view(&self, registry: &Registry, i: Ink, w: &mut Window, cx: &mut Cx) -> Div {
        let mut tabs = segments("plugin-tabs", i);
        for (installed, name) in [(false, tr("发现")), (true, tr("已安装"))] {
            let active = self.installed == installed;
            let id = format!("plugin-tab-{installed}");
            tabs = tabs.item(
                active,
                segment_label(id, name, i, active).on_click(cx.listener(move |s, _, _, cx| {
                    s.edit_hub(
                        |hub| {
                            hub.installed = installed;
                            hub.detail = None;
                            hub.removing = None;
                        },
                        cx,
                    )
                })),
            );
        }
        let busy = self.request.is_some();
        let mut tools = row().gap(px(8.)).flex_shrink_0().child(tabs).child(grow());
        if busy {
            tools = tools.child(label(tr("读取中…"), 13., i.sub));
        } else {
            tools = tools
                .child(
                    action("catalog-import", tr("导入目录"), "", i.sub, i.accent).on_click(
                        cx.listener(|_, _, w, cx| {
                            Picker::open(tr("选择插件目录文件"), &["tsv"]).pick(
                                w,
                                cx,
                                |s, path, _, cx| s.load_plugins(Some(path), cx),
                            );
                        }),
                    ),
                )
                .child(
                    action(
                        "catalog-refresh",
                        tr("刷新目录"),
                        "refresh-cw",
                        i.sub,
                        i.accent,
                    )
                    .on_click(cx.listener(|s, _, _, cx| s.load_plugins(None, cx))),
                );
        }
        let hint = tr("搜索插件或作者");
        if self.query.read(cx).presentation().placeholder().as_ref() != hint {
            self.query
                .update(cx, |q, cx| q.set_placeholder(hint, w, cx));
        }
        let query = self.query.read(cx).value();
        let mut list = col()
            .gap(px(12.))
            .child(tools)
            .child(crate::ui::popup::field(&self.query))
            .child(label(
                tr("模板只会在新建笔记时写入文本。订阅后请到已安装中启用。"),
                13.,
                i.sub,
            ));
        if self.external && !busy {
            let source = if self.feed.first().is_some_and(|p| p.local) {
                tr("本地目录")
            } else {
                tr("社区目录")
            };
            list = list.child(
                row()
                    .gap(px(8.))
                    .flex_wrap()
                    .child(label(source, 13., i.sub))
                    .child(
                        action("catalog-bundled", tr("恢复内置目录"), "", i.sub, i.accent)
                            .on_click(cx.listener(|s, _, w, cx| {
                                s.edit_hub(
                                    |h| {
                                        h.feed = plugins::parse(plugins::BUNDLED, false)
                                            .expect("tested bundled catalog");
                                        h.external = false;
                                        h.installed = false;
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
        let rows: Vec<_> = if self.installed {
            registry
                .entries()
                .iter()
                .map(|entry| &entry.plugin)
                .collect()
        } else {
            self.feed.iter().collect()
        };
        let mut visible = 0;
        for item in rows.into_iter().filter(|item| item.matches(&query)) {
            visible += 1;
            list = list.child(self.card(item, registry, i, cx));
        }
        if visible == 0 {
            let hint = if self.installed && registry.entries().is_empty() {
                tr("尚未订阅插件，前往“发现”试试。")
            } else {
                tr("没有匹配的插件")
            };
            list = list.child(panel(i).child(label(hint, 14., i.sub)));
        }
        list
    }
}

impl Room {
    fn edit_hub(&mut self, f: impl FnOnce(&mut Hub), cx: &mut Cx) {
        if let Some(h) = self.preferences.as_mut().and_then(|p| p.plugins.as_mut()) {
            f(h);
            cx.notify();
        }
    }

    fn clear_plugin_search(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(h) = self.preferences.as_ref().and_then(|p| p.plugins.as_ref()) {
            h.query.update(cx, |field, cx| field.set_value("", w, cx));
        }
    }

    fn load_plugins(&mut self, path: Option<PathBuf>, cx: &mut Cx) {
        let local = path.is_some();
        let task = cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { plugins::load(path) })
                .await;
            let _ = view.update(cx, |s, cx| {
                let Some(h) = s.preferences.as_mut().and_then(|p| p.plugins.as_mut()) else {
                    return;
                };
                h.request = None;
                match result {
                    Ok(items) => {
                        h.feed = items;
                        h.external = true;
                        h.detail = None;
                        h.removing = None;
                        h.installed = false;
                        s.plugin_feedback(
                            if local {
                                tr("已读入本地目录")
                            } else {
                                tr("目录已更新")
                            },
                            true,
                            cx,
                        );
                    }
                    Err(_) => {
                        s.plugin_feedback(tr("插件目录读取失败，已保留原来的列表。"), false, cx)
                    }
                }
                cx.notify();
            });
        });
        self.edit_hub(|h| h.request = Some(task), cx);
    }

    fn plugin_change(&mut self, change: Change, cx: &mut Cx) {
        let mut next = self.book.read(cx).config.clone();
        let label = match &change {
            Change::Subscribe(p) if next.plugins.get(&p.id).is_none() => {
                tr("已订阅，请在已安装中启用。")
            }
            Change::Subscribe(_) => tr("更新已安装"),
            Change::Remove(_) => tr("插件已卸载"),
            Change::Toggle(_) => "",
        };
        if std::sync::Arc::make_mut(&mut next.plugins)
            .change(change)
            .is_err()
        {
            self.plugin_feedback(tr("插件操作失败，请检查版本、来源和数量。"), false, cx);
            return;
        }
        if let Err(error) = self.install_config(next, cx) {
            self.failure(i18n::user_error(&error), cx);
            return;
        }
        self.edit_hub(|h| h.removing = None, cx);
        if !label.is_empty() {
            self.plugin_feedback(label, true, cx);
        }
        cx.notify();
    }
    fn plugin_feedback(&mut self, message: &'static str, success: bool, cx: &mut Cx) {
        if success {
            self.success(message, cx);
        } else {
            self.msg(message, cx);
        }
    }

    fn use_plugin(&mut self, id: &str, w: &mut Window, cx: &mut Cx) {
        let initial = self
            .book
            .read(cx)
            .config
            .plugins
            .active(id)
            .map(Plugin::expand);
        let Some(initial) = initial else {
            self.msg(tr("插件未启用"), cx);
            return;
        };
        self.command(Cmd::Settings, w, cx);
        self.create_with_text(None, &initial, w, cx);
    }
    pub(super) fn plugin_page(
        &self,
        p: &mut Preferences,
        i: Ink,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let hub = p.plugins.get_or_insert_with(|| Hub::new(w, cx));
        let registry = self.book.read(cx).config.plugins.clone();
        hub.view(&registry, i, w, cx)
    }
}
