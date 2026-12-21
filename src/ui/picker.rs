//! Themed file and folder selection. Listing is performed off the UI thread.
//! Keep native paths in memory, even when their display form is lossy.
use crate::i18n::tr;
use crate::ui::popup::MenuHint as _;
use gpui_kit::{
    component::{
        ActiveTheme as _, WindowExt,
        input::{InputEvent, InputState},
    },
    prelude::FluentBuilder,
    *,
};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Open,
    Folder,
    Save,
}
type Accept = Box<dyn FnOnce(Vec<PathBuf>, &mut Window, &mut App)>;

pub(crate) struct Picker {
    kind: Kind,
    title: SharedString,
    extensions: Vec<String>,
    start: Option<PathBuf>,
    filename: String,
    new_only: bool,
}
impl Picker {
    pub(crate) fn open(title: impl Into<SharedString>, extensions: &[&str]) -> Self {
        Self {
            kind: Kind::Open,
            title: title.into(),
            extensions: extensions.iter().map(|s| s.to_ascii_lowercase()).collect(),
            start: None,
            filename: String::new(),
            new_only: false,
        }
    }
    pub(crate) fn folder(title: impl Into<SharedString>) -> Self {
        Self {
            kind: Kind::Folder,
            ..Self::open(title, &[])
        }
    }
    pub(crate) fn save(title: impl Into<SharedString>, filename: impl AsRef<Path>) -> Self {
        let filename = filename.as_ref();
        Self {
            kind: Kind::Save,
            filename: filename
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            start: filename
                .parent()
                .filter(|p| p.is_absolute())
                .map(Path::to_owned),
            ..Self::open(title, &[])
        }
    }
    pub(crate) fn new_only(mut self) -> Self {
        self.new_only = true;
        self
    }
    pub(crate) fn at(mut self, path: impl AsRef<Path>) -> Self {
        self.start = Some(path.as_ref().to_owned());
        self
    }
    pub(crate) fn pick<T: 'static>(
        self,
        w: &mut Window,
        cx: &mut Context<T>,
        accept: impl FnOnce(&mut T, PathBuf, &mut Window, &mut Context<T>) + 'static,
    ) {
        let target = cx.weak_entity();
        self.show(
            false,
            w,
            cx,
            Box::new(move |mut paths, w, cx| {
                if let Some(p) = paths.pop() {
                    let _ = target.update(cx, |s, cx| accept(s, p, w, cx));
                }
            }),
        )
    }
    pub(crate) fn many<T: 'static>(
        self,
        w: &mut Window,
        cx: &mut Context<T>,
        accept: impl FnOnce(&mut T, Vec<PathBuf>, &mut Window, &mut Context<T>) + 'static,
    ) {
        let target = cx.weak_entity();
        self.show(
            true,
            w,
            cx,
            Box::new(move |paths, w, cx| {
                let _ = target.update(cx, |s, cx| accept(s, paths, w, cx));
            }),
        )
    }
    fn show(self, multiple: bool, w: &mut Window, cx: &mut App, accept: Accept) {
        let title = self.title.clone();
        let browser = cx.new(|cx| Browser::new(self, multiple, accept, w, cx));
        let cancelled = browser.read(cx).cancelled.clone();
        w.open_dialog(cx, move |d, w, _| {
            let flag = cancelled.clone();
            d.on_close(move |_, _, _| flag.set(true))
                .title(title.clone())
                .width(px(700.).min(w.viewport_size().width - px(22.)))
                .overlay_closable(false)
                .child(browser.clone())
        });
    }
}

