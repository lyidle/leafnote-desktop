use super::*;

impl Room {
    pub(in crate::ui) fn export_colors(
        &mut self,
        target: usize,
        name: Option<String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let filename = if name.is_some() {
            "LeafNote-color.json"
        } else {
            "LeafNote-colors.json"
        };
        let colors = self.book.read(cx).config.profiles[target].colors.clone();
        crate::ui::picker::Picker::save(tr("导出配色"), filename).pick(
            w,
            cx,
            move |s, dest, _, cx| {
                let message = if name.is_some() {
                    tr("配色已导出")
                } else {
                    tr("已导出全部配色")
                };
                s.activity = Some(tr("正在导出配色…").into());
                cx.spawn(async move |this, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move { colors.export(name.as_deref(), &dest) })
                        .await;
                    let _ = this.update(cx, |s, cx| {
                        s.activity = None;
                        s.result(result, message, cx);
                    });
                })
                .detach();
                cx.notify();
            },
        );
    }

    pub(in crate::ui) fn import_colors(&mut self, target: usize, w: &mut Window, cx: &mut Cx) {
        crate::ui::picker::Picker::open(tr("导入配色"), &["json"]).many(
            w,
            cx,
            move |s, files, _, cx| s.merge_colors(target, files, cx),
        );
    }
    pub(in crate::ui) fn merge_colors(&mut self, target: usize, files: Vec<PathBuf>, cx: &mut Cx) {
        let initial = self.book.read(cx).config.profiles[target].colors.clone();
        let mut next = initial.clone();
        self.activity = Some(tr("正在导入配色…").into());
        cx.spawn(async move |this, cx| {
            // Commit the batch only after every file passed validation.
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut count = 0;
                    for file in files {
                        count += next.import(&file)?;
                    }
                    Ok::<_, anyhow::Error>((next, count))
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.activity = None;
                match result {
                    Ok((_, 0)) => s.msg(tr("相同配色已存在"), cx),
                    Ok((colors, count)) => {
                        if s.book.read(cx).config.profiles[target].colors != initial {
                            s.msg(tr("配色已更改，请重新导入"), cx);
                            return;
                        }
                        let last = colors.custom().count();
                        s.profile(target, |p| p.colors = colors, cx);
                        if let Some(p) = &mut s.preferences
                            && p.target == target
                        {
                            p.show_custom(last);
                        }
                        s.success(tf("已导入 {0} 项自定义配色", &[&count]), cx);
                    }
                    Err(e) => s.result(Err(e), "", cx),
                }
            });
        })
        .detach();
        cx.notify();
    }
}
