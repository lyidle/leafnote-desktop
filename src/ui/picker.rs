//! The OS owns navigation, keyboard shortcuts, native paths and overwrite
//! confirmation. Return to the initiating window only if it is still alive.
use gpui_kit::{App, Context, SharedString, Window};
use std::path::{Path, PathBuf};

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
}
impl Picker {
    pub(crate) fn open(title: impl Into<SharedString>, extensions: &[&str]) -> Self {
        Self {
            kind: Kind::Open,
            title: title.into(),
            extensions: extensions.iter().map(|s| s.to_ascii_lowercase()).collect(),
            start: None,
            filename: String::new(),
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
    fn filters(&self) -> Vec<String> {
        if self.kind == Kind::Save {
            return Path::new(&self.filename)
                .extension()
                .and_then(|v| v.to_str())
                .map(|e| vec![e.to_ascii_lowercase()])
                .unwrap_or_default();
        }
        self.extensions.clone()
    }
    fn show(self, multiple: bool, w: &mut Window, cx: &mut App, accept: Accept) {
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title(self.title.as_str())
            .set_parent(w);
        let filters = self.filters();
        if !filters.is_empty() {
            dialog = dialog.add_filter(self.title.as_str(), &filters);
        }
        if let Some(start) = self.start.filter(|p| p.is_absolute()) {
            dialog = dialog.set_directory(start);
        }
        if self.kind == Kind::Save {
            dialog = dialog.set_file_name(self.filename);
        }
        w.spawn(cx, async move |cx| {
            let paths = match (self.kind, multiple) {
                (Kind::Folder, true) => dialog.pick_folders().await,
                (Kind::Open, true) => dialog.pick_files().await,
                (Kind::Folder, false) => dialog.pick_folder().await.map(|p| vec![p]),
                (Kind::Open, false) => dialog.pick_file().await.map(|p| vec![p]),
                (Kind::Save, _) => dialog.save_file().await.map(|p| vec![p]),
            };
            if let Some(paths) = paths.filter(|p| !p.is_empty()) {
                let paths = paths
                    .into_iter()
                    .map(|file| file.path().to_owned())
                    .collect();
                let _ = cx.update(move |w, cx| accept(paths, w, cx));
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod flow;
