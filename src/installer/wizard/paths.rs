//! Installation drafts live independently of the last validated Install.
//! Only an explicit Next publishes a snapshot for the integration step.
use super::*;
use anyhow::Context;
use component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder;

#[cfg(all(test, debug_assertions))]
mod tests;

struct Entry {
    input: Entity<InputState>,
    default: PathBuf,
}

pub(super) struct Draft {
    program: Entry,
    library: Entry,
    data: Entry,
    // A reinstalled profile can live elsewhere while Notes and the receipt
    // must still refer to the original data anchor.
    existing: Option<Profile>,
}

struct Profile {
    locations: cleanup::Locations,
    library: Option<PathBuf>,
}

impl Draft {
    pub(super) fn new(
        spec: &Install,
        default_program: PathBuf,
        default_data: PathBuf,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let mut entry = |kind, path: &Path, default| {
            let input = path_field::new(path, w, cx);
            cx.subscribe_in(&input, w, move |s, field, event, w, cx| {
                if s.step != Step::Options
                    || matches!(event, InputEvent::Focus)
                    || field.read(cx).is_composing()
                {
                    return;
                }
                let draft = s.paths.as_mut().unwrap();
                if matches!(event, InputEvent::Change) {
                    s.checking = None;
                    s.error = None;
                    draft.follow(kind, w, cx);
                } else if let Ok(path) = draft.target(kind, cx) {
                    draft.set(kind, &path, w, cx);
                }
                cx.notify();
            })
            .detach();
            Entry { input, default }
        };
        let data = spec.data.as_ref().unwrap_or(&default_data);
        let notes = data.join("Notes");
        Self {
            program: entry(Program, &spec.dir, default_program),
            library: entry(Library, &notes, notes.clone()),
            data: entry(Data, data, default_data.clone()),
            existing: None,
        }
    }

    fn entry(&self, kind: Location) -> &Entry {
        match kind {
            Program => &self.program,
            Library => &self.library,
            Data => &self.data,
        }
    }

    fn target(&self, kind: Location, cx: &App) -> Result<PathBuf> {
        kind.target(&self.entry(kind).input.read(cx).value(), &self.data.default)
    }

    fn anchor(&self, cx: &App) -> Result<PathBuf> {
        let data = self.target(Data, cx)?;
        if let Some(profile) = &self.existing
            && path_field::same(&profile.locations.active, &data)
        {
            return Ok(profile.locations.anchor.clone());
        }
        Ok(data)
    }

    /// Derive the next default from the selected program, even while the
    /// user is typing. Never replace an explicitly chosen notebook or profile.
    fn follow(&mut self, kind: Location, w: &mut Window, cx: &mut App) {
        if kind == Program {
            let Ok(program) = self.target(Program, cx) else {
                return;
            };
            let data = program.join("data");
            if path_field::same(&self.data.default, &data) {
                return;
            }
            let automatic = self
                .target(Data, cx)
                .is_ok_and(|v| path_field::same(&v, &self.data.default));
            self.data.default = data;
            if !automatic {
                return;
            }
            path_field::set(&self.data.input, &self.data.default, w, cx);
        } else if kind != Data {
            return;
        }
        let Ok(anchor) = self.anchor(cx) else { return };
        let next = anchor.join("Notes");
        if self.library.default != next {
            if self
                .target(Library, cx)
                .is_ok_and(|p| path_field::same(&p, &self.library.default))
            {
                path_field::set(&self.library.input, &next, w, cx);
            }
            self.library.default = next;
        }
    }

    fn set(&mut self, kind: Location, path: &Path, w: &mut Window, cx: &mut App) {
        path_field::set(&self.entry(kind).input, path, w, cx);
        self.follow(kind, w, cx);
    }

