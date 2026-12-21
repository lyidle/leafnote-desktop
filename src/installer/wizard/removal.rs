//! Removal and upgrade share a confirmation bound to a single running instance.
use super::*;
use anyhow::Context;
use component::{Disableable, checkbox::Checkbox};

impl Wizard {
    pub(super) fn removal(&self, i: Ink, cx: &Cx) -> Div {
        let selected = self.selection;
        let label_width = if crate::i18n::tag().starts_with("zh") {
            108.
        } else {
            154.
        };
        let option =
            |id: &'static str, title: &'static str, detail: &'static str, checked, disabled| {
                let color = if disabled { i.sub } else { i.text };
                Checkbox::new(id)
                    .checked(checked)
                    .disabled(disabled)
                    .accessibility_label(format!("{title}  {detail}"))
                    .w_full()
                    .child(
                        row()
                            .gap(px(12.))
                            .child(strong(title, 15., color).w(px(label_width)).flex_shrink_0())
                            .child(label(detail, 14., i.sub).flex_1().min_w_0())
                            .control_id(format!("{id}-label")),
                    )
            };
        let system = if cfg!(windows) {
            tr("快捷方式、登录启动、卸载登记和文件关联")
        } else {
            tr("桌面快捷方式、登录启动和文件关联")
        };
        let (note, color) = if selected.data {
            (tr("笔记和附件会保留。删除的应用数据无法恢复。"), i.danger())
        } else {
            (tr("所有笔记和附件都会保留。"), i.sub)
        };
        panel(i)
            .gap(px(18.))
            .child(strong(tr("选择要移除的内容"), 18., i.text))
            .child(
                option(
                    "remove-program",
                    tr("程序文件"),
                    tr("主程序和卸载工具"),
                    selected.program,
                    false,
                )
                .on_change(cx.listener(|s, checked, _, cx| {
                    s.selection.set_program(*checked);
                    s.error = None;
                    cx.notify();
                })),
            )
            .child(
                option(
                    "remove-system",
                    tr("系统集成"),
                    system,
                    selected.system,
                    selected.program,
                )
                .on_change(cx.listener(|s, checked, _, cx| {
                    s.selection.system = s.selection.program || *checked;
                    s.error = None;
                    cx.notify();
                })),
            )
            .child(
                option(
                    "remove-data",
                    tr("应用数据"),
                    tr("设置、搜索索引和日志"),
                    selected.data,
                    false,
                )
                .on_change(cx.listener(|s, checked, _, cx| {
                    s.selection.data = *checked;
                    s.error = None;
                    cx.notify();
                })),
            )
            .child(div().w_full().h(px(1.)).bg(rgb(i.border)))
            .child(label(note, 14., color).line_height(px(20.)))
    }

    pub(super) fn running_notice(&self, i: Ink) -> Div {
        let warning = if self.remove {
            tr("强制关闭可能丢失未保存的笔记和便签。关闭后将清理所选项目。")
        } else {
            tr("强制关闭可能丢失未保存的笔记和便签。关闭后将继续升级墨页。")
        };
        let exit = if cfg!(windows) {
            tr("请先保存笔记和便签，在系统托盘中选择「退出墨页」。")
        } else {
            tr("请先保存笔记和便签，在菜单栏中选择「退出墨页」。")
        };
        panel(i)
            .child(strong(tr("墨页仍在运行"), 20., i.text))
            .child(label(exit, 15., i.sub).line_height(px(22.)))
            .child(label(warning, 14., i.danger()).line_height(px(21.)))
    }

    pub(super) fn enter_running(&mut self, cx: &mut Cx) {
        self.step = Step::Running;
        // Cancel drops this one-shot task. A replacement instance must wait
        // for a fresh confirmation, even if the previous timer had not fired.
        self.force_delay = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(450))
                .await;
            let _ = this.update(cx, |s, cx| {
                s.force_delay = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn running_actions(&self, actions: Div, i: Ink, cx: &Cx) -> Div {
        let danger = Ink {
            accent: i.danger(),
            ..i
        };
        let force = button("force-running", tr("强制关闭并继续"), "power", danger, true);
        // Exclude the control from keyboard navigation and mouse handling
        // while a click or key press from the previous page may still arrive.
        let force = if self.force_delay.is_some() {
            force.opacity(0.45).cursor_default()
        } else {
            path_field::keyboard(force, danger).on_click(cx.listener(|s, event, w, cx| {
                if !matches!(event, ClickEvent::Mouse(e) if e.down.click_count > 1) {
                    w.blur(cx);
                    s.check_running(true, cx);
                }
            }))
        };
        actions
            .child(grow())
            .child(
                path_field::keyboard(button("cancel-running", tr("取消"), "x", i, false), i)
                    .on_click(cx.listener(|s, _, w, cx| {
                        if s.step == Step::Running {
                            w.blur(cx);
                            s.force_delay = None;
                            s.instance = None;
                            s.step = if s.remove {
                                Step::Remove
                            } else {
                                Step::Welcome
                            };
                            cx.notify();
                        }
                    })),
            )
            .child(force)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn replacements(
        &mut self,
        mut groups: Vec<links::Extensions>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(group) = groups.pop() else {
            self.check_running(false, cx);
            return;
        };
        ui::picker::Picker::open(
            crate::i18n::tf("为 {0} 选择其他默认应用", &[&links::label(&group)]),
            &["app"],
        )
        .at("/Applications")
        .pick(w, cx, move |s, path, w, cx| {
            s.release.release.extend_from_slice(&group);
            s.release.replacements.push((group, path));
            s.replacements(groups, w, cx);
        });
    }
    pub(super) fn check_running(&mut self, force: bool, cx: &mut Cx) {
        if self.locked() || self.force_delay.is_some() {
            return;
        }
        let origin = if self.remove {
            Step::Remove
        } else {
            Step::Welcome
        };
        if self.step != (if force { Step::Running } else { origin }) {
            return;
        }
        if self.remove && !self.selection.valid() {
            self.error = Some(tr("请选择要清理的项目").into());
            cx.notify();
            return;
        }
        let upgrade = if self.remove {
            None
        } else {
            let Some(item) = self.upgrade_target().cloned() else {
                return;
            };
            Some(item)
        };
        let instance = if force {
            let Some(token) = self.instance.take() else {
                return;
            };
            Some(token)
        } else {
            None
        };
        let spec = self.spec.clone();
        let selection = self.selection;
        #[cfg(target_os = "macos")]
        let release = self.release.clone();
        let displayed = self.profile.clone().unwrap_or_default();
        self.error = None;
        self.step = Step::Checking;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let target = upgrade.clone();
            let status = cx
                .background_executor()
                .spawn(async move {
                    if let Some(item) = &target {
                        maintenance::check_target(item, instance.is_some())?;
                    }
                    if let Some(instance) = instance {
                        instance
                            .force_close()
                            .context(tr("无法安全关闭墨页。请正常退出后重试。"))?;
                    }
                    match target {
                        Some(item) => running::at(&item.dir),
                        None => running::current(),
                    }
                    .context(tr("无法确认墨页是否已退出。请正常退出后重试。"))
                })
                .await;
            let result = match status {
                Ok(Some(instance)) => {
                    let _ = this.update(cx, |s, cx| {
                        s.instance = Some(instance);
                        s.enter_running(cx);
                    });
                    return;
                }
                Err(error) => Err(error),
                Ok(None) => {
                    if let Some(item) = upgrade {
                        let _ = this.update(cx, |s, cx| s.perform_upgrade(item, cx));
                        return;
                    }
                    if this
                        .update(cx, |s, cx| {
                            s.step = Step::Busy;
                            cx.notify();
                        })
                        .is_err()
                    {
                        return;
                    }
                    deploy::uninstall(
                        spec,
                        selection,
                        displayed,
                        #[cfg(target_os = "macos")]
                        release,
                        cx.background_executor(),
                    )
                    .await
                }
            };
            let _ = this.update(cx, |s, cx| {
                match result {
                    Ok(spec) => {
                        s.spec = spec;
                        s.step = Step::Finished;
                    }
                    Err(error) => {
                        s.step = origin;
                        s.error = Some(crate::i18n::user_error(&error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
