mod language;
mod paths;
mod removal;
use super::*;
use crate::{
    domain::{appearance::Ink, presets::PRESETS, settings::Startup},
    platform::associations as links,
    ui::{
        self, font,
        path_field::{self, Location},
        style::*,
    },
};
use gpui_kit::{
    component::{TitleBar, scroll::ScrollableElement},
    *,
};
use std::{path::Path, process::Command};

#[derive(Copy, Clone, PartialEq)]
enum Step {
    Scanning,
    Welcome,
    Options,
    Integration,
    Remove,
    Checking,
    Running,
    Busy,
    Upgrading,
    Upgraded,
    Finished,
}
impl Step {
    fn busy(self) -> bool {
        matches!(self, Self::Busy | Self::Checking | Self::Upgrading)
    }
}
use Location::*;

struct Wizard {
    paths: Option<paths::Draft>,
    profile: Option<PathBuf>,
    spec: Install,
    choices: integration::Choices,
    messages: integration::Summary,
    checking: Option<Task<()>>,
    existing: Vec<discovery::Existing>,
    remove: bool,
    selection: Removal,
    #[cfg(target_os = "macos")]
    release: links::Changes,
    force_delay: Option<Task<()>>,
    instance: Option<running::Instance>,
    step: Step,
    saving_language: bool,
    error: Option<String>,
    bytes: u64,
    transition: ui::chrome::Transition<Step>,
}
type Cx<'a> = gpui_kit::Context<'a, Wizard>;
pub fn show(remove: bool) -> Result<()> {
    let spec = if remove {
        deploy::current()?.spec
    } else {
        Install::suggested()?
    };
    let mut choices = integration::Choices::default();
    let mut profile = if remove {
        Some(cleanup::locations(&spec)?.active)
    } else {
        None
    };
    if remove && let Some((language, library, root)) = integration::installed_preferences(&spec) {
        choices.language = language;
        choices.library = library;
        profile = Some(root);
        language.activate();
    }
    let default_program = spec.dir.clone();
    let default_data = spec.data_dir()?;
    let preview = cfg!(all(feature = "qa", debug_assertions))
        && env::args_os().any(|arg| arg == "--snap-setup");
    #[cfg(all(feature = "qa", debug_assertions))]
    let spec = if preview {
        Install {
            dir: PathBuf::from(if cfg!(windows) {
                r"D:\Apps\LeafNote"
            } else {
                "/Users/demo/Applications/LeafNote"
            }),
            data: Some(PathBuf::from(if cfg!(windows) {
                r"D:\Documents\LeafNote Data"
            } else {
                "/Users/demo/Documents/LeafNote Data"
            })),
            ..spec
        }
    } else {
        spec
    };
    let bytes = env::current_exe()?.metadata()?.len();
    #[cfg(all(feature = "qa", debug_assertions, windows))]
    let bytes = if preview && env::var_os("LEAFNOTE_QA_RELEASE_SIZE").is_some() {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!(
                "target/{}-pc-windows-msvc/package/leafnote.exe",
                if cfg!(target_arch = "x86") {
                    "i686"
                } else {
                    env::consts::ARCH
                }
            ))
            .metadata()?
            .len()
    } else {
        bytes
    };
    let opened = std::rc::Rc::new(std::cell::Cell::new(false));
    let ready = opened.clone();
    gpui_kit::application().with_assets(Icons).run(move |cx| {
        crate::require_startup(font::init(cx));
        let title = language::title();
        let size = size(px(714.), px(539.));
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
            window_min_size: Some(size),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..TitleBar::title_bar_options()
            }),
            ..ui::window_options()
        };
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let activate = opts.focus && opts.show;
        let opening = gpui_kit::open_window(opts, cx, move |w, cx| {
            #[cfg(windows)]
            if !activate {
                crate::platform::background_window(w);
            }
            let dark = setup_dark(w);
            ui::style::apply(Ink::from(PRESETS[0], dark), dark, cx);
            let window = cx.new(|cx| {
                let wizard: WeakEntity<Wizard> = cx.weak_entity();
                cx.observe_window_activation(w, |s: &mut Wizard, w, cx| {
                    if w.is_window_active() {
                        s.verify_links(cx);
                    }
                })
                .detach();
                cx.observe_window_appearance(w, |_: &mut Wizard, w, cx| {
                    let dark = setup_dark(w);
                    ui::style::apply(Ink::from(PRESETS[0], dark), dark, cx);
                    cx.notify();
                })
                .detach();
                w.on_window_should_close(cx, move |_, cx| {
                    wizard.upgrade().is_none_or(|v| !v.read(cx).locked())
                });
                Wizard {
                    paths: (!remove)
                        .then(|| paths::Draft::new(&spec, default_program, default_data, w, cx)),
                    spec,
                    profile,
                    choices,
                    messages: integration::Summary::default(),
                    checking: None,
                    existing: Vec::new(),
                    remove,
                    selection: Removal::default(),
                    #[cfg(target_os = "macos")]
                    release: Default::default(),
                    force_delay: None,
                    instance: None,
                    step: if remove { Step::Remove } else { Step::Welcome },
                    saving_language: false,
                    error: None,
                    bytes,
                    transition: Default::default(),
                }
            });
            if !remove && !preview {
                window.update(cx, |s, cx| s.scan_installations(cx));
            }
            #[cfg(all(feature = "qa", debug_assertions))]
            if preview {
                ui::qa::size_hidden(w, size);
                window.update(cx, |_, cx| {
                    if env::var("LEAFNOTE_QA_IDLE").as_deref() == Ok("setup") {
                        ui::qa::idle::capture(w, cx, |_, _, _, _| {});
                        return;
                    }
                    cx.spawn_in(w, async move |view, cx| {
                        use crate::i18n::{Language, tag};
                        let original = tag();
                        let title_before = language::title();
                        assert_eq!(title_before, tr(ui::NAME));
                        let selected = if original == "en" {
                            Language::Japanese
                        } else {
                            Language::English
                        };
                        for name in [
                            "setup",
                            "setup-existing",
                            "setup-upgrade",
                            "upgrade-running",
                            "setup-languages",
                            "setup-selected",
                            "options",
                            "integration",
                            "setup-normal",
                            "setup-priority",
                            "setup-busy",
                            "setup-finished",
                            "setup-remove",
                            "remove-running",
                            "remove-finished",
                            "remove-languages",
                            "remove-selected",
                        ] {
                            if matches!(name, "setup-languages" | "remove-languages") {
                                cx.update(|w, cx| ui::qa::tap_control("setup-language", w, cx))
                                    .unwrap();
                            } else if matches!(name, "setup-selected" | "remove-selected") {
                                cx.update(|w, cx| {
                                    ui::qa::tap_control(
                                        &format!("lang-{}", selected as usize),
                                        w,
                                        cx,
                                    )
                                })
                                .unwrap();
                            } else if let Some(x) = match name {
                                "integration" => Some(300.),
                                "setup-normal" => Some(523.),
                                "setup-priority" => Some(613.),
                                _ => None,
                            } {
                                cx.update(|w, cx| ui::qa::tap(w, cx, x, 171.)).unwrap();
                            }
                            if matches!(
                                name,
                                "setup-busy"
                                    | "upgrade-running"
                                    | "setup-finished"
                                    | "setup-remove"
                                    | "remove-running"
                                    | "remove-finished"
                            ) {
                                cx.update(|w, cx| w.draw(cx).clear(cx)).unwrap();
                            }
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(600))
                                .await;
                            if cx
                                .update(|w, cx| {
                                    if name == "setup" {
                                        w.bounds_changed(cx);
                                    }
                                    w.draw(cx).clear(cx);
                                })
                                .is_err()
                            {
                                return;
                            }
                            let _ = view.update_in(cx, |s, w, cx| {
                                let out = ui::qa::dest();
                                fs::create_dir_all(&out).unwrap();
                                w.render_to_image()
                                    .unwrap()
                                    .save(out.join(format!("{name}.png")))
                                    .unwrap();
                                if name == "setup" {
                                    assert_eq!(s.choices.language, crate::i18n::Language::System);
                                    assert!(s.existing.is_empty());
                                    s.existing = vec![discovery::Existing {
                                        dir: s.spec.dir.clone(),
                                        version: VERSION.to_owned(),
                                    }];
                                    cx.notify();
                                } else if name == "setup-existing" {
                                    assert!(s.upgrade_target().is_none());
                                    s.existing[0].version = "0.0.1".into();
                                    cx.notify();
                                } else if name == "setup-upgrade" {
                                    assert!(s.upgrade_target().is_some());
                                    s.enter_running(cx);
                                } else if name == "upgrade-running" {
                                    assert!(s.instance.is_none() && s.force_delay.is_none());
                                    // Changing the language after an upgrade only affects the wizard.
                                    s.step = Step::Upgraded;
                                    s.select_language(selected, w, cx);
                                    assert_ne!(tag(), original);
                                    assert!(!s.saving_language && s.error.is_none());
                                    s.select_language(Language::System, w, cx);
                                    assert_eq!(tag(), original);
                                    s.step = Step::Welcome;
                                    s.existing.clear();
                                    cx.notify();
                                } else if name == "setup-languages" {
                                    assert_eq!(s.choices.language, Language::System);
                                } else if name == "setup-selected" {
                                    assert_eq!(s.choices.language, selected);
                                    assert_eq!(&*component::locale(), tag());
                                    assert_ne!(language::title(), title_before);
                                    assert_eq!(language::title(), tr(ui::NAME));
                                    s.select_language(Language::System, w, cx);
                                    assert_eq!(tag(), original);
                                    s.step = Step::Options;
                                    cx.notify();
                                } else if name == "options" {
                                    assert!(s.spec.desktop);
                                    assert_eq!(s.spec.menu, cfg!(windows));
                                    s.step = Step::Integration;
                                    cx.notify();
                                } else if name == "integration" {
                                    assert_eq!(s.choices.startup, Startup::Off);
                                } else if name == "setup-normal" {
                                    assert_eq!(s.choices.startup, Startup::Standard);
                                } else if name == "setup-priority" {
                                    assert_eq!(s.choices.startup, Startup::Early);
                                    // Preview completed and removal layouts without installing.
                                    s.profile = Some(s.spec.data_anchor().unwrap());
                                    s.step = Step::Busy;
                                    cx.notify();
                                } else if name == "setup-busy" {
                                    s.select_language(selected, w, cx);
                                    assert_eq!(tag(), original);
                                    s.step = Step::Finished;
                                    cx.notify();
                                } else if name == "setup-finished" {
                                    s.remove = true;
                                    s.step = Step::Remove;
                                    cx.notify();
                                } else if name == "setup-remove" {
                                    // Preview the warning without a live process or a close token.
                                    s.enter_running(cx);
                                } else if name == "remove-running" {
                                    assert!(s.instance.is_none());
                                    assert!(s.force_delay.is_none());
                                    s.step = Step::Finished;
                                    cx.notify();
                                } else if name == "remove-selected" {
                                    assert_eq!(s.choices.language, selected);
                                    assert_ne!(tag(), original);
                                    assert!(!s.saving_language && s.error.is_none());
                                    cx.quit();
                                }
                            });
                        }
                    })
                    .detach();
                });
            }
            if activate {
                w.activate_window();
            }
            window
        });
        cx.spawn(async move |_| {
            crate::require_startup(
                opening
                    .await
                    .map_err(|e| e.context(tr("无法创建安装向导窗口"))),
            );
            ready.set(true);
        })
        .detach();
    });
    ensure!(opened.get(), "{}", tr("无法创建安装向导窗口"));
    Ok(())
}
impl Wizard {
    fn chrome(i: Ink) -> TitleBar {
        let mac = cfg!(target_os = "macos");
        let caption = row().flex_1().gap(px(7.));
        let caption = if mac {
            caption.justify_center()
        } else {
            caption.child(brand(i, 23.))
        };
        TitleBar::new()
            .window_controls(!mac)
            .pl(px(if mac { 0. } else { 10. }))
            .bg(rgb(i.paper))
            .border_color(rgb(i.border))
            .text_color(rgb(i.text))
            .child(caption.child(strong(language::title(), 16., i.text)))
    }

