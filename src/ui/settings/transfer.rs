use super::*;
use crate::ui::picker::Picker;
use anyhow::ensure;
use gpui_kit::component::{
    Sizable, WindowExt,
    tab::{Tab, TabBar},
};

fn storage_row(glyph: &str, name: &'static str, hint: &'static str, i: Ink) -> Div {
    row()
        .w_full()
        .flex_shrink_0()
        .gap(px(12.))
        .py(px(15.))
        .child(
            row()
                .size(px(37.))
                .flex_shrink_0()
                .rounded(px(10.))
                .bg(rgb(i.tint()))
                .justify_center()
                .child(icon(glyph, 18., i.highlight())),
        )
        .child(
            col()
                .min_w_0()
                .flex_1()
                .gap(px(5.))
                .child(strong(name, 14., i.text))
                .child(label(hint, 12., i.sub).line_height(px(19.))),
        )
}

impl Page {
    pub(super) fn part(self) -> Option<Part> {
        match self {
            Self::Basics => Some(Part::General),
            Self::Space => Some(Part::Space),
            Self::Code => Some(Part::Code),
            Self::Callouts => Some(Part::Callouts),
            Self::Keys => Some(Part::Keys),
            Self::Associations => Some(Part::Links),
            Self::Library => Some(Part::Files),
            Self::Theme | Self::Storage | Self::Plugins | Self::About => None,
        }
    }
}
impl Room {
    pub(super) fn install_config(&self, next: Settings, cx: &mut Cx) -> Result<()> {
        next.keys.validate_all()?;
        let old = self.book.read(cx).config.keys.clone();
        native_keys::sync(&old, &next.keys, cx).map_err(|c| {
            anyhow::anyhow!(
                "{}",
                tf("系统无法注册 {0}，请更换快捷键", &[&next.keys.key(c)])
            )
        })?;
        if let Err(error) = self.book.read(cx).store.save(&next) {
            native_keys::saved(&old, cx);
            return Err(error);
        }
        self.book.update(cx, |s, cx| s.installed(next, cx));
        Ok(())
    }
    fn snapshot(&self, part: Part, target: usize, links: Vec<String>, cx: &Cx) -> Payload {
        let book = self.book.read(cx);
        let locations = Locations {
            root: book.store.root.clone(),
            folder: book.folder.clone(),
        };
        Payload::from_config(&book.config, part, target, locations, links)
    }
    fn export_config(&self, part: Part, target: usize, w: &mut Window, cx: &mut Cx) {
        if !part.needs_links() {
            self.export_section(self.snapshot(part, target, vec![], cx), w, cx);
            return;
        }
        if let Some(links) = self
            .preferences
            .as_ref()
            .and_then(|p| p.pending_links.clone().or_else(|| p.links.selected()))
        {
            self.export_section(self.snapshot(part, target, links, cx), w, cx);
            return;
        }
        cx.spawn_in(w, async move |view, cx| {
            let result = platform::associations::inspect(cx.background_executor()).await;
            let _ = view.update_in(cx, |s, w, cx| match result {
                Ok(rows) => {
                    let links = rows
                        .into_iter()
                        .filter(|r| r.ours)
                        .flat_map(|row| row.extensions)
                        .map(str::to_owned)
                        .collect();
                    if s.preferences.is_some() && !w.has_active_dialog(cx) {
                        s.export_section(s.snapshot(part, target, links, cx), w, cx);
                    }
                }
                Err(e) => s.result(Err(e), "", cx),
            });
        })
        .detach();
    }
    pub(super) fn export_section(&self, payload: Payload, w: &mut Window, cx: &mut Cx) {
        let file = format!("LeafNote-{}.json", payload.part().slug());
        Picker::save(tr("导出配置"), file).pick(w, cx, move |s, path, _, cx| {
            let result = if path == s.book.read(cx).store.root.join("leafnote.db") {
                Err(anyhow::anyhow!(tr("请选择其他文件")))
            } else {
                payload.write(&path)
            };
            s.result(result, tr("配置已导出"), cx);
        });
    }
    fn import_config(&self, part: Part, target: usize, w: &mut Window, cx: &mut Cx) {
        Picker::open(tr("导入配置"), &["json"]).pick(w, cx, move |s, path, w, cx| {
            let result = Payload::read(&path, part).and_then(|data| {
                data.prepare(&s.book.read(cx).config, target)
                    .map(|next| (data, next))
            });
            let (data, next) = match result {
                Ok(v) => v,
                Err(e) => {
                    s.result(Err(e), "", cx);
                    return;
                }
            };
            let mut message = match &data {
                Payload::All { .. } => tr(
                    "将替换两套窗口样式和应用偏好。文件位置与文件关联仅填入待应用项，不移动笔记。",
                )
                .to_string(),
                Payload::Locations(_) | Payload::Links(_) => {
                    tr("导入后请检查选项并手动应用。当前系统设置保持不变。").to_string()
                }
                Payload::CodeTheme(theme) => {
                    tf("导入代码主题「{0}」？同名主题将被替换。", &[&theme.name])
                }
                Payload::Callout(item) => {
                    tf("导入提示块「{0}」？同类型样式将被替换。", &[&item.label])
                }
                _ => tf("将替换当前的{0}，其他配置保持不变。", &[&part.label()]),
            };
            let before = &s.book.read(cx).config;
            if next.allow_remote && !before.allow_remote {
                message.push_str(tr(" 将允许加载网络图片。"));
            }
            for (slot, prompt) in [tr(" 将开启主窗口自动保存。"), tr(" 将开启便签自动保存。")]
                .into_iter()
                .enumerate()
            {
                if next.auto_save[slot] && !before.auto_save[slot] {
                    message.push_str(prompt);
                }
            }
            if part.targeted() {
                message.push_str(if before.sync {
                    tr(" 将同步到主窗口与便签。")
                } else if target == 1 {
                    tr(" 仅应用于便签。")
                } else {
                    tr(" 仅应用于主窗口。")
                });
            }
            let owner = cx.weak_entity();
            let data = std::rc::Rc::new(data);
            w.open_alert_dialog(cx, move |d, _, _| {
                let d = d.entrance(gpui_kit::component::dialog::DialogEntrance::Fade);
                let owner = owner.clone();
                let data = data.clone();
                d.confirm()
                    .centered()
                    .title(tr("导入配置"))
                    .description(message.clone())
                    .show_cancel(true)
                    .ok_text(tr("导入"))
                    .cancel_text(tr("取消"))
                    .on_ok(move |_, w, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            let result = s.apply_payload(&data, target, w, cx);
                            s.result(result, tr("配置已导入"), cx);
                        });
                        true
                    })
            });
        });
    }
    fn apply_payload(
        &mut self,
        data: &Payload,
        target: usize,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Result<()> {
        let session = self.book.read(cx);
        ensure!(
            self.activity.is_none() && !session.copying && session.deleting.is_none(),
            tr("文件操作尚未完成，请稍后重试")
        );
        let old = &session.config;
        let mut next = data.prepare(old, target)?;
        let startup = next.startup;
        let change_startup =
            matches!(data.part(), Part::All | Part::General) && startup != old.startup;
        next.startup = old.startup;
        next.startup_owner = old.startup_owner.clone();
        let lang = next.language;
        let change_language = lang != old.language;
        if let Payload::All { locations, .. } = data {
            // Store order for the archived notebook, while keeping the open
            // notebook and all unsaved documents until a path is applied.
            if next.directory.is_none() {
                for path in &mut next.manual {
                    if let Ok(rel) = path.strip_prefix(&locations.folder) {
                        *path = session.store.notes.join(rel);
                    }
                }
            }
            next.switch_library(old.directory.clone());
        }
        if !matches!(data, Payload::Locations(_) | Payload::Links(_)) {
            self.install_config(next, cx)?;
        }
        if change_language {
            lang.activate();
            tray::translate(cx);
            component::set_locale(i18n::tag());
            cx.refresh_windows();
        }
        if let Some(mut p) = self.preferences.take() {
            p.picker = None;
            p.draft = None;
            p.key_error = None;
            p.record = None;
            p.code_draft = None;
            if let Some(links) = data.links() {
                p.pending_links = Some(links.to_vec());
                if data.part() == Part::Links {
                    p.page = Page::Associations;
                }
            }
            if let Some(locations) = data.locations() {
                self.stage_locations(&mut p, locations, w, cx);
                p.page = Page::Storage;
                p.storage_tab = 1;
                p.scroll[Page::Storage as usize].take();
            }
            self.preferences = Some(p);
            if data.part() == Part::Links {
                self.refresh_links(cx);
            }
        }
        if change_startup {
            let weak = cx.weak_entity();
            let label = Startup::CHOICES
                .iter()
                .find(|(mode, _)| *mode == startup)
                .unwrap()
                .1;
            w.defer(cx, move |w, cx| {
                w.open_alert_dialog(cx, move |d, _, _| {
                    let d = d.entrance(gpui_kit::component::dialog::DialogEntrance::Fade);
                    let weak = weak.clone();
                    d.confirm()
                        .centered()
                        .title(tr("登录时启动"))
                        .description(tf("也将本机的登录启动方式改为“{0}”？", &[&tr(label)]))
                        .show_cancel(true)
                        .ok_text(tr("应用"))
                        .cancel_text(tr("取消"))
                        .on_ok(move |_, _, cx| {
                            let _ = weak.update(cx, |s, cx| s.startup(startup, cx));
                            true
                        })
                });
            });
        }
        cx.notify();
        Ok(())
    }
    pub(super) fn transfer_actions(&self, part: Part, target: usize, i: Ink, cx: &Cx) -> Div {
        let id = part.slug();
        row()
            .gap(px(8.))
            .flex_shrink_0()
            .child(
                tool(format!("import-{id}"), "upload", tr("导入"), i)
                    .size(px(34.))
                    .on_click(cx.listener(move |s, _, w, cx| s.import_config(part, target, w, cx))),
            )
            .child(
                tool(format!("export-{id}"), "download", tr("导出全部"), i)
                    .size(px(34.))
                    .on_click(cx.listener(move |s, _, w, cx| s.export_config(part, target, w, cx))),
            )
    }
    pub(super) fn storage_tabs(&self, p: &Preferences, cx: &Cx) -> TabBar {
        TabBar::new("storage-tabs")
            .underline()
            .small()
            .w_full()
            .flex_shrink_0()
            .children(
                [
                    ("storage-backup", tr("导入与导出")),
                    ("storage-location", tr("本机存储")),
                    ("storage-space", tr("空间管理")),
                ]
                .into_iter()
                .map(|(key, label)| {
                    Tab::new()
                        .cursor_pointer()
                        .aria_label(label)
                        .child(div().control_id(key).child(label))
                }),
            )
            .selected_index(p.storage_tab)
            .on_click(cx.listener(|s, n: &usize, _, cx| {
                if let Some(p) = &mut s.preferences {
                    p.storage_tab = *n;
                    p.disk_usage = None;
                    p.scroll[Page::Storage as usize].take();
                    cx.notify();
                }
            }))
    }
    pub(super) fn transfer_panel(&self, p: &Preferences, i: Ink, cx: &Cx) -> Div {
        let n = p.target;
        let actions = row()
            .gap(px(10.))
            .flex_wrap()
            .child(
                button("import-settings", tr("导入配置"), "upload", i, false)
                    .on_click(cx.listener(|s, _, w, cx| s.import_config(Part::All, 0, w, cx))),
            )
            .child(
                button("export-settings", tr("导出配置"), "download", i, true)
                    .on_click(cx.listener(|s, _, w, cx| s.export_config(Part::All, 0, w, cx))),
            );
        let card = || panel(i).px(px(20.)).py_0().gap_0();
        let full = card()
            .pb(px(17.))
            .child(storage_row(
                "layers",
                tr("全部配置"),
                tr("包含主窗口与便签的偏好、路径和关联选项，不含笔记内容、索引或日志。"),
                i,
            ))
            .child(actions);
        let mut list = card();
        for (idx, (part, glyph, title, hint)) in [
            (
                Some(Part::General),
                "settings-2",
                tr("常规设置"),
                tr("语言、启动项、编辑偏好与便签收起方式。"),
            ),
            (
                None,
                "palette",
                tr("主题配色"),
                tr("在外观设置中可单独导出一种配色。"),
            ),
            (
                Some(Part::Space),
                "type",
                tr("文字与间距"),
                tr("字号、行距、页面和代码内边距。"),
            ),
            (
                Some(Part::Callouts),
                "quote",
                tr("提示块"),
                tr("类型、名称与明暗配色。"),
            ),
            (
                Some(Part::Code),
                "square-code",
                tr("代码样式"),
                tr("当前样式与自定义代码主题。"),
            ),
            (
                Some(Part::Keys),
                "keyboard",
                tr("快捷键"),
                tr("包含应用内、全局快捷键与拖拽修饰键。"),
            ),
            (
                Some(Part::Files),
                "folder",
                tr("文件与拖拽"),
                tr("文件布局、排序与拖拽行为。"),
            ),
            (
                Some(Part::Locations),
                "hard-drive",
                tr("文件位置"),
                tr("导入后请检查路径并手动应用。"),
            ),
            (
                Some(Part::Links),
                "link",
                tr("文件关联"),
                tr("导入后请核对文件类型并手动应用。"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if idx > 0 {
                list = list.child(rule(i));
            }
            let id = part.map_or("colors", Part::slug);
            list = list.child(
                storage_row(glyph, title, hint, i)
                    .child(
                        button(format!("load-{id}"), tr("导入"), "upload", i, false)
                            .w(px(110.))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                if let Some(part) = part {
                                    s.import_config(part, n, w, cx)
                                } else {
                                    s.import_colors(n, w, cx)
                                }
                            })),
                    )
                    .child(
                        button(format!("save-{id}"), tr("导出全部"), "download", i, false)
                            .w(px(137.))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                if let Some(part) = part {
                                    s.export_config(part, n, w, cx)
                                } else {
                                    s.export_colors(n, None, w, cx)
                                }
                            })),
                    ),
            );
        }
        let target = row()
            .gap(px(6.))
            .child(strong(tr("分项导入与导出"), 16., i.text))
            .child(grow())
            .child(label(tr("样式目标"), 13., i.sub));
        let mut targets = segments("archive-target", i);
        for (k, name) in [tr("主窗口"), tr("便签")].into_iter().enumerate() {
            targets = targets.item(
                n == k,
                segment_label(format!("archive-target-{k}"), name, i, n == k).on_click(
                    cx.listener(move |s, _, _, cx| {
                        if let Some(p) = &mut s.preferences {
                            p.target = k;
                            cx.notify();
                        }
                    }),
                ),
            );
        }
        col()
            .gap(px(14.))
            .child(full)
            .child(target.child(targets))
            .child(list)
    }
}
