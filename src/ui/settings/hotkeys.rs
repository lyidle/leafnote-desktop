use super::*;
use crate::domain::shortcuts::{self, Bindings};
pub(super) struct Fields {
    filter: Entity<InputState>,
    scroll: UniformListScrollHandle,
}

enum Entry {
    Group(&'static str),
    Binding(Cmd),
}

fn search_text(text: &str) -> String {
    let mut normalized = text.to_lowercase();
    normalized.retain(|c| !c.is_whitespace());
    normalized
}

impl Room {
    pub(in crate::ui) fn record(&mut self, k: &Keystroke, cx: &mut Cx) {
        let Some((cmd, test)) = self.preferences.as_ref().and_then(|p| p.record) else {
            return;
        };
        if k.is_modifier_key() {
            return;
        }
        self.preferences.as_mut().unwrap().record = None;
        cx.notify();
        let escape = k.key == "escape" && !k.modifiers.modified();
        if escape && cmd != Cmd::Dismiss {
            return;
        }
        let m = k.modifiers;
        let tab = matches!(cmd, Cmd::Indent | Cmd::Outdent) && k.key == "tab";
        let soft = cmd == Cmd::SoftBreak && k.key == "enter" && m.shift;
        let list = cmd.list_only()
            && matches!(
                k.key.as_str(),
                "up" | "down" | "left" | "right" | "enter" | "delete"
            );
        let key = if escape
            || ((cmd.image_only() || tab || soft || list) && !m.control && !m.alt && !m.platform)
        {
            shortcuts::chord(k).ok_or_else(|| anyhow::anyhow!("{}", tr("需要一个主键")))
        } else {
            shortcuts::validate(k)
        };
        let key = match key {
            Ok(key) => key,
            Err(e) => {
                self.msg(e.to_string(), cx);
                return;
            }
        };
        let keys = &self.book.read(cx).config.keys;
        if test {
            let result = match keys.lookup(&key, cmd.image_only()) {
                Some(hit) if hit == cmd => {
                    tf("检测通过  ·  {0}  已绑定「{1}」", &[&key, &hit.label()])
                }
                Some(hit) => tf("{0}  当前绑定「{1}」", &[&key, &hit.label()]),
                None => tf("{0}  尚未分配", &[&key]),
            };
            self.msg(result, cx);
        } else {
            self.assign(cmd, key, cx);
        }
    }
    fn assign(&mut self, cmd: Cmd, key: String, cx: &mut Cx) {
        let mut keys = self.book.read(cx).config.keys.clone();
        let empty = key.is_empty();
        match keys.set(cmd, key) {
            Ok(()) => {
                self.config(|c| c.keys = keys, cx);
                if let Some(p) = &mut self.preferences {
                    p.record = None;
                }
                self.msg(
                    if empty {
                        tr("已清除快捷键")
                    } else {
                        tr("已更新快捷键")
                    },
                    cx,
                );
            }
            Err(e) => self.msg(e.to_string(), cx),
        }
    }
    fn listen_key(&mut self, c: Cmd, test: bool, w: &mut Window, cx: &mut Cx) {
        if test && let Err(e) = self.book.read(cx).config.keys.check(c) {
            self.msg(e.to_string(), cx);
            return;
        }
        if let Some(p) = &mut self.preferences {
            p.record = if p.record == Some((c, test)) {
                None
            } else {
                Some((c, test))
            };
        }
        self.focus.focus(w, cx);
        cx.notify();
    }
    fn binding(
        &self,
        c: Cmd,
        p: &Preferences,
        keys: &Bindings,
        i: Ink,
        compact: bool,
        cx: &Cx,
    ) -> Div {
        let key = keys.key(c);
        let state = p.record.filter(|(cmd, _)| *cmd == c);
        let text = match state {
            Some((_, true)) => tr("请按键检测…"),
            Some(_) => tr("请按新快捷键…"),
            None => {
                if key.is_empty() {
                    tr("未绑定")
                } else {
                    key
                }
            }
        }
        .to_owned();
        let mut record = hit(format!("bind-{c:?}"), i)
            .min_w(px(175.))
            .h(px(34.))
            .gap(px(8.))
            .px(px(10.))
            .border_1()
            .border_color(rgb(if state.is_some() { i.accent } else { i.border }))
            .bg(rgb(if state.is_some() { i.tint() } else { i.bg }))
            .child(label(text, 14., i.text));
        if state.is_none() {
            let hint = tr("点击录制");
            record = if compact {
                record.tooltip(move |w, cx| component::tooltip::Tooltip::new(hint).build(w, cx))
            } else {
                record.child(label(hint, 13., i.sub))
            };
        }
        row()
            .gap(px(6.))
            .w_full()
            .child(
                label(c.label(), 15., i.text)
                    .min_w_0()
                    .flex_1()
                    .line_height(px(20.))
                    .line_clamp(2),
            )
            .child(record.on_click(cx.listener(move |s, _, w, cx| s.listen_key(c, false, w, cx))))
            .child(
                pill(format!("clear-{c:?}"), tr("清除"), i, false)
                    .on_click(cx.listener(move |s, _, _, cx| s.assign(c, String::new(), cx))),
            )
            .child(
                pill(format!("test-{c:?}"), tr("检测"), i, true)
                    .on_click(cx.listener(move |s, _, w, cx| s.listen_key(c, true, w, cx))),
            )
            .child(
                tool(
                    format!("restore-{c:?}"),
                    "rotate-ccw",
                    tf("重置为 {0}", &[&c.default_key()]),
                    i,
                )
                .on_click(cx.listener(move |s, _, _, cx| s.assign(c, c.default_key().into(), cx))),
            )
    }
    pub(super) fn keys_page(&self, p: &Preferences, i: Ink, w: &mut Window, cx: &mut Cx) -> Div {
        let fields = p.keys.get_or_init(|| {
            let filter = cx.new(|cx| InputState::new(w, cx).clean_on_escape());
            let scroll = UniformListScrollHandle::new();
            let handle = scroll.clone();
            cx.subscribe(&filter, move |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    handle.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
            })
            .detach();
            Fields { filter, scroll }
        });
        let filter = settings_input(&fields.filter, tr("搜索命令或快捷键"), w, cx);
        let keys = &self.book.read(cx).config.keys;
        let content = col()
            .min_h_0()
            .flex_1()
            .gap(px(16.))
            .child(
                row()
                    .gap(px(12.))
                    .child(grow().child(filter.cleanable(true)))
                    .child(
                        button("restore-all", tr("恢复默认"), "rotate-ccw", i, false).on_click(
                            cx.listener(|s, _, w, cx| {
                                if let Some(p) = &mut s.preferences {
                                    p.record = None;
                                }
                                s.focus.focus(w, cx);
                                s.dialog = Some(Dialog::ResetKeys);
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(label(
                tr("点击录制后按下新组合键。检测只检查按键，不执行命令。按 Esc 取消。"),
                14.,
                i.sub,
            ));
        let query = search_text(&fields.filter.read(cx).value());
        let mut groups = Vec::new();
        let mut rows = Vec::with_capacity(Cmd::ALL.len() + 10);
        for &cmd in Cmd::ALL {
            if !groups.contains(&cmd.group()) {
                groups.push(cmd.group());
            }
        }
        for group in groups {
            let matches_group = query.is_empty() || search_text(group).contains(&query);
            let mut found = false;
            for &c in Cmd::ALL.iter().filter(|c| c.group() == group) {
                if !matches_group
                    && !search_text(c.label()).contains(&query)
                    && !search_text(keys.key(c)).contains(&query)
                {
                    continue;
                }
                if !found {
                    rows.push(Entry::Group(group));
                    found = true;
                }
                rows.push(Entry::Binding(c));
            }
        }
        if rows.is_empty() {
            return content.child(label(tr("没有匹配的命令"), 15., i.sub));
        }
        let view = cx.entity();
        let list = uniform_list("bindings", rows.len(), move |range, w, cx| {
            let compact = w.viewport_size().width < px(930.);
            view.update(cx, |s, cx| {
                let keys = &s.book.read(cx).config.keys;
                range
                    .filter_map(|k| {
                        let active = s.preferences.as_ref()?;
                        let line = row().h(px(49.)).w_full().px(px(12.));
                        Some(match rows.get(k)? {
                            Entry::Group(name) => line.child(strong(*name, 17., i.text)),
                            Entry::Binding(c) => line
                                .bg(rgb(i.paper))
                                .child(s.binding(*c, active, keys, i, compact, cx)),
                        })
                    })
                    .collect::<Vec<_>>()
            })
        })
        .track_scroll(&fields.scroll)
        .size_full();
        content.child(with_bar(
            grow().relative().overflow_hidden().pr(px(RAIL)).child(list),
            "keys-scroll",
            &fields.scroll,
            i,
        ))
    }
}