    fn candidate(&self, mut spec: Install, cx: &App) -> Result<(Install, Option<PathBuf>)> {
        spec.dir = self.target(Program, cx)?;
        let data = self.anchor(cx)?;
        // A previously displayed external notebook was reset to Notes. Send
        // the explicit path in that case, since None preserves a saved choice.
        let reset = self
            .existing
            .as_ref()
            .is_some_and(|p| p.locations.anchor == data && p.library.is_some());
        spec.data = (!path_field::same(&data, &spec.dir.join("data"))).then_some(data);
        let library = self.target(Library, cx)?;
        let library = if path_field::same(&library, &self.library.default) {
            reset.then(|| self.library.default.clone())
        } else {
            Some(library)
        };
        Ok((spec, library))
    }
}

enum Checked {
    Installed(discovery::Existing),
    Vacant(Install, Option<PathBuf>, Profile),
}

fn inspect(spec: &Install, library: &mut Option<PathBuf>) -> Result<Profile> {
    cleanup::retained(spec)?;
    let locations = cleanup::locations(spec)?;
    files::directory(&locations.anchor.join("Notes"))?;
    if let Some(dir) = library {
        *dir = storage::normal_path(dir).context(tr("文件夹无法访问"))?;
        if locations.anchor != locations.active {
            ensure!(
                !dir.starts_with(&locations.active) && !locations.active.starts_with(&*dir),
                tr("请选择与程序和应用数据分开的笔记文件夹")
            );
        }
    }
    let existing = integration::installed_preferences(spec).and_then(|(_, library, _)| library);
    Ok(Profile {
        locations,
        library: existing,
    })
}