    fn badge(glyph: &str, i: Ink) -> Div {
        row()
            .size(px(38.))
            .flex_shrink_0()
            .rounded(px(10.))
            .bg(rgb(i.tint()))
            .justify_center()
            .child(icon(glyph, 20., i.highlight()))
    }
    fn options(&self, i: Ink, cx: &Cx) -> Div {
        let mut card = panel(i)
            .gap(px(14.))
            .child(self.path(Program, i, cx))
            .child(self.path(Library, i, cx))
            .child(self.path(Data, i, cx))
            .child(div().w_full().h(px(1.)).bg(rgb(i.border)));
        let mut items = row().gap(px(22.));
        for (desktop, name, on) in [
            (true, tr("桌面快捷方式"), self.spec.desktop),
            (false, tr("开始菜单"), self.spec.menu),
        ] {
            if !desktop && !cfg!(windows) {
                continue;
            }
            items = items.child(
                hit(format!("shortcut-{desktop}"), i)
                    .px(px(4.))
                    .h(px(31.))
                    .gap(px(8.))
                    .child(switch(on, i))
                    .child(label(name, 15., i.text))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if desktop {
                            s.spec.desktop = !s.spec.desktop;
                        } else {
                            s.spec.menu = !s.spec.menu;
                        }
                        cx.notify();
                    })),
            );
        }
        card = card.child(items);
        card
    }
    fn integration(&self, i: Ink, cx: &Cx) -> Div {
        let target = cx.weak_entity();
        let login = row()
            .child(strong(tr("登录时启动"), 16., i.text))
            .child(grow())
            .child(ui::chrome::startup_choices(
                "setup",
                self.choices.startup,
                i,
                move |mode, _, cx| {
                    let _ = target.update(cx, |s, cx| {
                        s.choices.startup = mode;
                        cx.notify();
                    });
                },
            ));
        let groups: Vec<links::Extensions> = if cfg!(windows) {
            storage::index::EXTENSIONS
                .iter()
                .map(|&ext| vec![ext])
                .collect()
        } else {
            vec![links::markdown(), vec!["txt"]]
        };
        let mut heading = row()
            .child(strong(tr("默认使用墨页打开"), 16., i.text))
            .child(grow());
        if cfg!(windows) {
            let all = links::markdown()
                .iter()
                .all(|e| self.choices.suffixes.contains(e));
            let label = if all {
                tr("取消全部 Markdown")
            } else {
                tr("选择全部 Markdown")
            };
            heading = heading.child(pill("setup-all-markdown", label, i, false).on_click(
                cx.listener(|s, _, _, cx| {
                    s.choices.toggle(&links::markdown());
                    cx.notify();
                }),
            ));
        }
        let mut kinds = row().gap(px(18.)).flex_wrap();
        for group in groups {
            let on = group.iter().all(|e| self.choices.suffixes.contains(e));
            let choice = component::checkbox::Checkbox::new(SharedString::from(format!(
                "setup-file-{}",
                group[0]
            )))
            .checked(on)
            .label(links::label(&group))
            .on_change(cx.listener(move |s, _, _, cx| {
                s.choices.toggle(&group);
                cx.notify();
            }));
            kinds = kinds.child(choice);
        }
        let hint = if cfg!(windows) {
            tr("安装后自动检测所选格式，仅在需要确认时打开 Windows 默认应用设置。")
        } else {
            tr("安装后会按文稿类型向 macOS 申请更改默认应用。请按系统提示确认。")
        };
        // Center one or two lines in the same space so the file choices stay put.
        let startup = col()
            .child(login)
            .child(
                row().min_h(px(49.)).child(
                    label(tr(Startup::DESCRIPTION), 14., i.sub)
                        .flex_1()
                        .min_w_0()
                        .line_height(px(20.)),
                ),
            )
            .child(div().w_full().h(px(1.)).bg(rgb(i.border)));
        panel(i)
            .child(startup)
            .child(heading)
            .child(kinds)
            .child(label(hint, 14., i.sub).line_height(px(21.)))
            .child(label(tr("都可留空，稍后在墨页设置中更改。"), 14., i.sub))
    }
    fn content(&self, i: Ink, w: &mut Window, cx: &mut Cx) -> Div {
        match self.step {
            Step::Welcome if !self.existing.is_empty() => self.installations(i, w, cx),
            Step::Scanning | Step::Welcome => self.welcome(i),
            Step::Options => self.options(i, cx),
            Step::Integration => self.integration(i, cx),
            Step::Remove => self.removal(i, cx),
            Step::Running => self.running_notice(i),
            Step::Checking | Step::Busy | Step::Upgrading => {
                let label = if self.step == Step::Upgrading {
                    tr("正在升级墨页…")
                } else if self.step == Step::Checking {
                    tr("正在确认墨页是否已退出…")
                } else if self.remove {
                    tr("正在清理所选项目…")
                } else {
                    tr("正在复制并核验程序…")
                };
                panel(i).p(px(32.)).child(strong(label, 19., i.highlight()))
            }
            Step::Finished | Step::Upgraded => self.finished(i, w, cx),
        }
    }

    fn welcome(&self, i: Ink) -> Div {
        let mut card = panel(i).p(px(22.)).gap(px(23.));
        let features = [
            (
                "book-open",
                tr("本地 Markdown 笔记"),
                tr("可直接打开已有笔记文件夹，文件保留在原处。"),
            ),
            (
                "sticky-note",
                tr("桌面便签"),
                tr("把常用笔记单独打开，随时置顶和编辑。"),
            ),
            (
                "hard-drive",
                tr("按需加载"),
                tr("分段读取长文。启动项默认关闭，可在设置中调整。"),
            ),
        ];
        for (glyph, name, body) in features {
            let text = col()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(strong(name, 16., i.text))
                .child(label(body, 14., i.sub));
            card = card.child(
                row()
                    .py(px(4.))
                    .gap(px(16.))
                    .child(Self::badge(glyph, i))
                    .child(text),
            );
        }
        card
    }

    fn finished(&self, i: Ink, w: &mut Window, cx: &mut Cx) -> Div {
        let title = if self.step == Step::Upgraded {
            tr("升级完成")
        } else if !self.remove {
            tr("安装完成")
        } else if !self.selection.program {
            tr("所选项目已清理，程序已保留")
        } else if cfg!(windows) {
            tr("关闭此窗口后完成卸载")
        } else {
            tr("卸载完成")
        };
        let mut body = panel(i).child(
            row()
                .gap(px(11.))
                .child(icon("check", 26., i.accent))
                .child(strong(title, 22., i.text)),
        );
        if self.remove {
            return body;
        }
        for message in self
            .messages
            .settings_error
            .iter()
            .chain(&self.messages.associations)
        {
            body = body.child(label(message.clone(), 15., i.sub).line_height(px(21.)));
        }
        body = body.child(self.folder(Program, &self.spec.dir, i, w, cx));
        if let Ok(anchor) = self.spec.data_anchor() {
            let notes = anchor.join("Notes");
            let library = self.choices.library.as_ref().unwrap_or(&notes);
            body = body.child(self.folder(Library, library, i, w, cx));
        }
        if let Some(data) = self.profile.as_ref() {
            body = body.child(self.folder(Data, data, i, w, cx));
        }
        body
    }
    fn verify_links(&mut self, cx: &mut Cx) {
        if self.step != Step::Finished || self.remove || self.choices.suffixes.is_empty() {
            return;
        }
        let exe = executable(&self.spec.dir);
        self.checking = Some(cx.spawn(async move |this, cx| {
            if let Ok(rows) = links::inspect_for(exe, cx.background_executor()).await {
                let _ = this.update(cx, |s, cx| {
                    s.messages.associations =
                        Some(integration::checked(&s.choices.suffixes, &rows));
                    cx.notify();
                });
            }
        }));
    }

    fn submit(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.locked() {
            return;
        }
        self.error = None;
        match self.step {
            Step::Welcome if self.existing.is_empty() => {
                self.step = Step::Options;
                cx.notify();
            }
            Step::Welcome | Step::Scanning | Step::Upgrading => {}
            Step::Options | Step::Integration if !self.existing.is_empty() => {
                self.step = Step::Welcome;
                cx.notify();
            }
            Step::Options => self.check_paths(w, cx),
            Step::Remove => {
                w.blur(cx);
                #[cfg(target_os = "macos")]
                if self.selection.system {
                    self.release = Default::default();
                    self.step = Step::Checking;
                    cx.spawn_in(w, async move |this, cx| {
                        let status = links::inspect(cx.background_executor()).await;
                        let _ = this.update_in(cx, |s, w, cx| {
                            s.step = Step::Remove;
                            match status {
                                Ok(items) => s.replacements(
                                    items
                                        .into_iter()
                                        .filter(|item| item.ours)
                                        .map(|item| item.extensions)
                                        .collect(),
                                    w,
                                    cx,
                                ),
                                Err(e) => s.error = Some(crate::i18n::user_error(&e)),
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                    cx.notify();
                    return;
                }
                self.check_running(false, cx);
            }
            Step::Integration => {
                let choices = self.choices.clone();
                let selection = choices.clone();
                let spec = self.spec.clone();
                let displayed = self.profile.clone().unwrap_or_default();
                self.step = Step::Busy;
                cx.notify();
                cx.spawn(async move |this, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            ensure!(
                                cleanup::locations(&spec)?.active == displayed,
                                tr("数据位置或文件已改变，请重新打开向导")
                            );
                            selection.validate_library(&spec)?;
                            maintenance::install(spec)
                        })
                        .await;
                    let messages = match &result {
                        Ok(installed) => choices.apply(installed, cx.background_executor()).await,
                        _ => integration::Summary::default(),
                    };
                    let profile = if let Ok(installed) = &result {
                        let spec = installed.clone();
                        cx.background_executor()
                            .spawn(async move {
                                if let Some((_, library, root)) =
                                    integration::installed_preferences(&spec)
                                {
                                    Some((root, library))
                                } else {
                                    spec.data_anchor().ok().map(|root| (root, choices.library))
                                }
                            })
                            .await
                    } else {
                        None
                    };
                    let _ = this.update(cx, |s, cx| {
                        match result {
                            Ok(spec) => {
                                s.spec = spec;
                                if let Some((root, library)) = profile {
                                    s.profile = Some(root);
                                    s.choices.library = library;
                                }
                                s.messages = messages;
                                s.step = Step::Finished;
                            }
                            Err(e) => {
                                s.step = Step::Options;
                                s.error = Some(crate::i18n::user_error(&e));
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Step::Finished | Step::Upgraded => {
                if self.step == Step::Finished
                    && !self.remove
                    && let Err(e) = Command::new(executable(&self.spec.dir))
                        .current_dir(&self.spec.dir)
                        .env_remove("LEAFNOTE_DATA")
                        .spawn()
                {
                    self.error = Some(tf("无法启动 · {0}", &[&crate::i18n::Message::from_io(&e)]));
                    cx.notify();
                    return;
                }
                w.remove_window();
            }
            Step::Checking | Step::Running | Step::Busy => {}
        }
    }
}
fn setup_dark(w: &Window) -> bool {
    #[cfg(all(feature = "qa", debug_assertions))]
    if std::env::var_os("LEAFNOTE_QA_DARK_SETUP").is_some() {
        return true;
    }
    system_dark(w)
}

impl Wizard {
    // Only a fresh install follows these four stages. Maintenance and
    // upgrading have their own choices, with no path or startup steps.
    fn progress(&self, i: Ink) -> Option<Div> {
        if self.remove || !self.existing.is_empty() {
            return None;
        }
        let stage = match self.step {
            Step::Welcome => 1,
            Step::Options | Step::Checking => 2,
            Step::Integration | Step::Busy => 3,
            Step::Finished => 4,
            _ => return None,
        };
        Some(
            row()
                .flex_shrink_0()
                .gap(px(12.))
                .child(label(format!("{stage} / 4"), 13., i.sub))
                .child(row().gap(px(5.)).children((1..=4).map(|index| {
                    div()
                        .rounded_full()
                        .w(px(24.))
                        .h(px(4.))
                        .bg(rgb(if index <= stage { i.accent } else { i.border }))
                }))),
        )
    }
}

impl Render for Wizard {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let dark = setup_dark(w);
        let i = Ink::from(PRESETS[0], dark);
        let bar = Self::chrome(i);
        let opacity = self.transition.opacity(self.step, w, cx);
        let title = if self.remove {
            tr("墨页卸载向导")
        } else {
            tr("墨页安装向导")
        };
        let hero = row()
            .w_full()
            .px(px(32.))
            .py(px(20.))
            .gap(px(16.))
            .flex_shrink_0()
            .child(brand(i, 54.))
            .child(
                col()
                    .gap(px(2.))
                    .child(strong(title, 25., i.text))
                    .child(label(
                        tf(
                            "版本 {0}   ·   {1}   ·   程序 {2}",
                            &[
                                &VERSION,
                                &crate::platform::build_target(),
                                &storage::index::size_label(self.bytes),
                            ],
                        ),
                        14.,
                        i.sub,
                    )),
            )
            .child(grow())
            .child(self.language_picker(i, cx));
        let mut actions = row()
            .h(px(68.))
            .flex_shrink_0()
            .px(px(32.))
            .children(self.progress(i))
            .gap(px(10.))
            .bg(rgb(i.paper))
            .border_t_1()
            .border_color(rgb(i.border));
        if self.step == Step::Running {
            actions = self.running_actions(actions, i, cx);
        } else if self.step == Step::Scanning
            || (self.step == Step::Welcome && !self.existing.is_empty())
        {
            actions = self.installation_actions(actions, i, cx);
        } else if !self.step.busy() {
            actions = actions.child(grow());
            if self.step != Step::Upgraded && !(self.remove && self.step == Step::Finished) {
                let back = matches!(self.step, Step::Options | Step::Integration);
                actions = actions.child(
                    path_field::keyboard(
                        button(
                            "back",
                            if back {
                                tr("上一步")
                            } else if self.step == Step::Finished {
                                tr("稍后启动")
                            } else {
                                tr("取消")
                            },
                            if back { "arrow-left" } else { "x" },
                            i,
                            false,
                        ),
                        i,
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if s.saving_language {
                            return;
                        }
                        if back {
                            s.checking = None;
                            s.step = if s.step == Step::Integration {
                                Step::Options
                            } else {
                                Step::Welcome
                            };
                            s.error = None;
                            cx.notify();
                        } else {
                            w.remove_window();
                        }
                    })),
                );
            }
            let next = match self.step {
                Step::Welcome | Step::Options => tr("下一步"),
                Step::Remove if !self.selection.program => tr("清理所选项"),
                Step::Remove => tr("确认卸载"),
                Step::Upgraded => tr("完成"),
                Step::Finished if self.remove => tr("完成"),
                Step::Finished => tr("启动墨页"),
                _ => tr("安装墨页"),
            };
            let tone = if self.step == Step::Remove {
                Ink {
                    accent: i.danger(),
                    ..i
                }
            } else {
                i
            };
            let mut proceed = button(
                "proceed",
                next,
                match self.step {
                    Step::Welcome | Step::Options => "arrow-right",
                    Step::Remove => "trash",
                    Step::Finished if !self.remove => "power",
                    Step::Upgraded | Step::Finished => "check",
                    _ => "download",
                },
                tone,
                true,
            )
            .min_w(px(82.));
            if self.step == Step::Options {
                // Keep a just-typed parent intact until submission. Otherwise
                // mouse-down blur can hide the normalized folder before review.
                proceed = proceed.on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
            }
            if self.step == Step::Remove && !self.selection.valid() {
                actions = actions
                    .child(label(tr("请选择要清理的项目"), 14., i.sub))
                    .child(proceed.opacity(0.45).cursor_default());
            } else {
                actions = actions.child(
                    path_field::keyboard(proceed, tone)
                        .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
                );
            }
        }
        let mut layout = col()
            .size_full()
            .bg(linear_gradient(
                135.,
                linear_color_stop(rgb(i.tint()), 0.),
                linear_color_stop(rgb(i.bg), 0.78),
            ))
            .font_family(font::FAMILY)
            .text_color(rgb(i.text))
            .text_size(px(15.))
            .child(bar)
            .child(hero)
            .child(
                col()
                    .id("wizard-body")
                    .opacity(opacity)
                    .min_h_0()
                    .flex_1()
                    .overflow_y_scrollbar()
                    .child(
                        col()
                            .px(px(32.))
                            .pb(px(12.))
                            .flex_shrink_0()
                            .child(self.content(i, w, cx)),
                    ),
            );
        if let Some(err) = &self.error {
            layout = layout.child(label(err.clone(), 14., i.danger()).px(px(32.)).py(px(8.)));
        }
        if self.saving_language {
            actions = actions.opacity(0.55);
        }
        layout.child(actions).child(crate::ui::popup::layer(w, cx))
    }
}
