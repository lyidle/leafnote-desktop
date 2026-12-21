//! Product details and the bundled legal texts are available in one place.
use super::*;

impl Room {
    pub(super) fn about(&self, p: &Preferences, i: Ink, cx: &Cx) -> Div {
        let mut page = panel(i).child(row().gap(px(16.)).child(brand(i, 52.)).child(explanation(
            tr(NAME),
            tf(
                "版本 {0}  ·  {1}  ·  Rust / GPUI Kit",
                &[&env!("CARGO_PKG_VERSION"), &platform::build_target()],
            ),
            i,
        )));
        for (app, title, description) in [
            (true, tr("应用许可"), tr("GNU GPL 第 3 版 · GPL-3.0-only")),
            (
                false,
                tr("霞鹜文楷"),
                tr("LXGW WenKai Regular 1.530  ·  SIL Open Font License 1.1"),
            ),
        ] {
            let open = p
                .license
                .as_ref()
                .is_some_and(|(project, _)| *project == app);
            page = page.child(rule(i)).child(
                line(title, description, i).child(
                    button(
                        if app { "project-license" } else { "license" },
                        if open {
                            tr("收起许可")
                        } else {
                            tr("查看许可")
                        },
                        "book-open",
                        i,
                        false,
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if let Some(p) = &mut s.preferences {
                            p.license = if open {
                                None
                            } else if app {
                                match platform::notices::project() {
                                    Ok(text) => Some((true, text.into())),
                                    Err(e) => return s.failure(crate::i18n::user_error(&e), cx),
                                }
                            } else {
                                Some((false, font::LICENSE.into()))
                            };
                            cx.notify();
                        }
                    })),
                ),
            );
            if let Some((kind, text)) = &p.license
                && *kind == app
            {
                page = page.child(
                    label(text.clone(), 14., i.sub)
                        .line_height(px(22.))
                        .rounded(px(8.))
                        .bg(rgb(i.bg))
                        .p(px(14.)),
                );
            }
        }
        page = page.child(rule(i)).child(
            line(
                tr("完整许可与第三方声明"),
                tr("包含应用、字体、图标和依赖的许可文本。"),
                i,
            )
            .child(
                button("export-notices", tr("导出全部"), "file-text", i, false).on_click(
                    cx.listener(|_, _, w, cx| {
                        picker::Picker::save(tr("导出全部许可"), "LeafNote-LICENSES.txt").pick(
                            w,
                            cx,
                            |s, file, _, cx| {
                                s.result(
                                    platform::notices::export(&file),
                                    tr("已导出许可与声明"),
                                    cx,
                                )
                            },
                        )
                    }),
                ),
            ),
        );
        if *p.installed.get_or_init(crate::installer::installed_here) {
            page = page.child(rule(i)).child(
                line(
                    tr("移除应用"),
                    tr("退出墨页并打开卸载向导。设置可选清理，笔记和附件始终保留。"),
                    i,
                )
                .child(
                    button("uninstall", tr("卸载向导"), "trash", i, false).on_click(cx.listener(
                        |s, _, w, cx| {
                            if cx.windows().len() > 1
                                || s.book.read(cx).copying
                                || s.tabs.iter().any(|t| {
                                    t.live.as_ref().is_some_and(|l| {
                                        let n = l.doc.read(cx);
                                        n.dirty || n.busy() || n.composing.is_some()
                                    })
                                })
                            {
                                s.msg(tr("请先完成文件操作、保存笔记并关闭其他窗口"), cx);
                                return;
                            }
                            match std::env::current_exe().and_then(|exe| {
                                std::process::Command::new(exe).arg("--uninstall").spawn()
                            }) {
                                Ok(_) => s.close_window(w, cx),
                                Err(e) => s.failure(
                                    tf("无法启动卸载向导 · {0}", &[&i18n::Message::from_io(&e)]),
                                    cx,
                                ),
                            }
                        },
                    )),
                ),
            );
        }
        page
    }
}