impl Wizard {
    pub(super) fn check_paths(&mut self, w: &mut Window, cx: &mut Cx) {
        let draft = self.paths.as_ref().unwrap();
        if [Program, Library, Data]
            .iter()
            .any(|&kind| draft.entry(kind).input.read(cx).is_composing())
        {
            return;
        }
        let (spec, mut library) = match draft.candidate(self.spec.clone(), cx) {
            Ok(value) => value,
            Err(_) => {
                // Each location renders its own lexical error under the field.
                self.error = None;
                cx.notify();
                return;
            }
        };
        let mut choices = self.choices.clone();
        self.checking = Some(cx.spawn_in(w, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if let Some(item) = discovery::at(&spec.dir) {
                        return Ok(Checked::Installed(item));
                    }
                    let existing = inspect(&spec, &mut library)?;
                    choices.library = library;
                    choices.validate_library(&spec)?;
                    Ok::<_, anyhow::Error>(Checked::Vacant(spec, choices.library, existing))
                })
                .await;
            let _ = this.update_in(cx, |s, w, cx| {
                if s.step != Step::Options {
                    return;
                }
                s.checking = None;
                match result {
                    Ok(Checked::Installed(item)) => {
                        s.existing = vec![item];
                        s.step = Step::Welcome;
                        w.blur(cx);
                    }
                    Ok(Checked::Vacant(spec, library, existing)) => {
                        let draft = s.paths.as_mut().unwrap();
                        let active = existing.locations.active.clone();
                        let library = library.or_else(|| existing.library.clone());
                        draft.existing = Some(existing);
                        let mut changed = path_field::set(&draft.program.input, &spec.dir, w, cx);
                        changed |= path_field::set(&draft.data.input, &active, w, cx);
                        let notes = library.as_ref().unwrap_or(&draft.library.default);
                        changed |= path_field::set(&draft.library.input, notes, w, cx);
                        if changed {
                            s.error = Some(tr("路径已更新，请确认后再点「下一步」。").into());
                        } else {
                            s.spec.dir = spec.dir;
                            s.spec.data = spec.data;
                            s.profile = Some(active);
                            s.choices.library = library;
                            s.step = Step::Integration;
                            w.blur(cx);
                        }
                    }
                    Err(e) => s.error = Some(crate::i18n::user_error(&e)),
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn path(&self, kind: Location, i: Ink, cx: &Cx) -> Div {
        let draft = self.paths.as_ref().unwrap();
        let entry = draft.entry(kind);
        let (id, input_id) = ids(kind);
        let problem = draft.target(kind, cx).err();
        let mut title = row()
            .gap(px(5.))
            .h(px(22.))
            .child(label("*", 15., i.danger()))
            .child(strong(kind.title(), 15., i.text));
        if entry.input.read(cx).value().as_ref() != entry.default.to_string_lossy() {
            title = title.child(grow()).child(
                path_field::keyboard(
                    tool(format!("reset-{id}"), "rotate-ccw", tr("恢复默认位置"), i).h(px(22.)),
                    i,
                )
                .on_click(cx.listener(move |s, _, w, cx| {
                    let draft = s.paths.as_mut().unwrap();
                    let default = draft.entry(kind).default.clone();
                    draft.set(kind, &default, w, cx);
                    s.checking = None;
                    s.error = None;
                    cx.notify();
                })),
            );
        }
        let choose = path_field::folder_button(format!("choose-{id}"), tr("选择文件夹"), i)
            .on_click(cx.listener(move |s, _, w, cx| {
                let draft = s.paths.as_mut().unwrap();
                let text = draft.entry(kind).input.read(cx).value();
                s.checking = None;
                kind.picker(Path::new(text.as_ref()))
                    .pick(w, cx, move |s, path, w, cx| {
                        let Some(draft) = s.paths.as_mut() else {
                            return;
                        };
                        match kind.picked(path, &draft.data.default) {
                            Ok(path) => {
                                draft.set(kind, &path, w, cx);
                                s.error = None;
                            }
                            Err(e) => s.error = Some(crate::i18n::user_error(&e)),
                        }
                        cx.notify();
                    });
            }));
        let edit = row()
            .w_full()
            .gap(px(9.))
            .child(path_field::input(
                input_id,
                &entry.input,
                kind.title(),
                path_field::Mode::edit(problem.is_none()),
                i,
                cx,
            ))
            .child(choose);
        col()
            .gap(px(4.))
            .child(title)
            .child(edit)
            .when_some(problem, |v, e| {
                v.child(
                    label(crate::i18n::user_error(&e), 12., i.danger())
                        .control_id(format!("error-{id}")),
                )
            })
    }

    pub(super) fn scan_installations(&mut self, cx: &mut Cx) {
        if self.step != Step::Welcome || self.remove {
            return;
        }
        self.step = Step::Scanning;
        self.error = None;
        let previous = std::mem::take(&mut self.existing);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let mut found = discovery::scan();
                    // A copy discovered by typing its location may have no OS entry.
                    for known in previous {
                        if !found
                            .iter()
                            .any(|item| path_field::same(&item.dir, &known.dir))
                            && let Some(item) = discovery::at(&known.dir)
                        {
                            found.push(item);
                        }
                    }
                    found
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.existing = found;
                s.step = Step::Welcome;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn upgrade_target(&self) -> Option<&discovery::Existing> {
        match self.existing.as_slice() {
            [item] if maintenance::newer(&item.version) => Some(item),
            _ => None,
        }
    }

    pub(super) fn perform_upgrade(&mut self, item: discovery::Existing, cx: &mut Cx) {
        self.step = Step::Upgrading;
        self.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let spec = maintenance::upgrade(&item)?;
                    // Read the retained locations for display only. The new-install
                    // choices must never be applied to an existing profile.
                    let (library, profile) = match integration::installed_preferences(&spec) {
                        Some((_, library, active)) => (library, Some(active)),
                        None => (None, cleanup::locations(&spec).ok().map(|p| p.active)),
                    };
                    Ok::<_, anyhow::Error>((spec, library, profile))
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                match result {
                    Ok((spec, library, profile)) => {
                        s.spec = spec;
                        s.choices.library = library;
                        s.profile = profile;
                        s.step = Step::Upgraded;
                    }
                    Err(e) => {
                        s.step = Step::Welcome;
                        s.error = Some(crate::i18n::user_error(&e));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn installation_actions(&self, actions: Div, i: Ink, cx: &Cx) -> Div {
        let actions = actions.child(grow()).child(
            path_field::keyboard(button("cancel-setup", tr("取消"), "x", i, false), i).on_click(
                cx.listener(|s, _, w, _| {
                    if matches!(s.step, Step::Scanning | Step::Welcome) {
                        w.remove_window();
                    }
                }),
            ),
        );
        if self.step == Step::Scanning {
            actions.child(label(tr("正在检测已有安装…"), 14., i.sub))
        } else if self.upgrade_target().is_some() {
            actions.child(
                path_field::keyboard(button("upgrade", tr("升级"), "refresh-cw", i, true), i)
                    .on_click(cx.listener(|s, _, w, cx| {
                        w.blur(cx);
                        s.check_running(false, cx);
                    })),
            )
        } else {
            actions.child(
                path_field::keyboard(button("rescan", tr("重新检测"), "refresh-cw", i, true), i)
                    .on_click(cx.listener(|s, _, _, cx| s.scan_installations(cx))),
            )
        }
    }

    pub(super) fn installations(&self, i: Ink, w: &mut Window, cx: &mut Cx) -> Div {
        let upgrade = self.upgrade_target();
        let title = match upgrade {
            Some(app) => tf("墨页 {0} → {1}", &[&app.version, &VERSION]),
            None => tr("检测到已安装的墨页").to_owned(),
        };
        let hint = if upgrade.is_some() {
            tr("将在原位置升级，保留笔记、附件和设置。").to_owned()
        } else if self.existing.len() > 1 {
            tr("检测到多个安装，无法确定升级目标。请仅保留一个版本后重新检测。").to_owned()
        } else {
            let tool = if cfg!(windows) {
                "Uninstall.exe"
            } else {
                "Uninstall.app"
            };
            tf(
                "无法重复安装或降级。如需卸载，请在安装目录中运行 {0}。",
                &[&tool],
            )
        };
        let mut card = panel(i)
            .child(strong(title, 18., i.text))
            .child(label(hint, 14., i.sub).line_height(px(21.)));
        for (index, app) in self.existing.iter().enumerate() {
            let title = if upgrade.is_some() {
                Program.title().to_owned()
            } else {
                tf("墨页 {0}", &[&app.version])
            };
            let id = format!("installed-{index}");
            card = card.child(
                col()
                    .control_id(id.clone())
                    .gap(px(4.))
                    .child(strong(title, 15., i.text))
                    .child(folder_row(
                        (&id, "path-installed"),
                        Program.title(),
                        &app.dir,
                        false,
                        i,
                        w,
                        cx,
                    )),
            );
        }
        card
    }

    pub(super) fn folder(
        &self,
        kind: Location,
        dir: &Path,
        i: Ink,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let title = kind.title();
        let create = self.step == Step::Finished
            && !self.remove
            && kind == Library
            && self.choices.library.is_none();
        col()
            .gap(px(4.))
            .child(strong(title, 15., i.text))
            .child(folder_row(ids(kind), title, dir, create, i, w, cx))
    }
}

fn folder_row(
    (id, input_id): (&str, &'static str),
    title: &'static str,
    dir: &Path,
    create: bool,
    i: Ink,
    w: &mut Window,
    cx: &mut Cx,
) -> Div {
    let input = w.use_keyed_state(
        SharedString::from(format!("folder-{id}-{}", dir.display())),
        cx,
        |w, cx| path_field::state(dir, w, cx),
    );
    let path = dir.to_owned();
    let open = path_field::folder_button(format!("open-{id}"), tr("打开"), i)
        .aria_label(tf("打开文件夹 · {0}", &[&title]))
        .on_click(cx.listener(move |s, _, _, cx| {
            let result = (|| -> Result<()> {
                if create {
                    files::create_directory(&path)?;
                }
                ensure!(files::directory(&path)?, tr("文件或目录不存在"));
                crate::platform::reveal(&path, true)
            })();
            s.error = result.err().map(|e| crate::i18n::user_error(&e));
            cx.notify();
        }));
    row()
        .w_full()
        .gap(px(9.))
        .child(path_field::input(
            input_id,
            &input,
            title,
            path_field::Mode::ReadOnly,
            i,
            cx,
        ))
        .child(open)
}

fn ids(kind: Location) -> (&'static str, &'static str) {
    match kind {
        Program => ("program", "path-program"),
        Library => ("library", "path-library"),
        Data => ("data", "path-data"),
    }
}