#[derive(Debug)]
struct Entry {
    path: PathBuf,
    name: String,
    folder: bool,
}
fn extension(path: &Path, extensions: &[String]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|x| x.eq_ignore_ascii_case(e)))
}
fn listing(folder: &Path, kind: Kind, extensions: &[String]) -> io::Result<Vec<Entry>> {
    let mut files = vec![];
    for item in fs::read_dir(folder)? {
        let Ok(entry) = item else { continue };
        let path = entry.path();
        let is_match = extension(&path, extensions);
        let app = cfg!(target_os = "macos")
            && kind == Kind::Open
            && is_match
            && path.extension().is_some_and(|s| s == "app");
        let Ok(ty) = entry.file_type() else {
            continue;
        };
        let is_dir = !app && (ty.is_dir() || (ty.is_symlink() && path.is_dir()));
        if !is_dir
            && (!app && !ty.is_file() && !ty.is_symlink()
                || kind == Kind::Folder
                || (!extensions.is_empty() && !is_match))
        {
            continue;
        }
        files.push(Entry {
            path,
            name: entry.file_name().to_string_lossy().into_owned(),
            folder: is_dir,
        });
    }
    files.sort_by_cached_key(|e| (!e.folder, e.name.to_lowercase()));
    Ok(files)
}
fn name_only(raw: &str) -> Option<&str> {
    let name = raw.trim();
    if name.is_empty()
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
        || name.ends_with('.')
    {
        return None;
    }
    if cfg!(windows) {
        if name.contains(['<', '>', '"', '|', '?', '*']) {
            return None;
        }
        let stem = name.split('.').next()?.trim().to_ascii_uppercase();
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (["COM", "LPT"].iter().any(|key| {
                stem.strip_prefix(key)
                    .is_some_and(|v| v.len() == 1 && v.as_bytes()[0].is_ascii_digit())
            }))
        {
            return None;
        }
    }
    matches!(
        Path::new(name).components().next(),
        Some(Component::Normal(_))
    )
    .then_some(name)
}
fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default()
}
fn roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let bits = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
        (0..26)
            .filter(|n| bits & (1 << n) != 0)
            .map(|n| PathBuf::from(format!("{}:\\", (b'A' + n) as char)))
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/"), PathBuf::from("/Volumes")]
    }
}
struct Browser {
    spec: Picker,
    accept: Option<Accept>,
    multiple: bool,
    directory: PathBuf,
    items: Vec<Entry>,
    visible: Vec<usize>,
    selected: BTreeSet<usize>,
    cursor: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    path: Entity<InputState>,
    name: Entity<InputState>,
    mkdir: Entity<InputState>,
    creating: bool,
    overwrite: Option<(PathBuf, u64, Option<std::time::SystemTime>)>,
    cancelled: std::rc::Rc<std::cell::Cell<bool>>,
    serial: u64,
    busy: bool,
    error: Option<&'static str>,
    roots: Vec<PathBuf>,
}
impl Browser {
    fn new(
        spec: Picker,
        multiple: bool,
        accept: Accept,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let start = spec
            .start
            .clone()
            .filter(|p| p.is_absolute())
            .unwrap_or_else(home);
        let path = cx.new(|cx| InputState::new(w, cx).default_value(start.display().to_string()));
        let name = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder(if spec.kind == Kind::Save {
                    tr("文件名")
                } else {
                    tr("筛选当前文件夹")
                })
                .default_value(spec.filename.clone())
        });
        let mkdir = cx.new(|cx| InputState::new(w, cx).placeholder(tr("新文件夹名称")));
        cx.subscribe_in(&path, w, |s: &mut Self, _, e, w, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                s.go(w, cx)
            }
        })
        .detach();
        cx.subscribe_in(&mkdir, w, |s: &mut Self, _, e, w, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                s.submit(w, cx)
            }
        })
        .detach();
        cx.subscribe_in(&name, w, |s: &mut Self, _, e, w, cx| match e {
            InputEvent::Change => {
                s.overwrite = None;
                s.error = None;
                s.filter(cx);
                cx.notify()
            }
            InputEvent::PressEnter { .. } => s.submit(w, cx),
            _ => {}
        })
        .detach();
        let mut state = Self {
            spec,
            multiple,
            accept: Some(accept),
            directory: start.clone(),
            path,
            name,
            mkdir,
            creating: false,
            items: vec![],
            visible: vec![],
            cursor: None,
            selected: BTreeSet::new(),
            serial: 0,
            busy: false,
            error: None,
            overwrite: None,
            cancelled: Default::default(),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            roots: roots(),
        };
        state.load(start, true, w, cx);
        state
    }
    fn go(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let input = self.path.read(cx).value();
        let dir = PathBuf::from(input.trim().trim_matches('"'));
        if dir.is_absolute() {
            self.load(dir, false, w, cx)
        } else {
            self.error = Some(tr("请输入完整路径"));
            cx.notify()
        }
    }
    fn load(&mut self, requested: PathBuf, nearest: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.serial += 1;
        let serial = self.serial;
        self.busy = true;
        self.error = None;
        self.overwrite = None;
        let kind = self.spec.kind;
        let exts = self.spec.extensions.clone();
        cx.spawn_in(w, async move |this, cx| {
            let (dir, result) = cx
                .background_executor()
                .spawn(async move {
                    let dir = if nearest {
                        requested
                            .ancestors()
                            .find(|p| p.is_dir())
                            .map(Path::to_owned)
                            .unwrap_or_else(home)
                    } else {
                        requested
                    };
                    let result = listing(&dir, kind, &exts);
                    (dir, result)
                })
                .await;
            let _ = this.update_in(cx, move |s, w, cx| {
                if s.serial != serial || s.cancelled.get() {
                    return;
                }
                s.busy = false;
                match result {
                    Ok(items) => {
                        s.directory = dir;
                        s.items = items;
                        s.visible.clear();
                        s.selected.clear();
                        s.cursor = None;
                        s.creating = false;
                        s.path.update(cx, |v, cx| {
                            v.set_value(s.directory.display().to_string(), w, cx)
                        });
                        if kind != Kind::Save {
                            s.name.update(cx, |v, cx| v.set_value("", w, cx));
                        }
                        s.filter(cx);
                    }
                    Err(_) => s.error = Some(tr("无法读取目录，请检查路径和访问权限")),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn filter(&mut self, cx: &App) {
        if self.spec.kind == Kind::Save && self.visible.len() == self.items.len() {
            return;
        }
        let search = if self.spec.kind == Kind::Save {
            String::new()
        } else {
            self.name.read(cx).value().trim().to_lowercase()
        };
        self.visible = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| search.is_empty() || item.name.to_lowercase().contains(&search))
            .map(|(n, _)| n)
            .collect();
        self.selected.clear();
        self.cursor = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
    fn create(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let value = self.mkdir.read(cx).value();
        let Some(name) = name_only(&value) else {
            self.error = Some(tr("请填写有效的名称"));
            cx.notify();
            return;
        };
        let path = self.directory.join(name);
        self.serial += 1;
        let serial = self.serial;
        self.busy = true;
        cx.spawn_in(w, async move |this, cx| {
            let (path, ok) = cx
                .background_executor()
                .spawn(async move {
                    let ok = fs::create_dir(&path).is_ok();
                    (path, ok)
                })
                .await;
            let _ = this.update_in(cx, move |s, w, cx| {
                if s.serial != serial || s.cancelled.get() {
                    return;
                }
                s.busy = false;
                if ok {
                    s.mkdir.update(cx, |v, cx| v.set_value("", w, cx));
                    s.load(path, false, w, cx)
                } else {
                    s.error = Some(tr("无法新建文件夹，请检查同名项和权限"));
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn select(
        &mut self,
        position: usize,
        open: bool,
        shift: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let Some(&index) = self.visible.get(position) else {
            return;
        };
        let entry = &self.items[index];
        self.focus.focus(w, cx);
        if open && entry.folder {
            return self.load(entry.path.clone(), false, w, cx);
        }
        if self.spec.kind == Kind::Save && !entry.folder {
            self.name
                .update(cx, |v, cx| v.set_value(entry.name.clone(), w, cx));
        }
        let folders = self.spec.kind == Kind::Folder;
        if self.multiple && entry.folder == folders {
            self.selected.retain(|n| self.items[*n].folder == folders);
        }
        if self.multiple
            && shift
            && entry.folder == folders
            && let Some(first) = self.cursor
        {
            for &n in &self.visible[position.min(first)..=position.max(first)] {
                if self.items[n].folder == (self.spec.kind == Kind::Folder) {
                    self.selected.insert(n);
                }
            }
        } else if self.multiple && entry.folder == (self.spec.kind == Kind::Folder) {
            if !self.selected.insert(index) && !open {
                self.selected.remove(&index);
            }
        } else {
            self.selected.clear();
            self.selected.insert(index);
        }
        self.cursor = Some(position);
        self.overwrite = None;
        self.error = None;
        cx.notify();
        if open && !entry.folder && self.spec.kind != Kind::Save {
            self.submit(w, cx);
        }
    }
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.accept.is_none() {
            return;
        }
        if self.path.read(cx).value().as_str() != self.directory.display().to_string() {
            return self.go(w, cx);
        }
        if self.creating {
            return self.create(w, cx);
        }
        let paths = match self.spec.kind {
            Kind::Save => {
                let raw = self.name.read(cx).value();
                let Some(name) = name_only(&raw) else {
                    self.error = Some(tr("请填写有效的名称"));
                    cx.notify();
                    return;
                };
                let mut path = self.directory.join(name);
                if path.extension().is_none()
                    && let Some(ext) = Path::new(&self.spec.filename).extension()
                {
                    path.set_extension(ext);
                }
                self.check_save(path, raw.to_string(), w, cx);
                return;
            }
            Kind::Folder if self.selected.is_empty() => vec![self.directory.clone()],
            _ => {
                if self.selected.is_empty() {
                    self.error = Some(tr("请先选择文件"));
                    cx.notify();
                    return;
                }
                if self.spec.kind == Kind::Open
                    && let Some(dir) = self
                        .selected
                        .iter()
                        .map(|n| &self.items[*n])
                        .find(|item| item.folder)
                {
                    return self.load(dir.path.clone(), false, w, cx);
                }
                self.selected
                    .iter()
                    .map(|&n| self.items[n].path.clone())
                    .collect()
            }
        };
        self.finish(paths, w, cx)
    }
    fn check_save(&mut self, path: PathBuf, name: String, w: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        self.serial += 1;
        let serial = self.serial;
        cx.spawn_in(w, async move |this, cx| {
            let (path, check) = cx
                .background_executor()
                .spawn(async move {
                    let check = fs::symlink_metadata(&path);
                    (path, check)
                })
                .await;
            let _ = this.update_in(cx, move |s, w, cx| {
                if serial != s.serial || s.cancelled.get() {
                    return;
                }
                s.busy = false;
                cx.notify();
                if s.creating
                    || s.name.read(cx).value().as_str() != name
                    || s.path.read(cx).value().as_str() != s.directory.display().to_string()
                {
                    return;
                }
                match check {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Ok(_) if s.spec.new_only => {
                        s.error = Some(tr("为保护原文件，请使用尚未占用的文件名"));
                        return;
                    }
                    Ok(meta) if meta.is_file() && !meta.is_symlink() => {
                        let version = (path.clone(), meta.len(), meta.modified().ok());
                        if s.overwrite.as_ref() != Some(&version) {
                            s.overwrite = Some(version);
                            s.error = Some(tr("文件已存在，再次确认将覆盖原文件"));
                            return;
                        }
                    }
                    _ => {
                        s.error = Some(tr("该位置不能保存文件"));
                        return;
                    }
                }
                s.finish(vec![path], w, cx);
            });
        })
        .detach();
        cx.notify();
    }
    fn finish(&mut self, paths: Vec<PathBuf>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.cancelled.get()
            && let Some(accept) = self.accept.take()
        {
            w.close_dialog(cx);
            w.defer(cx, move |w, cx| accept(paths, w, cx));
        }
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.visible.is_empty() {
            return;
        }
        let pos = self.cursor.unwrap_or_default();
        let last = self.visible.len() - 1;
        let pos = match e.keystroke.key.as_str() {
            "enter" => return self.select(pos, true, false, w, cx),
            "space" => return self.select(pos, false, false, w, cx),
            "down" => {
                if self.cursor.is_none() {
                    0
                } else {
                    (pos + 1).min(last)
                }
            }
            "up" => pos.saturating_sub(1),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        cx.stop_propagation();
        w.prevent_default();
        self.cursor = Some(pos);
        self.scroll.scroll_to_item(pos, ScrollStrategy::Center);
        cx.notify();
    }
}
fn glyph(name: &str, ink: Hsla) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(16.))
        .flex_shrink_0()
        .text_color(ink)
}
fn action(
    id: impl Into<SharedString>,
    icon: &str,
    title: impl Into<SharedString>,
    only_icon: bool,
    cx: &App,
) -> Stateful<Div> {
    let title = title.into();
    let c = &cx.theme().colors;
    let (fg, accent) = (c.foreground, c.primary);
    let id = id.into();
    let primary = id.as_str() == "picker-confirm";
    div()
        .id(id.clone())
        .group(id.clone())
        .debug_selector(|| id.to_string())
        .flex()
        .items_center()
        .justify_center()
        .h(px(32.))
        .min_w(px(32.))
        .flex_shrink_0()
        .role(Role::Button)
        .tab_index(0)
        .aria_label(title.clone())
        .cursor_pointer()
        .rounded(px(7.))
        .text_size(px(13.))
        .text_color(fg)
        .when(!only_icon, |v| {
            v.gap(px(6.)).px(px(10.)).child(title.clone())
        })
        .when(!primary, |item| item.hover(move |v| v.text_color(accent)))
        .focus_visible(move |s| s.border_1().border_color(accent))
        .when(!icon.is_empty(), |v| {
            v.child(glyph(icon, fg).group_hover(id, move |s| s.text_color(accent)))
        })
        .when(only_icon, |v| {
            v.menu_hint(move |w, cx| component::tooltip::Tooltip::new(title.clone()).build(w, cx))
        })
}
impl Render for Browser {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let (accent, sub, border, base, tint, danger, fg, inverse) = (
            colors.primary,
            colors.muted_foreground,
            colors.border,
            colors.muted,
            colors.accent,
            colors.danger,
            colors.foreground,
            colors.primary_foreground,
        );
        let path = div()
            .flex()
            .items_center()
            .gap(px(5.))
            .child(
                action("pick-up", "arrow-up", tr("上一级"), true, cx).on_click(cx.listener(
                    |s, _, w, cx| {
                        if let Some(parent) = s.directory.parent() {
                            s.load(parent.to_owned(), false, w, cx);
                        }
                    },
                )),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .debug_selector(|| "picker-path".into())
                    .child(crate::ui::popup::field(&self.path)),
            )
            .child(
                action("pick-go", "arrow-right", tr("前往"), true, cx)
                    .on_click(cx.listener(|s, _, w, cx| s.go(w, cx))),
            )
            .child(
                action("pick-mkdir", "folder-plus", tr("新建文件夹"), true, cx).on_click(
                    cx.listener(|s, _, w, cx| {
                        s.creating = !s.creating;
                        s.error = None;
                        if s.creating {
                            s.mkdir.update(cx, |v, cx| v.focus(w, cx));
                        }
                        cx.notify();
                    }),
                ),
            );
        let mut places = div()
            .id("places")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.))
            .w(px(108.))
            .py(px(5.))
            .child(
                action("pick-home", "", tr("主目录"), false, cx)
                    .on_click(cx.listener(|s, _, w, cx| s.load(home(), false, w, cx))),
            );
        for (n, root) in self.roots.iter().enumerate() {
            let dest = root.clone();
            places = places.child(
                action(
                    format!("pick-disk-{n}"),
                    "",
                    dest.display().to_string(),
                    false,
                    cx,
                )
                .on_click(cx.listener(move |s, _, w, cx| s.load(dest.clone(), false, w, cx))),
            );
        }
        let view = cx.entity();
        let list = uniform_list("picker-entries", self.visible.len(), move |range, _, cx| {
            view.update(cx, |s, cx| {
                range
                    .filter_map(|pos| {
                        let &index = s.visible.get(pos)?;
                        let file = &s.items[index];
                        let marked = s.selected.contains(&index);
                        let folder = file.folder;
                        let hover = cx.theme().colors.list_hover;
                        let mut row = div()
                            .id(("picker-entry", pos))
                            .debug_selector(|| format!("picker-entry-{pos}"))
                            .flex()
                            .items_center()
                            .h(px(34.))
                            .px(px(9.))
                            .gap(px(8.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .role(Role::Button)
                            .aria_label(file.name.clone())
                            .aria_selected(marked)
                            .when(marked, |r| r.bg(tint))
                            .when(!marked, |r| r.hover(move |v| v.bg(hover)))
                            .when(s.cursor == Some(pos), |v| v.border_1().border_color(accent))
                            .child(glyph(
                                if folder { "folder" } else { "file" },
                                if folder || marked { accent } else { sub },
                            ))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .text_color(if marked { accent } else { fg })
                                    .child(file.name.clone()),
                            )
                            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                                s.select(pos, e.click_count() > 1, w.modifiers().shift, w, cx)
                            }));
                        if marked {
                            row = row.child(glyph("check", accent));
                        }
                        if folder {
                            row = row.child(
                                action(
                                    format!("pick-enter-{pos}"),
                                    "chevron-right",
                                    tr("打开文件夹"),
                                    true,
                                    cx,
                                )
                                .on_click(cx.listener(
                                    move |s, _, w, cx| {
                                        cx.stop_propagation();
                                        s.select(pos, true, false, w, cx)
                                    },
                                )),
                            );
                        }
                        Some(row)
                    })
                    .collect::<Vec<_>>()
            })
        })
        .track_scroll(&self.scroll)
        .size_full();
        let main = div()
            .flex()
            .flex_row()
            .w_full()
            .min_h_0()
            .h(
                (w.viewport_size().height - px(if self.creating { 315. } else { 266. }))
                    .clamp(px(72.), px(348.)),
            )
            .rounded(px(9.))
            .border_1()
            .border_color(border)
            .overflow_hidden()
            .when(w.viewport_size().width > px(535.), |v| {
                v.child(places.bg(base))
            })
            .child(
                div()
                    .id("picker-body")
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key))
                    .min_w_0()
                    .flex_1()
                    .p(px(5.))
                    .when(self.visible.is_empty() || self.busy, |v| {
                        v.flex()
                            .items_center()
                            .justify_center()
                            .text_color(sub)
                            .child(if self.busy {
                                tr("正在读取…")
                            } else {
                                tr("没有匹配项")
                            })
                    })
                    .when(!self.visible.is_empty() && !self.busy, |v| v.child(list)),
            );
        let status = if let Some(error) = self.error {
            error.to_owned()
        } else if !self.selected.is_empty() {
            if self.selected.len() == 1 {
                self.items[*self.selected.first().unwrap()].name.clone()
            } else {
                format!("{} · {}", tr("已选择"), self.selected.len())
            }
        } else if self.multiple {
            tr("单击多选，Shift 连选").into()
        } else if self.spec.kind == Kind::Folder {
            tr("选择当前文件夹").into()
        } else {
            self.spec.extensions.join(" · ")
        };
        let primary = if self.creating {
            tr("新建文件夹")
        } else if self.overwrite.is_some() {
            tr("确认覆盖")
        } else if self.spec.kind == Kind::Save {
            tr("保存")
        } else {
            tr("确认")
        };
        let footer = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .text_color(if self.error.is_some() { danger } else { sub })
                    .text_size(px(12.))
                    .line_clamp(2)
                    .child(status),
            )
            .child(
                action("picker-cancel", "", tr("取消"), false, cx).on_click(cx.listener(
                    |s, _, w, cx| {
                        s.cancelled.set(true);
                        w.close_dialog(cx)
                    },
                )),
            )
            .child(
                action("picker-confirm", "", primary, false, cx)
                    .bg(if self.overwrite.is_some() {
                        danger
                    } else {
                        accent
                    })
                    .text_color(inverse)
                    .hover(move |s| s.text_color(inverse).opacity(0.9))
                    .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
            );
        div()
            .flex()
            .flex_col()
            .text_size(px(14.))
            .gap(px(10.))
            .child(path)
            .when(self.creating, |panel| {
                panel.child(
                    div()
                        .debug_selector(|| "picker-mkdir-name".into())
                        .child(crate::ui::popup::field(&self.mkdir)),
                )
            })
            .child(main)
            .child(
                div()
                    .debug_selector(|| "picker-filename".into())
                    .child(crate::ui::popup::field(&self.name)),
            )
            .child(footer)
    }
}
#[cfg(test)]
mod tests {
    use super::{Kind, fs, listing, name_only};
    #[test]
    fn filenames_and_filters_confine_the_choice_to_a_child() {
        for s in ["", "..", "a/b", r"x\y", r"C:\x", "a:fork", "a.", "a\tb"] {
            assert!(name_only(s).is_none(), "{s}");
        }
        assert_eq!(name_only(" 中文 1.json "), Some("中文 1.json"));
        let root = tempfile::tempdir().unwrap();
        let folder = root.path();
        fs::create_dir(folder.join("folder")).unwrap();
        fs::write(folder.join("config.JSON"), b"{}").unwrap();
        fs::write(folder.join("config.txt"), b"").unwrap();
        let rows = listing(folder, Kind::Open, &["json".into()]).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0].folder);
        assert_eq!(rows[1].name, "config.JSON");
        assert_eq!(listing(folder, Kind::Folder, &[]).unwrap().len(), 1);
    }
}

#[cfg(test)]
mod flow;
