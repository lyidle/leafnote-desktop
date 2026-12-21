use super::*;
use crate::domain::settings::DragModifier;
use crate::domain::shortcuts::{self, Bindings};
use crate::ui::popup::MenuHint as _;
use gpui_kit::component::{
    Sizable,
    tab::{Tab, TabBar},
};
pub(super) struct Fields {
    filter: Entity<InputState>,
    scroll: UniformListScrollHandle,
}

enum Entry {
    Group(&'static str, usize),
    Binding(Cmd),
}

fn search_text(text: &str) -> String {
    let mut normalized = text.to_lowercase();
    normalized.retain(|c| !c.is_whitespace());
    normalized
}

impl Room {
    pub(in crate::ui) fn record(&mut self, k: &Keystroke, cx: &mut Cx) {
        let Some(cmd) = self.preferences.as_ref().and_then(|p| p.record) else {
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
        if self.preferences.as_ref().is_some_and(|p| p.testing) {
            self.capture_key(cmd, shortcuts::chord(k).unwrap_or_default(), cx);
            return;
        }
        let key = if cmd.plain_allowed(k) {
            shortcuts::chord(k).ok_or_else(|| anyhow::anyhow!("{}", tr("需要一个主键")))
        } else {
            shortcuts::validate(k)
        };
        match key {
            Ok(key) => self.assign(cmd, key, cx),
            Err(error) => self.key_error(cmd, error.to_string(), cx),
        }
    }
    pub(in crate::ui) fn capture_key(&mut self, cmd: Cmd, key: String, cx: &mut Cx) {
        if let Some(p) = &mut self.preferences
            && p.testing
        {
            p.testing = false;
            p.record = None;
            let expected = self.book.read(cx).config.keys.key(cmd);
            p.matched = Some((cmd, !key.is_empty() && key == expected));
            cx.notify();
        } else {
            self.assign(cmd, key, cx)
        }
    }
    fn key_error(&mut self, cmd: Cmd, why: String, cx: &mut Cx) {
        if let Some(p) = &mut self.preferences {
            p.record = None;
            p.testing = false;
            p.matched = None;
            p.key_error = Some((cmd, why));
        }
        cx.notify();
    }
    pub(in crate::ui) fn reset_keys(&mut self, clear: bool, cx: &mut Cx) -> Result<()> {
        let mut next = self.book.read(cx).config.clone();
        next.keys = if clear {
            Bindings::cleared()
        } else {
            Bindings::default()
        };
        self.book.read(cx).store.save(&next)?;
        let issue = native_keys::saved(&next.keys, cx).map(|cmd| {
            (
                cmd,
                tf("系统无法注册 {0}，请更换快捷键", &[&next.keys.key(cmd)]),
            )
        });
        self.book.update(cx, |book, cx| book.installed(next, cx));
        if let Some(p) = &mut self.preferences {
            p.record = None;
            p.testing = false;
            p.matched = None;
            p.key_error = issue;
            if p.key_error.is_some() {
                p.global_keys = true;
                if let Some(fields) = p.keys.get() {
                    fields.scroll.scroll_to_item(0, ScrollStrategy::Top);
                }
            }
        }
        Ok(())
    }
    fn set_keys(&mut self, keys: Bindings, cx: &mut Cx) -> Result<()> {
        let mut next = self.book.read(cx).config.clone();
        next.keys = keys;
        self.install_config(next, cx)?;
        if let Some(p) = &mut self.preferences {
            p.record = None;
            p.testing = false;
            p.matched = None;
            p.key_error = None;
        }
        Ok(())
    }
    pub(in crate::ui) fn assign(&mut self, cmd: Cmd, key: String, cx: &mut Cx) {
        let mut keys = self.book.read(cx).config.keys.clone();
        if let Err(error) = keys.set(cmd, key).and_then(|_| self.set_keys(keys, cx)) {
            self.key_error(cmd, error.to_string(), cx);
        }
    }
    fn listen_key(&mut self, c: Cmd, testing: bool, w: &mut Window, cx: &mut Cx) {
        if let Some(p) = &mut self.preferences {
            p.record = (p.record != Some(c) || testing != p.testing).then_some(c);
            p.testing = testing;
            p.matched = None;
            p.key_error = None;
            if testing && self.book.read(cx).config.keys.key(c).is_empty() {
                p.record = None;
                p.key_error = Some((c, tr("未绑定快捷键").to_owned()));
            }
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
        let active = p.record == Some(c);
        let blocked = native_keys::blocked(c, keys, cx);
        let problem = p.key_error.as_ref().is_some_and(|e| e.0 == c) || blocked;
        let title = if active && p.testing {
            tr("请按绑定的快捷键…")
        } else if active {
            tr("请按新快捷键…")
        } else if key.is_empty() {
            tr("未绑定")
        } else {
            key
        };
        let tip = if blocked {
            tr("系统占用，当前仅在应用内可用")
        } else {
            tr("点击录制")
        };
        let record = hit(format!("bind-{c:?}"), i)
            .role(Role::Button)
            .aria_label(format!("{}  {title}", c.label()))
            .w(px(if compact { 158. } else { 205. }))
            .h(px(34.))
            .px(px(7.))
            .border_1()
            .border_color(rgb(if problem {
                i.danger()
            } else if active {
                i.accent
            } else {
                i.border
            }))
            .bg(rgb(if active { i.tint() } else { i.bg }))
            .child(
                label(
                    title.to_string(),
                    if compact { 13. } else { 14. },
                    if problem { i.danger() } else { i.text },
                )
                .min_w_0()
                .truncate(),
            )
            .menu_hint(move |w, cx| component::tooltip::Tooltip::new(tip).build(w, cx))
            .on_click(cx.listener(move |s, _, w, cx| s.listen_key(c, false, w, cx)));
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
            .child(record)
            .child(
                action(
                    format!("test-{c:?}"),
                    tr("检测"),
                    "keyboard",
                    i.highlight(),
                    i.text,
                )
                .when(active && p.testing, |v| v.bg(rgb(i.tint())))
                .role(Role::Button)
                .opacity(if key.is_empty() { 0.45 } else { 1. })
                .on_click(cx.listener(move |s, _, w, cx| s.listen_key(c, true, w, cx))),
            )
            .child(
                tool(format!("clear-{c:?}"), "x", tr("清除"), i)
                    .on_click(cx.listener(move |s, _, _, cx| s.assign(c, String::new(), cx))),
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
            cx.subscribe(&filter, move |s, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change)
                    && let Some(p) = &mut s.preferences
                {
                    p.record = None;
                    p.matched = None;
                    p.testing = false;
                    p.key_error = None;
                }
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
        let browser = self.book.read(cx).config.browser;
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
        let drag = line(
            tr("切换操作的按键"),
            tf(
                "按住 {0} 拖动，临时改为{1}。",
                &[&browser.modifier.label(), &alternate],
            ),
            i,
        )
        .child(modifiers);
        let handle = fields.scroll.clone();
        let scopes = TabBar::new("shortcut-tabs")
            .underline()
            .small()
            .max_width(px(185.))
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .children(
                [(false, tr("应用内快捷键")), (true, tr("全局快捷键"))]
                    .into_iter()
                    .map(|(global, name)| {
                        Tab::new()
                            .cursor_pointer()
                            .aria_label(name)
                            .child(div().control_id(format!("scope-{global}")).child(name))
                    }),
            )
            .selected_index(usize::from(p.global_keys))
            .on_click(cx.listener(move |s, n: &usize, _, cx| {
                if let Some(p) = &mut s.preferences {
                    p.global_keys = *n == 1;
                    p.record = None;
                    p.testing = false;
                    p.matched = None;
                    p.key_error = None;
                }
                handle.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify()
            }));
        let bulk = |id: &'static str, clear: bool| {
            let (name, glyph, hover) = if clear {
                (tr("清空全部"), "eraser", i.danger())
            } else {
                (tr("恢复默认"), "rotate-ccw", i.highlight())
            };
            action(id, name, glyph, i.sub, hover).on_click(cx.listener(move |s, _, w, cx| {
                if let Some(p) = &mut s.preferences {
                    p.record = None;
                    p.testing = false;
                    p.matched = None;
                }
                s.focus.focus(w, cx);
                s.dialog = Some(if clear {
                    Dialog::ClearKeys
                } else {
                    Dialog::ResetKeys
                });
                cx.notify();
            }))
        };
        let actions = row()
            .gap(px(4.))
            .child(bulk("clear-keys", true))
            .child(bulk("restore-all", false));
        let mut content = col()
            .min_h_0()
            .flex_1()
            .gap(px(10.))
            .child(scopes.suffix(actions))
            .child(filter.cleanable(true));
        if let Some((cmd, matched)) = p.matched {
            let (status, color) = if matched {
                (tr("快捷键匹配"), i.highlight())
            } else {
                (tr("按键不匹配"), i.danger())
            };
            content = content.child(label(format!("{} · {status}", cmd.label()), 13., color));
        } else if let Some((cmd, error)) = &p.key_error {
            content = content.child(
                row()
                    .rounded(px(7.))
                    .px(px(10.))
                    .py(px(6.))
                    .bg(rgb(crate::domain::color::blend(i.paper, i.danger(), 8)))
                    .gap(px(8.))
                    .child(icon("circle-alert", 15., i.danger()))
                    .child(
                        label(format!("{} · {}", cmd.label(), error), 13., i.danger())
                            .min_w_0()
                            .flex_1()
                            .line_height(px(18.)),
                    ),
            );
        } else {
            content = content.child(label(
                if p.global_keys {
                    tr("应用在后台时也可用。红框表示系统占用，点击重新录制。")
                } else {
                    tr("点击快捷键录制，按 Esc 取消。检测只检查按键，不执行命令。")
                },
                13.,
                i.sub,
            ));
        }
        if !p.global_keys {
            content = content.child(drag);
        }
        let query = search_text(&fields.filter.read(cx).value());
        let mut groups = Vec::new();
        let mut rows = Vec::with_capacity(Cmd::ALL.len() + 10);
        for &cmd in Cmd::ALL {
            if cmd.global() == p.global_keys && !groups.contains(&cmd.group()) {
                groups.push(cmd.group());
            }
        }
        let state = fields.scroll.0.borrow();
        let step = state.last_item_size.map_or(px(49.), |s| s.item.height);
        let offset = -state.base_handle.offset().y;
        drop(state);
        let mut sticky: Option<Div> = None;
        for group in groups {
            let matches_group = query.is_empty() || search_text(group).contains(&query);
            let start = rows.len();
            for &c in Cmd::ALL
                .iter()
                .filter(|c| c.global() == p.global_keys && c.group() == group)
            {
                if !matches_group
                    && !search_text(c.label()).contains(&query)
                    && !search_text(keys.key(c)).contains(&query)
                {
                    continue;
                }
                rows.push(Entry::Binding(c));
            }
            let count = rows.len() - start;
            if count > 0 {
                sticky = sticky.or_else(|| pinned_heading(offset, step, start, count, group, i));
                rows.insert(start, Entry::Group(group, count));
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
                            Entry::Group(name, count) => col()
                                .h(px(49.))
                                .w_full()
                                .justify_end()
                                .child(group_heading(name, *count, i)),
                            Entry::Binding(c) => line
                                .bg(rgb(i.paper))
                                .border_x_1()
                                .border_color(rgb(i.border))
                                .when(!matches!(rows.get(k + 1), Some(Entry::Binding(_))), |d| {
                                    d.rounded_b(px(13.)).border_b_1()
                                })
                                .child(s.binding(*c, active, keys, i, compact, cx)),
                        })
                    })
                    .collect::<Vec<_>>()
            })
        })
        .track_scroll(&fields.scroll)
        .size_full();
        content.child(with_bar(
            grow()
                .relative()
                .overflow_hidden()
                .pr(px(RAIL))
                .child(list)
                .children(sticky),
            "keys-scroll",
            &fields.scroll,
            i,
        ))
    }
}
